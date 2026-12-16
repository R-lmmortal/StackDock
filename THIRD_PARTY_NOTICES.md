# StackDock 第三方许可 · Third-party notices

Windows x64 便携版和安装版在 **系统设置 → 开源许可证** 内提供可离线阅读的版权和许可全文。每个版本的发布附件还提供同一份 `THIRD_PARTY_NOTICES.txt`。编号指向文件后半部分的原文，多个包可以共用同一段文字。

Both Windows editions include the full notices offline under **Settings → Open source licenses**. Each release also ships the same `THIRD_PARTY_NOTICES.txt`. The index maps package versions to numbered texts, including notices shared by several packages.

## 生成与核查 · Reproduction

在仓库根目录运行以下命令。生成文件位于 `frontend/dist/THIRD_PARTY_NOTICES.txt`。

```powershell
pnpm --dir frontend install --frozen-lockfile
pnpm --dir frontend build
node --test frontend/tests/notices.test.mjs
```

[生成脚本](scripts/generate-notices.mjs)读取 Windows x64 Cargo 元数据和 pnpm 生产依赖树。清单还包含部分构建、测试依赖及安装器组件。升级依赖时请复核新增许可、来源以及下列补充文件。

The generator reads Windows x64 Cargo metadata and the installed pnpm production tree. The inventory also covers build and test dependencies, generated CSS, runtime helpers and installer components. Review new licenses and the supplemental texts below when upgrading. Links in the Cargo index provide the unmodified source archives for MPL-2.0 components.

| Component | License source |
| --- | --- |
| Geist, Geist Mono | [Geist](https://github.com/vercel/geist-font) · SIL OFL 1.1, bundled `geist/LICENSE.txt` |
| React, React DOM, Scheduler, TanStack | MIT texts from the installed packages |
| Lucide React, Feather | ISC and [Feather MIT](scripts/licenses/feather.txt) from [v4.29.2](https://github.com/feathericons/feather/blob/v4.29.2/LICENSE) |
| Tauri plugins | Package notices plus Tauri MIT and Apache-2.0 texts |
| webview2-com, webview2-com-sys, webview2-com-macros | [MIT](scripts/licenses/webview2-rs.txt) from [webview2-rs](https://github.com/wravery/webview2-rs/blob/edc2caf886175ccaebe86078c9cfe1ae2a187328/LICENSE) |
| SQLite | [Public domain](https://sqlite.org/copyright.html) |
| Windows installer | [NSIS 3.13](scripts/licenses/nsis.txt), [nsis-tauri-utils 0.6.1](scripts/licenses/nsis-tauri-utils.txt) |

StackDock 自身的 [MIT](LICENSE-MIT) 或 [Apache-2.0](LICENSE-APACHE) 授权只适用于本项目代码。第三方组件各自保留其原有许可。

StackDock's dual license applies to its own code. Third-party components retain their respective licenses.
