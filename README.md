# 轻笺 · LeafNote Desktop

把项目的 `TODO.md`、会议笔记和周末计划贴在 Windows 桌面上。每张便签可以单独置顶、折叠、换主题，也可以按工作区一起切换。

**[下载 Windows x64 便携版](https://github.com/yunyouren/LeafNote-Desktop/releases/download/v1.0.0/LeafNote-1.0.0-windows-x64.zip)**　·　[版本说明与校验值](https://github.com/yunyouren/LeafNote-Desktop/releases/tag/v1.0.0)　·　[English](README.en.md)

| 给便签加一张封面 | 跨工作区找便签 |
| :--- | :--- |
| ![周末手记，海岸封面下的行程清单](docs/screenshots/coast.png) | ![便签管理，按分组筛选并单独显示或隐藏便签](docs/screenshots/manager.png) |

## 第一次使用

1. 解压整个 ZIP，运行 `轻笺主题版.exe`。保留旁边的 `外观设置.exe` 和 `assets` 文件夹。便携版无需安装 Rust 或 Python。程序未签名，可用发布页的 SHA-256 清单核对下载文件。
2. 按 **Ctrl+N** 新建便签，按 **F2** 改标题。写完用 **Ctrl+Enter** 回到阅读状态。
3. 右键便签进入「便签分组」，把同一项目的便签放在一起。通过托盘切换工作区。管理中心可以跨组搜索，输入关键词后能把全部匹配项一起移动。

## 在一张便签里切换项目文件

把文件或项目文件夹拖到阅读状态的便签上，或从右键菜单选择「关联文件」。轻笺会查找根目录和 `docs/ai` 中常用的 Markdown 文件。按 **Ctrl+Tab** 切换标签，按 **Ctrl+Shift+Tab** 返回上一个。每张便签最多关联 32 个本地文件，支持 512 KiB 以内的 UTF-8 文本。

| 阅读项目清单 | 直接修改 Markdown |
| :--- | :--- |
| ![在 TODO、README 和 DONE 标签间切换](docs/screenshots/tabs.png) | ![编辑态保留标签，显示保存、另存为和当前状态](docs/screenshots/editor.png) |

- 文件默认以阅读状态打开。只想查看时可开启「只读锁定」。
- 点「编辑」后，**Ctrl+S** 保存到原文件。结束编辑、切换标签和正常退出也会尝试写回。
- **Ctrl+Shift+S** 另存副本，仍关联原文件。如果只想保留副本，另存成功后按 **Esc** 并确认放弃对原件的编辑。
- 发现外部修改时默认取消，草稿留在编辑器中。建议先核对两个版本。「合并保存」会在外部全文后追加整份本地编辑，重复段落需自行整理。写入失败时请保留窗口，重试或另存副本。

## 按自己的习惯排版

按 **Ctrl+E** 打开设置中心，预览纸色、圆角、透明度和阴影。可以直接套用样式，也可以锁定喜欢的组件，再替换字体、封面或背景。内容版式支持四方格、康奈尔、看板和周计划等。

![轻笺设置中心，左侧导航、中间外观选项和右侧实时预览](docs/screenshots/appearance.png)

以上画面来自 v1.0.0 隔离测试版，使用合成内容和 125% 缩放。便签和菜单取自原生绘制缓冲，设置中心取自 WinForms 控件，未包含桌面合成效果。验收范围与资源实测见 [验证记录](docs/ai/PLAN.md)。

想制作自己的主题？下载 [创作工具](https://github.com/yunyouren/LeafNote-Desktop/releases/download/v1.0.0/LeafNote-1.0.0-creator.zip)，按 [创作指南](创作指南.txt) 配置 Python 环境。日常使用只需要便携版。

## 升级与数据

在托盘选择「保存并退出」，备份整个 `%LOCALAPPDATA%\LeafNote2` 目录。单独备份关联的 Markdown 文件，再将新程序完整解压到新目录。保留旧版和升级前的备份，以便回退。不要用老版本保存新数据。

便签、历史和回收站以明文保存在本机。共享导出的便签不会带走关联文件。提交问题时请使用合成内容，避免附带个人便签及本机路径。

## 从源码构建

在 Windows 上准备 Rust MSVC、Windows SDK、PowerShell 7 和 .NET Framework 4.x。进入仓库根目录执行以下命令。

```powershell
cargo test --locked
./build.ps1
```

保留整个 `dist` 目录，运行其中的 `轻笺主题版.exe`。创作工具是可选组件，依赖和测试步骤见 [工程指南](ENGINEERING.md)。

## 参与开发

参阅 [使用说明](使用说明.txt)、[项目进度](docs/ai/STATE.md)、[待办](docs/ai/TODO.md) 和 [变更记录](CHANGELOG.md)。提交修改时请说明复现步骤和测试结果。

## 许可

项目原创代码、文档和本仓库随附的程序绘制插画采用 [MIT 许可证](LICENSE)。第三方依赖按各自的许可使用。
