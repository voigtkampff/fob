// Per-process game frame stats, built from read-only ETW pulses.
// GameTrace feeds the pulses; the unit tests feed synthetic ones. There is
// no Win32 in this file on purpose: the window maths, the frame-source
// selection and the input-to-frame pairing are pure functions of the pulse
// stream. Timestamps are milliseconds on one monotonic clock.
//
// Frame generation (DLSS/FSR/XeSS FG, NVIDIA Smooth Motion, AFMF) makes the
// rate reaching the display exceed the app's present rate, and app-submitted
// generated frames can arrive back-to-back. One frame queue cannot express
// that, so pulses arrive on separate streams and Report picks one per
// process; streams are never summed:
//
//  - Direct: DXGI 43/56, D3D9 2 — the app's own presents.
//  - KrnlPresent: DxgKrnl 184/251 — the kernel present path. When the app
//    submits generated frames through its own present calls (Streamline-style
//    FG), this stream runs ahead of Direct and is promoted.
//  - PresentHistory215/171: DxgKrnl 215 and 171 — kernel-side frame
//    signals. 215 is used when present, 171 only when 215 is absent; the
//    two never mix in one queue and are never added to the streams above.
//  - Blit: DxgKrnl 166 — Vulkan/OpenGL fallback, used only when no other
//    stream has frames for the process.
//  - Flip386/Flip259/Flip116: DxgKrnl display flips, bucketed per monitor
//    (VidPnSourceId) and per layer (259 carries a LayerIndex; 386/116 do
//    not). They count every frame reaching the display, including driver-
//    generated ones. While 386 is active on a monitor, 259 is dropped
//    (never mixed); 116 is used only while both are quiet. They upgrade a
//    process's numbers only when that process is in independent flip (a 266
//    on its monitor within FlipActiveMs) — otherwise a 60 fps windowed game
//    on a 144 Hz desktop would report the desktop rate.
//  - IndependentFlip: DxgKrnl 266 — per-flip marker that a monitor is in
//    independent (exclusive) flip; it also associates the raising process
//    with that monitor. It is never a frame by itself.
//  - Input: Win32k 63 (filtered to real user messages by GameTrace) /
//    234/235 (mouse APC, coalesced).
//  - Device: Win32k 72, a hardware input read; it only refines the
//    timestamp of a pending input, never stands on its own. csrss
//    raises it under its own pid (or none), so it lives in one
//    GameStats-wide queue, not a per-process one.
using System;
using System.Collections.Generic;

namespace WinperfSensors
{
    public enum GamePulse
    {
        Direct,
        KrnlPresent,
        PresentHistory215,
        PresentHistory171,
        Blit,
        Flip386,
        Flip259,
        Flip116,
        IndependentFlip,
        Input,
        Device,
    }

    /// One process row of a fob-game wire line.
    public sealed class GameProc
    {
        public uint Pid;
        public double? Fps;
        public double? Low1;
        public double? FrameMs;
        public double? InputMs;
        public int Frames;
    }

    public sealed class GameStats
    {
        // A pulse closer than this to the previous accepted one for the same
        // stream is a duplicate pulse, not a frame. 0.02 ms keeps Streamline-
        // style back-to-back submissions (a generated frame presented right
        // behind the real one) as separate frames; the old 0.25 ms dropped them.
        public const double MinGapMs = 0.02;
        // The Blit fallback keeps the old, coarser dedup: it only runs for
        // processes with no present events at all, where bursts are noise.
        const double BlitMinGapMs = 0.25;
        // fps and frame latency are measured over this window.
        public const double FpsWindowMs = 1000;
        // 1% Low uses up to this window, at most LowMaxFrames frames.
        public const double LowWindowMs = 5000;
        public const int LowMaxFrames = 600;
        public const int LowMinFrames = 20;
        // An input pairs with the next frame when 0 < delta <= PairMaxMs.
        public const double PairMaxMs = 250;
        // Reported input latency is the median of samples within this window;
        // an input untouched for StaleMs is never paired again and reports
        // null once it is older than this.
        public const double ReportWindowMs = 2000;
        public const double StaleMs = 3000;
        // Event 72 refines a pending input only when it lands within this
        // window before the 63/234 event. 32 ms covers a 1000 Hz device read
        // plus message-queue delay; the old 16 ms missed reads on busy systems.
        public const double DeviceLookbackMs = 32;
        // A monitor whose 266 (independent flip) landed within this window is
        // in exclusive flip; flips upgrade frame numbers only then.
        public const double FlipActiveMs = 2000;
        // Flips closer together than this on one bucket are the same VSync
        // instant seen on several planes: merged. Genuine 2000 fps flips are
        // exactly 0.5 ms apart and survive.
        const double FlipMergeMs = 0.5;
        // Promote a kernel stream over Direct when it shows at least this
        // multiple of Direct's 1 s frame count plus this many frames: the app
        // is submitting generated frames through the kernel present path.
        const double PromoteFactor = 1.35;
        const int PromoteDelta = 5;
        // A flip upgrade must not report a rate below this fraction of the
        // app stream's rate: flips far slower than the app's presents are a
        // different cadence (or the wrong monitor), not frame generation.
        const double FlipSanityMin = 0.85;

