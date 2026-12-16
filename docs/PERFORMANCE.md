# Windows 内存测量

[使用指南](../README.md) · [应用架构](ARCHITECTURE.md) · [构建与验证](../CONTRIBUTING.md)

在 Windows 11 的一次空载测试中，关闭窗口并驻留托盘 60 秒后，StackDock 的私有工作集为 **4.51 MiB**。此时只剩 Rust 宿主进程，主窗口对应的 WebView2 进程已经退出。这个数字不代表打开主窗口或运行多个服务时的内存上限。

## 测量结果

测试于 2026 年 12 月 14 日进行，使用 Windows 11 x64、200% 显示缩放和 Release 构建。每个场景均使用空项目，未启动任何托管服务。

| 场景 | Rust 宿主 | WebView2 合计 | 私有工作集合计 | 进程数 |
| --- | ---: | ---: | ---: | ---: |
| 主窗口打开 30 秒 | 4.57 MiB | 127.65 MiB | 132.22 MiB | 7 |
| 同一轮测试中关闭窗口到托盘 60 秒 | 4.51 MiB | 0.00 MiB | 4.51 MiB | 1 |
| 对照组，早期构建仅隐藏窗口 60 秒 | 4.69 MiB | 142.31 MiB | 147.00 MiB | 7 |

对比两种托盘实现，释放窗口后私有工作集减少约 **96.9%**。仅隐藏窗口的对照组来自另一份构建。重新打开托盘窗口时，应用需要重新创建 WebView2。

表中记录的是各场景的单次采样值。WebView2 版本、缩放比例、窗口尺寸、缓存和测量时机都会影响结果。判断版本间是否退化时，应在同一台机器上重复测量。

## 如何复测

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
