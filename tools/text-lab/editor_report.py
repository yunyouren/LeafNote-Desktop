"""Encode the QA RichEdit client bitmaps without resizing."""
from pathlib import Path
import csv
import struct
import sys

from PIL import Image

src, out = map(Path, sys.argv[1:])
out.mkdir(parents=True)
rows = (src / 'fonts.csv').read_text(encoding='utf-8-sig').splitlines()
font_cases = {f'{key}-{size}' for key in ('ui', 'medium', 'restart', 'reset', 'custom')
              for size in (13, 16, 18)}
if not font_cases.issubset({row.split(',')[0] for row in rows}):
    raise ValueError("Run the complete editorlab suite first")
(out / 'fonts.csv').write_text('case,face,twips,dpi\n' + '\n'.join(rows) + '\n', encoding='utf8')
dpi = rows[0].split(',')[-1]
html = f"""<!doctype html><meta charset=utf-8><title>轻笺 0.8.5 · 编辑字体</title>
<style>body{{max-width:980px;margin:4% auto;padding:0 3%;background:#f2f4f3;color:#223c35;font:16px/1.8 "Microsoft YaHei UI",sans-serif}}
section{{display:flex;gap:20px;overflow:auto}}figure{{margin:0}}img{{display:block}}h2{{margin-bottom:0}}</style>
<h1>编辑态中文笔画对照</h1>
<p>右键便签，打开「更多设置」，勾选「编辑时使用 Noto Sans SC Medium」。默认跟随正文字体。该选项独立保存在本张便签，缺少字体时回退。</p>
<p>同一份合成文字，{dpi} DPI。左侧跟随主题的微软雅黑 UI，右侧使用中等字重。画面为 RichEdit 客户区离屏绘制，未显示输入法候选窗与闪烁光标。横向滚动或打开原图查看。</p>"""
for size in (16, 13, 18):
    html += f'<h2>{size} 逻辑像素</h2><section>'
    for key, label, repeat in [('ui', 'Microsoft YaHei UI', 'reset'),
                               ('medium', 'Noto Sans SC Medium', 'restart')]:
        name = f'{key}-{size}'
        raw = (src / (name + '.bin')).read_bytes()
        if raw != (src / f'{repeat}-{size}.bin').read_bytes():
            raise ValueError('Saved state did not reproduce ' + name)
        dim = struct.unpack('<ii', raw[:8])
        image = Image.frombytes('RGB', dim, raw[8:], 'raw', 'BGRX')
        if image.getextrema()[0][0] == image.getextrema()[0][1]:
            raise ValueError('Empty image')
        image.save(out / (name + '.png'))
        html += f'<figure>{label}<a href="{name}.png"><img src="{name}.png" alt="{label}"></a></figure>'
    html += '</section>'
html += '<p>每档均比较了启用后与重启后、默认与关闭后的画面，像素一致。不同字体的字宽、行距和标点位置可能有差别。<a href="fonts.csv">查看控件字体记录</a></p>'
(out / '编辑对照.html').write_text(html, encoding='utf8')

matrix = [('ui-16', '浅色纯文本'), ('dark-16', '深色纯文本'),
          ('mark-16', 'Markdown 与表情'), ('transition-16', '半透明封面')]
if any((src / f'visual-{case}').is_dir() for case, _ in matrix):
    html = """<!doctype html><meta charset=utf-8><title>轻笺多 DPI 编辑对照</title>
<style>body{margin:2em;font:16px/1.6 "Microsoft YaHei UI",sans-serif}
section{display:flex;gap:1em;overflow:auto}figure{margin:0}img{display:block;background:#dedede}</style>
<h1>多 DPI 阅读与编辑对照</h1>
<p>屏幕外合成便签。阅读图取自应用提交给系统的分层位图。编辑图为 RichEdit 客户区，表中的坐标相对于便签左上角。测试切换应用 DPI，系统缩放保持不变。RichEdit 的行距仍受实际系统缩放影响。跨屏行距、候选窗、光标闪烁和桌面合成另需实测。</p>
"""
    for case, label in matrix:
        folder = src / f'visual-{case}'
        html += f'<h2>{label}</h2>'
        for dpi in (96, 120, 144, 168, 192):
            with (folder / f'{dpi}.csv').open(encoding='utf-8', newline='') as f:
                info = next(csv.DictReader(f))
            html += (f'<h3>{dpi} DPI</h3><p>编辑区起点 ({info["x"]}, {info["y"]})，'
                     f'点击落点 UTF-16 索引 {info["caret"]}，{info["font"]} {info["twips"]} twip</p><section>')
            for mode, caption in [('reading', '阅读窗口'), ('editor', '编辑区')]:
                raw = (folder / f'{dpi}-{mode}.bin').read_bytes()
                dims = struct.unpack('<ii', raw[:8])
                if mode == 'reading':
                    image = Image.frombytes('RGBa', dims, raw[8:], 'raw', 'BGRa').convert('RGBA')
                else:
                    image = Image.frombytes('RGB', dims, raw[8:], 'raw', 'BGRX')
                name = f'{case}-{dpi}-{mode}.png'
                image.save(out / name)
                html += f'<figure>{caption}<img src="{name}" alt="{caption}"></figure>'
            html += '</section>'
    (out / '多 DPI 对照.html').write_text(html, encoding='utf-8')