        public const int NoMonitor = -1;
        public const int NoLayer = -1;

        const double None = double.NegativeInfinity;
        static readonly double[] Empty = new double[0];

        sealed class Proc
        {
            // One queue per frame stream; each keeps its own gap guard, so a
            // duplicate on one stream never masks a frame on another.
            public readonly Queue<double> Direct = new Queue<double>();
            public readonly Queue<double> Krnl = new Queue<double>();
            public readonly Queue<double> Hist215 = new Queue<double>();
            public readonly Queue<double> Hist171 = new Queue<double>();
            public readonly Queue<double> Blt = new Queue<double>();
            public double LastDirect = None, LastKrnl = None;
            public double LastHist215 = None, LastHist171 = None, LastBlt = None;
            public int Monitor = NoMonitor;   // monitor this process presents to (184/251/266)
            public double Pending = None;     // earliest unpaired input timestamp
            public double LastInput = None;   // last raw input event timestamp
            public readonly Queue<double> SampleAt = new Queue<double>();
            public readonly Queue<double> SampleMs = new Queue<double>();
        }

        sealed class Monitor
        {
            public readonly int Id;
            // Flip timestamps bucketed by layer. 386/116 carry no layer and all
            // land in bucket 0; 259 lands in its LayerIndex bucket. Buckets are
            // never summed with each other or with the app streams.
            public readonly Dictionary<int, Queue<double>> Flips = new Dictionary<int, Queue<double>>();
            // Newest flip timestamp per bucket — the merge debounce compares
            // against this, never against the queue head (which is the oldest).
            public readonly Dictionary<int, double> LastFlip = new Dictionary<int, double>();
            public double LastIndependent = None; // 266: exclusive flip is active
            public double Last386 = None, Last259 = None, Last116 = None;

            public Monitor(int id) { Id = id; }
        }

        readonly object gate = new object();
        readonly Dictionary<uint, Proc> procs = new Dictionary<uint, Proc>();
        readonly Dictionary<int, Monitor> monitors = new Dictionary<int, Monitor>();
        // Event 72 timestamps, process-agnostic: the hardware read is raised
        // by csrss under its own pid, so it cannot live under the game's
        // bucket. One queue refines whatever input is pending.
        readonly Queue<double> device = new Queue<double>();
        string topSource = "(none)"; // busiest process's frame source, for diagnostics

