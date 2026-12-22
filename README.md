<div align="center">
  <img src="src-tauri/icons/128x128.png" width="84" height="84" alt="StackDock Logo" />
  <h1>StackDock</h1>
  <p><strong>面向本地全栈开发的轻量桌面服务控制台</strong></p>
  <p>
    一站式托管 <strong>Node.js 前端</strong> · <strong>Java 多模块后端（Maven / Gradle / JAR）</strong> · <strong>Python / Go 服务</strong><br />
    零侵入配置 · 多版本 JDK / Python / Go 切换 · Windows x64 与 macOS（Apple Silicon / Intel）
  </p>
  <p>
    <strong>简体中文</strong> · <a href="README_en.md">English</a>
  </p>
  <p><a href="#下载与安装">下载与安装</a> · <a href="docs/MACOS.md">Mac 首次打开</a> · <a href="CHANGELOG.md">版本记录</a></p>
  <p>
    <a href="https://github.com/Venustar-ZL/StackDock/actions/workflows/ci.yml"><img src="https://github.com/Venustar-ZL/StackDock/actions/workflows/ci.yml/badge.svg?branch=main" alt="Windows and macOS CI" /></a>
    <a href="https://github.com/Venustar-ZL/StackDock/actions/workflows/release.yml"><img src="https://github.com/Venustar-ZL/StackDock/actions/workflows/release.yml/badge.svg?branch=main&amp;event=workflow_dispatch" alt="Windows and macOS release validation" /></a>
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

**StackDock** 基于 **Rust + Tauri v2 + React 19 + SQLite WAL** 构建，专注做好「本地服务运行、日志与监控」这一件事。它不启动 LSP，不建立代码索引，只托管进程：

- **零侵入业务仓库**：项目、服务与工具链配置保存在本机 SQLite，业务目录中不会写入 `.stackdock*` 配置。密钥优先使用系统凭据管理器，降级机制见[安全说明](SECURITY.md)。
- **后台运行**　默认关闭窗口后，Rust 宿主继续管理服务并缓存日志。通过 Windows 托盘、macOS 菜单栏或 Dock 可重新打开窗口。
- **纯本地架构**：不启动内嵌 HTTP 服务，不占用任何额外端口，前后端全部通过 Tauri IPC 通信。

### 空载内存

| 测试环境 | 正常启动 30 秒后 | 关窗驻留约 60 秒后 | 统计口径 |
| --- | ---: | ---: | --- |
| Apple M4 · macOS 27.2.1 · v0.2.0 | 92.91 MiB | **36.36 MiB** | 宿主与 WebKit 物理内存占用，三轮中位数 |
| Windows 11 x64 · 200% 缩放 · 9a0886f | 180.64 MiB | **5.14 MiB** | 宿主与 WebView2 私有工作集，三轮中位数 |

两组测试均为空项目，未启动服务。系统计数器不同，请在同一平台内比较两种状态。Windows 开窗后的数字主要随 WebView2 GPU 进程波动，约 2 分钟后稳定在 135–142 MiB。[实测数据与复测方法](docs/PERFORMANCE.md) · [应用架构](docs/ARCHITECTURE.md)

### 与常见方式的差异

StackDock 不替代代码编辑器，也不替代 Docker 运行数据库与中间件，只负责把本机源码服务稳稳跑起来。

| 维度 | StackDock | 重型 IDE Services 面板 | 命令行脚本 / 终端复用 | Docker Compose |
| --- | --- | --- | --- | --- |
| Windows 11 空载内存 | 托盘约 5 MiB，开窗稳定后约 135–142 MiB | 同时跑多模块常占数 GB | 极低，但缺少图形化视图 | 需常驻容器引擎与虚拟机 |
| 多模块与多 JDK | 自动扫描 Maven / Gradle，按服务隔离 JDK 8/17/21 | 支持完整，但绑定重型工程索引 | 需手动维护环境变量脚本 | 需为各服务维护镜像与卷挂载 |
| 进程清理 | Windows 使用 Job Object，macOS 使用进程组 | 偶发残留子进程或守护进程 | 强制关闭终端常残留孤儿进程 | 随容器生命周期统一回收 |
| 业务仓库侵入 | 零侵入，配置只存本机 SQLite | 依赖 `.idea/` 等工程目录 | 常需在仓库放启动脚本或配置 | 需维护 `compose.yml` 与 `Dockerfile` |
| 日志与排错 | 实时过滤、聚合、TraceId 检索、GBK 防乱码 | 能力完整 | 依赖终端滚屏与手动 grep | 需 `docker compose logs` 组合过滤 |

---

## 界面预览

### macOS · 运行总览

