# 轻笺分区版式 v1

用于轻笺 0.8.0 以上。0.8.1 可在主题 typography.density 中选择 compact、standard、relaxed，密度归主题管理。在 assets/layouts 选择结构接近的 .leaflayout 复制到工作目录。它是可以直接导入的 UTF-8 JSON，无须打 ZIP。下例为左侧提示、右侧 Markdown 的双栏版式。

    {
      "version": 1,
      "name": "阅读对照",
      "root": {
        "type": "split", "axis": "x", "ratio": 32,
        "first": {"type": "cell", "title": "关键词", "kind": "text"},
        "second": {"type": "cell", "title": "笔记", "kind": "markdown"}
      }
    }

- x 是左右排列，y 是上下排列。ratio 为第一块的百分比，取 10 到 90 的整数。分隔条在小尺寸下会为两边保留最小可读空间。若仍放不下，自动改用标签。最多 6 层切分、12 个分区，文件最多 32 KiB。
- 叶子 type 固定为 cell。kind 支持 text、markdown、todo、board、day。待办每个非空行一项。看板至少安排两列 board 才能跨列移动。周计划的七个 day 按星期一到星期日的顺序放置，序号按 first 再 second 递归计数。每天使用一行紧凑标题，当前星期高亮。不要用 day 表示任意日期。
- name 与 title 为 1 到 32 个字符的非空单行文字。通过界面导出的模板包含分区标题。不要将个人内容填入这些字段。模板没有正文、待办内容或脚本。不能自定义未知键。
- 叶子可选 look，示例为 {"fill":"#DFEAD9","ink":"#243930","font":{"name":"KaiTi","size":17,"bold":false,"italic":false}}。fill 为半透明底色，ink 为正文色，font 是用于展示的正文字体。三者可分别省略以跟随主题。若写 font，四个字段都要写，字号 12 至 36，字体名最长 31 个字符。保留系统可用字体，不打包字体。主题切换时局部覆盖不会丢失，检查深浅主题对比度。
- 自定义版式先规划最窄内容区。康奈尔通常先纵向分出底部总结，再把上半部分左右分为关键词和正文。三列看板一般按 33% 再 50% 分两次。普通便签首次使用版式会将原文副本放入第一分区，内置康奈尔放入笔记区。每张便签的各个版式分别保存数据。

## 验收并分享

在技能根目录执行，路径换成实际文件。参考 references/layout.schema.json。需要真实预览时使用 Windows x64 的 scripts/preview.exe 与相邻素材。

    python scripts/leaf.py validate assets/layouts/文献阅读.leaflayout
    python scripts/leaf.py preview assets/examples/森语.json --layout assets/layouts/文献阅读.leaflayout --dpi 120 -o 预览.png
    python scripts/leaf.py preview assets/examples/夜海.json --layout assets/layouts/文献阅读.leaflayout --dpi 96 -o 深色.png

--layout 用原生分区渲染器和合成样例替换常规 --mode 内容，画布 520 × 360 逻辑像素，高 DPI 会限制实际位图上限。打开预览检查标题、边线、对比度、图层遮挡。新名称没有专用示例时会显示通用样例。通过校验的 .leaflayout 可直接在 Ctrl+L → 导入版式中使用。

## 搭配主题与版式

用「薄荷纸」和「文献阅读」作为起点。把 `assets/templates/起步.json` 和 `assets/layouts/文献阅读.leaflayout` 复制到可写的工作目录，分别命名为 `薄荷纸.json` 和 `文献阅读.leaflayout`。在工具包根目录运行，路径按实际工作目录修改。

    python scripts/leaf.py validate "工作目录/薄荷纸.json" --layout "工作目录/文献阅读.leaflayout"
    python scripts/leaf.py make "工作目录/薄荷纸.json" --layout "工作目录/文献阅读.leaflayout"

`validate` 同时检查两份文件，可在 Windows 以外使用。`make` 需要 Windows x64，会在源文件旁新建 `薄荷纸.build`，输出 `薄荷纸.leafstyle`、`文献阅读.leaflayout`、`layout.png` 和三张常规主题预览。检查 `layout.png` 后，将主题通过 Ctrl+E → 主题库 → 导入主题应用到便签，将版式通过 Ctrl+L 导入并应用到同一张便签。发送给其他创作者时另附创作 JSON、使用的片段和素材。仅需改变版式时，沿用上节的单独校验和预览命令。
