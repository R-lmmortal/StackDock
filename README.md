<div align="center">
  <img src="src-tauri/icons/128x128.png" width="84" height="84" alt="StackDock Logo" />
  <h1>StackDock</h1>
  <p><strong>面向本地全栈开发的轻量桌面服务控制台</strong></p>
  <p>
    一站式托管 <strong>Node.js 前端</strong> · <strong>Java 多模块后端（Maven / Gradle / JAR）</strong> · <strong>Python 服务</strong><br />
    零侵入配置 · 多版本 JDK / Python 切换 · Windows 进程树管理 · Windows 11 空载托盘实测约 4.5 MiB
  </p>
  <p>
    <strong>简体中文</strong> · <a href="README_en.md">English</a>
  </p>
  <p>
    <a href="https://github.com/Venustar-ZL/StackDock/actions/workflows/ci.yml"><img src="https://github.com/Venustar-ZL/StackDock/actions/workflows/ci.yml/badge.svg?branch=main" alt="Windows CI" /></a>
    <a href="https://github.com/Venustar-ZL/StackDock/actions/workflows/release.yml"><img src="https://github.com/Venustar-ZL/StackDock/actions/workflows/release.yml/badge.svg?branch=main&amp;event=workflow_dispatch" alt="Windows release validation" /></a>
    <a href="LICENSE-MIT"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg" alt="License: MIT OR Apache-2.0" /></a>
    <img src="https://img.shields.io/badge/platform-Windows%2010%2F11%20%7C%20macOS%2011%2B-0078D4.svg" alt="Platform: Windows 10/11 | macOS 11+" />
    <img src="https://img.shields.io/badge/Tauri-v2-24C8DB.svg" alt="Tauri v2" />
    <img src="https://img.shields.io/badge/Rust-2021-DEA584.svg" alt="Rust" />
    <img src="https://img.shields.io/badge/React-19-61DAFB.svg" alt="React 19" />
  </p>
</div>

---

## 为什么做 StackDock？

本地同时跑多个微服务与前端工程时，重型 IDE 的 Services / Run 面板动辄占用数 GB 内存；而命令行脚本又缺少清晰的日志过滤、多版本 JDK 隔离与可靠的进程树清理（Windows 下经常残留孤儿 `java.exe` / `node.exe` / `python.exe`）。

**StackDock** 基于 **Rust + Tauri v2 + React 19 + SQLite WAL** 构建，专注做好「本地服务运行、日志与监控」这一件事：

- **零侵入业务仓库**：项目、服务与工具链配置保存在本机 SQLite，业务目录中不会写入 `.stackdock*` 配置。密钥优先使用系统凭据管理器，降级机制见[安全说明](SECURITY.md)。
- **托盘运行**：启用关闭到托盘后，关闭窗口会释放 WebView2。Rust 核心继续管理服务和日志，点击托盘图标即可重建窗口。
- **纯本地架构**：不启动内嵌 HTTP 服务，不占用任何额外端口，前后端全部通过 Tauri IPC 通信。

| Windows 11 空载实测（Release，200% 缩放） | 私有工作集合计 | 宿主与 WebView2 进程数 |
| :--- | ---: | ---: |
| 主窗口打开 30 秒 | 132.22 MiB | 7 |
| 关闭窗口并驻留托盘 60 秒 | **4.51 MiB** | 1 |

> 这组数据来自同一轮空项目测试。运行服务后，日志缓冲会额外占用内存。详见[性能数据和复测方法](docs/PERFORMANCE.md)及[应用架构](docs/ARCHITECTURE.md)。

### 与常见方式的差异

StackDock 不替代代码编辑器，也不替代 Docker 运行数据库与中间件，只负责把本机源码服务稳稳跑起来。

| 维度 | StackDock | 重型 IDE Services 面板 | 命令行脚本 / 终端复用 | Docker Compose |
| --- | --- | --- | --- | --- |
| 常驻内存 | 托盘 4.51 MiB，开窗约 132 MiB | 同时跑多模块常占数 GB | 极低，但缺少图形化视图 | 需常驻容器引擎与虚拟机 |
| 多模块与多 JDK | 自动扫描 Maven / Gradle，按服务隔离 JDK 8/17/21 | 支持完整，但绑定重型工程索引 | 需手动维护环境变量脚本 | 需为各服务维护镜像与卷挂载 |
| Windows 进程清理 | Win32 Job Object 绑定，整棵进程树清理 | 偶发残留子进程或守护进程 | 强制关闭终端常残留孤儿进程 | 随容器生命周期统一回收 |
| 业务仓库侵入 | 零侵入，配置只存本机 SQLite | 依赖 `.idea/` 等工程目录 | 常需在仓库放启动脚本或配置 | 需维护 `compose.yml` 与 `Dockerfile` |
| 日志与排错 | 实时过滤、聚合、TraceId 检索、GBK 防乱码 | 能力完整 | 依赖终端滚屏与手动 grep | 需 `docker compose logs` 组合过滤 |

