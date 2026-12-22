# 在 Mac 上安装 StackDock

[返回 README](../README.md) · [English](MACOS_en.md) · [安全说明](../SECURITY.md)

## 1. 选择安装包

在苹果菜单  中打开「关于本机」，确认系统为 macOS 11 或更高版本。「芯片」一栏显示 Apple M 系列时下载 `aarch64` 镜像，「处理器」一栏显示 Intel 时下载 `x64` 镜像。Intel 版只在 GitHub 的 macOS 26 Intel 机器上做过自动化测试，界面尚未人工检查。

| 从 [v0.4.0 发布页](https://github.com/Venustar-ZL/StackDock/releases/tag/v0.4.0) 下载 | 用途 |
| --- | --- |
| [StackDock_0.4.0_aarch64.dmg](https://github.com/Venustar-ZL/StackDock/releases/download/v0.4.0/StackDock_0.4.0_aarch64.dmg) | Apple Silicon 安装镜像 |
| [StackDock_0.4.0_x64.dmg](https://github.com/Venustar-ZL/StackDock/releases/download/v0.4.0/StackDock_0.4.0_x64.dmg) | Intel 安装镜像 |
| [SHA256SUMS.txt](https://github.com/Venustar-ZL/StackDock/releases/download/v0.4.0/SHA256SUMS.txt) | 同一版本的校验清单 |

## 2. 核对文件

将镜像和校验清单放在同一目录。以下示例使用「下载」文件夹。在终端中运行以下命令，只核对 macOS 镜像。Intel 用户请把文件名中的 `aarch64` 换成 `x64`。

```bash
cd ~/Downloads
grep -F '  StackDock_0.4.0_aarch64.dmg' SHA256SUMS.txt | shasum -a 256 -c -
```

应看到 `StackDock_0.4.0_aarch64.dmg: OK`。若无输出、提示找不到文件或校验失败，请停止安装，检查下载来源、版本和文件名。校验和只能确认文件与清单一致。

## 3. 安装和首次打开

1. 双击 DMG，把 **StackDock** 拖到 **Applications（应用程序）**。复制完成后推出镜像，从「应用程序」启动 StackDock。
2. v0.4.0 使用 ad hoc 签名，未经 Apple 公证。如果系统仅提示无法验证开发者或无法检查恶意软件，请先确认下载来源和校验结果。只有在你信任该版本且接受风险时，才按 [Apple 官方指引](https://support.apple.com/zh-cn/102445)操作。
3. 尝试打开一次后，进入「系统设置 → 隐私与安全性」，在安全性区域找到 StackDock，点「仍要打开」，再次核对应用名称并确认。较早系统的入口在「系统偏好设置 → 安全性与隐私 → 通用」。

**如果系统报告应用已损坏、将损坏电脑或检测到恶意软件，请停止安装。** 不要关闭 Gatekeeper。由组织管理的 Mac 可能需要管理员协助。

## 4. 启动第一个服务

![StackDock 在 macOS 上的首次运行窗口，显示选择目录、探测 JDK 和新建项目组三个入口](assets/macos-first-run.jpg)

1. 按 `⌘4` 打开「工具链」，点「自动探测本机」。运行 StackDock 本身无需安装 Rust。请准备项目所需的 JDK、Node.js、Python 或 Go，未识别的版本可手动添加。
2. 按 `⌘O` 选择可信项目的根目录，扫描并导入所需服务。在「服务台」核对工作目录、启动命令、预构建命令和端口，再点「启动」。
3. 查看实时日志。按 `⌘3` 打开「端口雷达」检查监听端口，按 `⌘1` 返回服务台，按 `⌘K` 搜索服务。
4. 默认情况下，关闭窗口后服务继续运行。点 Dock 图标或通过菜单栏重新打开。只想停服务时点「停止全部」，完全退出请按 `⌘Q`。

[内存测量与复测方法](PERFORMANCE.md) · [第三方许可](../THIRD_PARTY_NOTICES.md)
