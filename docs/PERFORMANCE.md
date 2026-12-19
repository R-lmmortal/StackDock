# StackDock 空载内存测量

[使用指南](../README.md) · [应用架构](ARCHITECTURE.md) · [构建与验证](../CONTRIBUTING.md)

空载指项目列表为空、没有启动托管服务。macOS 记录各进程的物理内存占用（`phys_footprint`），Windows 记录私有工作集（`WorkingSetPrivate`）。两组测试使用不同的系统计数器、构建和设备，只宜在各自平台内比较开窗与后台状态。v0.2.0 设置中提到的约 4.5 MB 来自早期 Windows 测量，不能用来估算 macOS 占用。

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

在 Windows 11 的一次空载测试中，关闭窗口并驻留托盘 60 秒后，StackDock 的私有工作集为 **4.51 MiB**。此时只剩 Rust 宿主进程，主窗口对应的 WebView2 进程已经退出。这个数字不代表打开主窗口或运行多个服务时的内存上限。

### Windows 测量结果

测试于 2026 年 12 月 14 日进行，使用 Windows 11 x64、200% 显示缩放和 Release 构建。每个场景均使用空项目，未启动任何托管服务。

| 场景 | Rust 宿主 | WebView2 合计 | 私有工作集合计 | 进程数 |
| --- | ---: | ---: | ---: | ---: |
| 主窗口打开 30 秒 | 4.57 MiB | 127.65 MiB | 132.22 MiB | 7 |
| 同一轮测试中关闭窗口到托盘 60 秒 | 4.51 MiB | 0.00 MiB | 4.51 MiB | 1 |
| 对照组，早期构建仅隐藏窗口 60 秒 | 4.69 MiB | 142.31 MiB | 147.00 MiB | 7 |

对比两种托盘实现，释放窗口后私有工作集减少约 **96.9%**。仅隐藏窗口的对照组来自另一份构建。重新打开托盘窗口时，应用需要重新创建 WebView2。

表中记录的是各场景的单次采样值。WebView2 版本、缩放比例、窗口尺寸、缓存和测量时机都会影响结果。判断版本间是否退化时，应在同一台机器上重复测量。

### Windows 复测步骤

1. 使用 Windows x64 发布版。按[构建说明](../CONTRIBUTING.md)生成 `.release\stackdock.exe`，或使用同一版本的便携程序。先确认没有其他 StackDock 实例在运行，避免单实例机制唤醒已有窗口。
2. 在新的 PowerShell 会话里用独立目录启动。以下设置只影响本次会话和它创建的子进程。

   ```powershell
   $sample = Join-Path $env:TEMP ("StackDock-sample-" + [guid]::NewGuid())
   $env:STACKDOCK_DATA_DIR = Join-Path $sample "data"
   $env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $sample "webview"
   $app = Start-Process -FilePath .\.release\stackdock.exe -PassThru
   $app.Id
   ```

3. 保持项目列表为空，主窗口打开 30 秒后采样。以输出的 PID 为根，记录宿主及其 WebView2 子进程。不要把浏览器或其他应用的 WebView2 进程计入。
4. 确认设置中已开启关闭到托盘，点击窗口关闭按钮，等待 60 秒后再次采样。核对宿主 PID 是否相同，记录 WebView2 剩余进程数。
5. 从托盘完全退出，确认测试进程已经结束。比较两个版本时，固定窗口尺寸、缩放和等待时间，分别重复至少三次，并报告中位数及范围。

采样使用 Windows 的 `Win32_PerfFormattedData_PerfProc_Process` 计数器，按 `IDProcess` 匹配 PID。将各进程的 `WorkingSetPrivate` 字节数相加后除以 1,048,576，得到 MiB。任务管理器中使用其他统计口径的列可能给出不同数字。

## 带服务的测量

测量开发负载时，单独列出受管的 Java、Node.js、Python 和构建进程。记录服务数量、日志速率、平均行长、缓冲行数以及当前打开的视图。比较相同服务集合下的前台、托盘和重新打开窗口三个阶段。

例如，20 个服务各保留 3,000 行日志，每行正文平均 300 字节，仅正文约占 17.2 MiB。实际开销还包括日志元数据、内存分配和前端渲染。每服务 4 MiB 的限制仅约束[日志缓冲](../src-tauri/src/process/logs.rs)中的正文。
