// Real-time ETW session for the game block: frame pulses (DXGI / D3D9 /
// DxgKrnl presents) and input events (Win32k), via raw advapi32 P/Invoke —
// same zero-dependency pattern and x64-only layouts as NetTrace. Only the
// EVENT_HEADER is read (ProcessId, TimeStamp, ProviderId, EventDescriptor.Id):
// no payload is decoded, no graphics API is hooked, nothing is injected into
// any game process. Runs only while a fob-game pipe client is connected; the
// session is stopped on disconnect and on exit, and a stale one (helper
// killed) is stopped before starting.
using System;
using System.Runtime.InteropServices;
using System.Threading;

namespace WinperfSensors
{
    sealed class GameTrace : IDisposable
    {
        public const string SessionName = "fob-game";

        // Providers, verified registered on Windows 11 with wevtutil:
        //  - Microsoft-Windows-DXGI,   keyword 0x2:       42/55 present start, 43/56 present stop
        //  - Microsoft-Windows-D3D9,   keyword 0x1:       1 present start, 2 present stop
        //  - Microsoft-Windows-DxgKrnl, keyword 0x8000001 (Present | Base):
        //        184 present / 166 blit (Vulkan/OpenGL frame fallback),
        //        116/259 MMIOFlip (completion reference)
        //  - Microsoft-Windows-Win32k, keyword 0x4800000 (MessagePumpInternalAndInput | PointerInput):
        //        72 input device read, 63 retrieve / 88 queue / 234 mouse APC
        static readonly Guid Dxgi = new Guid("ca11c036-0102-4a2d-a6ad-f03cfed5d3c9");
        static readonly Guid D3d9 = new Guid("783aca0a-790e-4d7f-8451-aa850511c6b9");
        static readonly Guid DxgKrnl = new Guid("802ec45a-1e99-4b83-9920-87c98277ba9d");
        static readonly Guid Win32k = new Guid("8c416c79-d49b-4f01-a467-e56d3aa8234c");
        static readonly Guid[] Providers = { Dxgi, D3d9, DxgKrnl, Win32k };
        static readonly ulong[] Keywords = { 0x2, 0x1, 0x8000001, 0x4800000 };
        // The same provider GUIDs as the two 64-bit halves OnEvent compares
        // against, read straight out of the record: no byte[], no Guid, no
        // heap allocation per event — a 144 fps game raises thousands per
        // second. Guid.ToByteArray() yields the in-memory layout and
        // BitConverter reads it back little-endian, exactly like
        // Marshal.ReadInt64 does on x64 (this helper is win-x64 only).
        static readonly long DxgiLo, DxgiHi, D3d9Lo, D3d9Hi;
        static readonly long DxgKrnlLo, DxgKrnlHi, Win32kLo, Win32kHi;
        static GameTrace()
        {
            Halves(Dxgi, out DxgiLo, out DxgiHi);
            Halves(D3d9, out D3d9Lo, out D3d9Hi);
            Halves(DxgKrnl, out DxgKrnlLo, out DxgKrnlHi);
            Halves(Win32k, out Win32kLo, out Win32kHi);
        }
        static void Halves(Guid g, out long lo, out long hi)
        {
            var b = g.ToByteArray();
            lo = BitConverter.ToInt64(b, 0);
            hi = BitConverter.ToInt64(b, 8);
        }

        const uint WNODE_FLAG_TRACED_GUID = 0x00020000;
        const uint EVENT_TRACE_REAL_TIME_MODE = 0x00000100;
        const uint EVENT_TRACE_CONTROL_STOP = 1;
        const uint EVENT_CONTROL_CODE_ENABLE_PROVIDER = 1;
        const uint PROCESS_TRACE_MODE_REAL_TIME = 0x00000100;
        const uint PROCESS_TRACE_MODE_EVENT_RECORD = 0x10000000;
        const uint ERROR_ALREADY_EXISTS = 183;
        const ulong INVALID_PROCESSTRACE_HANDLE = ulong.MaxValue;
        const int PropertiesSize = 120;          // sizeof(EVENT_TRACE_PROPERTIES), x64
        const int PropertiesTotal = PropertiesSize + 2 * 1024 * 2; // + logger and file name buffers
        const int LogfileSize = 448;             // sizeof(EVENT_TRACE_LOGFILEW), x64

        [UnmanagedFunctionPointer(CallingConvention.Winapi)]
        delegate void EventRecordCallback(IntPtr record);

