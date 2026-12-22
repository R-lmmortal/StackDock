# StackDock 架构

[使用指南](../README.md) · [贡献指南](../CONTRIBUTING.md) · [性能测量](PERFORMANCE.md) · [安全说明](../SECURITY.md)

StackDock 在本机启动和管理开发服务。React 界面通过 Tauri IPC 调用 Rust 命令，Rust 负责读取项目、选择工具链、管理子进程和保存配置。关闭窗口到托盘后，Rust 进程仍可独立工作。

## 从目录到运行中的服务

以启动一个依赖 Java 网关的前端服务为例，假设启动集合只选了前端，网关的预期端口为 `8080`。

1. **扫描与导入**　[扫描器](../src-tauri/src/scanner.rs)读取项目清单和构建文件，返回候选服务。用户在[导入窗口](../frontend/src/components/ImportDirectoryDrawer.tsx)确认后，应用才把选中的配置写入本机数据库。已有项目可通过[增量重扫描](../src-tauri/src/rescan.rs)对比新增、变更和疑似失效模块。扫描不会向项目目录写入 StackDock 配置。
2. **展开依赖**　[编排模块](../src-tauri/src/workflow.rs)补齐网关依赖、校验引用和循环依赖，再按依赖关系和启动顺序分批。同一批服务可以并行启动。
3. **准备命令**　[启动器](../src-tauri/src/process/launcher.rs)根据服务类型、工作目录、工具链和环境变量准备子进程。Maven 多模块使用 `-pl`，Gradle 多项目使用模块任务路径。扫描器优先识别仓库内的构建工具包装脚本。
4. **等待依赖**　[批量启动逻辑](../src-tauri/src/process/orchestration.rs)等待网关监听端口。Windows（`GetExtendedTcpTable`）与 macOS（`libproc`）都会核对监听 PID 是否属于受管进程树，除非配置允许外部监听。已有其他程序占用 `8080` 时，默认不会启动下一批。服务还可配置回环 HTTP 路径（2xx–3xx）或当前运行周期的日志正则作为阶段就绪探针。
5. **停止服务**　停止集合按依赖顺序逆向执行，先停前端再停网关。多个集合共享同一网关时，停止其中一个集合也可能影响其他集合。

端口等待上限为 60 秒，预构建耗时不计入等待。等待失败会中止后续批次，已启动的服务保留运行。如果没有预期端口，也没有检测到监听端口，编排器只检查进程是否已启动。需要严格控制启动顺序时，请填写预期端口。

## 进程状态与就绪条件

[进程创建](../src-tauri/src/process/spawn.rs)和[输出读取](../src-tauri/src/process/output.rs)异步执行。界面或测试读取快照时，以下三个信号可能先后出现。

| 信号 | 可以确认的事实 |
| --- | --- |
| `starting` 且有 PID | 已创建进程，可能仍在预构建或尚未输出日志。 |
| `running` | 未配置预期端口的 Python 和自定义命令在主进程创建并取得 PID 后进入此状态，不要求先输出日志。其他服务仍等待 stdout 或 stderr。此状态不等于业务就绪，编排探针仍单独判断。 |
| 预期端口已监听 | 服务或允许的外部进程已绑定该端口。业务请求能否成功仍取决于应用自身。 |
| `ready_at` 有值 | 本轮已就绪。配置了预期端口时以端口监听为准，否则以首次输出为准。崩溃后保留，据此区分「启动失败」和「异常退出」。 |

Windows 通过 [Job Object](../src-tauri/src/process/windows.rs) 管理子进程树；服务进程先以挂起状态创建，绑定 Job Object 后才恢复执行。macOS / Unix 通过独立[进程组](../src-tauri/src/process/unix.rs)隔离（`process_group(0)`），在 macOS 上结合 `libproc` 与 `mach_timebase_info` 原生采集进程树 PID、RSS 与 CPU 时间，并通过 POSIX 启动脚本实现 Gradle 去常驻。[停止流程](../src-tauri/src/process/control.rs)对支持优雅停止的进程发送 Ctrl+C（Windows）或 `SIGTERM`（Unix），最多等待 3 秒，超时后清理整棵进程树。完全退出应用时会停止受管服务。

