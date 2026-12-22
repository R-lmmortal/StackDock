# 贡献指南 (Contributing to StackDock)

感谢你对 **StackDock** 的关注！无论是提交 Bug 报告、改进文档、适配 macOS / Linux 平台还是新增功能，都非常欢迎。

## 开发前必读

先阅读[架构说明](docs/ARCHITECTURE.md)，了解改动涉及的模块、事件和测试。涉及资源占用时，请按[性能测量方法](docs/PERFORMANCE.md)记录对照数据。

1. 桌面端使用 Tauri 的 `invoke` 和 `emit` 通信，不引入内嵌 HTTP 服务。配置保存在应用数据目录，不向业务仓库写入 `.stackdock*` 文件。
2. Windows 子进程在执行前必须绑定启用 `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` 的 Job Object。修改启停逻辑时，验证单服务停止、全部停止和应用退出都能清理进程树。
3. 每个服务使用有界日志缓冲。输出优先按 UTF-8 解码，非法字节回退 GBK。按批次推送日志，禁止将 stdout 或 stderr 持续写入 SQLite。
4. 保留 Maven、Gradle 多模块和可执行 JAR 支持。按服务、项目、全局默认、系统环境的顺序选择 JDK，只修改子进程环境。
5. 保持 `src-tauri/Cargo.toml` 默认启用 `custom-protocol`，保留 `embedded_frontend_assets_are_bundled_by_default` 回归测试。
6. 界面改动请同时检查深浅主题和中英文文案，沿用现有颜色变量与离线 Geist 字体。

## 本地开发与校验

```powershell
# 安装前端依赖并编译静态资源
pnpm --dir frontend install --frozen-lockfile
pnpm --dir frontend build

# 前端测试（需要支持 TS 类型擦除的 Node.js 22.18+ / 24+）
node --test frontend/tests/*.test.mjs

# Rust 回归测试与 Clippy 零警告检查
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo test --manifest-path src-tauri/Cargo.toml --locked
cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets -- -D warnings

# 启动桌面热更新开发模式
.\frontend\node_modules\.bin\tauri.cmd dev
```

macOS 上的 `cargo test` 包含[本机集成测试](src-tauri/tests/macos_live_verify.rs)。请准备 JDK 11+（含 `javac` 和 `jar`）、Maven、Node.js、npm、Python 3 和 Go 1.20+。测试会在临时目录创建本地服务，在回环地址监听随机端口，并测试凭据存取和退出清理。可通过 `cargo test --manifest-path src-tauri/Cargo.toml --locked --test macos_live_verify` 单独复测。

针对 `main` 的 Pull Request 和推送会触发 Windows 与 macOS CI。依赖变更需复核[第三方许可](THIRD_PARTY_NOTICES.md)，安全问题请按[安全说明](SECURITY.md)私下反馈。

## 发布验证

- **Windows**：在仓库根目录运行 `.\scripts\build-release.ps1 -OutputDirectory .release`，再运行 `.\scripts\test-release.ps1 -OutputDirectory .release` 核对三个文件的 SHA256 和许可内容。
- **macOS** 在仓库根目录运行 `./scripts/build-release-macos.sh -o .release-macos`，再运行 `./scripts/test-release-macos.sh -o .release-macos --test-app` 核对 DMG、校验和、许可内容、应用签名及隔离数据目录的冷启动。默认使用 ad hoc 签名，只验证本地完整性，不能证明开发者身份或通过 Apple 公证。
- 在未安装或运行 StackDock 的一次性 Windows 环境中，可给验证命令追加 `-TestInstaller`。它会启动便携版、静默安装、比对程序文件、启动安装版并卸载。启动检查使用隔离的数据目录，验证 SQLite 文件与 WebView2 进程。
- 手动触发 GitHub Actions 的 **Release** 工作流可以演练上述步骤并下载产物。只有推送与三个版本字段一致的 `v<版本>` 标签且所有检查成功后才会公开发布。发布前请确认变更记录中的日期、私密漏洞报告入口和版本号。

### macOS 正式签名与公证

在钥匙串中安装带私钥的 Developer ID Application 证书，通过 `security find-identity -v -p codesigning` 确认身份。使用 `xcrun notarytool store-credentials StackDock` 交互式保存公证凭据。请勿把密码、证书或私钥写入仓库。

```bash
export APPLE_SIGNING_IDENTITY="Developer ID Application: Your Name (TEAMID)"
./scripts/build-release-macos.sh -o .release-macos --notarize StackDock
./scripts/test-release-macos.sh -o .release-macos --require-notarized --test-app
```

`--notarize` 将签名后的 DMG 提交给 Apple，等待公证并附加凭票，再生成 SHA-256 清单。`--require-notarized` 会验证凭票，并对镜像及其中的应用执行 Gatekeeper 评估。当前 GitHub Actions 默认走本地签名流程。

## 开源协议约定

除非明确另行说明，你向本仓库提交的任何贡献将依据 Apache-2.0 协议第 5 条，同时按本项目的 **MIT OR Apache-2.0** 双重许可授权，不附加额外条款。
