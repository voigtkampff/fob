[English](README.md) | 中文

# Fob

Fob 是面向 Windows 10 和 11（x64）的性能监视器。它是 Abdenasser 的
[NeoHtop](https://github.com/Abdenasser/neohtop) 的分支（MIT，见
[LICENSE](LICENSE)）。Fob 在 NeoHtop 的进程监视器之上，增加了带详情抽屉的总览
仪表盘、托盘迷你窗口、桌面状态栏、硬盘空间分布图，以及可选的传感器助手。

Fob 此前名为 winperf。Rust crate 和部分内部名称仍使用 `winperf`。
随包发布的程序都叫 Fob：`fob.exe`、`fob-sensors.exe` 和 `fob-mft.exe`。

压缩包在[最新发布页](https://github.com/voigtkampff/fob/releases/latest)。
在该页选择 Windows 压缩包。要从源码构建，见
[构建 Windows 压缩包](#构建-windows-压缩包)。

<picture>
  <source
    media="(prefers-color-scheme: dark)"
    srcset="docs/screenshots/aurora/dashboard-aurora.webp"
  />
  <source
    media="(prefers-color-scheme: light)"
    srcset="docs/screenshots/aurora/dashboard-frost.webp"
  />
  <img
    alt="Fob Aurora 与 Frost 主题仪表盘"
    src="docs/screenshots/aurora/dashboard-aurora.webp"
  />
</picture>

## Fob 显示什么

主窗口有三个标签页：**仪表盘**、**进程**和**空间分布**。

- **6 套 Aurora 主题与无边框玻璃窗。** 内置 **Aurora**、**Lagoon**、
  **Ember**、**Frost**、**Sand** 以及不透明终端风 **TauCeti** 共 6 套主题，
  并内置离线字体（**Inter**、**Manrope**、**JetBrains Mono**）。主窗、设置窗与
  关于窗统一采用无边框圆角玻璃壳；5 套玻璃主题支持实时调节窗口背景模糊度
  （`mainBlur`），TauCeti 保持不透明表面。
- **总览仪表盘与 9 个详情抽屉。** 总览展示 CPU、GPU、内存、网络、温度与风扇、
  系统盘空间以及高占用进程。点击任意资源即可打开统一样式的详情抽屉（支持前进
  /后退导航），覆盖 9 类视图：CPU、GPU、内存、存储、网络、温度与风扇、系统、
  硬盘健康（多硬盘 S.M.A.R.T. 健康玻璃卡片）与进程详情。
- **CPU 核心分组。** 在混合架构 CPU 上，CPU 视图按 Windows 为每个核心报告的
  效率等级，把占用拆分为性能核与能效核。Intel CPU 显示 P 核和 E 核；AMD 及
  其他厂商显示性能核和能效核。每组取组内线程的平均占用，因此单组不会超过
  100%。
- **GPU 占用。** Fob 按适配器读取 Windows PDH 计数器
  `\GPU Engine(*)\Utilization Percentage`，并像任务管理器一样显示最忙的引擎。
  NVIDIA 显卡同时通过 NVML 读取，并在界面中一并显示专用/共享显存容量读数。
- **进程。** 支持列表视图与按应用分组的**应用**视图，提供**硬盘读取**、
  **硬盘写入**、**GPU %** 列，以及可选的**专用 GPU 内存**和**共享 GPU 内存**
  列。「—」表示当前无读数，绝不代表 `0`。表格采用固定等宽指标进度条，低窗口
  不透明度下固定表头与操作列同步半透磨砂；支持右键快捷操作菜单，并在进程详情
  中按需读取环境变量。各列来源与限制见
  [docs/process-disk-gpu.md](docs/process-disk-gpu.md)。
- **空间分布。** 用 6 色矩形树图、动态下钻用量条和右侧文件夹列表显示硬盘空间
  占用。选择硬盘后点击**扫描**；点击文件夹可下钻进入，右键项目可选择**在资源
  管理器中显示**，按 `Alt+Left` / `Alt+Right` 前进后退。仅在你主动点击**扫描**
  时 Fob 才会扫描硬盘。

<table>
  <tr>
    <td align="center" width="50%">
      <img
        src="docs/screenshots/aurora/processes-lagoon.webp"
        alt="Lagoon 主题下的进程页"
      />
      <br />
      <sub>进程页（Lagoon）</sub>
    </td>
    <td align="center" width="50%">
      <img
        src="docs/screenshots/aurora/space-ember.webp"
        alt="Ember 主题下的空间分布页"
      />
      <br />
      <sub>空间分布页（Ember）</sub>
    </td>
  </tr>
</table>

- **托盘迷你窗口。** 左键单击托盘图标打开宽 360 px 的面板，显示系统资源卡片与
  进程排行。失去焦点或按下 `Esc` 时自动收起，钉住后保持显示。拖动标题栏可移动
  位置，双击标题栏可回到托盘旁。所有主题（含 TauCeti）均支持独立调节迷你窗口
  玻璃通透度（`miniBlur`），并在低不透明度下保持文字清晰。
- **桌面状态栏。** 始终置顶且鼠标点击穿透的读数条，默认关闭。鼠标指针移入其区域
  时状态栏淡出消隐、移出后恢复，按住 `Ctrl` 拖动或游戏在前台时保持显示。按住 `Ctrl` 可拖动
  并在屏幕上下边缘附近自动吸附；具备兼容多显示器与多桌面的智能左/中/右三区锚定
  对齐，开关指标或调整高度时不会发生偏移。内置**日常**、**精简**、**游戏**三套
  预设，各自独立保存显示指标、排列顺序、迷你曲线、样式密度、高度、外观主题、
  不透明度及屏幕位置。可选的只读 Windows ETW **游戏**区块可显示前台游戏的 FPS、
  1% Low 帧、帧延迟与操作延迟（支持把帧生成计入读数），从不挂钩或注入游戏。

<table>
  <tr>
    <td align="center" width="32%">
      <img
        src="docs/screenshots/aurora/mini-aurora.webp"
        alt="Aurora 主题下的托盘迷你窗口"
        width="250"
      />
      <br />
      <sub>托盘迷你窗口（Aurora）</sub>
    </td>
    <td align="center" width="68%">
      <img
        src="docs/screenshots/aurora/overlay-aurora.webp"
        alt="桌面状态栏三预设：日常、精简与游戏"
        width="540"
      />
      <br />
      <sub>桌面状态栏三预设：日常 / 精简 / 游戏</sub>
    </td>
  </tr>
</table>

- **全局快捷键。** 可为迷你窗口、状态栏和主窗口分别设置显示或隐藏快捷键。三项
  默认均未设置，且每项都需包含 `Ctrl`、`Alt` 或 `Win`。
- **中文和英文。** Fob 默认跟随 Windows 显示语言，也可在设置、标题栏或托盘菜单
  中切换。
- **无遥测。** 已移除 NeoHtop 的用量上报。Fob 不会向本机以外发送任何系统信息。

<table>
  <tr>
    <td align="center" width="44%">
      <img
        src="docs/screenshots/aurora/themes.webp"
        alt="6 套 Aurora 主题总览：Aurora、Lagoon、Ember、Frost、Sand 与 TauCeti"
        width="360"
      />
      <br />
      <sub>6 套主题：Aurora、Lagoon、Ember、Frost、Sand、TauCeti</sub>
    </td>
    <td align="center" width="56%">
      <img
        src="docs/screenshots/aurora/dashboard-tauceti.webp"
        alt="TauCeti 不透明终端风仪表盘"
        width="500"
      />
      <br />
      <sub>仪表盘（TauCeti）</sub>
    </td>
  </tr>
</table>

尚未实现：电池、健康评分和网速测试。

## 运行 Fob

Fob 是一个便携文件夹，没有安装程序。

1. 从[最新发布页](https://github.com/voigtkampff/fob/releases/latest)下载并解压
   Windows 压缩包。
2. 将 `sensors` 和 `PawnIO` 文件夹保留在 `fob.exe` 旁边。
3. 运行 `fob.exe`。

默认情况下，Fob 在托盘中启动。关闭主窗口后，Fob 仍在托盘中运行。要退出，请使用
托盘菜单或标题栏菜单中的**退出**。`Ctrl+,` 打开设置。

`fob.exe` 使用 Windows 10 和 11 自带的 WebView2 运行时，以普通用户权限运行。

## 启用温度、风扇和各应用网速读数

没有传感器助手时，只有 NVIDIA 显卡会报告温度和风扇转速。可选的只读传感器助手会
在不提升 Fob 权限的情况下，增加 CPU 和主板传感器、各应用网速、游戏 ETW 指标以及
**空间分布**的 MFT 扫描。

要安装它，请在**温度与风扇**卡片上点击**启用完整温度检测**，或打开**设置 › 常规
› 传感器助手**并点击**安装**。Fob 会先列出步骤。在你按下**继续**并批准一次
Windows 权限（UAC）提示之前，Fob 不会安装任何东西。随后 Fob 会执行以下操作：

1. 安装 PawnIO 驱动（v2.2.0，由 namazso 签名），仅在尚未安装时才会安装。PawnIO
   会打开自己的安装窗口。
2. 把助手复制到 `C:\Program Files\Fob\sensors`。复制前，Fob 会用编译进 `fob.exe`
   的 SHA-256 哈希校验每个文件。
3. 通过任务计划程序 API 创建计划任务 `fob-sensors`。该任务会立即以管理员身份
   启动助手，并在你每次登录时自动启动，不再询问。

`fob.exe` 本身仍以普通权限运行。助手通过命名管道 `\\.\pipe\fob-sensors` 提供
传感器读数。它用 LibreHardwareMonitorLib 0.9.6 读取温度和风扇转速，从不改变
风扇转速。

**设置 › 常规 › 传感器助手**会显示已安装版本和随附版本，并提供**安装**、
**更新**、**修复**或**刷新状态**。**刷新状态**不会请求权限。要移除助手，选择
**停用…**。它会在一次权限提示后停止并移除助手。PawnIO 驱动会留在系统中；如果
没有其他程序需要它，可在 Windows 设置中卸载。

> **隐私说明。** 助手运行期间，同一 Windows 用户会话中的程序可以查询整块固定
> NTFS 硬盘的文件名、大小和文件夹结构，包括你无权打开的文件夹。助手不返回文件
> 内容，也不写入文件。

### 空间分布如何扫描硬盘

1. 如果助手已安装且为当前版本，助手读取 NTFS 主文件表（MFT）。扫描不会请求
   权限。
2. 如果助手缺失、过旧或不兼容，在 Windows 允许时，Fob 直接读取 MFT。
3. 否则 Fob 遍历文件夹。

结果会标明所用方法，例如 **MFT 助手扫描** 或 **文件夹扫描**。详情见
[docs/mft-helper.md](docs/mft-helper.md)。

## 设置

Fob 会自动把设置保存到应用配置文件夹中的 `settings.json`（Tauri 应用标识符
`com.hcb.fob`）。默认值来自
[src/lib/definitions/default-config.json](src/lib/definitions/default-config.json)。
可在设置窗口中修改。以下 `behavior` 默认值是最常调整的项目：

| 键                                          | 默认值                         | 含义                                               |
| ------------------------------------------- | ------------------------------ | -------------------------------------------------- |
| `refreshRate`                               | `3000`                         | 刷新间隔，单位毫秒，适用于主窗口和迷你窗口         |
| `language`                                  | `"auto"`                       | `auto` 跟随 Windows                                |
| `startInTray`                               | `true`                         | 仅以托盘图标启动                                   |
| `keepRunning`                               | `true`                         | 关闭主窗口后仍在托盘中运行                         |
| `launchAtLogin`                             | `false`                        | 登录 Windows 时打开 Fob                            |
| `mainBlur`                                  | `50`                           | 主窗口背景模糊度百分比（作用于玻璃主题）           |
| `miniBlur`                                  | `50`                           | 迷你窗口玻璃通透度百分比（全主题可调，含 TauCeti） |
| `overlayEnabled`                            | `false`                        | 显示状态栏                                         |
| `overlayPreset`                             | `"daily"`                      | 当前状态栏预设：`daily`、`compact` 或 `gaming`     |
| `overlayHeight`                             | `44`                           | 状态栏高度（px，`28`–`56`，按预设分别保存）        |
| `overlayOpacity`                            | `60`                           | 状态栏不透明度百分比（`10`–`100`，按预设分别保存） |
| `overlayDock`                               | `"top"`                        | 状态栏位置：`top`、`bottom` 或 `free`              |
| `overlayTheme`                              | `""`                           | 状态栏外观主题；空字符串表示跟随主界面             |
| `overlayBlocks`                             | `["cpu", "gpu", "ram", "net"]` | 默认日常预设启用的状态栏区块                       |
| `miniHotkey`, `overlayHotkey`, `mainHotkey` | `""`                           | 全局快捷键，未设置                                 |

三套状态栏预设（`daily`、`compact`、`gaming`）分别在 `overlayPresets` 中独立
保存各自的 `metrics`、`blocks`、`order`、`fieldOrder`、`charts`、`density`、
`height`、`opacity`、`dock`、`position` 和 `theme`。可选区块覆盖 `cpu`
（`cpu`、`cpuPower`、`cpuTemp`、`cpuVoltage`、`cpuClock`）、`gpu`（`gpu`、
`power`、`gpuTemp`）、`ram`、`vram`、`disk`、`net` 以及 `game`（`gameFps`、
`gameLow1`、`gameFrameTime`、`gameInputLatency`）。

## 构建 Windows 压缩包

Fob 在 Linux 上用 `cargo xwin` 交叉编译到 Windows。构建过程不生成安装程序，只
生成一个独立的 exe。VC 运行时和 WebView2Loader 是静态链接的（`.cargo/config.toml`
设置了 `STATIC_VCRUNTIME`）。

### 环境要求

- Node.js 22（`.nvmrc`）和 npm。
- Rust 1.88 或更新（`src-tauri/Cargo.toml` 中的 `rust-version`），以及
  `cargo-xwin` 和 `x86_64-pc-windows-msvc` 目标。
- [llvm-mingw](https://github.com/mstorsjo/llvm-mingw)，用于 `llvm-rc`。没有
  `llvm-rc` 时，构建出的 `fob.exe` 没有清单、图标和版本资源，Windows 会拒绝启动
  它。
- .NET 8 SDK，用于构建传感器助手。
- 带 `pefile` 的 Python 3（`pip install pefile`）。
- `curl`，用于一次性下载固定版本的 PawnIO 安装程序。

### 构建完整压缩包

```bash
LLVM_MINGW=/path/to/llvm-mingw DOTNET=/path/to/dotnet scripts/package-windows.sh
```

`LLVM_MINGW` 的默认值是
`/workspace/tools/llvm-mingw-20261020-ucrt-ubuntu-22.04-x86_64`。`DOTNET` 的
默认值是 `PATH` 上的 `dotnet`，然后是 `/workspace/tools/dotnet/dotnet`。

脚本会执行以下操作：

1. 用 `sensors-helper/build.sh` 构建传感器助手。该脚本会运行助手的线格式测试，
   构建 `fob-mft.exe` 和 `fob-sensors.exe`，下载并校验 `PawnIO_setup.exe`，并
   写入嵌入 `fob.exe` 的哈希清单。
2. 用 `npm run build` 构建前端。
3. 用 `cargo xwin build` 构建 exe。
4. 检查每个 exe 的清单、版本资源和图标。
5. 写出 `dist/fob-v<version>-x86_64-windows.zip` 和
   `dist/fob-v<version>-SHA256SUMS.txt`。

压缩包里是一个文件夹，包含 `fob.exe`、`sensors/`、`PawnIO/`、`licenses/`、
`LICENSE.txt`、`README.txt` 和 `SHA256SUMS.txt`。

### 只构建 exe

```bash
npm ci && npm run build    # frontend -> build/, embedded into the exe
cd src-tauri && cargo xwin build --target x86_64-pc-windows-msvc --release
# -> src-tauri/target/x86_64-pc-windows-msvc/release/winperf.exe (shipped as fob.exe)
```

请先把 `llvm-rc` 加入 `PATH`。

### 运行测试

| 命令                                                              | 覆盖范围                                                   |
| ----------------------------------------------------------------- | ---------------------------------------------------------- |
| `npm run check`                                                   | Svelte 和类型检查                                          |
| `npm run test:release`                                            | `node --test scripts/*.test.mjs` 和 metrics 测试           |
| `npm run release:check`                                           | 校验各清单文件中的版本号一致性                             |
| `for t in tests/*.mjs; do node "$t" \|\| exit; done`              | 前端脚本：仪表盘、i18n、文案、状态栏、矩形树图等           |
| `cd src-tauri && cargo test`                                      | Rust 后端。在 Linux 上需要 webkit2gtk-4.1 和 gtk3 开发包。 |
| `cargo test --manifest-path tools/monitoring-harness/Cargo.toml`  | 监控模块，不需要 GTK 和 WebKit 开发包                      |
| `cargo test --manifest-path sensors-helper/mft-worker/Cargo.toml` | MFT worker                                                 |
| `npm run format:check`                                            | Prettier 和 `cargo fmt`                                    |
| `npm run verify:ui`                                               | Windows UI Automation 界面冒烟检查                         |
| `npm run lint:rust`                                               | `cargo clippy -- -D warnings`，与 CI 一致                  |

`npm run lint:rust` 需要先运行 `npm run build`：即使只做 clippy 检查，
`generate_context!` 也会读取 `build/`。

`sensors-helper/build.sh` 也会运行助手的 C# 线格式测试。

## 已知限制

- Microsoft Defender 曾在传感器安装过程中把 winperf 0.4.0 标记为
  `Behavior:Win32/Execution.A!ml`。Fob 0.5.0 及之后改了安装步骤，但 exe 仍未
  签名，仍会提升一次权限并注册登录任务。见
  [docs-fob/defender-false-positive.md](docs-fob/defender-false-positive.md)。
- 各进程的**硬盘读取**和**硬盘写入**来自 `GetProcessIoCounters`。它们计入每一
  次读写调用，包括缓存读取，因此可能超过物理硬盘的实际读写量。

## 更多文档

- [CHANGELOG.md](CHANGELOG.md)：Fob 版本说明（截至 v0.9.0），以及它所基于的
  NeoHtop 1.3.0 说明。
- [docs/process-disk-gpu.md](docs/process-disk-gpu.md)：各进程的硬盘和 GPU 列。
- [docs/helper-settings.md](docs/helper-settings.md)：设置中的助手控件。
- [docs/mft-helper.md](docs/mft-helper.md)：通过助手的 MFT 扫描，以及安全边界。
- [tools/fob-perf/README.md](tools/fob-perf/README.md)：在 Windows 上采样 Fob 的
  CPU 和内存占用的只读工具（中文）。
- [.github/DEVELOPMENT.md](.github/DEVELOPMENT.md)：NeoHtop 的开发和发布指南。
  其中的发布步骤描述的是 NeoHtop 的多平台工作流，不是 Fob 的打包流程。

## 致谢与许可

Fob 基于 Abdenasser 的 [NeoHtop](https://github.com/Abdenasser/neohtop)，以
MIT License 发布。见 [LICENSE](LICENSE)。

传感器助手捆绑了采用各自许可的第三方组件：LibreHardwareMonitorLib（MPL-2.0）、
PawnIO（GPL-2.0）、HidSharp 和 ntfs-reader。它们的许可文本在
[sensors-helper/licenses/](sensors-helper/licenses/)。内置离线字体 Inter、
Manrope 与 JetBrains Mono 的许可文本在
[static/fonts/LICENSES/](static/fonts/LICENSES/)。其他第三方许可文本在
[licenses/](licenses/)。