        public void Pulse(uint pid, double ms, GamePulse kind, int monitor = NoMonitor, int layer = NoLayer,
            bool doNotFlip = false)
        {
            lock (gate)
            {
                if (kind == GamePulse.Device)
                {
                    // Event 72 belongs to no game pid (csrss raises it under
                    // its own or none): one global queue refines whatever
                    // input is pending, whichever process delivered it.
                    device.Enqueue(ms);
                    PruneDevice(device, ms);
                    return;
                }
                if (kind == GamePulse.IndependentFlip)
                {
                    // 266 is a marker, never a frame. It may be raised by
                    // System (pid 0/4): it still marks the monitor, but only a
                    // real process is associated with it.
                    if (monitor == NoMonitor) return;
                    var mon = GetMonitor(monitor);
                    mon.LastIndependent = ms;
                    if (pid != 0 && pid != 4)
                    {
                        Proc ip;
                        if (!procs.TryGetValue(pid, out ip)) { ip = new Proc(); procs[pid] = ip; }
                        ip.Monitor = monitor;
                    }
                    return;
                }
                if (kind == GamePulse.Flip386 || kind == GamePulse.Flip259 || kind == GamePulse.Flip116)
                {
                    // Display flips are per-monitor statistics, raised from
                    // kernel or DPC context under pid 0/4 as often as under the
                    // game: they never create a process bucket.
                    FlipPulse(kind, monitor, layer, doNotFlip, ms);
                    return;
                }
                Proc p;
                if (!procs.TryGetValue(pid, out p))
                {
                    p = new Proc();
                    procs[pid] = p;
                }
                switch (kind)
                {
                    case GamePulse.Direct:
                        Frame(p.Direct, ref p.LastDirect, ms, MinGapMs);
                        CompleteFor(p, ms, kind);
                        break;
                    case GamePulse.KrnlPresent:
                        if (monitor != NoMonitor) p.Monitor = monitor;
                        Frame(p.Krnl, ref p.LastKrnl, ms, MinGapMs);
                        CompleteFor(p, ms, kind);
                        break;
                    case GamePulse.PresentHistory215:
                        Frame(p.Hist215, ref p.LastHist215, ms, MinGapMs);
                        CompleteFor(p, ms, kind);
                        break;
                    case GamePulse.PresentHistory171:
                        Frame(p.Hist171, ref p.LastHist171, ms, MinGapMs);
                        CompleteFor(p, ms, kind);
                        break;
                    case GamePulse.Blit:
                        Frame(p.Blt, ref p.LastBlt, ms, BlitMinGapMs);
                        CompleteFor(p, ms, kind);
                        break;
                    case GamePulse.Input:
                        Input(p, ms);
                        break;
                }
            }
        }

        static Queue<double> LastHistQueue(Proc p) => p.Hist215.Count > 0 ? p.Hist215 : p.Hist171;

        void FlipPulse(GamePulse kind, int monitor, int layer, bool doNotFlip, double ms)
        {
            if (monitor == NoMonitor) return; // payload carried no VidPnSourceId
            var mon = GetMonitor(monitor);
            // 386 and 259 are two paths to the same flips: while 386 is active
            // on a monitor, 259 must not mix in; 116 is the legacy path and is
            // used only while both 386 and 259 are quiet.
            if (kind == GamePulse.Flip259 && ms - mon.Last386 <= FlipActiveMs) return;
            if (kind == GamePulse.Flip116 &&
                (ms - mon.Last386 <= FlipActiveMs || ms - mon.Last259 <= FlipActiveMs)) return;
            if (kind == GamePulse.Flip386)
            {
                mon.Last386 = ms;
                // A flip that requested no flip moved no pixels: seen, never
                // counted as a frame reaching the display.
                if (doNotFlip) return;
            }
            else if (kind == GamePulse.Flip259) mon.Last259 = ms;
            else mon.Last116 = ms;
            var bucket = kind == GamePulse.Flip259 && layer != NoLayer ? layer : 0;
            // Merge: several flips of the same VSync instant (multi-plane) are
            // one frame; genuine 2000 fps flips are 0.5 ms apart and survive.
            // Compared against the newest flip of the bucket — the queue head
            // is the oldest timestamp, up to 5 s back.
            double lastFlip;
            if (mon.LastFlip.TryGetValue(bucket, out lastFlip) && ms - lastFlip < FlipMergeMs) return;
            mon.LastFlip[bucket] = ms;
            Queue<double> q;
            if (!mon.Flips.TryGetValue(bucket, out q)) { q = new Queue<double>(); mon.Flips[bucket] = q; }
            q.Enqueue(ms);
            while (q.Count > LowMaxFrames) q.Dequeue();
            var cutoff = ms - LowWindowMs;
            while (q.Count > 0 && q.Peek() < cutoff) q.Dequeue();
            CompleteMonitorInputs(mon, ms);
        }

        /// The monitor a process's numbers are measured against: the one it
        /// presents to, or — when no event carried its pid — the sole monitor
        /// in independent flip. One helper so Measure, CompleteFor and
        /// CompleteMonitorInputs never disagree about which monitor a process
        /// belongs to.
        int ResolveMonitor(Proc p, double ms) =>
            p.Monitor != NoMonitor ? p.Monitor : SoleIndependentMonitor(ms);

        /// Test hook: flips and markers must never create a process bucket.
        internal bool HasProc(uint pid)
        {
            lock (gate) return procs.ContainsKey(pid);
        }

        Monitor GetMonitor(int id)
        {
            Monitor mon;
            if (!monitors.TryGetValue(id, out mon)) { mon = new Monitor(id); monitors[id] = mon; }
            return mon;
        }

