// dotnet run --project tests            -> compare with the fixture (exit 1 on mismatch)
// dotnet run --project tests -- --write -> regenerate the fixture
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading;
using WinperfSensors;

static class WireTests
{
    const string Board = "Example Board";
    const string Cpu = "Example Hybrid CPU";
    const string Gpu = "NVIDIA Example GPU";

    // Sensor identifiers/names as LibreHardwareMonitorLib 0.9.x reports them for
    // an example hybrid CPU, an example Super I/O chip and an NVIDIA GPU.
    static IEnumerable<Reading> Sample(int tick)
    {
        float d = tick; // small drift per line
        yield return new Reading(Cpu, "/intelcpu/0/temperature/0", "CPU Core #1", "Temperature", 47 + d);
        yield return new Reading(Cpu, "/intelcpu/0/temperature/1", "CPU Core #2", "Temperature", 45 + d);
        yield return new Reading(Cpu, "/intelcpu/0/temperature/16", "CPU Package", "Temperature", 52 + d);
        yield return new Reading(Cpu, "/intelcpu/0/temperature/17", "Core Max", "Temperature", 55 + d);
        yield return new Reading(Cpu, "/intelcpu/0/temperature/18", "Core Average", "Temperature", 46.25f + d);
        yield return new Reading(Cpu, "/intelcpu/0/load/0", "CPU Total", "Load", 12.5f); // filtered out
        yield return new Reading(Board, "/lpc/example/0/temperature/0", "CPU", "Temperature", 41);
        yield return new Reading(Board, "/lpc/example/0/temperature/1", "Motherboard", "Temperature", 33.5f);
        yield return new Reading(Board, "/lpc/example/0/temperature/6", "Temperature #6", "Temperature", null);
        yield return new Reading(Board, "/lpc/example/0/fan/0", "Fan #1", "Fan", 1102 + 10 * d);
        yield return new Reading(Board, "/lpc/example/0/fan/1", "Fan #2", "Fan", 1349 - 5 * d);
        yield return new Reading(Board, "/lpc/example/0/fan/2", "Fan #3", "Fan", 0);
        yield return new Reading(Board, "/lpc/example/0/fan/6", "Fan #7", "Fan", float.NaN);
        yield return new Reading(Board, "/lpc/example/0/control/1", "Fan #2", "Control", 42.35294f);
        yield return new Reading(Cpu, "/intelcpu/0/voltage/0", "CPU Core", "Voltage", 1.448608f);
        yield return new Reading(Cpu, "/intelcpu/0/voltage/1", "P-Core #1", "Voltage", 1.428589f);
        yield return new Reading(Board, "/lpc/example/0/voltage/0", "Vcore", "Voltage", 1.24f);
        yield return new Reading(Board, "/lpc/example/0/voltage/2", "AVCC", "Voltage", 3.36f); // filtered out
        yield return new Reading(Board, "/lpc/example/0/voltage/3", "+3.3V", "Voltage", 3.328f); // filtered out
        yield return new Reading(Gpu, "/gpu-nvidia/0/voltage/0", "GPU Core Voltage", "Voltage", 0.875f); // filtered out: CPU only
        yield return new Reading(Gpu, "/gpu-nvidia/0/temperature/0", "GPU Core", "Temperature", 48.5f + d);
        yield return new Reading(Gpu, "/gpu-nvidia/0/temperature/2", "GPU Hot Spot", "Temperature", 58.9f + d);
        yield return new Reading(Gpu, "/gpu-nvidia/0/fan/1", "GPU Fan 1", "Fan", 0);
        yield return new Reading(Gpu, "/gpu-nvidia/0/control/1", "GPU Fan 1", "Control", 0);
        yield return new Reading("Weird \"name\"\\ \t", "/x/0/temperature/0", "Ünïcode °", "Temperature", float.PositiveInfinity);
    }

    // Per-process network bytes per second as NetAgg would drain them.
    static List<NetUsage> Net(int tick)
    {
        var agg = new NetAgg();
        var names = new Dictionary<uint, string>
        {
            [10412] = "chrome", [7788] = "steam", [5120] = "Dropbox", [3344] = "svchost",
            [9001] = "OneDrive", [4] = "System", [6200] = "WeChat",
        };
        // chrome: 1.2 MB/s down over TCPv4 + IPv6, a little up
        agg.Add(11, 10412, 800_000u + (uint)tick * 50_000); agg.Add(27, 10412, 400_000);
        agg.Add(10, 10412, 35_000);
        agg.Add(11, 7788, 2_400_000u - (uint)tick * 300_000);  // steam download
        agg.Add(10, 5120, 180_000); agg.Add(11, 5120, 12_000); // Dropbox upload
        agg.Add(43, 3344, 2_048); agg.Add(42, 3344, 1_024);    // svchost UDP (DNS)
        agg.Add(59, 9001, 64_000); agg.Add(58, 9001, 9_000);   // UDP over IPv6
        agg.Add(11, 4, 512);
        agg.Add(18, 6200, 99_999);                             // ignored: "copied on behalf of user"
        agg.Add(12, 6200, 1);                                  // ignored: connect
        var list = agg.Drain();
        Check(agg.Drain().Count == 0, "drain resets");
        for (var i = 0; i < list.Count; i++)
        {
            var u = list[i];
            u.Name = names[u.Pid];
            list[i] = u;
        }
        return list;
    }

