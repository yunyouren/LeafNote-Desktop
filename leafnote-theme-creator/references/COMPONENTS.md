# 组件创作与交换

轻笺 0.9.35 起支持直接交换一组外观。先在设置中心的「组件混搭」页导出，或用工具包生成。导入只更新当前工作室预览，点击应用后写入便签。已锁定的分组会拒绝导入。每组最近一次导入会出现在本次窗口的来源列表。下次直接打开原组件文件，或将完成的搭配另存为主题。

## 如何写一份可复用的搭配

从 [松墨札记](../assets/templates/松墨札记.json) 开始。以下示例以素笺为底，借用手记装饰和森语标题，最后只调整标题强调色。

```json
{
  "name": "阅读札记",
  "base": "素笺",
  "components": {"decoration": "手记", "title": "森语"},
  "title": {"accent": "#35634C"}
}
```

| 组件名 | 设置中心 | 覆盖范围 |
|---|---|---|
| background | 背景 | background 全组，含底图 |
| title | 标题栏 | title 全组 |
| typography | 正文 | typography 全组，含文字阴影与分区密度 |
| frame | 窗口边框 | window.radius、edge、line、padding |
| shadow | 窗口阴影 | window.shadow |
| decoration | 布局装饰 | window.shape、layout、sticker，含封面与贴纸 |
| headings | 标题层级 | markdown 的三个 heading 数组 |
| inline | 行内样式 | markdown 其余字段 |
| todo | 待办 | todo 全组 |
| toolbar | 工具栏 | toolbar 全组 |

覆盖顺序由低到高为默认值、base、components、源文件显式字段、按命令顺序叠加的 --part。借用的组含该预设的默认字段。数组整体替换。只想改一个颜色时可用带 name 的 JSON 片段，不必交换整组。不要把分区正文写进外观文件。

## 交给 AI 迭代

在工具包目录执行。只运行可信工具包中的脚本。输出目录和文件名要选用尚未存在的路径。

```text
python -X utf8 scripts/leaf.py describe
python -X utf8 scripts/leaf.py inspect assets/templates/松墨札记.json
python -X utf8 scripts/leaf.py component assets/templates/松墨札记.json --group title -o 松墨标题.leafpart
python -X utf8 scripts/leaf.py validate 松墨标题.leafpart
python -X utf8 scripts/leaf.py unpack 松墨标题.leafpart -o 标题源
python -X utf8 scripts/leaf.py inspect assets/templates/起步.json --part 标题源/part.json
python -X utf8 scripts/leaf.py make assets/templates/起步.json --part 松墨标题.leafpart
```

describe 输出 JSON 字段目录，包含可用预设、范围、枚举、默认值及运行时字段名。inspect 输出 origins、bodyContrast 和 warnings。来源 source 表示主文件显式值，part[0] 是第一个片段。配置错误时 inspect 返回非零退出码并在标准错误输出 JSON 的 error。纯色不透明背景的正文对比度低于 4.5 会警告，其他背景返回 null。请用真实预览另查标题、行内色、图片和透明背景。

unpack 生成可编辑的 part.json 和本组素材。编辑后，最后一条命令的 --part 改用 标题源/part.json。要重新分享单组，用 component 指定对应组名并加同一 --part 参数。分享前仔细检查素材，工具保留原图字节和元数据。字体由接收方系统提供。

## 交换格式 v1

.leafpart 是 ZIP。manifest.json 为 {"format":"leafpart","version":1,"component":"title"}。style.json 只含该组完整的扁平运行时字段。图片使用固定条目 assets/image、assets/cover 或 assets/sticker_file，无外部路径，禁止多余条目。不要把 Creator JSON 直接改扩展名。使用 component 生成包，通过 unpack 回到创作格式。完整 .leafstyle 和 .leaflayout 沿用旧格式。