        void Input(Proc p, double ms)
        {
            // A hardware read (event 72) within the lookback window is the real
            // start of the input. Reads are consumed in order: anything at or
            // before this process's last input was already considered by it, so
            // a 1000 Hz device can never hand the same read to two inputs. The
            // queue is shared (csrss raises event 72 under its own pid), so the
            // consumed entries are dropped here rather than marked.
            PruneDevice(device, ms);
            var candidate = ms;
            while (device.Count > 0)
            {
                var d = device.Peek();
                if (p.LastInput != None && d <= p.LastInput) { device.Dequeue(); continue; }
                if (d <= ms && ms - d <= DeviceLookbackMs) candidate = d;
                break;
            }
            // Keep the earliest unpaired input; a stale one never survives a
            // newer input.
            if (p.Pending == None || ms - p.Pending > StaleMs || candidate < p.Pending)
                p.Pending = candidate;
            if (ms > p.LastInput) p.LastInput = ms;
        }

        static void Frame(Queue<double> q, ref double last, double ms, double minGapMs)
        {
            if (ms - last < minGapMs) return; // duplicate pulse
            last = ms;
            q.Enqueue(ms);
            while (q.Count > LowMaxFrames) q.Dequeue();
            var cutoff = ms - LowWindowMs;
            while (q.Count > 0 && q.Peek() < cutoff) q.Dequeue();
        }

        static bool ExceedsDirect(int stream1, int direct1) =>
            direct1 >= 2 && stream1 >= direct1 * PromoteFactor && stream1 - direct1 >= PromoteDelta;

        bool FrameGenActive(Proc p, double nowMs)
        {
            var from1 = nowMs - FpsWindowMs;
            var direct1 = CountSince(p.Direct, from1);
            if (direct1 < 2) return false;
            if (ExceedsDirect(CountSince(p.Krnl, from1), direct1)) return true;
            if (ExceedsDirect(CountSince(LastHistQueue(p), from1), direct1)) return true;
            var monId = ResolveMonitor(p, nowMs);
            if (monId != NoMonitor && monitors.TryGetValue(monId, out var mon) &&
                nowMs - mon.LastIndependent <= FlipActiveMs)
            {
                var flipBest = 0;
                foreach (var kv in mon.Flips)
                {
                    var c = CountSince(kv.Value, from1);
                    if (c > flipBest) flipBest = c;
                }
                if (ExceedsDirect(flipBest, direct1)) return true;
            }
            return false;
        }

        /// Completes a pending input on a frame pulse. During frame generation,
        /// only the app's real Direct presents complete it so generated frames
        /// never shorten the reported latency. Otherwise, in independent flip,
        /// actual display flips complete it.
        void CompleteFor(Proc p, double ms, GamePulse kind)
        {
            if (FrameGenActive(p, ms))
            {
                if (kind == GamePulse.Direct) Complete(p, ms);
                return;
            }
            var monId = ResolveMonitor(p, ms);
            if (monId != NoMonitor && monitors.TryGetValue(monId, out var mon) &&
                ms - mon.LastIndependent <= FlipActiveMs)
                return;
            Complete(p, ms);
        }

        void CompleteMonitorInputs(Monitor mon, double ms)
        {
            foreach (var kv in procs)
            {
                var p = kv.Value;
                if (ResolveMonitor(p, ms) == mon.Id && p.Pending != None && !FrameGenActive(p, ms))
                    Complete(p, ms);
            }
        }

        static void Complete(Proc p, double ms)
        {
            if (p.Pending == None) return;
            var delta = ms - p.Pending;
            p.Pending = None; // consumed (or discarded): one input, one frame
            if (delta > 0 && delta <= PairMaxMs)
            {
                p.SampleAt.Enqueue(ms);
                p.SampleMs.Enqueue(delta);
            }
            var cutoff = ms - ReportWindowMs;
            while (p.SampleAt.Count > 0 && p.SampleAt.Peek() < cutoff)
            {
                p.SampleAt.Dequeue();
                p.SampleMs.Dequeue();
            }
        }

        static void PruneDevice(Queue<double> q, double ms)
        {
            var cutoff = ms - DeviceLookbackMs;
            while (q.Count > 0 && q.Peek() < cutoff) q.Dequeue();
        }

