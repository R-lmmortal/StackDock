# StackDock 第三方许可 · Third-party notices

两端均可在 **系统设置 → 开源许可证** 离线阅读版权和许可全文。也可在[发布页](https://github.com/Venustar-ZL/StackDock/releases)下载对应平台的清单。编号指向文件后半部分的原文，多个包可以共用同一段文字。

Both platforms include the full notices offline under **Settings → Open source licenses**. Choose the matching release asset below. The index maps package versions to numbered texts, including notices shared by several packages.

| 平台 / Platform | v0.4.0 发布附件 / Release asset |
| --- | --- |
| Windows x64 · Portable / NSIS | [THIRD_PARTY_NOTICES.txt](https://github.com/Venustar-ZL/StackDock/releases/download/v0.4.0/THIRD_PARTY_NOTICES.txt) |
| macOS · Apple Silicon | [THIRD_PARTY_NOTICES-macos-aarch64.txt](https://github.com/Venustar-ZL/StackDock/releases/download/v0.4.0/THIRD_PARTY_NOTICES-macos-aarch64.txt) |
| macOS · Intel | [THIRD_PARTY_NOTICES-macos-x64.txt](https://github.com/Venustar-ZL/StackDock/releases/download/v0.4.0/THIRD_PARTY_NOTICES-macos-x64.txt) |

## 生成与核查 · Reproduction

在仓库根目录运行以下命令。生成文件位于 `frontend/dist/THIRD_PARTY_NOTICES.txt`。

```powershell
pnpm --dir frontend install --frozen-lockfile
pnpm --dir frontend build
node --test frontend/tests/notices.test.mjs
```

[生成脚本](scripts/generate-notices.mjs)优先使用 `STACKDOCK_TARGET`，默认取 Rust 宿主平台。脚本按目标平台筛选 Cargo 元数据，再合并 pnpm 生产依赖树和部分构建、测试依赖。仅 Windows 清单包含 NSIS。两个平台的本地文件同名，发布时为 macOS 文件加上平台后缀。升级依赖时请复核新增许可、来源以及下列补充文件。

The generator filters Cargo metadata by `STACKDOCK_TARGET` (defaulting to the Rust host) and reads the pnpm production tree. It includes selected build and test dependencies, generated CSS and runtime helpers. Only Windows includes NSIS. Both builds use the same local filename. Release packaging adds the macOS suffix. Review new licenses and the supplemental texts below when upgrading. Links in the Cargo index provide the unmodified source archives for MPL-2.0 components.

| Component | License source |
| --- | --- |
| Geist, Geist Mono | [Geist](https://github.com/vercel/geist-font) · SIL OFL 1.1, bundled `geist/LICENSE.txt` |
| React, React DOM, Scheduler, TanStack | MIT texts from the installed packages |
| Lucide React, Feather | ISC and [Feather MIT](scripts/licenses/feather.txt) from [v4.29.2](https://github.com/feathericons/feather/blob/v4.29.2/LICENSE) |
| Tauri plugins | Package notices plus Tauri MIT and Apache-2.0 texts |
| mac-notification-sys | [Apache-2.0](LICENSE-APACHE) under the crate’s MIT/Apache-2.0 license choice. The published crate omits the license files. |
| objc2 and related macOS crates | Package notices with a [supplemental MIT text](scripts/licenses/objc2.txt) for crates missing the workspace license |
| webview2-com, webview2-com-sys, webview2-com-macros | [MIT](scripts/licenses/webview2-rs.txt) from [webview2-rs](https://github.com/wravery/webview2-rs/blob/edc2caf886175ccaebe86078c9cfe1ae2a187328/LICENSE) |
| SQLite | [Public domain](https://sqlite.org/copyright.html) |
| Windows installer | [NSIS 3.13](scripts/licenses/nsis.txt), [nsis-tauri-utils 0.6.1](scripts/licenses/nsis-tauri-utils.txt) |

StackDock 自身的 [MIT](LICENSE-MIT) 或 [Apache-2.0](LICENSE-APACHE) 授权只适用于本项目代码。第三方组件各自保留其原有许可。

StackDock's dual license applies to its own code. Third-party components retain their respective licenses.