        [DllImport("advapi32.dll", CharSet = CharSet.Unicode, EntryPoint = "StartTraceW")]
        static extern uint StartTrace(out ulong handle, string name, IntPtr properties);
        [DllImport("advapi32.dll", CharSet = CharSet.Unicode, EntryPoint = "ControlTraceW")]
        static extern uint ControlTrace(ulong handle, string name, IntPtr properties, uint control);
        [DllImport("advapi32.dll")]
        static extern uint EnableTraceEx2(ulong handle, ref Guid provider, uint control, byte level,
            ulong matchAny, ulong matchAll, uint timeout, IntPtr parameters);
        [DllImport("advapi32.dll", EntryPoint = "OpenTraceW", SetLastError = true)]
        static extern ulong OpenTrace(IntPtr logfile);
        [DllImport("advapi32.dll")]
        static extern uint ProcessTrace(ulong[] handles, uint count, IntPtr start, IntPtr end);
        [DllImport("advapi32.dll")]
        static extern uint CloseTrace(ulong handle);
        [DllImport("kernel32.dll")]
        static extern bool QueryPerformanceFrequency(out long frequency);
        [DllImport("kernel32.dll")]
        static extern bool QueryPerformanceCounter(out long counter);

        readonly GameStats stats;
        readonly EventRecordCallback callback; // kept alive while ETW may call it
        ulong session, trace = INVALID_PROCESSTRACE_HANDLE;
        IntPtr logfile, loggerName;
        Thread pump;

        // One monotonic ms clock for the whole process (QPC-based, ClientContext 1),
        // so a session restart does not rewind the stats windows. Initialised in
        // Start() before the pump thread exists; NowMs is only read while Running.
        static long qpcBase;
        static double qpcMsPerTick = 1;
        static bool clockReady;

        public GameTrace(GameStats stats)
        {
            this.stats = stats;
            callback = OnEvent;
        }

        public bool Running => pump != null;

        public double NowMs
        {
            get
            {
                long c;
                QueryPerformanceCounter(out c);
                return (c - qpcBase) * qpcMsPerTick;
            }
        }

        static void EnsureClock()
        {
            if (clockReady) return;
            long freq;
            if (QueryPerformanceFrequency(out freq) && freq > 0) qpcMsPerTick = 1000.0 / freq;
            QueryPerformanceCounter(out qpcBase);
            clockReady = true;
        }

        static IntPtr NewProperties()
        {
            var p = Marshal.AllocHGlobal(PropertiesTotal);
            Marshal.Copy(new byte[PropertiesTotal], 0, p, PropertiesTotal);
            Marshal.WriteInt32(p, 0, PropertiesTotal);            // Wnode.BufferSize
            Marshal.Copy(Guid.NewGuid().ToByteArray(), 0, p + 24, 16); // Wnode.Guid
            Marshal.WriteInt32(p, 40, 1);                          // Wnode.ClientContext: QPC
            Marshal.WriteInt32(p, 44, unchecked((int)WNODE_FLAG_TRACED_GUID));
            Marshal.WriteInt32(p, 48, 64);                         // BufferSize (KB)
            Marshal.WriteInt32(p, 52, 4);                          // MinimumBuffers
            Marshal.WriteInt32(p, 56, 32);                         // MaximumBuffers
            Marshal.WriteInt32(p, 64, unchecked((int)EVENT_TRACE_REAL_TIME_MODE));
            Marshal.WriteInt32(p, 68, 1);                          // FlushTimer (s)
            Marshal.WriteInt32(p, 112, 0);                         // LogFileNameOffset
            Marshal.WriteInt32(p, 116, PropertiesSize);            // LoggerNameOffset
            return p;
        }

        /// Stop a session with our name (e.g. left by a killed helper).
        public static void StopStale()
        {
            var p = NewProperties();
            try { ControlTrace(0, SessionName, p, EVENT_TRACE_CONTROL_STOP); }
            finally { Marshal.FreeHGlobal(p); }
        }