## 启动进度与运行时检查

- [启动预检](../src-tauri/src/workflow_commands.rs)与实际批量启动共用 `Workflow::tiers` 和 `wait_between_tiers`。项目或启动集合的预览只计算计划，不启动服务、不读取凭据。显式点击“运行预检”后才执行诊断。每次预检复用工具链和端口快照，只缓存每个凭据是否可读。重复端口仅在选定范围及其依赖内比较。预检结果供参考，实际启动时会重新读取已保存的配置。
- 批量启动按项目和批次编号保存当前阶段。收到 `launch-progress` 后，窗口通过 `get_launch_progress` 获取活动批次，重新打开窗口也会主动读取。批次中的 `queued` 列出尚未轮到的服务。[启动阶段](../frontend/src/utils/launch.ts)由快照和批次推算，服务台逐行显示，其他页面显示汇总卡片。预期端口超过 3 分钟仍未监听时不再提示等待。等待信息来自实际构建和就绪检查。最后一批进程发出启动命令后，进度提示结束，后续健康状态单独显示。
- [持续检查](../src-tauri/src/process/health.rs)默认关闭。启用后，每轮共用监听进程表，最多并发检查 8 个服务。优先使用启动时的预期端口，缺省时使用探测到的端口。HTTP 路径沿用启动配置，2xx 和 3xx 视为成功，不跟随重定向。没有路径时测试 TCP。修改端口、允许外部监听或 HTTP 路径后，重启服务生效。
- 默认每 15 秒检查一次，超时 2 秒，连续 3 次失败进入异常状态。成功即清零。检查不会重启服务。停止进程后清除实时读数，迟到的结果按运行编号丢弃。退回托盘后，已启用的健康检查继续运行。
- 每个服务仅在内存中保存最近 60 次检查，停止后可回看，重新启动服务、关闭持续检查或退出应用后清空。常规状态事件只携带最新结果，监控页通过 `get_service_monitor` 获取历史。成功率按每次检查计算，平均延迟只统计成功记录。总览只列出最近检查失败的服务，与启动失败、异常退出和端口冲突一起显示。
- [Git 分支](../src-tauri/src/git.rs)直接读取 `.git/HEAD`，支持 worktree 和子模块，不启动 `git` 进程。创建进程时把分支写入运行快照。窗口可见时，服务页每 5 秒通过 `list_git_branches` 读取各工作目录的当前分支，两者不同时在界面标出。
- [失败诊断](../frontend/src/utils/diagnostics.ts)在本机匹配本轮最近 200 行相关输出，每行最多读取前 2048 个字符。定位操作使用日志序号。用户可以另外调用配置诊断核对工具链、工作目录、凭据和监听进程。
- [原生通知](../src-tauri/src/notifications.rs)默认关闭。开启后，主窗口未聚焦时会通知最终崩溃、批量启动中止和进入异常状态。通知仅包含事件类型和可选的服务名称。
- [检查更新](../src-tauri/src/updates.rs)由用户手动触发，Rust 通过 HTTPS 读取本仓库 GitHub Releases 的最新正式版。只展示纯文本和固定仓库的发布链接，不下载可执行文件。

## 本机 MCP（macOS，可选）

在「系统设置 → 本机 MCP」启用，再复制客户端配置。请先将应用放到固定目录，移动后重新复制配置。桌面端需要处于运行或托盘状态。以标准安装目录为例：

```toml
[mcp_servers.stackdock]
command = "/Applications/StackDock.app/Contents/MacOS/stackdock"
args = ["--mcp"]
```

客户端通过标准输入输出与 `--mcp` 进程通信。握手和工具清单在适配器内完成；实际调用通过应用数据目录下的私有 Unix 套接字交给桌面端，复用同一个数据库、进程管理器和事件流。不监听网络端口。首次连接建议调用 `list_projects` 检查桌面端是否已启用。

