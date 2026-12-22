# StackDock 空载内存测量

[使用指南](../README.md) · [应用架构](ARCHITECTURE.md) · [构建与验证](../CONTRIBUTING.md)

空载指项目列表为空、没有启动托管服务。macOS 记录各进程的物理内存占用（`phys_footprint`），Windows 记录私有工作集（`WorkingSetPrivate`）。两组测试使用不同的系统计数器、构建和设备，只宜在各自平台内比较开窗与后台状态。设置中提到的约 5 MB 来自 Windows 托盘测量，不能用来估算 macOS 占用。

## macOS · Apple Silicon

2026-12-19 在 Apple M4、16 GB 内存、macOS 27.2.1（26B131）上测试 [v0.2.0 发布镜像](https://github.com/Venustar-ZL/StackDock/releases/tag/v0.2.0)。校验 SHA-256 后将应用从镜像复制到临时目录，直接启动包内的 arm64 可执行文件。每轮使用新的数据目录和默认窗口（1140 × 740 点），停留在深色服务台的空项目页。

| 状态 | 第 1 轮 | 第 2 轮 | 第 3 轮 | 中位数 | 每轮进程数 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 正常启动 30 秒后，主窗口可见 | 104.72 MiB | 92.91 MiB | 91.33 MiB | **92.91 MiB** | 4 |
| 同轮关闭窗口，后台驻留约 60 秒 | 38.60 MiB | 36.28 MiB | 36.36 MiB | **36.36 MiB** | 2 |

开窗占用范围为 91.33–104.72 MiB，后台为 36.28–38.60 MiB。三轮开窗时均有 Rust 宿主及 WebKit 的 WebContent、GPU、Networking 进程。关窗后，宿主 PID 不变，WebContent 和 GPU 退出，Networking 仍在运行。后台合计包含该网络进程。

[逐进程原始数据（CSV）](measurements/macos-v0.2.0-arm64.csv) 按轮次记录开窗（`open`）和关窗（`tray`）的字节数。0 表示采样时对应进程已退出。每轮先将进程占用相加再除以 1,048,576，最后对三轮合计取中位数。WebKit 进程按本轮启动时新增的 PID 和相同的责任进程筛选，再与关窗时的 PID 核对。进程数据是依次读取的，系统缓存与后台回收时机可能影响结果。

### macOS 复测步骤

1. 准备[同一版本的发布包](MACOS.md)，确认应用已完全退出。在终端中记录已有的 WebKit 进程，再用独立的空数据目录运行应用。请按实际安装位置调整路径。

   ```bash
   sample_dir="$(mktemp -d)"
   ps -axo pid=,comm= | grep '/com.apple.WebKit\.' > "$sample_dir/before.txt"
   STACKDOCK_DATA_DIR="$sample_dir/data" /Applications/StackDock.app/Contents/MacOS/stackdock &
   app_pid=$!
   echo "$app_pid"
   sleep 30
   ps -axo pid=,comm= | grep '/com.apple.WebKit\.' > "$sample_dir/open.txt"
   diff "$sample_dir/before.txt" "$sample_dir/open.txt"
   footprint -p "$app_pid" --noCategories -f bytes
   ```

2. 用 `footprint -p PID --noCategories -f bytes` 逐一读取本轮新增、确认归属的 WebKit 进程。只取 `phys_footprint`，不取峰值。新窗口通常会创建 WebContent、GPU 和 Networking 进程。它们由系统启动，直接按宿主的子进程过滤可能漏计。避免同时打开其他 WebKit 应用，无法确认归属时单列宿主或重新测量。
3. 按 `⌘W` 关闭窗口，确认应用留在菜单栏。等待 60 秒后，再测同一宿主和本轮仍存活的辅助进程。记录 PID、进程名和字节数。若出现其他新进程，请先确认归属。
4. 完全退出应用，确认本轮 PID 已结束。每次使用新数据目录，独立重复三轮。固定窗口大小、页面和等待时间，按场景分别报告总量中位数与范围。后台直接启动（`--minimized`）没有打开过窗口，应单独测量。

## Windows 11 · x64

2026-12-21 至 22 日在同一台笔记本上测试 `9a0886f` 的 Release 构建：Intel Core i7-14650HX、32 GB 内存、Intel UHD 与 NVIDIA RTX 5060 Laptop 双显卡、2560 × 1600 屏幕 200% 缩放、Windows 11 build 26300、WebView2 Runtime 159.0.4402.72。每轮使用新的 `STACKDOCK_DATA_DIR` 和 WebView2 用户数据目录，项目列表为空，没有托管服务，窗口为默认尺寸并停留在服务台空页面。

关窗驻留托盘时只剩 Rust 宿主，私有工作集约 **5 MiB**。打开主窗口时，启动后 30 秒的中位数为 180.64 MiB，约 2 分钟后稳定在 **135–142 MiB**。其中八成以上来自 WebView2 自身的进程，StackDock 前端所在的渲染进程约 21–25 MiB。即使前端不占内存，开窗时也会超过 100 MiB，约 45 MB 的目标只在托盘状态下达到。

### 窗口状态

每种状态测 3 轮，记录宿主与全部 WebView2 子进程的私有工作集合计。最小化和还原通过 `ShowWindow` 完成；关窗向主窗口发送 `WM_CLOSE`，与点击关闭按钮相同；重新打开是再次启动程序，由单实例机制唤醒原进程的窗口。

| 状态 | 中位数 | 范围 | 进程数 |
| --- | ---: | ---: | ---: |
| 启动后 30 秒 | 180.64 MiB | 153.53–186.66 MiB | 7 |
| 随后最小化 60 秒 | 138.75 MiB | 132.10–149.36 MiB | 7 |
| 还原 30 秒 | 138.46 MiB | 130.30–138.63 MiB | 7 |
| 关闭到托盘 60 秒 | **5.14 MiB** | 5.05–6.49 MiB | 1 |
| 从托盘重新打开 30 秒 | 159.04 MiB | 148.99–159.68 MiB | 7 |

按进程拆分如下，每项取三轮中位数，各项相加不等于上表的合计中位数。

| 进程 | 启动后 30 秒 | 最小化 60 秒 | 托盘 60 秒 |
| --- | ---: | ---: | ---: |
| GPU 进程 | 110.27 MiB | 67.30 MiB | — |
| WebView2 主进程 | 31.60 MiB | 29.62 MiB | — |
| 渲染进程（StackDock 前端） | 25.55 MiB | 24.88 MiB | — |
| 网络服务 | 7.30 MiB | 6.88 MiB | — |
| Rust 宿主 | 5.16 MiB | 5.11 MiB | 5.14 MiB |
| 存储服务 | 2.76 MiB | 2.70 MiB | — |
| 崩溃上报 | 2.48 MiB | 2.21 MiB | — |

GPU 进程最大，波动也最大。启动后约 110 MiB，最小化或运行一段时间后回落到约 65 MiB，之后没有回升。启动后 30 秒的数字主要受它影响，早期单轮采样的 132.22 MiB 也只是落在这段波动中的某一时刻。

### 长时间空闲

另测一轮：主窗口打开 15 分钟，每 30 秒采样；再关窗驻留托盘，每 60 秒采样。

- 开窗第 30 秒为 174.79 MiB，第 61 秒降到 129.08 MiB。前 4 分钟内 GPU 进程两次短暂上升，合计到 157.26 MiB 和 142.70 MiB。
- 约 5 分钟后稳定在 134.55–135.21 MiB，到第 15 分钟没有上升趋势。
- 关窗后只剩宿主，三次采样为 5.15–5.17 MiB。之后测试者从托盘手动退出，没有更长的托盘数据。

### WebView2 启动参数对比

用 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` 附加 Chromium 参数，不改代码，并保留 wry 默认的 `--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection`。三种参数各测 3 轮，在同一会话内连续进行。表中为中位数与范围。

| 附加参数 | 启动后 30 秒 | 启动后 90 秒 | 随后最小化 30 秒 | 还原 30 秒 | 进程数 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 无（当前发布版） | 172.68（150.00–174.77） | 141.68（140.97–147.11） | 141.66（141.04–142.87） | 143.76（142.48–150.77） | 7 |
| `--in-process-gpu` | 101.86（100.27–103.40） | **100.01**（99.33–100.56） | 100.14（99.31–100.73） | 101.34（101.31–103.85） | 6 |
| `--disable-gpu` | 97.16（94.67–100.24） | **95.26**（93.69–95.61） | 96.09（94.10–97.66） | 96.70（95.90–98.44） | 7 |

单位为 MiB。

- `--in-process-gpu` 把 GPU 工作并入 WebView2 主进程，仍使用硬件加速。独立 GPU 进程消失，主进程从约 31 MiB 增至约 56 MiB。稳定后合计减少约 42 MiB（约 29%），启动初期的峰值也随之消失。代价是显卡驱动异常会让整个 WebView2 主进程退出，而不是只重启 GPU 进程。
- `--disable-gpu` 改用软件合成。GPU 进程仍在，但降到约 19 MiB，合计再少约 5 MiB。滚动、动画和高频日志刷新的绘制开销会转到 CPU，200% 缩放下更明显。本轮没有测量 CPU 占用和帧率。
- 本会话中 Rust 宿主约 10 MiB，前一会话约 5 MiB。同一会话内三种参数一致，不影响对比，原因尚未查明。

[逐进程原始数据（CSV）](measurements/windows-9a0886f-x64.csv) 共 533 行，`session` 列区分窗口状态（`states`）、长时间空闲（`idle`）和参数对比（`ab`），`role` 列按命令行中的 `--type` 标注进程类型。字段均为字节数。

### 早期记录

2026-12-14 用早期 Release 构建单轮采样：开窗 30 秒 132.22 MiB，关窗驻留托盘 60 秒 4.51 MiB。另一份仅隐藏窗口的对照构建在托盘 60 秒时仍为 147.00 MiB，WebView2 进程没有退出。因此关窗时销毁窗口、释放 WebView2 的做法保留至今，重新打开时需要重新创建 WebView2。

### Windows 复测步骤

1. 按[构建说明](../CONTRIBUTING.md)生成 Windows x64 发布版，或使用同一版本的便携程序。先从托盘退出所有 StackDock 实例，否则单实例机制会唤醒已有窗口，测到的是那个实例。
2. 在仓库根目录运行[测量脚本](../scripts/measure-memory-windows.ps1)。脚本会自动打开、最小化、还原和关闭窗口，运行期间请不要操作 StackDock。

   ```powershell
   .\scripts\measure-memory-windows.ps1 -Exe .\.release\stackdock.exe -OutCsv .\mem-states.csv -Mode states -Rounds 3
   .\scripts\measure-memory-windows.ps1 -Exe .\.release\stackdock.exe -OutCsv .\mem-idle.csv -Mode idle
   .\scripts\measure-memory-windows.ps1 -Exe .\.release\stackdock.exe -OutCsv .\mem-ab.csv -Mode quick -Variant in-process-gpu -BrowserArgs --in-process-gpu
   ```

3. 每轮使用临时数据目录，结束时结束测试实例的进程树并删除临时目录。比较两个版本时，固定机器、缩放、窗口尺寸和等待时间，每种状态至少测三轮，报告中位数与范围。

脚本使用 `Win32_PerfFormattedData_PerfProc_Process` 计数器，按 `IDProcess` 匹配从宿主 PID 递归找到的子进程，将 `WorkingSetPrivate` 字节数相加后除以 1,048,576 得到 MiB。任务管理器的其他列使用不同口径，数字可能不同。

## 带服务的测量

测量开发负载时，单独列出受管的 Java、Node.js、Python 和构建进程。记录服务数量、日志速率、平均行长、缓冲行数以及当前打开的视图。比较相同服务集合下的前台、托盘和重新打开窗口三个阶段。

例如，20 个服务各保留 3,000 行日志，每行正文平均 300 字节，仅正文约占 17.2 MiB。实际开销还包括日志元数据、内存分配和前端渲染。每服务 4 MiB 的限制仅约束[日志缓冲](../src-tauri/src/process/logs.rs)中的正文。
