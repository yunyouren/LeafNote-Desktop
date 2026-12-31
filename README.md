# 轻笺 · LeafNote Desktop

轻笺是一款用 Rust 和 Win32 编写的 Windows 桌面便签工具。每张便签可独立设置置顶、折叠、外观和版式。

![海岸封面](assets/sea.jpg)

- 把项目的 TODO、README 等 Markdown 文件关联到同一张便签，按 Ctrl+Tab 切换。
- 用工作区隔开不同项目，通过管理中心搜索和批量移动便签。
- 按 Ctrl+E 打开设置中心，混搭主题组件，选择四方格、康奈尔或看板等版式。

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
