// Bounds-checked payload field reads from an ETW EVENT_RECORD, kept free of
// Win32 API calls so the unit tests (and the tdh.dll probe, which links this
// file directly) can drive them. x64 EVENT_RECORD layout: UserDataLength
// (USHORT) at 86, UserData pointer at 96.
using System;
using System.Runtime.InteropServices;

namespace WinperfSensors
{
    static class EventPayload
    {
        const int UserDataLengthOffset = 86;
        const int UserDataOffset = 96;

        /// The int32 at <paramref name="offset"/> within the event's payload.
        /// Reads 0 when the offset is unknown (-1, the manifest query failed
        /// or the field is absent), past the payload, or the record carries
        /// no payload at all — a degraded field, never a wrong value.
        public static int ReadInt32(IntPtr record, int offset)
        {
            if (offset < 0) return 0;
            var len = (ushort)Marshal.ReadInt16(record, UserDataLengthOffset);
            if (len < offset + 4) return 0;
            var data = Marshal.ReadIntPtr(record, UserDataOffset);
            if (data == IntPtr.Zero) return 0;
            return Marshal.ReadInt32(data, offset);
        }

        public static uint ReadUInt32(IntPtr record, int offset) => unchecked((uint)ReadInt32(record, offset));
    }
}