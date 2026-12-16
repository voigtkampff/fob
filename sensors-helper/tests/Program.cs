// dotnet run --project tests            -> compare with the fixture (exit 1 on mismatch)
// dotnet run --project tests -- --write -> regenerate the fixture
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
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
        // DXGI/D3D9 present within 2 s suppresses DxgKrnl 184/166 for the pid.
        var dedup = new GameStats();
        dedup.Pulse(7, 1000, GamePulse.Direct);
        dedup.Pulse(7, 1006.94, GamePulse.Direct);
        dedup.Pulse(7, 1003, GamePulse.KrnlFrame); // within 2 s of a Direct pulse: ignored
        dedup.Pulse(7, 1010, GamePulse.KrnlFlip);  // completion reference, not a frame
        Check(dedup.Report(2000)[0].Frames == 2,
            "game: DxgKrnl pulses skipped while DXGI presents, flips are not frames");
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
        // Duplicate pulses closer than 0.25 ms are not frames.
        var dup = new GameStats();
        dup.Pulse(5, 100, GamePulse.Direct);
        dup.Pulse(5, 100.1, GamePulse.Direct);
        dup.Pulse(5, 106.94, GamePulse.Direct);
        Check(dup.Report(200)[0].Frames == 2, "game: sub-0.25 ms duplicate pulses ignored");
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
