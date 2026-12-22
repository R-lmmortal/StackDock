<div align="center">
  <img src="src-tauri/icons/128x128.png" width="84" height="84" alt="StackDock Logo" />
  <h1>StackDock</h1>
  <p><strong>Lightweight Desktop Service Dock for Local Full-Stack Development</strong></p>
  <p>
    Manage <strong>Node.js frontends</strong> · <strong>Java multi-module backends (Maven / Gradle / JAR)</strong> · <strong>Python and Go services</strong> in one place<br />
    Local configuration · Multiple JDKs, Python runtimes and Go SDKs · Windows x64 and macOS (Apple Silicon / Intel)
  </p>
  <p>
    <a href="README.md">简体中文</a> · <strong>English</strong>
  </p>
  <p><a href="#download--install">Download &amp; install</a> · <a href="docs/MACOS_en.md">First launch on Mac</a> · <a href="CHANGELOG.md">Changelog</a></p>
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

## Why StackDock?

Running multiple microservices alongside frontend apps inside a heavyweight IDE Services panel easily consumes gigabytes of RAM, while ad-hoc terminal scripts lack structured log filtering, per-service JDK isolation, and reliable process-tree teardown (leaving behind orphan `java.exe` / `node.exe` / `python.exe` processes on Windows).

Built with **Rust + Tauri v2 + React 19 + SQLite WAL**, **StackDock** focuses strictly on doing local service lifecycle, logging, and observability exceptionally well. It runs no language server and builds no code index; it only hosts processes:

- **Local configuration**: Project, service and toolchain metadata stays in local SQLite, outside your repositories. Secrets use the OS credential manager when available. See the [security policy](SECURITY.md) for fallback behavior.
- **Background operation** keeps the Rust host running after the window closes. Reopen it from the Windows tray, macOS menu bar or Dock to inspect buffered logs.
- **Pure local IPC**: No embedded HTTP server and no extra listening port — frontend and backend communicate exclusively over Tauri IPC.

### Idle memory

| Test environment | 30 s after launch | About 60 s after closing the window | Metric |
| --- | ---: | ---: | --- |
| Apple M4 · macOS 27.2.1 · v0.2.0 | 92.91 MiB | **36.36 MiB** | Host and WebKit physical footprint, median of three runs |
| Windows 11 x64 · 200% scaling · 9a0886f | 180.64 MiB | **5.14 MiB** | Host and WebView2 private working set, median of three runs |

Both tests used an empty project list with no running services. The counters differ across systems, so compare the two states within each platform. On Windows the open-window figure moves mostly with the WebView2 GPU process and settles at 135–142 MiB after about 2 minutes. [Measurements and methodology](docs/PERFORMANCE.md) · [Architecture](docs/ARCHITECTURE.md)

### Where StackDock Fits

StackDock does not replace your code editor or Docker for databases and middleware. It focuses strictly on running local source-based services reliably.

| Aspect | StackDock | IDE Services Panel | Shell Scripts / Terminal Multiplexers | Docker Compose |
| --- | --- | --- | --- | --- |
| Windows 11 idle memory | ~5 MiB in tray (~135–142 MiB once the open window settles) | Often several GB across multi-module workspaces | Minimal, with no dedicated GUI | Requires container daemon and VM |
| Multi-module & JDKs | Auto-scans Maven/Gradle; per-service JDK 8/17/21 | Full support, tied to heavy IDE indexing | Manual env scripts per service | Requires images and volume mounts |
| Process cleanup | Job Objects on Windows and process groups on macOS | Occasional lingering daemons or child processes | Closing terminals often leaves orphan processes | Managed cleanly by container lifecycle |
| Repo intrusion | None; config stays in local SQLite | Uses `.idea/` or workspace files | Often adds scripts or Procfiles to repos | Requires `compose.yml` and Dockerfiles |
| Log inspection | Live filters, aggregation, TraceId search, UTF-8/GBK decoding | Full built-in console | Terminal scrollback and manual grep | `docker compose logs` filtering |

