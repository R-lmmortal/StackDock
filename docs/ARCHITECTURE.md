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
| `running` | 已收到服务的 stdout 或 stderr 输出。 |
| 预期端口已监听 | 服务或允许的外部进程已绑定该端口。业务请求能否成功仍取决于应用自身。 |

Windows 通过 [Job Object](../src-tauri/src/process/windows.rs) 管理子进程树；服务进程先以挂起状态创建，绑定 Job Object 后才恢复执行。macOS / Unix 通过独立[进程组](../src-tauri/src/process/unix.rs)隔离（`process_group(0)`），在 macOS 上结合 `libproc` 与 `mach_timebase_info` 原生采集进程树 PID、RSS 与 CPU 时间，并通过 POSIX 启动脚本实现 Gradle 去常驻。[停止流程](../src-tauri/src/process/control.rs)对支持优雅停止的进程发送 Ctrl+C（Windows）或 `SIGTERM`（Unix），最多等待 3 秒，超时后清理整棵进程树。完全退出应用时会停止受管服务。

## 工具链与数据

- [JDK 选择](../src-tauri/src/toolchain.rs)依次检查服务覆盖、项目默认、全局默认和系统环境。启动器只为子进程配置 `JAVA_HOME` 和 `PATH`。Python 服务优先查找工作目录或项目根目录下的本地虚拟环境。macOS 作为 `.app` 从 Finder / Dock 启动时会自动补充登录 Shell 与 Homebrew / nvm / pyenv / uv / mise 等常用路径。
- [应用状态](../src-tauri/src/state.rs)在数据目录打开 `data.db`。[SQLite](../src-tauri/src/db.rs) 使用 WAL，保存项目、服务、工具链、设置、编排和操作记录。可在系统设置查看实际目录，测试时可通过 `STACKDOCK_DATA_DIR` 指定独立目录。
- 普通环境变量以明文保存在配置中。`{{secret:KEY}}` 在启动时从[凭据存储](../src-tauri/src/secrets.rs)解析。请先检查项目脚本和工具链来源，再向子进程提供凭据。
- [项目配置包](../src-tauri/src/bundle.rs)支持将单个项目、服务和编排手动导出为使用相对路径与工具链版本提示的 `.stackdock.json`（默认自动脱敏疑似明文敏感变量，保留 `{{secret:KEY}}` 引用），并在其他目录或机器上单事务导入重锚。

## 窗口与日志

桌面端的[前端接口](../frontend/src/api.ts)调用 [Tauri 命令](../src-tauri/src/commands.rs)和[编排命令](../src-tauri/src/workflow_commands.rs)。服务状态通过 `service-status` 推送，资源采样通过 `service-metrics` 推送。浏览器开发预览使用本地演示数据，发布版不启动 HTTP 接口。

Rust 先尝试 UTF-8 解码，遇到非法字节回退 GBK。每个服务使用独立的[日志环形缓冲](../src-tauri/src/process/logs.rs)，高频 stdout 和 stderr 不写入 SQLite。

| 限制 | 默认值或上限 |
| --- | --- |
| 每服务保留行数 | 默认 3,000 行，可在设置中调整 |
| 每服务日志正文 | 最多 4 MiB，与行数限制同时生效 |
| 单行输入 | 最多保留 64 KiB 原始字节，过长时截断 |
| 前端推送 | 约每 50 毫秒一次，每服务每批正文预算约 256 KiB |

[日志订阅](../frontend/src/hooks/useServiceLogs.ts)通过 `watch_logs` 提交各服务已收到的最后序号，拉取历史记录并合并 `service-logs-batch` 增量。[前端合并逻辑](../frontend/src/utils/logs.ts)按服务和序号处理重复、迟到及已清空的数据。

启用关闭到托盘时，[窗口生命周期逻辑](../src-tauri/src/lib.rs)释放 WebView，Rust 继续读取服务输出。通过[托盘 / 菜单栏](../src-tauri/src/tray.rs)或 macOS Dock 图标重新打开窗口后，只能恢复环形缓冲中尚未淘汰的日志。需要长期留存时请及时导出。

## 修改后如何验证

通用构建和测试命令见[贡献指南](../CONTRIBUTING.md)。以下测试覆盖容易出现回归的行为。

| 改动 | 建议重点检查 |
| --- | --- |
| 进程创建、退出 | [Job Object 绑定与嵌套进程清理](../src-tauri/src/process/tests/jobs.rs)、[优雅停止](../src-tauri/src/process/tests/graceful.rs) |
| 依赖与端口 | [监听归属与启动顺序](../src-tauri/src/process/tests/ordering.rs)、[超时与取消](../src-tauri/src/process/tests/limits.rs) |
| 日志与服务重启 | [并发推流与延迟输出](../src-tauri/src/process/tests/throughput.rs)、[前端日志合并](../frontend/tests/logs.test.mjs) |
| 发布资源 | [默认嵌入前端资源](../src-tauri/src/lib.rs)、[第三方许可](../frontend/tests/notices.test.mjs)、[Windows 安装与卸载](../scripts/test-release.ps1) |
