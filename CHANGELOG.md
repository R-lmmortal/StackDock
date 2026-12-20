# 版本记录 · Changelog

## 未发布 · Unreleased

### 功能改进

- 在「项目编排 → 启动预检」查看项目或启动集合的启动顺序、自动加入的依赖和就绪条件。手动运行预检可发现目录、工具链、凭据、端口占用及重复端口问题。
- 在「运行总览」查看最近未通过检查的服务。服务的「监控」页可回看最近 60 次健康检查、成功率和成功请求的平均延迟。
- 在设置中启用持续健康检查，查看本机 HTTP 或 TCP 检查的延迟、连续失败次数和恢复状态。可单独开启后台系统通知。
- 批量启动时显示阶段与等待原因。服务异常退出后，可在服务详情查看本地诊断建议，定位匹配日志并核对已保存配置。
- 在设置中手动检查 GitHub 正式版，查看发布说明并打开对应发布页。

### 稳定性与安全修复

- **进程树与停止竞态**：加固 Windows Job Object 与 macOS 进程组清理、并发停止互斥及 PID 校验；修复批量启动与启动集合失败时重复提示的问题。
- **日志管道与 GBK 边界**：超长 GBK 行在 64 KiB 截断边界改为流式解码，避免产生乱码替代符；端口日志探测上限收口并卸载至阻塞线程池，防止高吞吐日志阻塞异步读取。
- **数据库与凭据容错**：调整 SQLite `busy_timeout` 顺序并将写事务统一为 `BEGIN IMMEDIATE`；检测到损坏数据库时自动隔离备份并重建；凭据元数据写库失败时自动回滚密钥库，并支持中毒锁恢复。
- **启动参数与环境注入**：规范化工具链目录尾斜杠与畸形 `PATH` 容错；加固 POSIX/Windows 壳参数转义（Windows 经子进程环境变量传递注入值以避开 `cmd /C` 二次 `%VAR%` 展开）；补齐已注册 Python 虚拟环境的 `VIRTUAL_ENV`。
- **扫描、配置包与界面同步**：修复项目扫描与架构检视在符号链接循环或自引用模块下死循环/重复扫描的问题；修复多字节路径配置包导出切片与 JDBC URL 凭据脱敏；串行化前端状态刷新队列，修复窄事件取消宽刷新、快照丢 `log_stats`、端口雷达 macOS PID 1 防护及异步视图覆盖竞态。

### English

#### Features

- Open Preflight in project workflows to review stages, dependencies and readiness checks for a project or launch set. Run checks to find missing directories, tools or secrets and detect occupied or duplicate ports.
- Overview highlights services whose latest health check failed. The Monitor tab shows the last 60 checks, their success rate and mean latency for successful checks.
- Enable recurring local HTTP or TCP checks in Settings to track latency, consecutive failures and recovery. Background notifications have their own switch.
- Follow batch startup stages and see which readiness check is pending. After a crash, review local suggestions, jump to the matching log line and check the saved configuration.
- Check GitHub for stable updates on demand, read the notes and open the release page.

#### Fixes & Hardening

- **Process cleanup & orchestration**: Hardened Windows Job Object / macOS process-group teardown, concurrent stop handling, and PID guards; deduplicated batch start failure notifications across foreground and tray triggers.
- **Log pipeline & GBK boundaries**: Switched truncated GBK lines at the 64 KiB boundary to streaming decode (eliminating trailing `U+FFFD` mojibake), capped tracked log endpoints, and offloaded OS port scans from async stream readers.
- **SQLite & secret resilience**: Set `busy_timeout` before `WAL`, upgraded write transactions to `BEGIN IMMEDIATE`, added automatic quarantine-and-rebuild recovery for corrupted databases, added vault rollback when secret metadata persistence fails, and recovered cleanly from poisoned locks.
- **Launcher escaping & toolchains**: Added POSIX/Windows shell-argument escaping (routing Windows injected values through child env vars to avoid `cmd /C` `%VAR%` expansion), normalized trailing slashes in toolchain homes, preserved valid `PATH` entries when a host entry is malformed, and set `VIRTUAL_ENV` for registered Python venv toolchains.
- **Scanner, bundles & UI sync**: Guarded project scanning and architecture inspection against symlink cycles and duplicate modules; fixed UTF-8 boundary slicing and JDBC query password redaction in project bundles; serialized the frontend refresh queue to stop narrow events from cancelling broader refreshes and guarded async view/drawer races plus macOS PID 1 protection in Port Radar.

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