---

## 界面预览

### 深色主题 · 实时监控与进程树明细
![StackDock 深色监控视图](docs/assets/monitor-dark.png)

### 浅色主题 · 模块依赖拓扑与架构概览
![StackDock 浅色架构概览视图](docs/assets/overview-light.png)

---

## 核心能力

### 1. 全栈项目扫描与多模块托管
- **Java 多模块**：原生支持 **Maven 多模块**（`-pl <module>` / `mvnw.cmd`）、**Gradle 多项目**（`:<module>:bootRun` / `gradlew.bat`）与可执行 JAR；自动识别 `spring.application.name`、启动类、COLA / DDD 分层模块与库模块，过滤不可启动的子库。
- **Node.js 前端**：自动识别 `pnpm` / `yarn` / `npm` / `bun` 脚本与常见开发端口。
- **Python 服务**：一等支持 **FastAPI / Uvicorn、Django、Flask、Streamlit 与自定义 Python 脚本**；启动时自动激活项目 `.venv` / `venv` / `.conda` 虚拟环境，注入 `PYTHONUNBUFFERED=1`、`PYTHONUTF8=1` 与彩色输出，并修正 Uvicorn `stderr` 的 `INFO:` 日志级别归类。
- **目录一键导入**：选择项目根目录即可自动扫描全部候选服务并推荐启动项。

### 2. 多版本工具链按需隔离（不污染系统环境变量）
- 自动发现本机 **JDK（8 / 11 / 17 / 21+）**、**Maven**、**Gradle**、**Node.js** 与 **Python（系统 / `uv` / `pyenv` / Conda，自动跳过 Windows Store 占位别名）**。
- **三级优先级解析**：`服务级覆盖 > 项目级默认 > 全局默认 > 系统 PATH`，仅向目标子进程注入 `JAVA_HOME` / `PATH`，绝不改动全局系统环境变量。

### 3. 可靠的进程树与构建编排
- **Windows 进程树清理**：服务在开始执行前绑定独立的 **Win32 Job Object**（`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`），停止服务、停止全部或退出软件时一并清理受管子进程。
- **优雅停止**：停止时先向隐藏控制台发送 `Ctrl+C`，给予应用关闭钩子 3 秒优雅退出窗口，超时后再强制结束。
- **Gradle 去常驻**：常规 `bootRun` / `run` 仅用 Gradle 完成编译，应用主进程由 StackDock 直接托管运行，省去常驻 Gradle 守护开销并支持优雅停止。
- **项目编排与顺序启动**：支持保存「启动集合」、配置显式服务依赖、按依赖拓扑分批并行启动，并等待前一批服务真实端口就绪后再启动下一批（构建耗时不计入 60 秒等待上限）；支持异常退出自动重试与启动前一键诊断。
- **环境切换与安全凭据**：支持项目级运行环境覆盖；敏感密钥存入系统凭据库（不可用时自动降级为 AES-256-GCM 加密文件），在环境变量中通过 `{{secret:KEY}}` 安全注入。

### 4. 高吞吐日志终端、架构洞察与桌面体验
- **虚拟化日志终端**：每服务独立有界环形缓冲（默认 3,000 行，可调至 20,000 行；正文上限 4 MiB，单行 64 KiB 截断）、50ms 批处理按需推流、UTF-8 优先 + GBK 回退自动解码防中文乱码、ANSI 色彩、`Ctrl+F` 关键词/级别检索、聚合日志与 TraceId 筛选、`localhost:PORT` 一键打开浏览器、日志导出。
- **架构概览与变更检测**：可视化展示多模块依赖拓扑、中间件（MySQL / Redis / Nacos / Kafka / LLM 等）与精简目录树；自动检测本模块及传递依赖模块的源码、构建文件或产物 JAR 变更并提示重启。
- **端口雷达**：扫描本机 TCP 监听端口，高亮端口冲突并支持一键终止占用进程。
- **桌面级细节**：单实例防重复打开并自动唤起主窗口、支持开机自启与静默启动至托盘、`Ctrl+K` 全局命令搜索、未保存配置防丢保护、内置离线 Geist / Geist Mono 字体与自定义字体字号，并原生支持 **简体中文 / English / 跟随系统** 即时切换（覆盖界面、托盘菜单与后端诊断提示）。

