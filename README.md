# 轻笺 · LeafNote Desktop

把项目的 `TODO.md`、会议笔记和周末计划贴在 Windows 桌面上。每张便签都能单独置顶、折叠、换主题，也可以按工作区一起切换。

**[下载 Windows x64 便携版](https://github.com/yunyouren/LeafNote-Desktop/releases/download/v0.9.41/LeafNote-0.9.41-windows-x64.zip)**　·　[版本说明与校验值](https://github.com/yunyouren/LeafNote-Desktop/releases/tag/v0.9.41)　·　[English](README.en.md)

| 带封面的 Markdown 便签 | 关联本地文件 |
| :--- | :--- |
| ![周末手记，海岸封面下的行程清单](docs/screenshots/coast.png) | ![同一张便签内切换 TODO、README 和 DONE 文件](docs/screenshots/tabs.png) |

## 第一次使用

1. 解压整个 ZIP，运行 `轻笺主题版.exe`。保留旁边的 `外观设置.exe` 和 `assets` 文件夹。无需安装 Rust 或 Python。
2. 按 **Ctrl+N** 新建便签，按 **F2** 改标题。写完用 **Ctrl+Enter** 回到阅读状态。
3. 把项目文件夹拖到阅读状态的便签上，轻笺会查找根目录和 `docs/ai` 中常用的 Markdown 文件。用 **Ctrl+Tab** 切换标签。
4. 右键便签进入「便签分组」，把同一项目的便签放在一起。通过托盘切换工作区，管理中心仍可搜索其他组。

**编辑关联文件前**，请确认目标路径。文件默认以阅读态打开，点「编辑」后，**Ctrl+S** 保存原件，**Ctrl+Shift+S** 另存副本。切换标签和退出时也会尝试写回。只需副本时，另存后按 **Esc** 并确认放弃对原件的编辑。只想查看时可开启「只读锁定」。发生冲突时建议先取消并核对内容。「合并」会将外部版本与本地版本前后拼接。

## 按自己的习惯排版

按 **Ctrl+E** 打开设置中心。可以直接套用样式，也可以保留喜欢的封面，单独替换纸色、字体或阴影。内容版式支持四方格、康奈尔、看板和周计划等。

![轻笺设置中心，左侧导航、中间外观选项和右侧实时预览](docs/screenshots/appearance.png)

三张图均使用合成内容，在 125% 缩放下从隔离测试版采集。便签取自原生窗口绘制帧，设置中心取自 WinForms 窗口，未包含桌面合成效果。

想制作自己的主题？下载 [创作工具](https://github.com/yunyouren/LeafNote-Desktop/releases/download/v0.9.41/LeafNote-0.9.41-creator.zip)，按 [创作指南](创作指南.txt) 配置 Python 环境。日常使用只需要便携版。

## 从源码构建

在 Windows 上准备 Rust MSVC、Windows SDK、PowerShell 7 和 .NET Framework 4.x。进入仓库根目录执行以下命令。

```powershell
cargo test --locked
./build.ps1
```

保留整个 `dist` 目录，运行其中的 `轻笺主题版.exe`。创作工具是可选组件，依赖和测试步骤见 [工程指南](ENGINEERING.md)。

## 数据与隐私

便签、历史和回收站以明文保存在 `%LOCALAPPDATA%\LeafNote2`。切换版本前先保存退出并备份。关联文件支持写回原件，遇到外部修改时可取消保存并核对差异。提交问题时请使用合成内容。

## 参与开发

参阅 [使用说明](使用说明.txt)、[创作指南](创作指南.txt)、[项目进度](docs/ai/STATE.md)、[待办](docs/ai/TODO.md) 和 [变更记录](CHANGELOG.md)。提交修改时请说明复现步骤和测试结果，避免附带个人便签及本机路径。

## 许可

项目原创代码、文档和本仓库随附的程序绘制插画采用 [MIT 许可证](LICENSE)。第三方依赖按各自的许可使用。