在 Apple Silicon Mac 上使用 v0.2.0 启动两个 Node.js 服务、一个 Python 服务和一个 Java JAR。总览中的内存数值来自这四个示例服务，应用自身的空载数据见[性能测量](docs/PERFORMANCE.md)。

![macOS 深色运行总览，四个示例服务全部运行，右侧为活动记录](docs/assets/macos-overview.jpg)

<details>
<summary>查看 macOS 浅色监控、Windows 进程树与模块拓扑</summary>

#### macOS · Java 服务监控

![macOS 浅色监控页，显示 Java 服务内存、CPU 趋势、进程和 8080 监听端口](docs/assets/macos-monitor-light.jpg)

#### Windows v0.1.0 · 实时监控与进程树

![深色监控视图](docs/assets/monitor-dark.png)

#### Windows v0.1.0 · 模块拓扑与架构概览

![浅色架构概览](docs/assets/overview-light.png)

</details>

---

## 核心能力

### 1. 全栈项目扫描与多模块托管
- **Java 多模块**：原生支持 **Maven 多模块**（`-pl <module>` / `mvnw.cmd` / `./mvnw`）、**Gradle 多项目**（`:<module>:bootRun` / `gradlew.bat` / `./gradlew`）与可执行 JAR；自动识别 `spring.application.name`、启动类、COLA / DDD 分层模块与库模块，过滤不可启动的子库。
- **Node.js 前端**：自动识别 `pnpm` / `yarn` / `npm` / `bun` 脚本与常见开发端口。
- **Python 服务**：一等支持 **FastAPI / Uvicorn、Django、Flask、Streamlit 与自定义 Python 脚本**；启动时自动激活项目 `.venv` / `venv` / `.conda` 虚拟环境，也可为项目或服务指定 Conda 环境并运行其激活脚本，注入 `PYTHONUNBUFFERED=1`、`PYTHONUTF8=1` 与彩色输出，并修正 Uvicorn `stderr` 的 `INFO:` 日志级别归类。
- **Go 服务**：读取 `go.mod` / `go.work`，为每个 `package main` 生成 `go run` 启动项，识别 Gin、Echo、Fiber、Kratos、go-zero 等框架和常见端口配置；源码或 `go.mod` 变更后提示重启，并正确归类标准库 `log`、`slog`、zap 写到 `stderr` 的日志级别。
- **目录一键导入、增量重扫与配置包迁移**：选择项目根目录即可自动扫描全部候选服务并推荐启动项；支持目录增量重扫差异对比，以及脱敏后的项目配置包导入/导出。

### 2. 多版本工具链按需隔离（不污染系统环境变量）
- 自动发现本机 **JDK（8 / 11 / 17 / 21+）**、**Maven**、**Gradle**、**Node.js**、**Python（系统 / `uv` / `pyenv` / Conda，自动跳过 Windows Store 占位别名）** 与 **Go**。
- 列出版本管理器安装的全部版本，不限于当前启用的一个。支持 **vfox**、nvm / nvm-windows、fnm、Volta、mise、asdf、SDKMAN! 和 jabba，并识别 vfox 与 nvm-windows 的自定义安装目录。
- **三级优先级解析**：JDK、Python、Node.js 和 Go 均按 `服务级覆盖 > 项目级默认 > 全局默认 > 系统 PATH` 选择（Python 服务自带的 `.venv` 排在项目级默认之前），仅向目标子进程注入 `JAVA_HOME` / `PATH`，绝不改动全局系统环境变量。

### 3. 可靠的进程树与构建编排
- **Windows 进程树清理**：服务在开始执行前绑定独立的 **Win32 Job Object**（`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`），停止服务、停止全部或退出软件时一并清理受管子进程。
- **macOS 进程管理**　每个服务使用独立进程组。通过系统接口采集内存、CPU 和监听端口。
- **优雅停止**　对支持优雅停止的服务，Windows 发送 `Ctrl+C`，macOS 发送 `SIGTERM`。最多等待 3 秒，再清理剩余进程。
- **Gradle 去常驻**：常规 `bootRun` / `run` 仅用 Gradle 完成编译，应用主进程由 StackDock 直接托管运行，省去常驻 Gradle 守护开销并支持优雅停止。
- **项目编排、就绪探测与健康监控**：支持保存「启动集合」、配置显式服务依赖、预览启动计划与启动前一键预检，按依赖拓扑分批并行启动，在每个服务上实时显示排队、构建、等待端口和就绪耗时，支持 TCP 端口、本机 HTTP 路径与日志正则就绪探测（构建耗时不计入 60 秒等待上限）；支持异常退出自动重试、一键定位失败日志，以及可选的后台 HTTP / TCP 健康检查（保留最近 60 次检查历史、成功率与平均延迟）。
- **环境切换与安全凭据**：支持项目级运行环境覆盖；敏感密钥存入系统凭据库（不可用时自动降级为 AES-256-GCM 加密文件），在环境变量中通过 `{{secret:KEY}}` 安全注入。

