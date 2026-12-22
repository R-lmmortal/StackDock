# 版本记录 · Changelog

## 0.5.0 · 未发布

- 整组启动时，每个服务显示排队中、构建中、等待端口或已就绪及耗时，项目标题显示就绪数量。配置了预期端口的服务在端口监听后才算就绪。
- 服务构建失败、启动失败或异常退出时，提示会写明服务名称并一直保留。点「查看日志」或点列表中的失败服务，直接跳到最可能的出错行。
- 日志成为服务页的第一个标签。启动或重启正在查看的服务会自动切到日志，启动其他服务不切换视图。新增「上一个错误」「下一个错误」按钮，较早的日志因超出上限被清理时会提示。
- 访问地址、运行时长和内存在服务名称下方始终可见。
- 「运行总览」只回答现在有没有问题，列出异常服务、端口冲突、资源占用排名和活动记录，不再重复整份服务列表和资源趋势图。单个服务的趋势在「监控」页查看。
- `Ctrl+K` 可以查找启动集合，用 `Ctrl+Enter` 启动或停止，用 `Shift+Enter` 重启。服务列表支持方向键。
- 主题新增「跟随系统」。设置修改后立即生效，不再需要保存。
- 移除服务和停止全部需要再点一次确认。部分服务运行时，项目可以「启动其余」或停止整组。
- 收起导航的按钮移到顶栏最左侧，快捷键 `Ctrl+B`。项目折叠状态、列表宽度和日志换行设置在重启后保留。
- Python、Node.js 和 Go 可以按项目设置默认版本，也可以为单个服务指定。未指定时使用全局默认。Python 服务未指定时仍优先使用项目自带的 `.venv`。
- 自动探测读取 conda 的环境记录、`.condarc` 中的 `envs_dirs` 和各安装的 `envs` 目录，列出全部环境并以环境名区分。
- 没有配置端口的 Python 脚本和自定义命令，启动后立即显示「运行中」，不再因为没有输出而停在「启动中」（[#3](https://github.com/Venustar-ZL/StackDock/pull/3)，感谢 @R-lmmortal）。
- 日志可以单独选择深色、浅色或跟随系统的主题，隐藏接收时间，或保留脚本原有样式。没有颜色的警告和错误以琥珀色和红色显示（基于 [#4](https://github.com/Venustar-ZL/StackDock/pull/4)，感谢 @R-lmmortal）。
- 日志级别能识别 Loguru 的 `WARNING`、Python 和 Java 的异常行，以及 `[错误]`、`[警告]` 等中文标记。
- macOS 可以在系统设置中开启本机 MCP，让 AI 客户端查看项目、服务状态和日志。启动、停止和重启需要另外授权。默认关闭，不监听网络端口，也不能新增服务或修改启动命令（基于 [#5](https://github.com/Venustar-ZL/StackDock/pull/5)，感谢 @R-lmmortal）。
- 使用 conda 环境启动服务时，会设置 `CONDA_PREFIX`、`CONDA_DEFAULT_ENV` 和完整 `PATH`，加入 `conda env config vars` 保存的变量，并运行环境的 `activate.d` 脚本。
- 导入项目时识别 `environment.yml`，自动选中同名的已登记环境，未登记时给出提示。
- 所选 Python 环境中没有解释器时，服务不会启动，并提示重新选择。
- 配置包保存所选工具链的类型、名称和版本。导入时 conda 环境按名称匹配，不会换成版本相同的其他环境。

限制：conda 的 `activate.d` 脚本在服务环境变量之后运行，可能覆盖同名变量。

### English

- During a group launch, each service shows whether it is queued, building, waiting for its port or ready, and how long it took. The project title counts the ready services. A service with an expected port counts as ready only once that port is open.
- When a service fails to build, fails to start or crashes, a message names it and stays until closed. "View log", or a click on the failed service, jumps to the most likely cause.
- Logs are now the first tab of a service. Starting or restarting the open service switches to its log; starting another one leaves the view alone. New buttons step to the previous and next error, and a note appears when older lines were dropped to stay within the limit.
- The address, uptime and memory of a service are always visible below its name.
- Overview now only answers whether anything is wrong: failed services, port conflicts, resource usage ranking and activity. The full service list and trend charts are gone from it. Trends of a single service are on its Monitor tab.
- `Ctrl+K` also finds launch sets. `Ctrl+Enter` starts or stops, `Shift+Enter` restarts. Arrow keys move through the service list.
- Added a "System" theme. Settings apply at once, without a save button.
- Removing a service and stopping everything ask for a second click. A partly running project can start the rest or stop as a whole.
- The button that collapses the navigation moved to the far left of the top bar, with `Ctrl+B` as its shortcut. Collapsed projects, list width and log wrapping are remembered.
- Python, Node.js and Go can be set per project and chosen for a single service; otherwise the global default applies. A Python service without a choice still prefers the project's own `.venv`.
- Detection reads conda's list of environments, `envs_dirs` from `.condarc` and the `envs` directory of each installation, and labels every environment with its name.
- Python scripts and custom commands without a port show as running once launched, instead of staying at "starting" until they print something ([#3](https://github.com/Venustar-ZL/StackDock/pull/3), thanks to @R-lmmortal).
- Logs have their own dark, light or system theme, can hide the receive time and can keep a script's own styling. Warnings and errors without colors appear in amber and red (based on [#4](https://github.com/Venustar-ZL/StackDock/pull/4), thanks to @R-lmmortal).
- Log levels recognize Loguru's `WARNING`, Python and Java exception lines, and Chinese markers such as `[错误]` and `[警告]`.
- On macOS, local MCP can be turned on in Settings so that AI clients can view projects, service status and logs. Starting, stopping and restarting need a separate permission. It is off by default, opens no network port, and cannot add services or edit commands (based on [#5](https://github.com/Venustar-ZL/StackDock/pull/5), thanks to @R-lmmortal).
- Services in a conda environment start with `CONDA_PREFIX`, `CONDA_DEFAULT_ENV`, the full `PATH` and the variables saved by `conda env config vars`, after the environment's `activate.d` scripts have run.
- Importing a project reads `environment.yml` and preselects the registered environment of that name, or says that it is not registered.
- A service does not start when the chosen Python environment has no interpreter, and the message asks for another choice.
- Project bundles store the kind, name and version of the chosen toolchains. Conda environments are matched by name on import, never replaced by another one with the same Python version.

Limitation: conda `activate.d` scripts run after the service's own variables are set and can override them.

## 0.4.0 · 2026-12-22

- 新增 Go 服务类型。扫描 `go.mod` 和 `go.work` 时为每个 `package main` 生成启动项，识别常见框架与端口。迁移、代码生成等一次性命令会列出，但默认不勾选。
- 自动探测本机 Go 工具链，支持编译检查、下载依赖和编译到 `bin/`。源码或依赖变更后提示重启。
- 自动探测会列出 vfox 安装的全部 JDK、Node.js、Python、Go、Maven 和 Gradle 版本，不再只有当前启用的一个。Windows 上新增 fnm、Volta、mise、jabba 和 nvm-windows 自定义目录。uv 安装的 Python 支持 `UV_PYTHON_INSTALL_DIR` 自定义目录。
- `JAVA_HOME` 指向版本管理器的“当前版本”链接时，保存该版本的实际目录，之后切换版本不会改变已保存的工具链。
- 显示项目和服务所在的 Git 分支。运行中的服务显示启动时的分支，目录随后切换分支时会标出。启动日志也会记录分支。
- 结构化日志（`level=info`、`"level":"info"`）按自身级别显示，不再因写入 `stderr` 而归为警告。
- macOS 上优先保存 Homebrew 的稳定路径，升级小版本后已保存的 Go、Node.js 和 JDK 仍然有效。
- 新增 Intel Mac 安装镜像 `StackDock_0.4.0_x64.dmg`。自动探测也会查找 Intel 版 Homebrew 安装的 Miniforge 和 Miniconda。
- 工具链页面的表格不再横向裁切，填写示例随工具链类型和操作系统变化。

### 升级与限制

从 v0.3.0 升级前，请完全退出应用并备份数据目录。备份可能含敏感配置，请妥善保管。

本版本面向 Windows x64、Apple Silicon Mac 和 Intel Mac。Intel 版在 GitHub 的 macOS 26 Intel 机器上完成自动化测试，尚未在 Intel Mac 上人工检查界面。Windows 程序未签名。macOS 使用 ad hoc 签名，未经 Apple 公证，首次启动可能受 Gatekeeper 限制。

### English

- Added Go services. Scanning `go.mod` and `go.work` offers a launch command for each `package main` and detects common frameworks and ports. One-off commands such as migrations and code generators are listed but not preselected.
- Go toolchains are detected automatically. Build actions check compilation, download modules or compile to `bin/`. StackDock suggests a restart when sources or dependencies change.
- Auto-detection lists every JDK, Node.js, Python, Go, Maven and Gradle version installed by vfox instead of only the active one. On Windows it also covers fnm, Volta, mise, jabba and custom nvm-windows directories. Python versions installed by uv are found in a custom `UV_PYTHON_INSTALL_DIR` too.
- When `JAVA_HOME` names a version manager's "active version" link, StackDock saves the version's own directory, so switching versions later does not change the saved toolchain.
- Projects and services show their Git branch. A running service keeps the branch it was started from and flags a later switch in its directory. The launch log records the branch too.
- Structured logs (`level=info`, `"level":"info"`) keep their own level instead of showing as warnings because they were written to `stderr`.
- On macOS, StackDock saves the stable Homebrew path, so saved Go, Node.js and JDK entries survive minor upgrades.
- Added a disk image for Intel Macs, `StackDock_0.4.0_x64.dmg`. Auto-detection also finds Miniforge and Miniconda installed by Homebrew on Intel.
- The Toolchains table no longer clips horizontally, and input examples follow the toolchain type and operating system.

#### Upgrading and platform limitations

Before upgrading from v0.3.0, quit StackDock completely and back up the data directory. Protect the backup as it may contain sensitive settings.

This release targets Windows x64, Apple Silicon Macs and Intel Macs. The Intel build passes automated tests on GitHub macOS 26 Intel machines, but its interface has not been checked by hand on an Intel Mac. Windows builds are unsigned. The macOS build uses ad hoc signing without Apple notarization. Gatekeeper may block the first launch.

## 0.3.0 · 2026-12-20

### 启动与排错

- 在「项目编排 → 启动预检」预览项目或启动集合的启动顺序、依赖和就绪条件。手动运行预检可排查目录、工具链、凭据、端口占用与重复端口。
- 批量启动时显示当前阶段和等待原因。服务异常退出后，可在详情中查看本地诊断建议并定位相关日志。
- 在「运行总览」查看最近检查失败的服务，在「监控」页回看最近 60 次检查、成功率和成功请求的平均延迟。
- 在设置中按需启用本机 HTTP 或 TCP 健康检查和后台系统通知。两项默认关闭。也可手动查询 GitHub 正式版、查看说明并打开发布页。

### 稳定性与数据保护

- 服务自动重试后，重新等待本次运行的就绪信号。依赖在就绪前自行退出时，即使退出码为 0，也会报告启动失败并中止后续阶段。手动停止仍按取消处理。
- 改进 Windows 和 macOS 的进程树清理、并发停止与 PID 校验，减少重复失败提示。改进启动参数转义、工具链路径处理和 Python 虚拟环境识别。
- 导出配置包时，继续检查含 `{{secret:KEY}}` 引用的连接串中是否还有明文密码或令牌。保存凭据元数据失败时，在实际写入的凭据库执行回滚。回滚失败时提示用户核对凭据。
- 改进 SQLite 写入冲突处理。检测到数据库损坏时，隔离原库并新建数据库，活动记录中保留备份文件名。
- 修复符号链接循环、重复扫描、多字节路径导出和超长 GBK 日志截断问题。减少端口扫描对日志读取的影响，修复界面刷新覆盖较新状态的问题。

### 升级与限制

从 v0.2.0 升级前，请完全退出应用并备份数据目录。备份可能含敏感配置，请妥善保管。分享配置包前仍需检查自定义变量和命令中的敏感信息。

本版本面向 Windows x64 和 Apple Silicon Mac。Windows 程序未签名。macOS 使用 ad hoc 签名，未经 Apple 公证，首次启动可能受 Gatekeeper 限制。

### English

#### Startup and diagnostics

- Preview stages, dependencies and readiness checks for a project or launch set. Run Preflight to find missing directories, tools or credentials and detect occupied or duplicate ports.
- Follow batch startup progress and see why a stage is waiting. After a crash, review local diagnostics and jump to the relevant log line.
- Overview highlights services whose latest health check failed. Monitor shows the last 60 checks, their success rate and mean latency for successful checks.
- Enable recurring local HTTP or TCP checks and background notifications independently in Settings. Both default to off. Check GitHub for stable updates on demand, read the notes and open the release page.

#### Reliability and data protection

- Retries require a fresh readiness signal. When a dependency exits before it is ready, even with code 0, StackDock reports a startup failure and stops launching subsequent stages. A manual stop still cancels the batch.
- Improved process cleanup, concurrent stops and PID checks on Windows and macOS. Reduced duplicate failure alerts and improved argument quoting, toolchain paths and Python environment detection.
- Bundle export checks for plaintext passwords and tokens even when a connection string also contains a `{{secret:KEY}}` reference. If saving credential metadata fails, StackDock rolls back the write on the same backend and reports any rollback failure.
- Improved SQLite write contention handling. If StackDock detects database corruption, it quarantines the original file, creates a fresh database and records the backup name in Activity.
- Fixed symlink loops, duplicate scans, multibyte export paths and truncated GBK logs. Port scans now interfere less with log readers. UI refreshes preserve newer state.

#### Upgrading and platform limitations

Before upgrading from v0.2.0, quit StackDock completely and back up the data directory. Protect the backup as it may contain sensitive settings. Review custom variables and commands before sharing a bundle.

This release targets Windows x64 and Apple Silicon Macs. Windows builds are unsigned. The macOS build uses ad hoc signing without Apple notarization. Gatekeeper may block the first launch.

## 0.2.0 · 2026-12-19

本次首次提供 Apple Silicon 版 macOS 安装镜像，继续提供 Windows x64 便携版和安装包。

- 在 macOS 上使用系统菜单、Dock、快捷键和钥匙串，探测本机工具链，查看服务进程、内存和监听端口。
- 重新扫描已有项目，对比新增、变更和缺失的服务。通过 `.stackdock.json` 导出、预览和导入项目配置。
- 通过本机 HTTP 响应和日志匹配判断依赖服务是否就绪。修复界面刷新时抽屉中的编辑内容被重置的问题。

**分发限制**　macOS 版本使用 ad hoc 签名，未经 Apple 公证，Gatekeeper 可能阻止首次打开。Windows 版本未签名。请核对同一发布页中的 `SHA256SUMS.txt`。

### English

This release adds a macOS disk image for Apple Silicon alongside the Windows x64 portable app and installer.

- Use native macOS menus, Dock controls, keyboard shortcuts and Keychain. Detect toolchains and monitor processes, memory and listening ports.
- Rescan existing projects to review added, changed and missing services. Export, preview and import `.stackdock.json` project configurations.
- Check dependency readiness using loopback HTTP responses and log patterns. Drawer edits now survive parent component updates.

The macOS build uses an ad hoc signature and has no Apple notarization. Gatekeeper may block it. Windows builds are unsigned. Check downloads against `SHA256SUMS.txt` from this release.

## 0.1.0 · 2026-12-17

首个公开版本面向 Windows 10/11 x64。提供便携程序、NSIS 安装包、第三方许可和 SHA256 校验和。

- 扫描本机项目，按项目组管理 Node.js、Java 和 Python 服务。支持 Maven、Gradle、可执行 JAR 和 Python 虚拟环境。
- 按服务、项目和全局配置选择工具链。支持服务依赖、启动集合、端口就绪检查和失败重试。
- 通过 Windows Job Object 管理服务进程树。支持实时日志、搜索与导出、资源监控、端口冲突检查和模块拓扑。
- 支持中英文界面、深浅主题、托盘运行、开机自启和静默启动。配置保存在本机，支持系统凭据库及文件降级。

**已知限制**　Windows 构建未签名。部分定制 Gradle 任务由 Gradle 直接运行，停止时可能无法执行优雅关闭钩子。macOS 和 Linux 尚未纳入本次发布验证。

### English

Initial release for Windows 10/11 x64. Includes portable and NSIS builds, third-party notices and SHA256 checksums.

- Discover and run Node.js, Java and Python projects, including Maven and Gradle modules, JARs and virtual environments.
- Select per-service toolchains, configure dependencies, start groups in order and inspect logs, ports, process trees and module relationships.
- Use English or Chinese, light or dark themes, and optional startup in the system tray.

Windows builds are unsigned. Some custom Gradle tasks may skip graceful shutdown. macOS and Linux are outside this release's validation scope.
