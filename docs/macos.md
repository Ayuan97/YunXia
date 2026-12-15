# 云匣 macOS 使用与构建说明

[下载云匣 0.7.1 通用版 DMG](https://github.com/Ayuan97/YunXia/releases/download/v0.7.1/YunXia_0.7.1_universal.dmg) · [查看发布说明与校验值](https://github.com/Ayuan97/YunXia/releases/tag/v0.7.1)

## 环境要求与安装

- 通用版包含 Apple Silicon 和 Intel 两种架构，最低系统版本为 macOS 11.0。Intel Mac 暂未实机测试。
- 双击打开 DMG，将 `YunXia.app` 拖入「应用程序」。也可直接运行构建目录中的 `YunXia.app`。
- 应用采用本地签名（ad hoc），未经 Apple 公证。

## 私有 OSS 配置

1. 在阿里云创建标准存储类型的 OSS 桶，将读写权限设为「私有」，开启**版本控制**。
2. 打开云匣「设置」，填写 **桶名（Bucket）**、**地域（Region）**、**AccessKey ID** 和 **AccessKey Secret**。
3. 建议使用仅能访问该桶的 RAM 用户密钥。

## 从 Finder 添加同步目录

1. 从 Finder 将普通文件夹拖入云匣窗口，或点击「本机同步」→「添加同步目录」→「浏览」，选择本地文件夹。
2. 确认云端目录和同步方向，点击「开始同步」。例如，[截图](images/macos-sync.png)中的 `/Users/Shared/产品设计` 对应云端的 `/产品设计`。
3. 在 Windows 或另一台 Mac 上连接同一个私有桶，映射到**同一个云端目录**。各设备的本地路径可以不同。

**双向同步会传播删除。** 选择「仅上传」或「仅下载」时，来源端删除文件后，目标端仍保留已有副本。未映射到本地目录的云端文件也可在应用内预览或按需下载。

## 大文件断点续传与批量重试

超过 **32 MiB** 的文件支持断点续传。

- 上传中断后，已映射的同步目录会在下次同步时自动续传。
- 手动上传中断后，需回到**原云端目录**，再次选择相同文件或整批文件。
- 整批重试时会自动跳过已确认内容一致的同名文件。同名文件内容不同或无法核对时，上传会停止，以免覆盖。

## 代码账户恢复与本地钥匙串

在「设置」→「代码账户」中添加或编辑账户，点击「保存并同步」。另一台电脑连接同一个私有 OSS 桶时会自动恢复账户。以后每次启动云匣，也会从该桶读取账户信息。需要手动恢复时，点击「设置」→「代码账户」→「从 OSS 恢复」。

新恢复的账户默认为手动模式。项目目录和草稿授权由各台电脑独立保留。浏览器会话不会迁移，需要在本机重新登录。

macOS 钥匙串用于保护本机凭据。**有权读取 OSS 中账户文件的人也能读取其中的令牌和托管私钥。** 请限制 `.yunxia/accounts/` 目录的读取权限。

## 菜单栏与快捷键

关闭主窗口后，云匣仍在后台运行。点击菜单栏图标可以重新打开窗口或退出云匣。

| 功能 | 快捷键 | 说明 |
| :--- | :--- | :--- |
| 打开随手记 | <kbd>Command</kbd> + <kbd>Option</kbd> + <kbd>N</kbd> | 全局快捷键，主窗口关闭后也可使用 |
| 打开搜索结果所在目录 | <kbd>Command</kbd> + <kbd>Return</kbd> | 在搜索结果列表中选中一项，按下后在云匣内打开所在目录并选中该项 |

## 源码构建

安装 Xcode Command Line Tools、Rust 稳定版和 Node.js 24（含 npm）后，在仓库根目录运行以下命令。

```bash
npm --prefix ui ci
npm --prefix ui run build
MACOSX_DEPLOYMENT_TARGET=11.0 npx --yes @tauri-apps/cli@2.13.1 build --ci --bundles app,dmg -- --locked
```

构建完成后，应用包位于 `target/release/bundle/macos/YunXia.app`，DMG 镜像位于 `target/release/bundle/dmg/`。

构建通用版时，先运行 `rustup target add aarch64-apple-darwin x86_64-apple-darwin`，然后在上面的 `build --ci` 后加上 `--target universal-apple-darwin`。产物位于 `target/universal-apple-darwin/release/bundle/`。