### 4. 高吞吐日志终端、架构洞察与桌面体验
- **虚拟化日志终端**：每服务独立有界环形缓冲（默认 3,000 行，可调至 20,000 行；正文上限 4 MiB，单行 64 KiB 截断）、50ms 批处理按需推流、UTF-8 优先 + GBK 回退自动解码防中文乱码、ANSI 色彩、`Ctrl+F`（macOS 用 `⌘F`）关键词/级别检索、上一个/下一个错误跳转、聚合日志与 TraceId 筛选、`localhost:PORT` 一键打开浏览器、日志导出。
- **架构概览与变更检测**：可视化展示多模块依赖拓扑、中间件（MySQL / Redis / Nacos / Kafka / LLM 等）与精简目录树；自动检测本模块及传递依赖模块的源码、构建文件或产物 JAR 变更并提示重启。
- **Git 分支显示**：在项目和服务上显示所在分支。运行中的服务显示启动时的分支，工作目录随后切到其他分支时会标出。
- **端口雷达**：扫描本机 TCP 监听端口，高亮端口冲突并支持一键终止占用进程。
- **桌面级细节**：单实例防重复打开并自动唤起主窗口、支持开机自启与静默启动至托盘、可选后台原生系统通知与手动检查正式版更新、`Ctrl+K`（macOS 用 `⌘K`）查找并启停服务与启动集合、深色 / 浅色 / 跟随系统主题、未保存配置防丢保护、内置离线 Geist / Geist Mono 字体与自定义字体字号，并原生支持 **简体中文 / English / 跟随系统** 即时切换（覆盖界面、托盘菜单与后端诊断提示）。

---

## 下载与安装