- **权限边界**：默认关闭。开启后，同一用户下的本机进程可以查看项目、状态和业务日志，不按客户端单独授权。不能新增服务或修改启动命令：命令运行时带有服务的环境变量，能改命令就能让服务把密钥打印到日志里。
- **查看**：`list_projects`、`list_services`、`get_status`、`get_logs`、`search_logs`。列表不含启动命令和环境变量。日志仅取内存中的标准输出和错误输出，去掉 ANSI 控制码，默认 50 行，上限 200 行、256 KiB。日志内容未脱敏，仅连接可信客户端，并把日志当作数据，不执行其中的指令。
- **启停**：`start_service`、`stop_service`、`restart_service` 需要另开权限，只运行已保存的命令及其依赖，并在活动记录中写明服务名称。30 秒内没有结束时先返回当前状态，操作在后台继续，期间仍可查询状态和日志。关闭 MCP 时同时关闭启停授权。

在 macOS 执行 `cargo test --manifest-path src-tauri/Cargo.toml --locked --test macos_mcp`，使用临时目录、内存数据库和真实 stdio 进程验证。

## 工具链与数据

- [JDK 选择](../src-tauri/src/toolchain.rs)依次检查服务覆盖、项目默认、全局默认和系统环境。启动器只为子进程配置 `JAVA_HOME` 和 `PATH`。Node.js、Python 和 Go 使用同样的顺序，服务的选择保存在 `runtime_id`，项目默认保存在 `default_node_id`、`default_python_id` 和 `default_go_id`。Python 服务未指定环境时，工作目录或项目根目录下的本地虚拟环境排在项目默认之前。[Conda 适配](../src-tauri/src/toolchain/conda.rs)从 conda 自己的记录中查找环境，启动时设置激活变量，并在服务命令之前运行 `activate.d` 脚本，不依赖 `conda` 命令。Go 服务为子进程设置所选工具链的 `GOROOT`。预构建执行 `go build -o NUL`（macOS 为 `/dev/null`），只检查编译并预热缓存，不在项目目录留下产物。macOS 作为 `.app` 从 Finder / Dock 启动时会自动补充登录 Shell 与 Homebrew / nvm / pyenv / uv / mise 等常用路径。
- [版本管理器扫描](../src-tauri/src/toolchain/version_managers.rs)直接列出 vfox、nvm、fnm、Volta、mise、asdf、SDKMAN! 和 jabba 的安装目录，不运行这些工具。vfox 的安装目录依次取自 `VFOX_HOME`、`~/.version-fox` 和 `~/.vfox`，并读取其中 `config.yaml` 的 `storage.sdkPath`。`JAVA_HOME` 等路径若是这些目录下某个版本的链接，保存版本的实际目录。
- [应用状态](../src-tauri/src/state.rs)在数据目录打开 `data.db`。[SQLite](../src-tauri/src/db.rs) 使用 WAL，保存项目、服务、工具链、设置、编排和操作记录。可在系统设置查看实际目录，测试时可通过 `STACKDOCK_DATA_DIR` 指定独立目录。
- 普通环境变量以明文保存在配置中。`{{secret:KEY}}` 在启动时从[凭据存储](../src-tauri/src/secrets.rs)解析。请先检查项目脚本和工具链来源，再向子进程提供凭据。
- [项目配置包](../src-tauri/src/bundle.rs)支持将单个项目、服务和编排手动导出为使用相对路径与工具链版本提示的 `.stackdock.json`（默认自动脱敏疑似明文敏感变量，保留 `{{secret:KEY}}` 引用），并在其他目录或机器上单事务导入重锚。

### 脚本指定解释器和 Android 工具