        /// Per-process stats, busiest first; pids without a frame in the last
        /// 5 s are dropped. <paramref name="nowMs"/> is on the pulse clock.
        public List<GameProc> Report(double nowMs)
        {
            lock (gate)
            {
                var list = new List<GameProc>();
                var dead = new List<uint>();
                var topFrames = -1;
                topSource = "(none)";
                foreach (var kv in procs)
                {
                    var p = kv.Value;
                    Prune(p, nowMs);
                    string source;
                    var g = Measure(kv.Key, p, nowMs, out source);
                    if (g == null)
                    {
                        dead.Add(kv.Key);
                        continue;
                    }
                    list.Add(g);
                    if (g.Frames > topFrames) { topFrames = g.Frames; topSource = kv.Key + "=" + source; }
                }
                foreach (var d in dead) procs.Remove(d);
                list.Sort((a, b) =>
                {
                    var c = b.Frames.CompareTo(a.Frames);
                    return c != 0 ? c : a.Pid.CompareTo(b.Pid);
                });
                return list;
            }
        }

        GameProc Measure(uint pid, Proc p, double nowMs, out string source)
        {
            source = "?";
            // App streams first; never summed, one wins.
            var frames5 = Window(p.Direct, nowMs - LowWindowMs);
            source = "direct";
            if (frames5.Length == 0)
            {
                frames5 = Window(p.Krnl, nowMs - LowWindowMs);
                if (frames5.Length > 0) source = "krnl";
                else
                {
                    frames5 = Window(LastHistQueue(p), nowMs - LowWindowMs);
                    if (frames5.Length > 0) source = "hist";
                    else
                    {
                        frames5 = Window(p.Blt, nowMs - LowWindowMs);
                        if (frames5.Length > 0) source = "blit";
                    }
                }
                if (frames5.Length == 0) return null; // nothing in 5 s: the process is gone
            }
            else
            {
                // Frame generation submitted through the app's own present path
                // shows up as a kernel stream running ahead of Direct: promote
                // to it so the reported rate includes the generated frames.
                var krnl5 = Window(p.Krnl, nowMs - LowWindowMs);
                var hist5 = Window(LastHistQueue(p), nowMs - LowWindowMs);
                var direct1 = CountSince(frames5, nowMs - FpsWindowMs);
                var krnl1 = CountSince(krnl5, nowMs - FpsWindowMs);
                var hist1 = CountSince(hist5, nowMs - FpsWindowMs);
                double[] best = null;
                string bestSource = null;
                if (ExceedsDirect(krnl1, direct1))
                {
                    best = krnl5; bestSource = "krnl";
                }
                if (ExceedsDirect(hist1, direct1) && (best == null || hist1 > krnl1))
                {
                    best = hist5; bestSource = "hist";
                }
                if (best != null) { frames5 = best; source = bestSource; }
            }

            var first1 = LowerBound(frames5, nowMs - FpsWindowMs);
            var g = new GameProc { Pid = pid };
            MeasureStream(frames5, first1, g);

            // Display-flip upgrade (driver frame generation: Smooth Motion,
            // AFMF, ...). Only while the process's monitor is in independent
            // flip (266 within FlipActiveMs): otherwise a windowed game on a
            // high-Hz desktop would report the desktop's flip rate.
            var monId = ResolveMonitor(p, nowMs);
            if (monId != NoMonitor && monitors.TryGetValue(monId, out var mon) &&
                nowMs - mon.LastIndependent <= FlipActiveMs && g.Fps.HasValue)
            {
                double[] flip5 = null;
                var flipFirst = 0;
                var flipBest = 0;
                foreach (var kv in mon.Flips)
                {
                    var w = Window(kv.Value, nowMs - LowWindowMs);
                    if (w.Length < 2) continue;
                    var f1 = LowerBound(w, nowMs - FpsWindowMs);
                    var count1 = w.Length - f1;
                    if (count1 < 2) continue;
                    if (flip5 == null || count1 > flipBest) { flip5 = w; flipFirst = f1; flipBest = count1; }
                }
                if (flip5 != null)
                {
                    var upgraded = new GameProc { Pid = pid };
                    MeasureStream(flip5, flipFirst, upgraded);
                    // Sanity: flips far slower than the app's presents are a
                    // different cadence, not generated frames.
                    if (upgraded.Fps.HasValue && upgraded.Fps.Value >= g.Fps.Value * FlipSanityMin)
                    {
                        g = upgraded;
                        source = "flip";
                    }
                }
            }

            // Input latency: the median of the samples in the last 2 s, and
            // only while the process has seen input in the last 3 s.
            if (nowMs - p.LastInput <= StaleMs && p.SampleAt.Count > 0)
            {
                var recent = new List<double>();
                var at = p.SampleAt.ToArray();
                var ms = p.SampleMs.ToArray();
                for (var i = 0; i < at.Length; i++)
                    if (at[i] >= nowMs - ReportWindowMs) recent.Add(ms[i]);
                if (recent.Count > 0)
                {
                    recent.Sort();
                    var mid = recent.Count / 2;
                    g.InputMs = recent.Count % 2 == 1
                        ? recent[mid]
                        : (recent[mid - 1] + recent[mid]) / 2.0;
                }
            }

            return g;
        }

