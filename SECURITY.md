# 安全说明 · Security policy

## 报告安全问题

请注明受影响的版本和处理器架构。如果可以安全复现，请用[最新稳定版](https://github.com/Venustar-ZL/StackDock/releases/latest)确认问题是否仍然存在。公开报告前请先检查是否涉及真实凭据、用户文件、内部仓库、非预期命令执行或进程终止。

1. 在 GitHub [Security 页面](https://github.com/Venustar-ZL/StackDock/security)选择 **Report a vulnerability** 私下报告。该入口需要仓库启用[私密漏洞报告](https://docs.github.com/en/code-security/concepts/vulnerability-reporting-and-management/repository-security-advisories)。
2. 如果入口不可用，请只在 Issue 中请求维护者开通私密报告渠道。不要在公开 Issue 或 PR 中附上漏洞细节、真实数据或复现脚本。
3. 私密报告请包含 StackDock 版本、操作系统、影响范围、最小复现步骤和脱敏后的预期与实际结果。请勿发送整个数据目录。

## 下载安装

从[官方发布页](https://github.com/Venustar-ZL/StackDock/releases)下载程序和同一版本的 `SHA256SUMS.txt`。请核对文件名和完整的 SHA-256。校验和可以发现文件差异，无法单独证明发布者身份。

- **macOS** 的 v0.4.0 分别提供 Apple Silicon 和 Intel 镜像。应用和镜像均使用 ad hoc 签名，没有 Developer ID 签名和 Apple 公证。即使 `codesign --verify` 通过，Gatekeeper 仍可能阻止打开。请参阅[安装及首次打开](docs/MACOS.md)。
- **Windows** 的便携程序和安装包均未签名，SmartScreen 可能显示提示。校验方法见[下载与安装](README.md#下载与安装)。
- 如果来源不明、校验不符，或系统报告文件已损坏或含恶意软件，请停止安装。不要关闭系统安全检查。

## 本机信任边界

- 仅启动可信的本地项目。核对工作目录、预构建、启动命令、项目 wrapper 和工具链来源。项目脚本以当前用户的权限执行，进程树清理机制不能隔离文件或网络访问。
- 普通环境变量、命令和项目配置保存在本机 SQLite。敏感值请在工具链页登记后通过 `{{secret:KEY}}` 引用。目标进程及其子进程可能读取注入的值。
- 优先使用 macOS 钥匙串或 Windows 凭据管理器。不可用时，文件后端将 `vault.enc` 和密钥 `.vault.key` 放在同一数据目录。能读取两者的程序可以还原凭据。保护目录权限和备份，谨慎使用 `STACKDOCK_DATA_DIR`。
- 分享 `.stackdock.json` 前请检查命令、路径和环境变量中的敏感内容。自动脱敏可能漏掉自定义名称或命令中的密钥。导入后先检查命令及凭据引用，再启动服务。
- 持续健康检查和系统通知默认关闭。开启前请确认本机 HTTP 探针允许重复 GET 请求，且服务名称适合显示在通知中心或锁屏上。失败诊断在本机执行。
- 点击“检查更新”会向 `api.github.com` 查询 StackDock 正式版，不附带项目、配置或日志。下载前请核对发布页和校验值。
- 服务输出可能含有令牌、路径和请求内容。分享导出日志或截图前请脱敏。发现凭据泄露时请先吊销或轮换。

## Reporting and safe use

Report the affected version and CPU architecture. If safe, check the [latest stable build](https://github.com/Venustar-ZL/StackDock/releases/latest). Use **Report a vulnerability** on the [Security tab](https://github.com/Venustar-ZL/StackDock/security). If unavailable, open an issue requesting a private channel without disclosing details. Include the version, OS, impact, minimal steps and redacted results privately. Never post credentials, exploit details, complete logs or the data directory publicly.

Run only trusted repositories, wrappers, toolchains and commands. They inherit your user privileges and can access injected secrets. Ordinary settings and environment values are stored in SQLite. Use `{{secret:KEY}}` references. If the OS credential store is unavailable, the fallback stores `vault.enc` and `.vault.key` together. Anyone who can read both can recover the values. Protect the data directory and its backups. Redact logs and screenshots, and revoke exposed credentials.

Review commands, paths and environment values before sharing a `.stackdock.json` bundle. Automatic redaction can miss custom names or secrets embedded in commands. Review imported commands and secret references before starting services.

Download files and `SHA256SUMS.txt` from the [same official release](https://github.com/Venustar-ZL/StackDock/releases). SHA-256 checksums verify file consistency but cannot establish publisher identity on their own. Windows builds are unsigned. The [macOS v0.4.0 builds](docs/MACOS_en.md) for Apple Silicon and Intel use ad hoc signatures. They have no Developer ID signature or Apple notarization. Gatekeeper can block them even when signature integrity checks pass. Stop if the source is uncertain, the hash differs, or the OS reports damage or malware. Keep system security checks enabled.
