# 云匣（YunXia）

在 Windows 和 macOS 之间同步文件、管理 Git 项目、记录笔记。云匣直连你自己的阿里云 OSS，无需自建服务器。

## 界面预览

<table>
  <tr>
    <th>平台</th>
    <th width="45%">文件夹颜色与标签</th>
    <th width="45%">添加同步目录</th>
  </tr>
  <tr>
    <th>Windows</th>
    <td valign="top"><img src="docs/images/windows-files.png" alt="Windows 文件夹右键菜单" width="100%"></td>
    <td valign="top"><img src="docs/images/windows-sync.png" alt="Windows 同步目录与同步方式" width="100%"></td>
  </tr>
  <tr>
    <th>macOS</th>
    <td valign="top"><img src="docs/images/macos-files.png" alt="macOS 文件夹右键菜单" width="100%"></td>
    <td valign="top"><img src="docs/images/macos-sync.png" alt="macOS 同步目录与同步方式" width="100%"></td>
  </tr>
</table>

## 安装

- **Windows x64**　[下载 0.7.1 安装包](https://github.com/Ayuan97/YunXia/releases/download/v0.7.1/YunXia_0.7.1_x64-setup.exe) · [独立 EXE](https://github.com/Ayuan97/YunXia/releases/download/v0.7.1/YunXia_0.7.1_x64.exe)（需 WebView2）。两个版本均未签名。[使用与构建说明](docs/windows.md)
- **macOS**　[下载 0.7.1 通用版 DMG](https://github.com/Ayuan97/YunXia/releases/download/v0.7.1/YunXia_0.7.1_universal.dmg)，适用于 Apple Silicon 和 Intel Mac，需 macOS 11.0 或更高版本。安装包未经 Apple 公证。[使用与构建说明](docs/macos.md)

## 快速同步

1. 准备一个私有的阿里云 OSS 标准存储桶，开启版本控制。
2. 在「设置」中填写桶名、地域、AccessKey ID 和 AccessKey Secret。
3. 将文件夹拖入云匣，确认云端目录和同步方向，点击「开始同步」。
4. 在另一台电脑上连接同一个桶，映射到**同一个云端目录**。两台电脑的本地路径可以不同。

**双向同步时，在一端删除已同步的文件，另一端也会删除。** 选择「仅上传」或「仅下载」时，来源端删除文件后，目标端仍保留副本。

未映射的文件可按需预览或下载。超过 32 MiB 的文件支持上传断点续传。Git 项目单独管理，笔记支持直接粘贴截图。

## 快捷键

<table>
  <tr><th>平台</th><th>打开随手记</th><th>打开搜索结果所在目录</th></tr>
  <tr><td>Windows</td><td><kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>N</kbd></td><td><kbd>Ctrl</kbd> + <kbd>Enter</kbd></td></tr>
  <tr><td>macOS</td><td><kbd>Command</kbd> + <kbd>Option</kbd> + <kbd>N</kbd></td><td><kbd>Command</kbd> + <kbd>Return</kbd></td></tr>
</table>
