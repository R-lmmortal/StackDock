# 安全说明 · Security policy

## 报告安全问题

首个维护系列为 0.1.x。请使用该系列的最新补丁版本复现问题。公开报告前请先检查是否涉及真实凭据、用户文件、内部仓库、非预期命令执行或进程终止。

1. 在 GitHub [Security 页面](https://github.com/Venustar-ZL/StackDock/security)选择 **Report a vulnerability** 私下报告。该入口需要仓库启用[私密漏洞报告](https://docs.github.com/en/code-security/concepts/vulnerability-reporting-and-management/repository-security-advisories)。
2. 如果入口不可用，请只在 Issue 中请求维护者开通私密报告渠道。不要在公开 Issue 或 PR 中附上漏洞细节、真实数据或复现脚本。
3. 私密报告请包含 StackDock 版本、操作系统、影响范围、最小复现步骤和脱敏后的预期与实际结果。请勿发送整个数据目录。

## 本机信任边界

- 仅启动可信的本地项目。核对工作目录、预构建、启动命令、项目 wrapper 和工具链来源。项目脚本以当前用户的权限执行，进程树清理机制不能隔离文件或网络访问。
- 普通环境变量、命令和项目配置保存在本机 SQLite。敏感值请在工具链页登记后通过 `{{secret:KEY}}` 引用。目标进程及其子进程可能读取注入的值。
- 优先使用系统凭据库。不可用时，文件后端将 `vault.enc` 和密钥 `.vault.key` 放在同一数据目录。能读取两者的程序可以还原凭据。保护目录权限和备份，谨慎使用 `STACKDOCK_DATA_DIR`。
- 服务输出可能含有令牌、路径和请求内容。分享导出日志或截图前请脱敏。发现凭据泄露时请先吊销或轮换。
- Windows 构建未签名。请核对官方发布地址和对应版本的 SHA256。校验和只能核对文件一致性，不能独立证明发布者身份。

## Reporting and safe use

The first maintained series is 0.1.x. Reproduce on its latest patch. Use **Report a vulnerability** on the [Security tab](https://github.com/Venustar-ZL/StackDock/security). If unavailable, open an issue requesting a private channel without disclosing details. Include the version, OS, impact, minimal steps and redacted results privately. Never post credentials, exploit details, complete logs or the data directory publicly.

Run only trusted repositories, wrappers, toolchains and commands. They inherit your user privileges and can access injected secrets. Ordinary settings and environment values are stored in SQLite. Use `{{secret:KEY}}` references. If the OS credential store is unavailable, the fallback stores `vault.enc` and `.vault.key` together. Anyone who can read both can recover the values. Protect the data directory and its backups. Redact logs and screenshots, and revoke exposed credentials.

Download unsigned Windows builds from the official release page. SHA256 checksums verify file consistency but cannot establish publisher identity on their own.
