# 版本记录 · Changelog

## 0.1.0 · 待发布 / Unreleased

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