        public bool Start()
        {
            if (Running) return true;
            EnsureClock();
            var props = NewProperties();
            try
            {
                var err = StartTrace(out session, SessionName, props);
                if (err == ERROR_ALREADY_EXISTS)
                {
                    StopStale();
                    err = StartTrace(out session, SessionName, props);
                }
                if (err != 0) { Program.Log("game etw start: " + err); return false; }
            }
            finally { Marshal.FreeHGlobal(props); }

            for (var i = 0; i < Providers.Length; i++)
            {
                var enabled = EnableTraceEx2(session, ref Providers[i], EVENT_CONTROL_CODE_ENABLE_PROVIDER,
                    4 /* informational */, Keywords[i], 0, 0, IntPtr.Zero);
                if (enabled != 0)
                {
                    // Some anti-cheat stacks block ETW providers temporarily.
                    // Log once and let the caller back off; never a hot loop.
                    Program.Log("game etw enable: " + enabled);
                    Stop();
                    return false;
                }
            }

            logfile = Marshal.AllocHGlobal(LogfileSize);
            Marshal.Copy(new byte[LogfileSize], 0, logfile, LogfileSize);
            loggerName = Marshal.StringToHGlobalUni(SessionName);
            Marshal.WriteIntPtr(logfile, 8, loggerName);                       // LoggerName
            Marshal.WriteInt32(logfile, 28, unchecked((int)(PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD)));
            Marshal.WriteIntPtr(logfile, 424, Marshal.GetFunctionPointerForDelegate(callback)); // EventRecordCallback
            trace = OpenTrace(logfile);
            if (trace == INVALID_PROCESSTRACE_HANDLE)
            {
                Program.Log("game etw open: " + Marshal.GetLastWin32Error());
                Stop();
                return false;
            }
            var handle = trace;
            pump = new Thread(() =>
            {
                var r = ProcessTrace(new[] { handle }, 1, IntPtr.Zero, IntPtr.Zero);
                if (r != 0) Program.Log("game etw process: " + r);
            }) { IsBackground = true, Name = "etw-game" };
            pump.Start();
            return true;
        }

        void OnEvent(IntPtr record)
        {
            // EVENT_HEADER (x64): ProcessId at 12, TimeStamp at 16 (QPC ticks,
            // ClientContext = 1), ProviderId at 24, EventDescriptor.Id at 40.
            // No payload is read, so no undocumented event layout is relied on.
            // The provider is matched by its GUID's two 64-bit halves read
            // straight out of the record — zero allocation per event.
            var id = (ushort)Marshal.ReadInt16(record, 40);
            var pid = (uint)Marshal.ReadInt32(record, 12);
            var lo = Marshal.ReadInt64(record, 24);
            var hi = Marshal.ReadInt64(record, 32);
            var ms = (Marshal.ReadInt64(record, 16) - qpcBase) * qpcMsPerTick;
            GamePulse kind;
            if (lo == DxgiLo && hi == DxgiHi)
            {
                if (id != 43 && id != 56) return; // 42/55 are present starts
                kind = GamePulse.Direct;
            }
            else if (lo == D3d9Lo && hi == D3d9Hi)
            {
                if (id != 2) return; // 1 is the present start
                kind = GamePulse.Direct;
            }
            else if (lo == DxgKrnlLo && hi == DxgKrnlHi)
            {
                if (id == 184 || id == 166) kind = GamePulse.KrnlFrame;
                else if (id == 116 || id == 259) kind = GamePulse.KrnlFlip;
                else return;
            }
            else if (lo == Win32kLo && hi == Win32kHi)
            {
                if (id == 63 || id == 88 || id == 234) kind = GamePulse.Input;
                else if (id == 72)
                {
                    // A hardware input read belongs to no game: csrss raises
                    // it under its own pid, or under none. It refines
                    // whatever input is pending, so it never needs this
                    // event's pid — hence before the pid == 0 drop below.
                    stats.Pulse(pid, ms, GamePulse.Device);
                    return;
                }
                else return;
            }
            else return;
            if (pid == 0) return; // System/DPC events carry no game
            stats.Pulse(pid, ms, kind);
        }

        public void Stop()
        {
            var props = NewProperties();
            try { ControlTrace(session, SessionName, props, EVENT_TRACE_CONTROL_STOP); }
            finally { Marshal.FreeHGlobal(props); }
            if (trace != INVALID_PROCESSTRACE_HANDLE) CloseTrace(trace);
            trace = INVALID_PROCESSTRACE_HANDLE;
            pump?.Join(2000);
            pump = null;
            session = 0;
            if (logfile != IntPtr.Zero) { Marshal.FreeHGlobal(logfile); logfile = IntPtr.Zero; }
            if (loggerName != IntPtr.Zero) { Marshal.FreeHGlobal(loggerName); loggerName = IntPtr.Zero; }
        }

        public void Dispose() => Stop();
    }
}