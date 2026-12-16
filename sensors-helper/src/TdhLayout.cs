// One-time ETW payload layout resolution via tdh.dll, so GameTrace can read
// a few fixed fields (VidPnSourceId, LayerIndex, FlipDoNotFlip, message) out
// of an event record without hardcoding undocumented offsets.
//
// TRACE_EVENT_INFO / EVENT_PROPERTY_INFO were verified against the Windows
// 11 SDK headers and against live TdhGetManifestEventInformation queries:
//   TRACE_EVENT_INFO: PropertyCount @100, TopLevelPropertyCount @104,
//                     EventPropertyInfoArray @112 (inline, ANYSIZE_ARRAY)
//   EVENT_PROPERTY_INFO (24 bytes each): Flags @0, NameOffset @4 (offset
//                     from the start of TRACE_EVENT_INFO, null-terminated
//                     Unicode), InType @8 (USHORT).
// A payload property's byte offset is the sum of the fixed sizes of the
// properties before it; the walk stops at the first variable-length
// property, so anything after one stays unknown (-1) instead of wrong.
//
// Every (provider, event id, event version) is queried at most once and
// cached; the hot ETW path is a dictionary hit and two Marshal reads. If a
// manifest query fails the layout is cached as all -1 and the caller
// degrades (no monitor bucketing, no message filtering) — never a retry
// loop. Only the ETW pump thread touches the cache; Thread.Join on restart
// gives the visibility ordering.
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;

namespace WinperfSensors
{
    sealed class TdhLayout
    {
        // Byte offset of a payload field from the start of UserData;
        // -1 = unknown (manifest query failed or the field is absent or
        // sits after a variable-length property).
        public int VidPnSourceId = -1;
        public int LayerIndex = -1;
        public int FlipDoNotFlip = -1;
        public int Message = -1;

        const int PropertyCountOffset = 100;
        const int TopLevelCountOffset = 104;
        const int PropertyInfoArrayOffset = 112;
        const int PropertyInfoSize = 24;
        const uint ERROR_INSUFFICIENT_BUFFER = 122;
        const uint ERROR_NOT_FOUND = 1168;

        [DllImport("tdh.dll", EntryPoint = "TdhGetManifestEventInformation", SetLastError = true)]
        static extern uint TdhGetManifestEventInformation(ref Guid provider, IntPtr descriptor, IntPtr buffer, ref uint size);

        struct Key : IEquatable<Key>
        {
            public readonly long Lo, Hi;
            public readonly ushort Id;
            public readonly byte Version;
            public Key(long lo, long hi, ushort id, byte version) { Lo = lo; Hi = hi; Id = id; Version = version; }
            public bool Equals(Key o) => Lo == o.Lo && Hi == o.Hi && Id == o.Id && Version == o.Version;
            public override bool Equals(object o) => o is Key && Equals((Key)o);
            public override int GetHashCode()
            {
                unchecked
                {
                    var h = (int)(Lo ^ (Lo >> 32));
                    h = h * 397 ^ (int)(Hi ^ (Hi >> 32));
                    return h * 397 ^ Id ^ Version;
                }
            }
        }

        static readonly Dictionary<Key, TdhLayout> cache = new Dictionary<Key, TdhLayout>();

        /// Layout of the event in <paramref name="record"/>, queried once.
        /// The record's own EVENT_DESCRIPTOR (at offset 40) is passed to TDH,
        /// so Id, Version and the control GUID come straight from the event.
        public static TdhLayout Get(IntPtr record, Guid provider)
        {
            var lo = Marshal.ReadInt64(record, 24);
            var hi = Marshal.ReadInt64(record, 32);
            var id = (ushort)Marshal.ReadInt16(record, 40);
            // EVENT_DESCRIPTOR.Version is a full UCHAR — masking it would
            // collide versions that differ above bit 3 in the cache key.
            var version = Marshal.ReadByte(record, 42);
            var key = new Key(lo, hi, id, version);
            TdhLayout layout;
            if (cache.TryGetValue(key, out layout)) return layout;
            layout = Query(record, provider, id, version);
            cache[key] = layout;
            return layout;
        }

