// Real-time ETW session for the game block: frame pulses (DXGI / D3D9 /
// DxgKrnl presents, display flips) and input events (Win32k), via raw
// advapi32 P/Invoke — same zero-dependency pattern and x64-only layouts as
// NetTrace. The EVENT_HEADER is always read (ProcessId, TimeStamp,
// ProviderId, EventDescriptor.Id); a few payload fields (VidPnSourceId,
// LayerIndex, FlipDoNotFlip, Win32k message) are decoded through tdh.dll
// with a one-time per-(provider, id, version) layout cache — no graphics
// API is hooked, nothing is injected into any game process, no game memory
// is read. Runs only while a fob-game pipe client is connected; the session
// is stopped on disconnect and on exit, and a stale one (helper killed) is
// stopped before starting.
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
        //  - Microsoft-Windows-DxgKrnl, keyword 0x8000001 (Base | Present):
        //        184/251 kernel presents (app + frame-generation submits),
        //        215/171 present history (215 preferred, 171 only when 215
        //        is absent), 166 blit (Vulkan/OpenGL fallback),
        //        266 independent-flip marker, 386/259/116 display flips
        //        (386 primary; 259 per layer, dropped while 386 is active;
        //        116 legacy, only while both are quiet)
        //  - Microsoft-Windows-Win32k, keyword 0x4C00000 (MessagePump |
        //        MessagePumpInternalAndInput | PointerInput): 63 retrieve
        //        (filtered to real user messages), 234/235 mouse APC
        //        (coalesced input), 72 input device read. Event 88 is not
        //        used: it fires for the same pump traffic with no extra signal.
        // Event versions below were confirmed against live manifests with
        // TdhGetManifestEventInformation; TDH resolves payloads by the
        // record's own descriptor, so a version mismatch degrades to
        // "field unknown", never to a wrong value.
        static readonly Guid Dxgi = new Guid("ca11c036-0102-4a2d-a6ad-f03cfed5d3c9");
        static readonly Guid D3d9 = new Guid("783aca0a-790e-4d7f-8451-aa850511c6b9");
        static readonly Guid DxgKrnl = new Guid("802ec45a-1e99-4b83-9920-87c98277ba9d");
        static readonly Guid Win32k = new Guid("8c416c79-d49b-4f01-a467-e56d3aa8234c");
        static readonly Guid[] Providers = { Dxgi, D3d9, DxgKrnl, Win32k };
        static readonly ulong[] Keywords = { 0x2, 0x1, 0x8000001, InputMessages.Win32kKeywords };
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

        // Diagnostics counters: how many events of each kind actually
        // arrived since Start(). They answer "did the provider deliver this
        // event at all" on a real machine, where the unit tests cannot go.
        long cDxgi, cD3d9, cKrnl, cHist215, cHist171, cBlit;
        long cIndFlip, cFlip386, cFlip386Skip, cFlip259, cFlip116;
        long cW63, cW63Drop, cW234, cW235, cW72;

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
            // Fresh session, fresh counters: the diagnostics line must
            // describe this session only.
            Interlocked.Exchange(ref cDxgi, 0); Interlocked.Exchange(ref cD3d9, 0);
            Interlocked.Exchange(ref cKrnl, 0); Interlocked.Exchange(ref cHist215, 0);
            Interlocked.Exchange(ref cHist171, 0); Interlocked.Exchange(ref cBlit, 0);
            Interlocked.Exchange(ref cIndFlip, 0); Interlocked.Exchange(ref cFlip386, 0);
            Interlocked.Exchange(ref cFlip386Skip, 0); Interlocked.Exchange(ref cFlip259, 0);
            Interlocked.Exchange(ref cFlip116, 0);
            Interlocked.Exchange(ref cW63, 0); Interlocked.Exchange(ref cW63Drop, 0);
            Interlocked.Exchange(ref cW234, 0); Interlocked.Exchange(ref cW235, 0);
            Interlocked.Exchange(ref cW72, 0);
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
            // ClientContext = 1), ProviderId at 24, EventDescriptor at 40
            // (Id at 40, Version at 42). The provider is matched by its GUID's
            // two 64-bit halves read straight out of the record — zero
            // allocation per event. Payload fields come from TdhLayout, which
            // queries tdh.dll once per (provider, id, version) and caches the
            // field offsets; a failed query leaves offsets at -1 and the
            // affected field is simply not used.
            var id = (ushort)Marshal.ReadInt16(record, 40);
            var pid = (uint)Marshal.ReadInt32(record, 12);
            var lo = Marshal.ReadInt64(record, 24);
            var hi = Marshal.ReadInt64(record, 32);
            var ms = (Marshal.ReadInt64(record, 16) - qpcBase) * qpcMsPerTick;
            GamePulse kind;
            var monitor = GameStats.NoMonitor;
            var layer = GameStats.NoLayer;
            var doNotFlip = false;
            if (lo == DxgiLo && hi == DxgiHi)
            {
                if (id != 43 && id != 56) return; // 42/55 are present starts
                kind = GamePulse.Direct;
                Interlocked.Increment(ref cDxgi);
            }
            else if (lo == D3d9Lo && hi == D3d9Hi)
            {
                if (id != 2) return; // 1 is the present start
                kind = GamePulse.Direct;
                Interlocked.Increment(ref cD3d9);
            }
            else if (lo == DxgKrnlLo && hi == DxgKrnlHi)
            {
                var layout = TdhLayout.Get(record, DxgKrnl);
                // The manifest gives field offsets, not values: read the
                // payload at the offset. A failed query (offset -1) leaves
                // the monitor unattributed rather than guessing one.
                monitor = layout.VidPnSourceId >= 0
                    ? EventPayload.ReadInt32(record, layout.VidPnSourceId)
                    : GameStats.NoMonitor;
                switch (id)
                {
                    case 184:
                    case 251:
                        kind = GamePulse.KrnlPresent;
                        Interlocked.Increment(ref cKrnl);
                        break;
                    case 215:
                        kind = GamePulse.PresentHistory215;
                        Interlocked.Increment(ref cHist215);
                        break;
                    case 171:
                        kind = GamePulse.PresentHistory171;
                        Interlocked.Increment(ref cHist171);
                        break;
                    case 166:
                        kind = GamePulse.Blit;
                        Interlocked.Increment(ref cBlit);
                        break;
                    case 266:
                        kind = GamePulse.IndependentFlip;
                        Interlocked.Increment(ref cIndFlip);
                        break;
                    case 386:
                        doNotFlip = EventPayload.ReadInt32(record, layout.FlipDoNotFlip) != 0;
                        kind = GamePulse.Flip386;
                        if (doNotFlip) Interlocked.Increment(ref cFlip386Skip);
                        else Interlocked.Increment(ref cFlip386);
                        break;
                    case 259:
                        layer = layout.LayerIndex >= 0
                            ? EventPayload.ReadInt32(record, layout.LayerIndex)
                            : GameStats.NoLayer;
                        kind = GamePulse.Flip259;
                        Interlocked.Increment(ref cFlip259);
                        break;
                    case 116:
                        // Legacy MMIOFlip: an old manifest without
                        // VidPnSourceId would leave the flip unattributed and
                        // dropped; assume the primary display.
                        if (monitor == GameStats.NoMonitor) monitor = 0;
                        kind = GamePulse.Flip116;
                        Interlocked.Increment(ref cFlip116);
                        break;
                    default:
                        return;
                }
            }
            else if (lo == Win32kLo && hi == Win32kHi)
            {
                if (id == 72)
                {
                    // A hardware input read belongs to no game: csrss raises
                    // it under its own pid, or under none. It refines
                    // whatever input is pending, so it never needs this
                    // event's pid — hence before the pid == 0 drop below.
                    Interlocked.Increment(ref cW72);
                    stats.Pulse(pid, ms, GamePulse.Device);
                    return;
                }
                if (id == 234 || id == 235)
                {
                    // Mouse input APC, 235 the coalesced variant: the input
                    // reached the queue; the game's pump delivers it as 63.
                    kind = GamePulse.Input;
                    if (id == 234) Interlocked.Increment(ref cW234);
                    else Interlocked.Increment(ref cW235);
                }
                else if (id == 63)
                {
                    // Event 63 fires for every message pulled from a pump
                    // queue, WM_TIMER and WM_PAINT included. Pairing those
                    // with presents would report meaningless latencies, so
                    // only real keyboard/mouse/pointer messages are counted.
                    // If the manifest query failed (offset -1), nothing is
                    // filtered: the old behaviour, better than none.
                    var layout = TdhLayout.Get(record, Win32k);
                    if (layout.Message >= 0 && !InputMessages.IsUserInput(EventPayload.ReadUInt32(record, layout.Message)))
                    {
                        Interlocked.Increment(ref cW63Drop);
                        return;
                    }
                    kind = GamePulse.Input;
                    Interlocked.Increment(ref cW63);
                }
                else return;
            }
            else return;
            // 266 may be raised by System (pid 0/4): it still marks its
            // monitor, so it is passed through. Display flips (386/259/116)
            // are per-monitor statistics raised from kernel or DPC context
            // under pid 0/4 as often as under the game — passed through too,
            // and GameStats buckets them without a process. Every other kind
            // with pid 0 is a System event and carries no game.
            if (pid == 0 && kind != GamePulse.IndependentFlip
                && kind != GamePulse.Flip386 && kind != GamePulse.Flip259 && kind != GamePulse.Flip116) return;
            stats.Pulse(pid, ms, kind, monitor, layer, doNotFlip);
        }

        /// One line for the diagnostics log: which events arrived and which
        /// frame source the busiest process ended up on.
        public string Diagnostics()
        {
            return "dxgi=" + Volatile.Read(ref cDxgi) +
                " d3d9=" + Volatile.Read(ref cD3d9) +
                " krnl=" + Volatile.Read(ref cKrnl) +
                " h215=" + Volatile.Read(ref cHist215) +
                " h171=" + Volatile.Read(ref cHist171) +
                " blit=" + Volatile.Read(ref cBlit) +
                " indFlip=" + Volatile.Read(ref cIndFlip) +
                " f386=" + Volatile.Read(ref cFlip386) +
                " skip386=" + Volatile.Read(ref cFlip386Skip) +
                " f259=" + Volatile.Read(ref cFlip259) +
                " f116=" + Volatile.Read(ref cFlip116) +
                " w63=" + Volatile.Read(ref cW63) +
                " w63drop=" + Volatile.Read(ref cW63Drop) +
                " w234=" + Volatile.Read(ref cW234) +
                " w235=" + Volatile.Read(ref cW235) +
                " w72=" + Volatile.Read(ref cW72) +
                " top=" + stats.TopSource();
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
