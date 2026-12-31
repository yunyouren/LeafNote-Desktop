# 轻笺 Creator 1 格式

复制 assets/templates/起步.json，或从以下完整示例开始。浮光、素笺、夜海、无界、手记、便利贴、拾光、胶片、森语、云朵、专注、极客都在 assets/examples。assets/旅行信纸.json 演示本地图片。仅 name 必填。可写 author、version 字符串和 base 内置名称。没有 base 时从默认纸笺开始。每个属性独立覆盖，数组整组替换。后面的 --part 优先，只取样式字段，JSON 片段不能有 base 或 components。按组借用与 .leafpart 见 [组件创作与交换](COMPONENTS.md)。

```json
{
  "name": "山间日记",
  "base": "手记",
  "background": {"type": "ruled", "color": "#FFF9E9"},
  "typography": {"font": "KaiTi", "size": 18, "color": "#263D31"},
  "layout": {"fastener": "tape"},
  "sticker": {"type": "fern", "rotation": 18, "x": 96, "y": 95}
}
```

## 属性速查

精确枚举、默认值、范围和运行时字段对应关系见同目录 theme.schema.json。编辑器可将它关联至创作文件。未知字段和重复键会报错。颜色为 #RRGGBB，允许 auto 的字段会跟随渲染器默认色。尺寸为逻辑像素，百分比为 0 到 100 的整数。

| 组 | 字段和选项 |
|---|---|
| background | type 可取 solid、transparent、glass、gradient、image、ruled、grid、kraft。color、end、angle、opacity。图片模式须填 image，fit 可取 cover、contain、stretch、tile，veil 控制遮罩。 |
| window | radius、edge、line、padding、shadow（off / soft / strong）、shape（rounded / torn / folded / cloud）。 |
| layout | type 可取 classic、stripe、photo、frame、date。photo 和 frame 可指定 cover，省略使用内置照片。height 为封面高度，fastener 为 none / tape / pin。 |
| sticker | type 可取 none、fern、kitten、image。image 必填 src。size 为 16 到 320，rotation 为 0 到 359，x、y 是可移动范围百分比，右下角为 100、100。opacity 调整透明度。 |
| title | font、size、bold、italic、color、background、height、decoration（dot / line / none）、align（left / center / right）、accent、divider。 |
| typography | font、size、bold、italic、color、gap、paragraph、shadow。shadow 是文字阴影开关。0.8.1 起 density 可取 compact（紧凑）、standard（标准，默认）、relaxed（舒展）。仅改变分区展示，保留编辑字号和分区字体覆盖。 |
| markdown | headingSize、headingColor、headingBold 各六项，按 H1 至 H6 排列。字号 0 表示自动。另有 strong、em、highlight、quote、quoteBackground、quoteLine、code、codeBackground、codeFont、codeRadius。 |
| todo | shape 可取 rounded、circle、square。color、doneColor、strike、progress（hidden / bar / text）、progressColor、width。 |
| toolbar | visibility 可取 always、hover、hidden。color 与 reverse 控制图标颜色和顺序。 |

## 创作与交换

```text
python scripts/leaf.py make assets/旅行信纸.json
python scripts/leaf.py pack assets/templates/起步.json --part assets/parts/手账.json -o 薄荷手账.leafstyle
```

make 在源文件旁创建同名 .build 文件夹，内有三张预览和成品。单项输出可显式使用 --force 覆盖自己的旧产物。不同片段在 validate、preview、pack 时需保持顺序一致。用完整主题作为片段会覆盖其明确写出的所有字段。

源文件上限 64 KiB。图片相对各自 JSON 使用正斜线，不可越过所在目录。支持 PNG、JPG、JPEG、BMP，单张至多 16 MiB 和 6400 万像素。切换类型后用空字符串清除不再使用的路径。分享前检查原图隐私信息，打包保留原图字节。字体和内置素材由目标系统与软件提供。

.leafstyle 是 ZIP，manifest.json 中 format 为 leafstyle，version 为数字 1，theme 保存作者元数据。style.json 存放扁平运行时配置。可选素材仅使用 assets/image、assets/cover、assets/sticker_file。轻笺 0.7.x 导入时使用文件名建议命名，重新导出不保留作者元数据。源 JSON 和片段应另行保存，不要把创作源文件直接交给工作室导入。
