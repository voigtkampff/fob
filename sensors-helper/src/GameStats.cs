// Per-process game frame stats, built from read-only ETW pulses.
// GameTrace feeds the pulses; the unit tests feed synthetic ones. There is
// no Win32 in this file on purpose: the window maths, the DXGI/DxgKrnl
// double-count guard and the input-to-present pairing are pure functions of
// the pulse stream. Timestamps are milliseconds on one monotonic clock.
using System;
using System.Collections.Generic;

namespace WinperfSensors
{
    /// What a pulse is:
    ///  - Direct: DXGI 43/56 or D3D9 2, a present stop — a frame completed.
    ///  - KrnlFrame: DxgKrnl 184/166, a frame, but only for processes with no
    ///    DXGI/D3D9 presents in the last 2 s (the Vulkan/OpenGL fallback;
    ///    DX11/12 would otherwise double count).
    ///  - KrnlFlip: DxgKrnl 116/259, a completion reference for input
    ///    pairing only — never a frame.
    ///  - Input: Win32k 63/88/234, input delivered/read for a process.
    ///  - Device: Win32k 72, a hardware input read; it only refines the
    ///    timestamp of a pending input, never stands on its own. csrss
    ///    raises it under its own pid (or none), so it lives in one
    ///    GameStats-wide queue, not a per-process one.
    public enum GamePulse
    {
        Direct,
        KrnlFrame,
        KrnlFlip,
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
        // pid is a duplicate pulse, not a frame.
        public const double MinGapMs = 0.25;
        // A DXGI/D3D9 present within this window suppresses DxgKrnl 184/166
        // for the same pid.
        public const double DirectWindowMs = 2000;
        // fps and frame latency are measured over this window.
        public const double FpsWindowMs = 1000;
        // 1% Low uses up to this window, at most LowMaxFrames frames.
        public const double LowWindowMs = 5000;
        public const int LowMaxFrames = 600;
        public const int LowMinFrames = 20;
        // An input pairs with the next present when 0 < delta <= PairMaxMs.
        public const double PairMaxMs = 250;
        // Reported input latency is the median of samples within this window;
        // an input untouched for StaleMs is never paired again and reports
        // null once it is older than this.
        public const double ReportWindowMs = 2000;
        public const double StaleMs = 3000;
        // Event 72 refines a pending input only when it lands within this
        // window before the 63/88/234 event.
        public const double DeviceLookbackMs = 16;

        const double None = double.NegativeInfinity;

        sealed class Proc
        {
            public readonly Queue<double> Frames = new Queue<double>();
            public double LastDirect = None; // last DXGI/D3D9 present (dedup anchor)
            public double LastFrame = None;  // last accepted frame pulse (gap guard)
            public double Pending = None;    // earliest unpaired input timestamp
            public double LastInput = None;  // last raw input event timestamp
            public readonly Queue<double> SampleAt = new Queue<double>();
            public readonly Queue<double> SampleMs = new Queue<double>();
        }

        readonly object gate = new object();
        readonly Dictionary<uint, Proc> procs = new Dictionary<uint, Proc>();
        // Event 72 timestamps, process-agnostic: the hardware read is raised
        // by csrss under its own pid, so it cannot live under the game's
        // bucket. One queue refines whatever input is pending.
        readonly Queue<double> device = new Queue<double>();

        public void Pulse(uint pid, double ms, GamePulse kind)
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
                Proc p;
                if (!procs.TryGetValue(pid, out p))
                {
                    p = new Proc();
                    procs[pid] = p;
                }
                switch (kind)
                {
                    case GamePulse.Direct:
                        p.LastDirect = ms;
                        Frame(p, ms);
                        Complete(p, ms);
                        break;
                    case GamePulse.KrnlFrame:
                        // DXGI/D3D9 already counts this frame: skip the
                        // kernel pulse so DX11/12 processes are not doubled.
                        if (ms - p.LastDirect <= DirectWindowMs) break;
                        Frame(p, ms);
                        Complete(p, ms);
                        break;
                    case GamePulse.KrnlFlip:
                        Complete(p, ms);
                        break;
                    case GamePulse.Input:
                        Input(p, ms);
                        break;
                }
            }
        }

        void Input(Proc p, double ms)
        {
            PruneDevice(device, ms);
            // A hardware read (event 72) within the lookback window is the
            // real start of the input; use its earlier timestamp. The read
            // belongs to no process, so the queue is the GameStats-wide one.
            var candidate = ms;
            if (device.Count > 0 && device.Peek() < candidate) candidate = device.Peek();
            // Keep the earliest unpaired input; a stale one never survives a
            // newer input.
            if (p.Pending == None || ms - p.Pending > StaleMs || candidate < p.Pending)
                p.Pending = candidate;
            if (ms > p.LastInput) p.LastInput = ms;
        }

        static void Frame(Proc p, double ms)
        {
            if (ms - p.LastFrame < MinGapMs) return; // duplicate pulse
            p.LastFrame = ms;
            p.Frames.Enqueue(ms);
            while (p.Frames.Count > LowMaxFrames) p.Frames.Dequeue();
            var cutoff = ms - LowWindowMs;
            while (p.Frames.Count > 0 && p.Frames.Peek() < cutoff) p.Frames.Dequeue();
        }

        static void Complete(Proc p, double ms)
        {
            if (p.Pending == None) return;
            var delta = ms - p.Pending;
            p.Pending = None; // consumed (or discarded): one input, one present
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
                foreach (var kv in procs)
                {
                    var p = kv.Value;
                    Prune(p, nowMs);
                    if (p.Frames.Count == 0)
                    {
                        dead.Add(kv.Key);
                        continue;
                    }
                    list.Add(Measure(kv.Key, p, nowMs));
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

        static GameProc Measure(uint pid, Proc p, double nowMs)
        {
            var frames = p.Frames.ToArray(); // ascending
            var cutoff = nowMs - FpsWindowMs;
            var first = 0;
            while (first < frames.Length && frames[first] < cutoff) first++;
            var count = frames.Length - first;
            var g = new GameProc { Pid = pid, Frames = count };
            // fps and frame latency: interval-based over the last second.
            if (count >= 2)
            {
                var span = frames[frames.Length - 1] - frames[first];
                if (span > 0)
                {
                    g.Fps = (count - 1) * 1000.0 / span;
                    g.FrameMs = span / (count - 1);
                }
            }
            // 1% Low: the slowest 1% of the frame intervals in the 5 s window.
            if (frames.Length >= LowMinFrames)
            {
                var gaps = new double[frames.Length - 1];
                for (var i = 0; i < gaps.Length; i++) gaps[i] = frames[i + 1] - frames[i];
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

        static void Prune(Proc p, double nowMs)
        {
            var cutoff = nowMs - LowWindowMs;
            while (p.Frames.Count > 0 && p.Frames.Peek() < cutoff) p.Frames.Dequeue();
            if (p.Pending != None && nowMs - p.Pending > StaleMs) p.Pending = None;
            var sc = nowMs - ReportWindowMs;
            while (p.SampleAt.Count > 0 && p.SampleAt.Peek() < sc)
            {
                p.SampleAt.Dequeue();
                p.SampleMs.Dequeue();
            }
        }
    }
}