---

## Screenshots

### macOS · Running services

This v0.2.0 session on Apple Silicon runs two Node.js services, one Python service and one Java JAR. The memory total in Overview belongs to those four sample services. See [idle measurements](docs/PERFORMANCE.md) for StackDock itself.

![Dark macOS overview with four running services and their activity history](docs/assets/macos-overview-en.jpg)

<details>
<summary>See the macOS service monitor, Windows process tree and module topology</summary>

#### macOS · Java service monitor

![Light macOS monitor showing the Java process, memory and CPU trends, and port 8080](docs/assets/macos-monitor-light-en.jpg)

#### Windows v0.1.0 · Resource monitor and process tree

![Dark service monitor](docs/assets/monitor-dark.png)

#### Windows v0.1.0 · Module topology and architecture

![Light architecture overview](docs/assets/overview-light.png)

</details>

---

## Key Features

### 1. Full-Stack Project Discovery & Multi-Module Hosting
- **Java Multi-Module**: First-class support for **Maven multi-module** (`-pl <module>` / `mvnw.cmd` / `./mvnw`), **Gradle multi-project** (`:<module>:bootRun` / `gradlew.bat` / `./gradlew`), and executable JARs. Automatically extracts `spring.application.name`, main entry classes, COLA / DDD layers, and filters out non-runnable library modules.
- **Node.js Frontends**: Detects `pnpm` / `yarn` / `npm` / `bun` dev scripts and expected ports automatically.
- **Python Services**: First-class support for **FastAPI / Uvicorn, Django, Flask, Streamlit, and custom Python scripts**. Automatically activates `.venv` / `venv` / `.conda`, or a Conda environment chosen for the project or service including its activation scripts. Injects `PYTHONUNBUFFERED=1`, `PYTHONUTF8=1`, and ANSI color output, and fixes Uvicorn `stderr` `INFO:` log classification.
- **Go Services**: Reads `go.mod` / `go.work` and offers a `go run` command for every `package main`. Detects Gin, Echo, Fiber, Kratos, go-zero and other frameworks, along with common port settings. Suggests a restart when sources or `go.mod` change, and assigns the right level to standard `log`, `slog` and zap output on `stderr`.
- **Directory Import, Incremental Rescan & Portable Bundles**: Point StackDock at any repo root to discover runnable services with smart recommendations, diff incremental changes via project rescan, or export/import redacted project bundles.