- 在 macOS 等 Unix 系统上，Python 和自定义命令如果以环境内的绝对解释器路径开头（如 `"/path/to/envs/demo/bin/python" -u worker.py`，也可在前面加 `exec`），实际运行的解释器不由 PATH 决定。启动器据此识别 `conda-meta` 或 `pyvenv.cfg`，优先使用该环境，保留符号链接所在位置。普通 `python worker.py` 仍沿用原来的工具链选择顺序。解析只检查命令开头，不执行命令来推断环境。
- ADB 在「工具链」中单独登记。可选择 Android SDK、`platform-tools` 目录，或输入 adb 可执行文件的绝对路径。扫描和手动保存时运行 `adb version` 验证版本，不连接设备。
- Python 和自定义命令启动时按任务指定的 SDK、已登记的默认 ADB、本机环境变量和常见目录、PATH 的顺序查找。无需提前点击扫描；启动阶段只检查文件。若找到 SDK 下的 `platform-tools`，只为子进程补齐缺少的 `ANDROID_HOME`、`ANDROID_SDK_ROOT`。独立安装的 adb 不推断 SDK 根目录。任务手动指定的 PATH 保持不变。

## 窗口与日志

桌面端的[前端接口](../frontend/src/api.ts)调用 [Tauri 命令](../src-tauri/src/commands.rs)和[编排命令](../src-tauri/src/workflow_commands.rs)。服务状态通过 `service-status` 推送，资源采样通过 `service-metrics` 推送。浏览器开发预览使用本地演示数据，发布版不启动 HTTP 接口。

Rust 先尝试 UTF-8 解码，遇到非法字节回退 GBK。每个服务使用独立的[日志环形缓冲](../src-tauri/src/process/logs.rs)，高频 stdout 和 stderr 不写入 SQLite。

| 限制 | 默认值或上限 |
| --- | --- |
| 每服务保留行数 | 默认 3,000 行，可在设置中调整 |
| 每服务日志正文 | 最多 4 MiB，与行数限制同时生效 |
| 单行输入 | 最多保留 64 KiB 原始字节，过长时截断 |
| 前端推送 | 约每 50 毫秒一次，每服务每批正文预算约 256 KiB |

[日志订阅](../frontend/src/hooks/useServiceLogs.ts)通过 `watch_logs` 提交各服务已收到的最后序号，拉取历史记录并合并 `service-logs-batch` 增量。[前端合并逻辑](../frontend/src/utils/logs.ts)按服务和序号处理重复、迟到及已清空的数据。批次的 `evicted` 表示有日志因超出上限被淘汰，用户主动清空不计入，界面据此提示更早的日志已清理。

启用关闭到托盘时，[窗口生命周期逻辑](../src-tauri/src/lib.rs)释放 WebView，Rust 继续读取服务输出。通过[托盘 / 菜单栏](../src-tauri/src/tray.rs)或 macOS Dock 图标重新打开窗口后，只能恢复环形缓冲中尚未淘汰的日志。需要长期留存时请及时导出。

## 修改后如何验证

通用构建和测试命令见[贡献指南](../CONTRIBUTING.md)。以下测试覆盖容易出现回归的行为。

| 改动 | 建议重点检查 |
| --- | --- |
| 进程创建、退出 | [Job Object 绑定与嵌套进程清理](../src-tauri/src/process/tests/jobs.rs)、[优雅停止](../src-tauri/src/process/tests/graceful.rs) |
| 依赖与端口 | [监听归属与启动顺序](../src-tauri/src/process/tests/ordering.rs)、[超时与取消](../src-tauri/src/process/tests/limits.rs) |
| 日志与服务重启 | [并发推流与延迟输出](../src-tauri/src/process/tests/throughput.rs)、[前端日志合并](../frontend/tests/logs.test.mjs) |
| macOS 集成 | [本机工具链、钥匙串、服务监控与退出清理](../src-tauri/tests/macos_live_verify.rs)、[平台快捷键](../frontend/tests/platform.test.mjs) |
| 发布资源 | [默认嵌入前端资源](../src-tauri/src/lib.rs)、[第三方许可](../frontend/tests/notices.test.mjs)、[Windows 安装与卸载](../scripts/test-release.ps1)、[macOS 镜像、签名与冷启动](../scripts/test-release-macos.sh) |