从 [GitHub Releases](https://github.com/Venustar-ZL/StackDock/releases) 下载程序和同版校验清单。下表对应 v0.4.0，可直接下载 [SHA256SUMS.txt](https://github.com/Venustar-ZL/StackDock/releases/download/v0.4.0/SHA256SUMS.txt)。

| 平台 | 文件 | 操作 |
| --- | --- | --- |
| macOS 11+ · Apple Silicon | [StackDock_0.4.0_aarch64.dmg](https://github.com/Venustar-ZL/StackDock/releases/download/v0.4.0/StackDock_0.4.0_aarch64.dmg) | 打开镜像，拖入「应用程序」。请先读[校验和首次打开指南](docs/MACOS.md) |
| macOS 11+ · Intel | [StackDock_0.4.0_x64.dmg](https://github.com/Venustar-ZL/StackDock/releases/download/v0.4.0/StackDock_0.4.0_x64.dmg) | 同上 |
| Windows 10/11 x64 · 便携版 | [stackdock.exe](https://github.com/Venustar-ZL/StackDock/releases/download/v0.4.0/stackdock.exe) | 双击启动 |
| Windows 10/11 x64 · 安装版 | [StackDock_0.4.0_x64-setup.exe](https://github.com/Venustar-ZL/StackDock/releases/download/v0.4.0/StackDock_0.4.0_x64-setup.exe) | 按简体中文或英文向导安装 |

**macOS** 使用 ad hoc 签名，未经 Apple 公证，首次打开可能受 Gatekeeper 限制。请按「关于本机」显示的芯片选择镜像：M 系列选 `aarch64`，Intel 选 `x64`。

**Windows** 需要 [WebView2 Runtime](https://learn.microsoft.com/zh-cn/microsoft-edge/webview2/concepts/distribution)。便携版和安装版均未签名，SmartScreen 可能提示风险。在 PowerShell 中按下载的文件选择一条命令，将结果与同版清单核对。来源不明或校验不符时请勿运行。

```powershell
Get-FileHash .\stackdock.exe -Algorithm SHA256
Get-FileHash .\StackDock_0.4.0_x64-setup.exe -Algorithm SHA256
```

## 首次运行

1. 打开 **工具链 → 自动探测本机**，检查项目需要的运行时和构建工具。未识别的工具链可手动添加。
2. 按 `Ctrl+O`（macOS 用 `⌘O`）或点击 **导入项目**，选择你信任的项目根目录，勾选需要运行的服务，点击 **导入选中服务**。
3. 在 **服务台 → 配置与环境** 检查工作目录、预构建和启动命令。普通环境变量以明文保存在 SQLite，敏感值请使用 `{{secret:KEY}}` 引用。
4. 启动服务，在 **实时日志** 检查启动结果和端口。结束开发时点击 **停止全部**，默认关闭窗口后服务仍在后台运行。macOS 上按 `⌘Q` 可完全退出。

[版本记录](CHANGELOG.md) · [安全说明](SECURITY.md) · [第三方许可](THIRD_PARTY_NOTICES.md) · [贡献指南](CONTRIBUTING.md)

---

## 平台支持与项目边界

- v0.4.0 提供 Windows 10/11 x64、macOS Apple Silicon 和 macOS Intel 安装包。macOS 最低系统版本设为 11.0，实机测试环境见[性能记录](docs/PERFORMANCE.md)。
- Intel 版只在 GitHub 的 macOS 26 Intel 机器上做过自动化测试，界面尚未人工检查。Linux 尚未实机验证，本版未提供安装包。可在 [#1](https://github.com/Venustar-ZL/StackDock/issues/1) 反馈需求。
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

# 5. 可选：测量开窗、最小化、托盘等状态的内存（会自动开关窗口，先退出其他 StackDock 实例）
.\scripts\measure-memory-windows.ps1 -Exe .\.release\stackdock.exe -OutCsv .\mem-states.csv -Mode states
```

### 常用命令（macOS zsh / bash）

完整测试会启动 Java、Node.js 和 Python 示例服务。请先核对[集成测试环境要求](CONTRIBUTING.md#本地开发与校验)。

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
│   ├── MACOS.md / MACOS_en.md      # macOS 安装与首次运行
│   ├── PERFORMANCE.md              # Windows 与 macOS 空载内存实测
│   ├── measurements/               # 内存实测逐进程原始数据（CSV）
│   └── assets/                     # README 展示截图
├── src-tauri/                      # Rust 桌面后端（纯 Tauri IPC，无 HTTP 服务）
│   ├── Cargo.toml                  # Release 瘦身配置 (LTO + strip + opt-level="s")
│   ├── tauri.conf.json             # 窗口、版本与双平台打包配置
│   ├── capabilities/default.json   # Tauri v2 最小权限声明
│   └── src/
│       ├── main.rs                 # 入口（兼作 Windows Ctrl+C 辅助进程）
│       ├── lib.rs                  # 单实例、开机自启、窗口按需创建与退出清理
│       ├── commands/               # Tauri IPC 命令层，按功能区分文件
│       ├── git.rs                  # 读取工作目录所在的 Git 分支
│       ├── i18n.rs                 # 后端与系统托盘双语适配（zh-CN / en / 系统语言探测）
│       ├── process/                # 进程树、启停编排、日志管线、资源采样、变更检测与回归测试
│       ├── workflow.rs             # 启动集合、依赖拓扑排序与环境覆盖
│       ├── workflow_commands.rs    # 编排与一键诊断 IPC
│       ├── scanner/                # 目录扫描：Maven / Gradle / Node / Python / Go / JAR，按构建工具分文件
│       ├── rescan.rs               # 已有项目增量重扫描与差异对比
│       ├── bundle/                 # .stackdock.json 项目配置包脱敏导出与重锚导入
│       ├── toolchain/              # 工具链发现与三级优先级解析，按工具链类型列出候选目录
│       ├── inspector/              # 服务架构、中间件与模块拓扑分析，按服务类型收集模块
│       ├── ports.rs                # 端口雷达
│       ├── db/                     # SQLite WAL 数据层与迁移，按数据表分文件
│       ├── secrets.rs              # 系统凭据库 + AES-256-GCM 降级
│       ├── notifications.rs        # 可选后台原生系统通知
│       ├── updates.rs              # 手动查询 GitHub Releases 正式版更新
│       └── tray.rs                 # 系统托盘菜单、动态状态与窗口重建
├── frontend/                       # React 19 + TypeScript + Vite 6 + Tailwind v4
└── scripts/
    ├── build-release.ps1           # Windows 一键发布打包脚本
    ├── build-release-macos.sh      # macOS DMG 一键发布打包脚本
    └── measure-memory-windows.ps1  # Windows 发布版与 WebView2 进程内存测量
```

---

## 开源协议

本项目采用 **[MIT](LICENSE-MIT)** 或 **[Apache-2.0](LICENSE-APACHE)** 双重许可协议（任选其一）：

- Copyright © 2026 [Venustar-ZL](https://github.com/Venustar-ZL)
- 欢迎通过 Issue 反馈问题或提交 PR，贡献前请先阅读 [CONTRIBUTING.md](CONTRIBUTING.md)。

---

## 社区

感谢 [LINUX DO](https://linux.do) 社区佬友们的反馈与建议。