---

## 下载与安装

- 前往 [GitHub Releases](https://github.com/Venustar-ZL/StackDock/releases) 下载对应系统的文件。
  - **macOS 11+（Apple Silicon）** 下载 `StackDock_<version>_aarch64.dmg`，打开镜像并将 StackDock 拖入「应用程序」。该版本使用 ad hoc 签名，未经 Apple 公证，Gatekeeper 可能阻止首次打开。可用 `shasum -a 256 StackDock_0.2.0_aarch64.dmg` 核对同版 `SHA256SUMS.txt`。
  - **免安装便携版**：`stackdock.exe`（双击即用）
  - **安装向导版**：`StackDock_<version>_x64-setup.exe`（简体中文 / 英文 NSIS 安装器）
- 支持 Windows 10 / 11 x64。启动 StackDock 需要 [WebView2 Runtime](https://learn.microsoft.com/zh-cn/microsoft-edge/webview2/concepts/distribution)，无需安装 Rust。项目本身需要的 JDK、Node.js 或 Python 请另行准备。
- Windows 构建未签名，SmartScreen 可能提示风险。请从上方官方发布页下载，并在同一版本中下载 `SHA256SUMS.txt`。在下载目录用 PowerShell 计算所选文件的校验和，将结果与清单中同名文件逐字核对。来源不明或校验不符时请勿运行。

```powershell
Get-FileHash .\stackdock.exe -Algorithm SHA256
# 使用安装版时，将文件名替换成下载的版本
Get-FileHash .\StackDock_0.2.0_x64-setup.exe -Algorithm SHA256
```

## 首次运行

1. 打开 **工具链 → 自动探测本机**，检查项目需要的运行时和构建工具。未识别的工具链可手动添加。
2. 按 `Ctrl+O` 或点击 **导入项目**，选择你信任的项目根目录，勾选需要运行的服务，点击 **导入选中服务**。
3. 在 **服务台 → 配置与环境** 检查工作目录、预构建和启动命令。普通环境变量以明文保存在 SQLite，敏感值请使用 `{{secret:KEY}}` 引用。
4. 启动服务，在 **实时日志** 检查启动结果和端口。结束开发时点击 **停止全部**，关闭窗口默认会保留服务在托盘运行。

[版本记录](CHANGELOG.md) · [安全说明](SECURITY.md) · [第三方许可](THIRD_PARTY_NOTICES.md) · [贡献指南](CONTRIBUTING.md)

---

## 平台支持与项目边界

- **平台状态**：支持 **Windows 10 / 11 x64** 与 **macOS 11+（Apple Silicon / Intel）**。Windows 通过 Win32 Job Object 与 `GetExtendedTcpTable` 管理进程树和端口，macOS 通过进程组、`libproc`、CoreText 字体枚举、CoreFoundation 系统语言、Keychain 凭据库与原生 Overlay 标题栏 / Dock / 菜单栏深度适配。Linux 的进程组隔离与打包尚待实机验证，欢迎在 [#1](https://github.com/Venustar-ZL/StackDock/issues/1) 中反馈。
- **明确非目标**：不做代码编辑器、Git 客户端、JVM 断点调试器，不做容器/K8s 编排，也不向业务仓库注入配置文件。
- **已知限制**：
  - 带自定义 `doFirst` / `doLast` / `finalizedBy`、使用 Java 8 运行、声明 `mainModule` 或单命令启动多应用的 Gradle 任务仍回退由 Gradle 直接启动，停止时直接结束进程树。
  - Windows 系统关机或注销时，托管服务会随 Job Object 立即终止，不等待优雅停止。

---

## 从源码构建与验证

### 环境要求
- **Rust**：`stable` 工具链（Windows 需 `x86_64-pc-windows-msvc` + Visual Studio C++ 生成工具；macOS 需 Xcode Command Line Tools）
- **Node.js & pnpm**：推荐 Node.js 24 和 pnpm 10，与 CI 一致。前端构建会读取 Cargo 锁文件并生成离线许可清单，首次构建需要联网下载依赖。

### 常用命令（Windows PowerShell）

```powershell
# 1. 安装前端依赖并构建静态资源（首次编译 Rust 前必须执行一次）
pnpm --dir frontend install --frozen-lockfile
pnpm --dir frontend build

# 2. 运行前端单元测试与 Rust 回归测试
node --test frontend/tests/*.test.mjs
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo test --manifest-path src-tauri/Cargo.toml --locked
cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets -- -D warnings

# 3. 启动桌面热更新开发模式（在仓库根目录执行）
.\frontend\node_modules\.bin\tauri.cmd dev

# 4. 打包并核对便携版、NSIS 安装包和第三方许可
.\scripts\build-release.ps1 -OutputDirectory .release
.\scripts\test-release.ps1 -OutputDirectory .release
```

### 常用命令（macOS zsh / bash）

```bash
# 1. 安装前端依赖并构建静态资源（首次编译 Rust 前必须执行一次）
pnpm --dir frontend install --frozen-lockfile
pnpm --dir frontend build

# 2. 运行前端单元测试与 Rust 回归测试
node --test frontend/tests/*.test.mjs
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo test --manifest-path src-tauri/Cargo.toml --locked
cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets -- -D warnings

# 3. 启动桌面热更新开发模式（在仓库根目录执行）
./frontend/node_modules/.bin/tauri dev

# 4. 打包并核对 DMG 安装镜像、App Bundle 和第三方许可
./scripts/build-release-macos.sh -o .release-macos
./scripts/test-release-macos.sh -o .release-macos --test-app
```

---

## 目录结构

```text
StackDock/
├── CONTRIBUTING.md                 # 贡献指南
├── LICENSE-MIT / LICENSE-APACHE    # MIT OR Apache-2.0 双许可
├── docs/
│   ├── ARCHITECTURE.md             # 应用架构、服务生命周期与日志流
│   ├── PERFORMANCE.md              # Windows 内存数据与复测方法
│   └── assets/                     # README 展示截图
├── src-tauri/                      # Rust 桌面后端（纯 Tauri IPC，无 HTTP 服务）
│   ├── Cargo.toml                  # Release 瘦身配置 (LTO + strip + opt-level="s")
│   ├── tauri.conf.json             # 无边框窗口 & Windows NSIS 打包配置
│   ├── capabilities/default.json   # Tauri v2 最小权限声明
│   └── src/
│       ├── main.rs                 # 入口（兼作 Windows Ctrl+C 辅助进程）
│       ├── lib.rs                  # 单实例、开机自启、窗口按需创建与退出清理
│       ├── commands.rs             # Tauri IPC 命令层
│       ├── i18n.rs                 # 后端与系统托盘双语适配（zh-CN / en / 系统语言探测）
│       ├── process/                # 进程树、启停编排、日志管线、资源采样、变更检测与回归测试
│       ├── workflow.rs             # 启动集合、依赖拓扑排序与环境覆盖
│       ├── workflow_commands.rs    # 编排与一键诊断 IPC
│       ├── scanner.rs              # 目录扫描：Maven / Gradle / Node / Python / JAR
│       ├── toolchain.rs            # 工具链发现与三级优先级解析
│       ├── inspector.rs            # 服务架构、中间件与模块拓扑分析
│       ├── ports.rs                # 端口雷达
│       ├── db.rs                   # SQLite WAL 数据层与迁移
│       ├── secrets.rs              # 系统凭据库 + AES-256-GCM 降级
│       └── tray.rs                 # 系统托盘菜单、动态状态与窗口重建
├── frontend/                       # React 19 + TypeScript + Vite 6 + Tailwind v4
└── scripts/
    ├── build-release.ps1           # Windows 一键发布打包脚本
    └── build-release-macos.sh      # macOS DMG 一键发布打包脚本
```

---

## 开源协议

本项目采用 **[MIT](LICENSE-MIT)** 或 **[Apache-2.0](LICENSE-APACHE)** 双重许可协议（任选其一）：

- Copyright © 2026 [Venustar-ZL](https://github.com/Venustar-ZL)
- 欢迎通过 Issue 反馈问题或提交 PR，贡献前请先阅读 [CONTRIBUTING.md](CONTRIBUTING.md)。