    static int Main(string[] args)
    {
        Check(MftRequest.Parse(new byte[] {70,77,48,49,67,0,0,0}) == 'C', "MFT drive root request");
        Check(MftRequest.IsVolumeDevice(@"\Device\HarddiskVolume3"), "local volume device");
        foreach (var target in new[] { @"\??\C:\Users", @"\Device\Mup\server", @"\Device\HarddiskVolume3\folder", @"\Device\HarddiskVolume" })
            Check(!MftRequest.IsVolumeDevice(target), "reject SUBST, remote, and subtree aliases");
        var rejected = 0;
        foreach (var bytes in new[] { new byte[0], new byte[7], new byte[9],
            new byte[] {70,77,48,48,67,0,0,0}, new byte[] {70,77,48,49,99,0,0,0},
            new byte[] {70,77,48,49,67,1,0,0}, new byte[] {70,77,48,49,47,0,0,0} })
        {
            try { MftRequest.Parse(bytes); } catch (ArgumentException) { rejected++; }
        }
        Check(rejected == 7, "MFT rejects malformed, oversized, old-version, path, and unknown requests");
        // Prove the output does not depend on the machine's culture (decimal commas).
        Thread.CurrentThread.CurrentCulture = new CultureInfo("de-DE");
        var fixture = Path.Combine(AppContext.BaseDirectory, "../../../../../src-tauri/tests/fixtures/sensors-pipe.jsonl");
        var lines = new List<string>();
        for (var tick = 0; tick < 3; tick++)
            lines.Add(Wire.Line(1793612400000 + tick * 1000L, Sample(tick), Net(tick), 1000, null));
        var oldStyle = Wire.Line(1793612400000, Sample(0)); // helper without ETW
        var text = string.Join("\n", lines) + "\n";

        if (Array.IndexOf(args, "--write") >= 0)
        {
            File.WriteAllText(fixture, text);
            Console.WriteLine("wrote " + Path.GetFullPath(fixture));
            return 0;
        }
        Check(lines[0].StartsWith("{\"ts\":1793612400000,\"sensors\":[{\"hw\":\"Example Hybrid CPU\""), "prefix");
        Check(!lines[0].Contains("Load"), "non-wanted types are dropped");
        Check(lines[0].Contains("\"value\":46.25}"), "invariant decimals");
        Check(lines[0].Contains("\"value\":42.35}"), "two decimals at most");
        Check(lines[0].Contains("\"id\":\"/lpc/example/0/fan/6\",\"name\":\"Fan #7\",\"type\":\"Fan\",\"value\":null}"), "NaN -> null");
        Check(lines[0].Contains("\"hw\":\"Weird \\\"name\\\"\\\\ \\t\""), "escaping");
        Check(oldStyle.EndsWith("\"value\":null}]}"), "infinity -> null, no net field without ETW");
        Check(lines[0].Contains(",\"net\":{\"ms\":1000,\"procs\":[{\"pid\":7788,\"name\":\"steam\",\"rx\":2400000,\"tx\":0},{\"pid\":10412,\"name\":\"chrome\",\"rx\":1200000,\"tx\":35000}"),
            "net: busiest first, TCP/UDP v4/v6 summed per pid");
        Check(!lines[0].Contains("\"pid\":6200"), "ignored event ids");
        Check(lines[0].Contains("\"id\":\"/intelcpu/0/voltage/0\",\"name\":\"CPU Core\",\"type\":\"Voltage\",\"value\":1.45}"),
            "CPU voltage keeps two decimals at most");
        Check(lines[0].Contains("\"id\":\"/intelcpu/0/voltage/1\",\"name\":\"P-Core #1\",\"type\":\"Voltage\",\"value\":1.43}"),
            "every /intelcpu/ voltage rail is sent");
        Check(lines[0].Contains("\"id\":\"/lpc/example/0/voltage/0\",\"name\":\"Vcore\",\"type\":\"Voltage\",\"value\":1.24}"),
            "Super I/O Vcore is the CPU rail and is sent");
        Check(!lines[0].Contains("AVCC") && !lines[0].Contains("+3.3V"),
            "whole-board Super I/O rails (AVCC, +3.3V) are never sent");
        Check(!lines[0].Contains("GPU Core Voltage"), "GPU voltage is not CPU voltage");
        Check(!Wire.Wanted(new Reading(Board, null, "Voltage #4", "Voltage", 1.2f))
            && !Wire.Wanted(new Reading(Board, "", null, "Voltage", 1.2f)),
            "voltage without an id or a CPU word in its name is dropped (null-safe)");
        Check(!Wire.Wanted(new Reading(Board, "/lpc/example/0/voltage/9", "CPU Termination", "Voltage", 0.54f)),
            "CPU Termination is not the core supply");
        Check(!Wire.Wanted(new Reading(Board, "/lpc/example/0/voltage/10", "CPU VCCIO", "Voltage", 1.05f)),
            "CPU VCCIO is not the core supply");
        Check(!Wire.Wanted(new Reading("Example APU", "/amdcpu/0/voltage/1", "SoC (SVI2 TFN)", "Voltage", 1.05f)),
            "an APU SoC rail is not the core supply");
        Check(Wire.Wanted(new Reading(Cpu, "/intelcpu/0/power/0", "CPU Package", "Power", 85.3f)),
            "CPU package power is sent (LHM reports W)");
        Check(!Wire.Wanted(new Reading(Gpu, "/gpu-nvidia/0/power/0", "GPU Package", "Power", 200f)),
            "GPU power stays out: it comes from NVML");
        Check(!Wire.Wanted(new Reading(Cpu, "/intelcpu/0/power/1", "CPU Cores", "Power", 60f)),
            "only the package power sensor is sent");
        Check(Wire.Line(1793612400000, new[] { new Reading(Cpu, "/intelcpu/0/power/0", "CPU Package", "Power", 85.3f) })
                .Contains("\"id\":\"/intelcpu/0/power/0\",\"name\":\"CPU Package\",\"type\":\"Power\",\"value\":85.3"),
            "power goes on the wire with its W value");
        Check(NetAgg.Direction(10) == 1 && NetAgg.Direction(59) == -1 && NetAgg.Direction(18) == 0, "directions");
        var onDisk = File.Exists(fixture) ? File.ReadAllText(fixture) : "";
        // MSR-derived throttle: pure decoding, degradation and the wire field.
        Check(MsrDecode.Thermal(0x1) && MsrDecode.ThermalLog(0x2)
            && MsrDecode.Prochot(0x4) && MsrDecode.ProchotLog(0x8),
            "thermal status/log and PROCHOT bits");
        Check(MsrDecode.DistanceToTjMax(0x0000000088143280UL) == 20,
            "distance to TjMax is bits 16-22");
        Check(MsrDecode.PackageTimerAdvanced(11, 10) && !MsrDecode.PackageTimerAdvanced(10, 10)
            && !MsrDecode.PackageTimerAdvanced(10, null),
            "0x613 timer only counts a change after a baseline");
        var window = new ThrottleWindow();
        window.Add(true, false);
        window.Add(false, true);
        window.Add(true, false);
        window.Add(false, false);
        Check(window.ThermalPercent == 50 && window.PackagePercent == 25,
            "throttle duty cycle over the sample window");
        var throttled = new ThrottleState
        {
            Supported = true, Thermal = true, Package = true,
            ThermalPercent = 50, PackagePercent = 25, DistanceToTjMax = 20,
        };
        Check(Wire.Line(1793612400000, Sample(0), null, 0, throttled)
                .Contains("\"throttle\":{\"supported\":true,\"thermal\":true,\"thermalLog\":false,\"prochot\":false,\"prochotLog\":false,\"package\":true,\"distanceToTjMax\":20,\"thermalPercent\":50,\"packagePercent\":25}"),
            "throttle state goes on the wire");
        Check(Wire.UpdateLine(1793612400000, Sample(0), null, 0, () => throttled)
                .Contains("\"throttle\":"),
            "the line assembly path carries a non-null throttle");
        Check(!Wire.UpdateLine(1793612400000, Sample(0), null, 0, () => null)
                .Contains("\"throttle\""),
            "an unavailable MSR reader omits the throttle field");
        // Game frame stats: pure aggregation over synthetic ETW pulses.
        var game = new GameStats();
        // 100 frames exactly 6.94 ms apart is ~144 fps.
        for (var i = 0; i < 100; i++) game.Pulse(1234, i * 6.94, GamePulse.Direct);
        var report = game.Report(100 * 6.94);
        Check(report.Count == 1 && report[0].Pid == 1234, "game: one process row");
        Check(report[0].Frames == 100 && Math.Abs(report[0].Fps.Value - 144.0) < 1.0,
            "game: fps from frame intervals");
        Check(Math.Abs(report[0].FrameMs.Value - 6.94) < 0.01, "game: frame latency is the mean interval");
        Check(report[0].Low1.HasValue && Math.Abs(report[0].Low1.Value - 144.0) < 1.0,
            "game: 1% Low of uniform frames equals fps");
        // DXGI/D3D9 presents and kernel presents count the same frame on
        // separate streams; when the rates match the report keeps the app
        // stream, so a frame is never doubled.
        var dedup = new GameStats();
        dedup.Pulse(7, 1000, GamePulse.Direct);
        dedup.Pulse(7, 1006.94, GamePulse.Direct);
        dedup.Pulse(7, 1003, GamePulse.KrnlPresent);    // same frame, kernel side
        dedup.Pulse(7, 1009.94, GamePulse.KrnlPresent);
        Check(dedup.Report(2000)[0].Frames == 2,
            "game: kernel presents at the app rate do not double the frame count");
        // Input -> present pairing: event 72 refines, >250 ms drops, 3 s idle nulls.
        var input = new GameStats();
        input.Pulse(9, 500, GamePulse.Device);  // hardware read
        input.Pulse(9, 505, GamePulse.Input);   // delivery: pending becomes 500 (72 within 16 ms)
        input.Pulse(9, 519, GamePulse.Direct);  // present: delta 19 ms
        var paired = input.Report(600);
        Check(paired.Count == 1 && paired[0].InputMs.HasValue && Math.Abs(paired[0].InputMs.Value - 19) < 0.001,
            "game: input latency pairs with the next present, event 72 refines the timestamp");
        // Event 72 arrives under csrss's pid (or none), never the game's:
        // the global device queue must still refine the game's input.
        var cross = new GameStats();
        cross.Pulse(777, 500, GamePulse.Device); // csrss pid, hardware read
        cross.Pulse(9, 505, GamePulse.Input);    // game delivery: pending becomes 500
        cross.Pulse(9, 519, GamePulse.Direct);   // present: delta 19 ms
        var crossPair = cross.Report(600);
        Check(crossPair.Count == 1 && crossPair[0].InputMs.HasValue && Math.Abs(crossPair[0].InputMs.Value - 19) < 0.001,
            "game: event 72 from another pid refines the game's input timestamp");
        var stale = new GameStats();
        stale.Pulse(9, 100, GamePulse.Input);
        stale.Pulse(9, 110, GamePulse.Direct);
        for (var t = 1000; t <= 4000; t += 20) stale.Pulse(9, t, GamePulse.Direct);
        var idle = stale.Report(4000);
        Check(idle.Count == 1 && !idle[0].InputMs.HasValue && idle[0].Frames > 0,
            "game: input latency null after 3 s without input");
        // Duplicate pulses closer than 0.02 ms are not frames; 0.05 ms
        // apart is (a Streamline-style generated frame behind its real one).
        var dup = new GameStats();
        dup.Pulse(5, 100, GamePulse.Direct);
        dup.Pulse(5, 100.01, GamePulse.Direct); // < 0.02 ms: duplicate
        dup.Pulse(5, 100.05, GamePulse.Direct); // >= 0.02 ms: a frame
        dup.Pulse(5, 106.94, GamePulse.Direct);
        Check(dup.Report(200)[0].Frames == 3, "game: sub-0.02 ms duplicate pulses ignored, 0.05 ms apart kept");
        // Win32k keyword set: MessagePump (0x400000) is what actually
        // delivers event 63; the old 0x4800000 set missed it, so input
        // latency always read "—".
        Check((InputMessages.Win32kKeywords & 0x400000) != 0
            && (InputMessages.Win32kKeywords & 0x800000) != 0
            && (InputMessages.Win32kKeywords & 0x4000000) != 0,
            "game: Win32k keyword covers MessagePump, internal input and pointer input");
        Check(InputMessages.IsUserInput(0x00FF)
            && InputMessages.IsUserInput(0x0100) && InputMessages.IsUserInput(0x0102)
            && InputMessages.IsUserInput(0x0104) && InputMessages.IsUserInput(0x0105)
            && InputMessages.IsUserInput(0x0200) && InputMessages.IsUserInput(0x0203)
            && InputMessages.IsUserInput(0x0207) && InputMessages.IsUserInput(0x020E)
            && InputMessages.IsUserInput(0x0245) && InputMessages.IsUserInput(0x0247),
            "game: WM_INPUT (Raw Input), keyboard, mouse and pointer messages pass the filter");
        Check(!InputMessages.IsUserInput(0x0001) && !InputMessages.IsUserInput(0x000F)
            && !InputMessages.IsUserInput(0x0020) && !InputMessages.IsUserInput(0x0113)
            && !InputMessages.IsUserInput(0x0312),
            "game: WM_CREATE / WM_PAINT / WM_SETCURSOR / WM_TIMER and friends are filtered out");
        // Payload reads are bounds-checked against the record's
        // UserDataLength: unknown (-1), past-the-end and missing-payload
        // reads degrade to 0, never to a wrong value.
        var rec = Marshal.AllocHGlobal(128);
        var payload = Marshal.AllocHGlobal(64);
        try
        {
            Marshal.WriteInt16(rec, 86, 64);       // UserDataLength
            Marshal.WriteIntPtr(rec, 96, payload); // UserData
            Marshal.WriteInt32(payload, 0, 42);
            Marshal.WriteInt32(payload, 12, -7);
            Check(EventPayload.ReadInt32(rec, 0) == 42 && EventPayload.ReadInt32(rec, 12) == -7
                && EventPayload.ReadUInt32(rec, 0) == 42u,
                "game: payload int/uint reads at the manifest offsets");
            Check(EventPayload.ReadInt32(rec, -1) == 0, "game: unknown field offset (-1) reads 0");
            Check(EventPayload.ReadInt32(rec, 61) == 0, "game: read past the payload length returns 0");
            Marshal.WriteIntPtr(rec, 96, IntPtr.Zero);
            Check(EventPayload.ReadInt32(rec, 0) == 0, "game: missing payload reads 0");
        }
        finally { Marshal.FreeHGlobal(rec); Marshal.FreeHGlobal(payload); }
        // Frame generation: the app submits 60 fps, the display flips at
        // 120 Hz because 266 (independent flip) is active and 386 confirms
        // it — the reported rate must include the generated frames.
        var fg = new GameStats();
        for (var i = 0; i < 120; i++)
        {
            var t = i * 8.33;
            if (i % 2 == 0) fg.Pulse(1234, t, GamePulse.Direct);          // app: 60 fps
            fg.Pulse(0, t, GamePulse.IndependentFlip, monitor: 1);        // 266 marker
            fg.Pulse(1234, t, GamePulse.Flip386, monitor: 1);             // real flip
        }
        var fgr = fg.Report(119 * 8.33);
        Check(fgr.Count == 1 && fgr[0].Frames == 120
            && fgr[0].Fps.HasValue && Math.Abs(fgr[0].Fps.Value - 120) < 1.0
            && fgr[0].FrameMs.HasValue && Math.Abs(fgr[0].FrameMs.Value - 8.33) < 0.1
            && fgr[0].Low1.HasValue && Math.Abs(fgr[0].Low1.Value - 120) < 1.0,
            "game: display flips upgrade the rate — FG on, generated frames included in fps/1%-low/latency");
        // FG off, native 90: app and flips run at the same rate, nothing inflates.
        var native = new GameStats();
        for (var i = 0; i < 90; i++)
        {
            var t = i * 11.11;
            native.Pulse(8, t, GamePulse.Direct);
            native.Pulse(0, t, GamePulse.IndependentFlip, monitor: 1);
            native.Pulse(8, t, GamePulse.Flip386, monitor: 1);
        }
        var nr = native.Report(89 * 11.11);
        Check(nr.Count == 1 && nr[0].Fps.HasValue && Math.Abs(nr[0].Fps.Value - 90) < 1.0,
            "game: native 90 Hz stays 90 with independent flip active");
        // Small window: a 60 fps windowed game on a 144 Hz desktop must not
        // be reported at the desktop rate — no 266 means no upgrade.
        var windowed = new GameStats();
        for (var i = 0; i < 60; i++) windowed.Pulse(6, i * 16.67, GamePulse.Direct);
        for (var i = 0; i < 144; i++) windowed.Pulse(6, i * 6.94, GamePulse.Flip386, monitor: 2);
        var wr = windowed.Report(1000);
        Check(wr.Count == 1 && wr[0].Fps.HasValue && wr[0].Fps.Value < 61 && wr[0].Frames == 60,
            "game: desktop-rate flips without 266 do not upgrade a 60 fps windowed game");
        // 386/259/116 are three paths to the same flip: while 386 is active
        // the others must not add a second frame for the same VSync instant.
        var noDouble = new GameStats();
        for (var i = 0; i < 100; i++)
        {
            var t = i * 6.94;
            noDouble.Pulse(9, t, GamePulse.Direct);
            noDouble.Pulse(0, t, GamePulse.IndependentFlip, monitor: 1);
            noDouble.Pulse(9, t, GamePulse.Flip386, monitor: 1);
            noDouble.Pulse(9, t + 0.6, GamePulse.Flip259, monitor: 1); // past merge, suppressed
            noDouble.Pulse(9, t + 0.7, GamePulse.Flip116, monitor: 1); // past merge, suppressed
        }
        var ndr = noDouble.Report(100 * 6.94);
        Check(ndr.Count == 1 && ndr[0].Fps.HasValue && Math.Abs(ndr[0].Fps.Value - 144) < 1.5,
            "game: 259/116 do not double-count while 386 is active");
        // FlipDoNotFlip: the flip moved no pixels — seen, never counted.
        var dnf = new GameStats();
        for (var i = 0; i < 60; i++) dnf.Pulse(9, i * 16.67, GamePulse.Direct);
        for (var i = 0; i < 120; i++)
        {
            var t = i * 8.33;
            dnf.Pulse(0, t, GamePulse.IndependentFlip, monitor: 1);
            dnf.Pulse(9, t, GamePulse.Flip386, monitor: 1, doNotFlip: true);
        }
        var dnr = dnf.Report(1000);
        Check(dnr.Count == 1 && dnr[0].Fps.HasValue && Math.Abs(dnr[0].Fps.Value - 60) < 1.0 && dnr[0].Frames == 60,
            "game: FlipDoNotFlip pulses are never counted as frames");
        // Monitors are isolated: a process associated with monitor 1 must
        // not be upgraded by monitor 2's independent flips.
        var iso = new GameStats();
        for (var i = 0; i < 60; i++)
        {
            var t = i * 16.67;
            iso.Pulse(9, t, GamePulse.Direct);
            iso.Pulse(9, t, GamePulse.KrnlPresent, monitor: 1); // associates pid 9 with monitor 1
        }
        for (var i = 0; i < 144; i++)
        {
            var t = i * 6.94;
            iso.Pulse(0, t, GamePulse.IndependentFlip, monitor: 2);
            iso.Pulse(9, t, GamePulse.Flip386, monitor: 2);
        }
        var ir = iso.Report(1000);
        Check(ir.Count == 1 && ir[0].Fps.HasValue && Math.Abs(ir[0].Fps.Value - 60) < 1.0,
            "game: another monitor's flips do not upgrade this process");
        // Kernel-side frame generation: the kernel present stream runs at
        // 2x the app rate and is promoted above the app stream.
        var promo = new GameStats();
        for (var i = 0; i < 60; i++)
        {
            var t = i * 16.67;
            promo.Pulse(8, t, GamePulse.Direct);
            promo.Pulse(8, t, GamePulse.KrnlPresent);        // real frame
            promo.Pulse(8, t + 8.33, GamePulse.KrnlPresent); // generated frame
        }
        var pr = promo.Report(61 * 16.67);
        Check(pr.Count == 1 && pr[0].Fps.HasValue && Math.Abs(pr[0].Fps.Value - 120) < 2,
            "game: a kernel stream at 2x the app rate is promoted");
        // Streamline-style FG: the app submits the generated frame right
        // behind the real one (0.05 ms apart); both are counted.
        var sb = new GameStats();
        for (var i = 0; i < 60; i++)
        {
            var t = i * 16.67;
            sb.Pulse(5, t, GamePulse.Direct);
            sb.Pulse(5, t + 0.05, GamePulse.Direct);
        }
        var sbr = sb.Report(61 * 16.67);
        Check(sbr.Count == 1 && sbr[0].Frames >= 100 && sbr[0].Fps.HasValue && sbr[0].Fps.Value > 110,
            "game: back-to-back Streamline presents are counted, not deduplicated away");
        // A 1000 Hz mouse: a hardware read every millisecond, arriving as
        // reads arrive. Consecutive inputs must each take a different read
        // — the old Peek-based pairing could hand the same read to several
        // inputs. Expected deltas: 510-468=42, 525-501=24, 532-516=16;
        // median 24. If a read were reused, the median would be 57.
        var hz = new GameStats();
        for (var t = 400; t <= 500; t++) hz.Pulse(3, t, GamePulse.Device);
        hz.Pulse(3, 500, GamePulse.Input);   // start: oldest read in the 32 ms window = 468
        for (var t = 501; t <= 520; t++) hz.Pulse(3, t, GamePulse.Device);
        hz.Pulse(3, 510, GamePulse.Direct);  // completes input 1: delta 42
        hz.Pulse(3, 515, GamePulse.Input);   // reads <= 500 consumed; start = 501
        for (var t = 521; t <= 532; t++) hz.Pulse(3, t, GamePulse.Device);
        hz.Pulse(3, 525, GamePulse.Direct);  // completes input 2: delta 24
        hz.Pulse(3, 528, GamePulse.Input);   // reads <= 515 consumed; start = 516
        hz.Pulse(3, 532, GamePulse.Direct);  // completes input 3: delta 16
        var hr = hz.Report(600);
        Check(hr.Count == 1 && hr[0].InputMs.HasValue && Math.Abs(hr[0].InputMs.Value - 24) < 0.01,
            "game: 1000 Hz reads advance per input; the same read is never reused");
        // In independent flip, the app's present is not when the frame
        // reached the display: the pending input completes on the
        // monitor's actual flips instead.
        var flipPair = new GameStats();
        flipPair.Pulse(9, 0, GamePulse.KrnlPresent, monitor: 1);      // associates pid 9 with monitor 1
        flipPair.Pulse(0, 100, GamePulse.IndependentFlip, monitor: 1); // 266: exclusive flip active
        flipPair.Pulse(9, 100, GamePulse.Input);                       // input at 100
        flipPair.Pulse(9, 110, GamePulse.Direct);                      // app present: must NOT complete
        flipPair.Pulse(9, 125, GamePulse.Flip386, monitor: 1);         // real flip at 125: delta 25
        var fr = flipPair.Report(200);
        Check(fr.Count == 1 && fr[0].InputMs.HasValue && Math.Abs(fr[0].InputMs.Value - 25) < 0.001,
            "game: in independent flip, input completes on the display flip, not the app present");
        // A process no event ever associated with a monitor (no 184/251/266
        // carrying its pid) still pairs its inputs on the display flips when
        // exactly one monitor is in independent flip — the same fallback
        // Measure uses for the flip upgrade.
        var sole = new GameStats();
        sole.Pulse(9, 0, GamePulse.Direct);
        sole.Pulse(0, 100, GamePulse.IndependentFlip, monitor: 1);
        sole.Pulse(9, 100, GamePulse.Input);
        sole.Pulse(9, 110, GamePulse.Direct);               // app present: must NOT complete
        sole.Pulse(9, 125, GamePulse.Flip386, monitor: 1); // display flip completes: delta 25
        var sr = sole.Report(200);
        Check(sr.Count == 1 && sr[0].InputMs.HasValue && Math.Abs(sr[0].InputMs.Value - 25) < 0.001,
            "game: input pairs on display flips via the sole independent monitor without process association");
        // Kernel/DPC-context flips arrive under pid 0 (or System 4): they are
        // per-monitor statistics — they must upgrade the frame rate and must
        // never create a process bucket for the raising pid.
        foreach (var flip in new[] { GamePulse.Flip386, GamePulse.Flip259, GamePulse.Flip116 })
        {
            var kflips = new GameStats();
            for (var i = 0; i < 120; i++)
            {
                var t = i * 8.33;
                if (i % 2 == 0) kflips.Pulse(1234, t, GamePulse.Direct); // app: 60 fps
                kflips.Pulse(0, t, GamePulse.IndependentFlip, monitor: 1);
                var raiser = i % 2 == 0 ? 0u : 4u;
                kflips.Pulse(raiser, t, flip, monitor: 1,
                    layer: flip == GamePulse.Flip259 ? 2 : GameStats.NoLayer);
            }
            var kfr = kflips.Report(119 * 8.33);
            Check(kfr.Count == 1 && kfr[0].Frames == 120
                && kfr[0].Fps.HasValue && Math.Abs(kfr[0].Fps.Value - 120) < 1.0
                && !kflips.HasProc(0) && !kflips.HasProc(4),
                "game: pid-0/4 display flips upgrade the rate without a process bucket (" + flip + ")");
        }
        // Two flips 0.3 ms apart are the same VSync instant seen on two
        // planes: merged into one frame. The debounce compares against the
        // newest flip of the bucket, not the queue head (the oldest).
        var merge = new GameStats();
        for (var i = 0; i < 60; i++) merge.Pulse(7, i * 16.67, GamePulse.Direct);
        for (var i = 0; i < 120; i++)
        {
            var t = i * 8.33;
            merge.Pulse(0, t, GamePulse.IndependentFlip, monitor: 1);
            merge.Pulse(0, t, GamePulse.Flip386, monitor: 1);
            if (i % 2 == 0) merge.Pulse(0, t + 0.3, GamePulse.Flip386, monitor: 1); // same instant: merge
        }
        var mr = merge.Report(119 * 8.33);
        Check(mr.Count == 1 && mr[0].Frames == 120
            && mr[0].Fps.HasValue && Math.Abs(mr[0].Fps.Value - 120) < 1.0,
            "game: flips < 0.5 ms apart merge; the debounce uses the newest flip, not the queue head");
        // InputMs under frame generation (pure read-only ETW):
        // 1. No FG (independent flip, Direct ~= Flip): still completes on Flip.
        var noFgFlip = new GameStats();
        for (var i = 0; i < 80; i++)
        {
            var t = i * 12.5;
            noFgFlip.Pulse(10, t, GamePulse.Direct);
            noFgFlip.Pulse(0, t, GamePulse.IndependentFlip, monitor: 1);
            noFgFlip.Pulse(10, t + 4.0, GamePulse.Flip386, monitor: 1);
        }
        noFgFlip.Pulse(10, 1000.0, GamePulse.Input);
        noFgFlip.Pulse(10, 1012.5, GamePulse.Direct);
        noFgFlip.Pulse(0, 1012.5, GamePulse.IndependentFlip, monitor: 1);
        noFgFlip.Pulse(10, 1020.5, GamePulse.Flip386, monitor: 1); // delta 20.5 (not Direct's 12.5)
        var noFgFlipR = noFgFlip.Report(1025.0);
        Check(noFgFlipR.Count == 1 && noFgFlipR[0].InputMs.HasValue
            && Math.Abs(noFgFlipR[0].InputMs.Value - 20.5) < 0.001,
            "game: without FG in independent flip, input still completes on hardware flip");
        // 2. App-side FG (Direct ~80 fps, KrnlPresent / PresentHistory215 ~160 fps):
        //    input completes on Direct, never on the earlier generated pulse;
        //    reported Fps/FrameMs still reflect ~160 fps.
        foreach (var fgStream in new[] { GamePulse.KrnlPresent, GamePulse.PresentHistory215 })
        {
            var appFg = new GameStats();
            for (var i = 0; i < 80; i++)
            {
                var t = i * 12.5;
                appFg.Pulse(11, t, GamePulse.Direct);
                appFg.Pulse(11, t, fgStream);
                appFg.Pulse(11, t + 6.25, fgStream);
            }
            appFg.Pulse(11, 1000.0, GamePulse.Input);
            appFg.Pulse(11, 1006.25, fgStream);             // generated frame: must NOT complete
            appFg.Pulse(11, 1012.5, GamePulse.Direct);     // real frame: delta 12.5
            appFg.Pulse(11, 1012.5, fgStream);
            var appFgR = appFg.Report(1015.0);
            Check(appFgR.Count == 1 && appFgR[0].InputMs.HasValue
                && Math.Abs(appFgR[0].InputMs.Value - 12.5) < 0.001
                && appFgR[0].Fps.HasValue && Math.Abs(appFgR[0].Fps.Value - 160.0) < 3.0
                && appFgR[0].FrameMs.HasValue && Math.Abs(appFgR[0].FrameMs.Value - 6.25) < 0.2,
                "game: app-side FG (" + fgStream + ") completes input on Direct while reporting ~160 fps");
        }
        // 3. Driver/Flip FG (Direct ~80 fps, independent Flip386 / Flip259 ~160 fps):
        //    input completes on Direct, never on the earlier generated flip;
        //    reported Fps/FrameMs still reflect ~160 fps.
        foreach (var flipKind in new[] { GamePulse.Flip386, GamePulse.Flip259 })
        {
            var drvFg = new GameStats();
            for (var i = 0; i < 80; i++)
            {
                var t = i * 12.5;
                drvFg.Pulse(12, t, GamePulse.Direct);
                drvFg.Pulse(0, t, GamePulse.IndependentFlip, monitor: 1);
                drvFg.Pulse(12, t, flipKind, monitor: 1, layer: flipKind == GamePulse.Flip259 ? 0 : GameStats.NoLayer);
                drvFg.Pulse(12, t + 6.25, flipKind, monitor: 1, layer: flipKind == GamePulse.Flip259 ? 0 : GameStats.NoLayer);
            }
            drvFg.Pulse(12, 1000.0, GamePulse.Input);
            drvFg.Pulse(12, 1006.25, flipKind, monitor: 1, layer: flipKind == GamePulse.Flip259 ? 0 : GameStats.NoLayer); // generated flip: must NOT complete
            drvFg.Pulse(12, 1012.5, GamePulse.Direct);     // real frame: delta 12.5
            drvFg.Pulse(12, 1018.75, flipKind, monitor: 1, layer: flipKind == GamePulse.Flip259 ? 0 : GameStats.NoLayer);
            var drvFgR = drvFg.Report(1020.0);
            Check(drvFgR.Count == 1 && drvFgR[0].InputMs.HasValue
                && Math.Abs(drvFgR[0].InputMs.Value - 12.5) < 0.001
                && drvFgR[0].Fps.HasValue && Math.Abs(drvFgR[0].Fps.Value - 160.0) < 3.0
                && drvFgR[0].FrameMs.HasValue && Math.Abs(drvFgR[0].FrameMs.Value - 6.25) < 0.2,
                "game: driver FG (" + flipKind + ") completes input on Direct while reporting ~160 fps");
        }
        // 4. No Direct stream (Blit/Krnl only): input still completes normally.
        foreach (var nonDirect in new[] { GamePulse.Blit, GamePulse.KrnlPresent })
        {
            var nd = new GameStats();
            for (var i = 0; i < 60; i++) nd.Pulse(13, i * 16.67, nonDirect);
            nd.Pulse(13, 1000.0, GamePulse.Input);
            nd.Pulse(13, 1014.0, nonDirect);
            var ndR = nd.Report(1020.0);
            Check(ndR.Count == 1 && ndR[0].InputMs.HasValue
                && Math.Abs(ndR[0].InputMs.Value - 14.0) < 0.001,
                "game: without Direct stream (" + nonDirect + "), input still completes normally");
        }
        // 5. Exiting FG (ratio drops back down) restores hardware Flip completion.
        var exitFg = new GameStats();
        for (var i = 0; i < 80; i++)
        {
            var t = i * 12.5;
            exitFg.Pulse(14, t, GamePulse.Direct);
            exitFg.Pulse(0, t, GamePulse.IndependentFlip, monitor: 1);
            exitFg.Pulse(14, t, GamePulse.Flip386, monitor: 1);
            exitFg.Pulse(14, t + 6.25, GamePulse.Flip386, monitor: 1);
        }
        exitFg.Pulse(14, 1000.0, GamePulse.Input);
        exitFg.Pulse(14, 1006.25, GamePulse.Flip386, monitor: 1);
        exitFg.Pulse(14, 1012.5, GamePulse.Direct);
        var duringFgR = exitFg.Report(1015.0);
        Check(duringFgR.Count == 1 && duringFgR[0].InputMs.HasValue
            && Math.Abs(duringFgR[0].InputMs.Value - 12.5) < 0.001,
            "game: exit-FG test confirms Direct completion while FG is active");
        // Advance > 2 s of native 1:1 frames so both the 1 s FG window and old samples age out.
        for (var i = 0; i < 200; i++)
        {
            var t = 1025.0 + i * 12.5;
            exitFg.Pulse(14, t, GamePulse.Direct);
            exitFg.Pulse(0, t, GamePulse.IndependentFlip, monitor: 1);
            exitFg.Pulse(14, t + 4.0, GamePulse.Flip386, monitor: 1);
        }
        var tEnd = 1025.0 + 200 * 12.5;
        exitFg.Pulse(14, tEnd, GamePulse.Input);
        exitFg.Pulse(14, tEnd + 12.5, GamePulse.Direct);           // must NOT complete
        exitFg.Pulse(0, tEnd + 12.5, GamePulse.IndependentFlip, monitor: 1);
        exitFg.Pulse(14, tEnd + 20.5, GamePulse.Flip386, monitor: 1); // completes: delta 20.5
        var afterFgR = exitFg.Report(tEnd + 25.0);
        Check(afterFgR.Count == 1 && afterFgR[0].InputMs.HasValue
            && Math.Abs(afterFgR[0].InputMs.Value - 20.5) < 0.001,
            "game: after exiting FG, input returns to completing on hardware flip");
        // fob-game wire: invariant numbers, nulls, and the unavailable marker.
        Check(Wire.GameLine(1793612400000, new[] { new GameProc
            { Pid = 1234, Fps = 144.09, Low1 = 112.5, FrameMs = 6.94, InputMs = 19, Frames = 100 } })
            == "{\"ts\":1793612400000,\"status\":\"ok\",\"procs\":[{\"pid\":1234,\"fps\":144.1,\"low1\":112.5,\"frameMs\":6.9,\"inputMs\":19,\"frames\":100}]}",
            "game line format");
        Check(Wire.GameLine(1793612400000, new GameProc[0], "unavailable")
            == "{\"ts\":1793612400000,\"status\":\"unavailable\",\"procs\":[]}",
            "game unavailable line");
        Check(Wire.GameLine(1, new[] { new GameProc { Pid = 1 } }).Contains("\"fps\":null"),
            "game metrics are null until measurable");
        Check(onDisk == text, "fixture " + Path.GetFullPath(fixture) + " is up to date (run with --write)");
        Console.WriteLine(failures == 0 ?  $"PASS: {checks} checks, sensor fixture, MFT request and game stats validation" : $"FAIL: {failures}");
        return failures == 0 ? 0 : 1;
    }

    static int failures;
    static int checks;

    static void Check(bool ok, string what)
    {
        checks++;
        if (!ok)
        {
            failures++;
            Console.WriteLine("FAIL: " + what);
        }
    }
}