        static TdhLayout Query(IntPtr record, Guid provider, ushort id, byte version)
        {
            var layout = new TdhLayout();
            var descriptor = record + 40; // EVENT_HEADER.EventDescriptor
            uint size = 0;
            // First call with a null buffer: 122 means the event exists and
            // size was filled in; 1168 means the manifest has no such
            // event/version. Anything else is a real failure.
            var r = TdhGetManifestEventInformation(ref provider, descriptor, IntPtr.Zero, ref size);
            if (r == ERROR_INSUFFICIENT_BUFFER && size > 0)
            {
                var buf = Marshal.AllocHGlobal((int)size);
                try
                {
                    if (TdhGetManifestEventInformation(ref provider, descriptor, buf, ref size) == 0)
                        Parse(layout, buf, size);
                    else
                        Program.Log("tdh layout id=" + id + " v" + version + ": " +
                            Marshal.GetLastWin32Error());
                }
                finally { Marshal.FreeHGlobal(buf); }
            }
            else if (r != 0 && r != ERROR_NOT_FOUND)
                Program.Log("tdh layout id=" + id + " v" + version + ": " + r);
            return layout;
        }

        static void Parse(TdhLayout layout, IntPtr buf, uint size)
        {
            var topLevel = Marshal.ReadInt32(buf, TopLevelCountOffset);
            if (topLevel <= 0 || (long)PropertyInfoArrayOffset + (long)topLevel * PropertyInfoSize > size) return;
            var offset = 0L;
            for (var i = 0; i < topLevel; i++)
            {
                var e = buf + PropertyInfoArrayOffset + i * PropertyInfoSize;
                var nameOff = Marshal.ReadInt32(e, 4);
                var inType = (ushort)Marshal.ReadInt16(e, 8);
                if (nameOff > 0 && nameOff < size)
                {
                    var name = Marshal.PtrToStringUni(buf + nameOff);
                    if (name != null)
                    {
                        if (layout.VidPnSourceId < 0 && name.Equals("VidPnSourceId", StringComparison.OrdinalIgnoreCase))
                            layout.VidPnSourceId = (int)offset;
                        else if (layout.LayerIndex < 0 && name.Equals("LayerIndex", StringComparison.OrdinalIgnoreCase))
                            layout.LayerIndex = (int)offset;
                        else if (layout.FlipDoNotFlip < 0 && name.Equals("FlipDoNotFlip", StringComparison.OrdinalIgnoreCase))
                            layout.FlipDoNotFlip = (int)offset;
                        else if (layout.Message < 0 && name.Equals("message", StringComparison.OrdinalIgnoreCase))
                            layout.Message = (int)offset;
                    }
                }
                var fixedSize = FixedSize(inType);
                if (fixedSize < 0) break; // variable-length: later offsets are not locatable
                offset += fixedSize;
            }
        }

        // TDH_INTYPE -> fixed payload size on x64; -1 = variable/unknown.
        // Verified against live manifests: the values below match what
        // TdhGetManifestEventInformation reports for the DxgKrnl and Win32k
        // events fob reads (e.g. Win32k 63: CallbackCount INT8 @0, hwnd
        // POINTER @1, WParam @9, LParam @17, message UINT32 @25).
        static int FixedSize(ushort tdhType)
        {
            switch (tdhType)
            {
                case 3: case 4: return 1;   // INT8, UINT8
                case 5: case 6: return 2;   // INT16, UINT16
                case 7: case 8: return 4;   // INT32, UINT32
                case 9: case 10: return 8;  // INT64, UINT64
                case 11: return 4;          // FLOAT
                case 12: return 8;          // DOUBLE
                case 13: return 4;          // BOOLEAN
                case 15: return 16;         // GUID
                case 16: return 8;          // POINTER
                case 17: return 8;          // FILETIME
                case 18: return 16;         // SYSTEMTIME
                case 20: return 4;          // HEXINT32
                case 21: return 8;          // HEXINT64
                default: return -1;         // strings, binary, counted arrays
            }
        }
    }
}