        /// fps, frame latency and 1% Low from one stream's timestamps.
        static void MeasureStream(double[] asc, int first1, GameProc g)
        {
            var count1 = asc.Length - first1;
            g.Frames = count1;
            // fps and frame latency: interval-based over the last second.
            if (count1 >= 2)
            {
                var span = asc[asc.Length - 1] - asc[first1];
                if (span > 0)
                {
                    g.Fps = (count1 - 1) * 1000.0 / span;
                    g.FrameMs = span / (count1 - 1);
                }
            }
            // 1% Low: the slowest 1% of the frame intervals in the 5 s window.
            if (asc.Length >= LowMinFrames)
            {
                var gaps = new double[asc.Length - 1];
                for (var i = 0; i < gaps.Length; i++) gaps[i] = asc[i + 1] - asc[i];
                Array.Sort(gaps);
                var k = Math.Max(1, (int)Math.Ceiling(gaps.Length * 0.01));
                var sum = 0.0;
                for (var i = gaps.Length - k; i < gaps.Length; i++) sum += gaps[i];
                var avgSlow = sum / k;
                if (avgSlow > 0)
                {
                    var low = 1000.0 / avgSlow;
                    if (g.Fps.HasValue && low > g.Fps.Value) low = g.Fps.Value;
                    g.Low1 = low;
                }
            }
        }

        /// The one monitor with an independent flip in the last 2 s, or
        /// NoMonitor when none or several are active (ambiguous: do not guess).
        int SoleIndependentMonitor(double nowMs)
        {
            var found = NoMonitor;
            foreach (var kv in monitors)
            {
                if (nowMs - kv.Value.LastIndependent > FlipActiveMs) continue;
                if (found != NoMonitor) return NoMonitor;
                found = kv.Key;
            }
            return found;
        }

        static double[] Window(Queue<double> q, double fromMs)
        {
            if (q.Count == 0) return Empty;
            var arr = new double[q.Count];
            var n = 0;
            foreach (var t in q) if (t >= fromMs) arr[n++] = t;
            if (n == arr.Length) return arr;
            if (n == 0) return Empty;
            var trimmed = new double[n];
            Array.Copy(arr, trimmed, n);
            return trimmed;
        }

        static int CountSince(double[] asc, double fromMs) => asc.Length - LowerBound(asc, fromMs);

        static int CountSince(Queue<double> q, double fromMs)
        {
            var n = 0;
            foreach (var t in q) if (t >= fromMs) n++;
            return n;
        }

        static int LowerBound(double[] a, double v)
        {
            var lo = 0;
            var hi = a.Length;
            while (lo < hi)
            {
                var m = (lo + hi) / 2;
                if (a[m] < v) lo = m + 1;
                else hi = m;
            }
            return lo;
        }

        /// Busiest process's frame source from the last Report, for the
        /// diagnostics line. Empty string when no Report ran yet.
        public string TopSource()
        {
            lock (gate) return topSource;
        }

        static void Prune(Proc p, double nowMs)
        {
            var cutoff = nowMs - LowWindowMs;
            PruneQueue(p.Direct, cutoff);
            PruneQueue(p.Krnl, cutoff);
            PruneQueue(p.Hist215, cutoff);
            PruneQueue(p.Hist171, cutoff);
            PruneQueue(p.Blt, cutoff);
            if (p.Pending != None && nowMs - p.Pending > StaleMs) p.Pending = None;
            var sc = nowMs - ReportWindowMs;
            while (p.SampleAt.Count > 0 && p.SampleAt.Peek() < sc)
            {
                p.SampleAt.Dequeue();
                p.SampleMs.Dequeue();
            }
        }

        static void PruneQueue(Queue<double> q, double cutoff)
        {
            while (q.Count > 0 && q.Peek() < cutoff) q.Dequeue();
        }
    }
}
