# 版本记录 · Changelog

## 未发布 · Unreleased

- 在「项目编排 → 启动预检」查看项目或启动集合的启动顺序、自动加入的依赖和就绪条件。手动运行预检可发现目录、工具链、凭据、端口占用及重复端口问题。
- 在「运行总览」查看最近未通过检查的服务。服务的「监控」页可回看最近 60 次健康检查、成功率和成功请求的平均延迟。
- 在设置中启用持续健康检查，查看本机 HTTP 或 TCP 检查的延迟、连续失败次数和恢复状态。可单独开启后台系统通知。
- 批量启动时显示阶段与等待原因。服务异常退出后，可在服务详情查看本地诊断建议，定位匹配日志并核对已保存配置。
- 在设置中手动检查 GitHub 正式版，查看发布说明并打开对应发布页。

### English

- Open Preflight in project workflows to review stages, dependencies and readiness checks for a project or launch set. Run checks to find missing directories, tools or secrets and detect occupied or duplicate ports.
- Overview highlights services whose latest health check failed. The Monitor tab shows the last 60 checks, their success rate and mean latency for successful checks.
- Enable recurring local HTTP or TCP checks in Settings to track latency, consecutive failures and recovery. Background notifications have their own switch.
- Follow batch startup stages and see which readiness check is pending. After a crash, review local suggestions, jump to the matching log line and check the saved configuration.
- Check GitHub for stable updates on demand, read the notes and open the release page.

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