### 2. Per-Service Toolchain Isolation (Zero System Env Pollution)
- Auto-discovers installed **JDKs (8 / 11 / 17 / 21+)**, **Maven**, **Gradle**, **Node.js**, **Go**, and **Python** (system / `uv` / `pyenv` / Conda, automatically skipping Windows Store stub aliases).
- Lists every version installed by a version manager, not only the active one. Supports **vfox**, nvm / nvm-windows, fnm, Volta, mise, asdf, SDKMAN! and jabba, including custom install directories set in vfox and nvm-windows.
- **3-Tier Resolution Priority**: `Service Override > Project Default > Global Default > System PATH` for JDKs, Python, Node.js and Go (a Python service's own `.venv` comes before the project default) — applied strictly via child-process `JAVA_HOME` / `PATH` injection without touching system environment variables.

### 3. Reliable Process-Tree Teardown & Workflow Orchestration
- **Windows process trees**: StackDock attaches services to individual **Win32 Job Objects** (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`) before execution to clean up managed descendants on Stop, Stop All or Exit.
- **macOS process management** uses a separate process group per service and tracks memory, CPU and listening ports.
- **Graceful shutdown** sends `Ctrl+C` on Windows or `SIGTERM` on macOS for supported services. StackDock waits up to three seconds before stopping remaining processes.
- **Daemonless Gradle Runs**: Standard `bootRun` / `run` tasks compile via Gradle while StackDock hosts the application JVM directly — eliminating lingering Gradle daemon memory and restoring clean `Ctrl+C` / `SIGTERM` shutdown.
- **Workflows, Readiness Probes & Health Monitoring**: Save reusable **Launch Sets**, declare explicit inter-service dependencies, preview launch plans with preflight checks, and launch in topological waves, with each service showing whether it is queued, building, waiting for its port or ready; readiness probes cover TCP ports, loopback HTTP paths, or log patterns (prebuild time excluded from the 60s readiness timeout); includes auto-retry on crash, one-click jumps to the failing log line, and optional background HTTP/TCP health monitoring (retaining the last 60 checks with success rate and mean latency).
- **Environments & Secret Vault**: Switch project-level environment variable profiles; store sensitive tokens in the OS keyring (with automatic AES-256-GCM encrypted file fallback) and inject them safely via `{{secret:KEY}}`.

### 4. High-Throughput Logs, Architecture Insights & Desktop Craft
- **Virtualized Log Terminal**: Bounded per-service ring buffer (default 3,000 lines, configurable up to 20,000; 4 MiB text cap, 64 KiB single-line truncation), 50ms batched push, UTF-8 with GBK fallback to prevent garbled CJK output on Windows, full ANSI colors, `Ctrl+F` (`⌘F` on macOS) search & level filters, previous/next error navigation, aggregated multi-service logs with TraceId search, clickable `localhost:PORT` links, and `.log` export.
- **Architecture Overview & Staleness Detection**: Visualizes multi-module dependency graphs, detected middleware (MySQL / Redis / Nacos / Kafka / LLM, etc.), and a concise directory tree; flags running services when source files, build scripts, or JAR artifacts change across transitive dependencies.
- **Git Branches**: Shows the branch of each project and service. A running service keeps the branch it was started from and flags a later switch in its working directory.
- **Port Radar**: Scans local TCP listening sockets, highlights port conflicts blocking configured services, and lets you terminate conflicting processes safely.
- **Desktop Polish**: Single-instance activation, launch at login & silent tray startup, optional background native notifications & on-demand GitHub stable update checks, `Ctrl+K` (`⌘K` on macOS) to find, start and stop services and launch sets, dark / light / system themes, unsaved config guard, bundled offline Geist / Geist Mono fonts with customizable font family & sizing, and built-in **English / 简体中文 / Follow System** instant switching across UI, system tray, and backend diagnostics.

---

## Download & Install

Download the app and checksums from the same [GitHub release](https://github.com/Venustar-ZL/StackDock/releases). For the v0.4.0 files below, use [SHA256SUMS.txt](https://github.com/Venustar-ZL/StackDock/releases/download/v0.4.0/SHA256SUMS.txt).

| Platform | File | Installation |
| --- | --- | --- |
| macOS 11+ · Apple Silicon | [StackDock_0.4.0_aarch64.dmg](https://github.com/Venustar-ZL/StackDock/releases/download/v0.4.0/StackDock_0.4.0_aarch64.dmg) | [Verify the download](docs/MACOS_en.md), open the image and drag StackDock into Applications |
| macOS 11+ · Intel | [StackDock_0.4.0_x64.dmg](https://github.com/Venustar-ZL/StackDock/releases/download/v0.4.0/StackDock_0.4.0_x64.dmg) | Same as above |
| Windows 10/11 x64 · Portable | [stackdock.exe](https://github.com/Venustar-ZL/StackDock/releases/download/v0.4.0/stackdock.exe) | Double-click to launch |
| Windows 10/11 x64 · Installer | [StackDock_0.4.0_x64-setup.exe](https://github.com/Venustar-ZL/StackDock/releases/download/v0.4.0/StackDock_0.4.0_x64-setup.exe) | Follow the English or Simplified Chinese installation wizard |

For **macOS**, check the chip in About This Mac: choose `aarch64` for Apple M-series chips or `x64` for Intel. Both images use ad hoc signing and have no Apple notarization. Gatekeeper may block the [first launch](docs/MACOS_en.md).

**Windows** requires the [WebView2 Runtime](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution). Both Windows builds are unsigned and may trigger SmartScreen. Run the matching PowerShell command and compare the output with the same release's checksum list. Stop if the source is uncertain or the hash differs.

```powershell
Get-FileHash .\stackdock.exe -Algorithm SHA256
Get-FileHash .\StackDock_0.4.0_x64-setup.exe -Algorithm SHA256
```

## First run

1. Choose **Toolchains → Auto-Detect**. Add missing runtimes or build tools manually.
2. Press `Ctrl+O` (`⌘O` on macOS) or click **Import Project**, choose a trusted repository and import the services you want.
3. Review working directories, pre-build and startup commands in the service configuration. Ordinary environment values are stored in SQLite as plain text. Use `{{secret:KEY}}` for credentials.
4. Start the service and check its logs and ports. Use **Stop All** when finished. Services keep running in the background when you close the window by default. On macOS, press `⌘Q` to quit.

[Changelog](CHANGELOG.md) · [Security](SECURITY.md) · [Third-party notices](THIRD_PARTY_NOTICES.md) · [Contributing](CONTRIBUTING.md)

---

## Platform Support & Scope

- v0.4.0 ships Windows x64 builds for Windows 10/11 and macOS builds for Apple Silicon and Intel. The macOS deployment target is 11.0. See the [test environment](docs/PERFORMANCE.md).
- The Intel build has only been through automated tests on GitHub macOS 26 Intel machines; its interface has not been checked by hand. Linux remains unverified and has no installer in this release. Share feedback in [#1](https://github.com/Venustar-ZL/StackDock/issues/1).
- **Explicit Non-Goals**: StackDock is not a code editor, Git client, JVM debugger, or container/Kubernetes orchestrator, and never writes config files into user repos.
- **Known Limitations**:
  - Gradle tasks with custom `doFirst` / `doLast` / `finalizedBy` hooks, Java 8 runtimes, `mainModule`, or multi-app commands fall back to running directly through Gradle and use the platform’s process cleanup mechanism on stop.
  - On Windows OS shutdown/logoff, managed child processes terminate immediately with the Job Object rather than waiting for graceful hooks.

---

## Building from Source

### Prerequisites
- **Rust**: `stable` toolchain (`x86_64-pc-windows-msvc` + Visual Studio C++ Build Tools on Windows; Xcode Command Line Tools on macOS)
- **Node.js & pnpm**: Use Node.js 24 and pnpm 10 to match CI. Building the frontend also reads Cargo metadata to generate offline notices. The first build downloads dependencies.

### Commands (Windows PowerShell)

```powershell
# 1. Install frontend dependencies and build embedded assets (required before Rust builds)
pnpm --dir frontend install --frozen-lockfile
pnpm --dir frontend build

# 2. Run frontend unit tests, Rust test suite, and Clippy
node --test frontend/tests/*.test.mjs
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo test --manifest-path src-tauri/Cargo.toml --locked
cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets -- -D warnings

# 3. Start desktop dev mode with hot reload (from repo root)
.\frontend\node_modules\.bin\tauri.cmd dev

# 4. Build and verify the portable exe, NSIS installer and license bundle
.\scripts\build-release.ps1 -OutputDirectory .release
.\scripts\test-release.ps1 -OutputDirectory .release

# 5. Optional: measure memory while open, minimized and in the tray (opens and closes windows; quit other StackDock instances first)
.\scripts\measure-memory-windows.ps1 -Exe .\.release\stackdock.exe -OutCsv .\mem-states.csv -Mode states
```

### Commands (macOS zsh / bash)

The [integration test](src-tauri/tests/macos_live_verify.rs) uses JDK 11+ with `javac` and `jar`, Maven, Node.js with npm, Python 3, and Go 1.20+. It starts local services and tests credential storage.

```bash
# 1. Install frontend dependencies and build embedded assets (required before Rust builds)
pnpm --dir frontend install --frozen-lockfile
pnpm --dir frontend build

# 2. Run frontend unit tests, Rust test suite, and Clippy
node --test frontend/tests/*.test.mjs
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo test --manifest-path src-tauri/Cargo.toml --locked
cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets -- -D warnings

# 3. Start desktop dev mode with hot reload (from repo root)
./frontend/node_modules/.bin/tauri dev

# 4. Build and verify the macOS DMG, app bundle and license notices
./scripts/build-release-macos.sh -o .release-macos
./scripts/test-release-macos.sh -o .release-macos --test-app
```

---

## Repository Structure

```text
StackDock/
├── CONTRIBUTING.md                 # Contribution guidelines
├── LICENSE-MIT / LICENSE-APACHE    # Dual license (MIT OR Apache-2.0)
├── docs/
│   ├── ARCHITECTURE.md             # App architecture, service lifecycle and log delivery
│   ├── MACOS.md / MACOS_en.md      # Installing and opening StackDock on macOS
│   ├── PERFORMANCE.md              # Windows and macOS idle memory measurements
│   ├── measurements/               # Per-process raw memory samples (CSV)
│   └── assets/                     # README screenshots
├── src-tauri/                      # Rust desktop backend (pure Tauri IPC, no HTTP server)
│   ├── Cargo.toml                  # Release size optimization (LTO + strip + opt-level="s")
│   ├── tauri.conf.json             # Window settings, version and platform packaging
│   ├── capabilities/default.json   # Tauri v2 minimal capability permissions
│   └── src/
│       ├── main.rs                 # Entrypoint (doubles as Windows Ctrl+C helper)
│       ├── lib.rs                  # Single-instance, autostart, on-demand window & cleanup
│       ├── commands/               # Tauri IPC commands, one file per feature area
│       ├── git.rs                  # Reads the Git branch of a working directory
│       ├── i18n.rs                 # Backend & system tray i18n (zh-CN / en / auto)
│       ├── process/                # Process trees, orchestration, logs, telemetry, staleness & tests
│       ├── workflow.rs             # Launch sets, topological dependencies & env profiles
│       ├── workflow_commands.rs    # Workflow IPC & config diagnostics
│       ├── scanner/                # Directory scanner: Maven / Gradle / Node / Python / Go / JAR
│       ├── rescan.rs               # Incremental project rescan & diff
│       ├── bundle/                 # Redacted .stackdock.json bundle export & import
│       ├── toolchain/              # Toolchain discovery & 3-tier resolution
│       ├── inspector/              # Architecture, middleware & module topology inspector
│       ├── ports.rs                # Port Radar
│       ├── db/                     # SQLite WAL persistence & migrations, one file per table
│       ├── secrets.rs              # OS keyring + AES-256-GCM encrypted fallback
│       ├── notifications.rs        # Optional background native OS notifications
│       ├── updates.rs              # On-demand GitHub Releases stable update check
│       └── tray.rs                 # System tray menu, live tooltip & window recreation
├── frontend/                       # React 19 + TypeScript + Vite 6 + Tailwind v4
└── scripts/
    ├── build-release.ps1           # Windows release packaging script
    ├── build-release-macos.sh      # macOS DMG release packaging script
    └── measure-memory-windows.ps1  # Memory sampling for the Windows release and its WebView2 processes
```

---

## License

Dual-licensed under either **[MIT](LICENSE-MIT)** or **[Apache-2.0](LICENSE-APACHE)** at your option:

- Copyright © 2026 [Venustar-ZL](https://github.com/Venustar-ZL)
- Issues and PRs are welcome — please read [CONTRIBUTING.md](CONTRIBUTING.md) before contributing.
