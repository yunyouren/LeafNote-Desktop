"""Export pre-compositor frames from the QA note windows."""
import csv
import statistics
import sys
from pathlib import Path
from PIL import Image

src, dest = map(Path,sys.argv[1:])
dest.mkdir(parents=True)
data=(src/'windows.csv').read_bytes()
rows=list(csv.DictReader(data.decode('utf-8-sig').splitlines()))
(dest/'windows.csv').write_bytes(data)
html="""<!doctype html><meta charset=utf-8><title>轻笺 · 整窗实验</title>
<style>body{margin:3%;font:16px/1.7 "Microsoft YaHei UI",sans-serif;background:#faf9f5;color:#223344}
section{display:flex;gap:14px;overflow:auto}img{display:block;background:linear-gradient(130deg,#394c79,#99b1a0)}table{border-collapse:collapse}td,th{text-align:right;padding:6px 14px;border-bottom:1px solid #ddd}button{padding:6px 12px}</style>
<h1>轻笺 · Markdown 正文对照</h1>
<p>仅正文切换引擎，标题、工具栏、换行测量和命中区域沿用当前版本。图片来自隔离实例提交给 Windows 的整窗帧。玻璃底色由网页模拟，不包含系统模糊效果。</p>
<button onclick="document.querySelectorAll('img').forEach(i=>i.style.background=i.style.background?'':'#ece9dc')">切换底色</button>
<select onchange="document.querySelectorAll('section div').forEach(e=>e.hidden=e.className===this.value)"><option value="">全部</option><option value="dw">现有与两倍</option><option value="dw2">现有与原生</option><option value="gdi">两种 DirectWrite</option></select>"""
names={'gdi':'原有 GDI','dw':'混合 · 原生','dw2':'混合 · 两倍'}
w,h=int(rows[0]['width']),int(rows[0]['height'])
for variant,title in [('paper','纸色'),('glass','半透明')]:
    html+=f'<h2>{title}</h2><section>'
    frames=set()
    for mode,label in names.items():
        key=variant+'-'+mode
        raw=(src/(key+'.bgra')).read_bytes()
        if len(raw)!=w*h*4:raise ValueError(key)
        frames.add(raw)
        frame=Image.frombytes('RGBa',(w,h),raw,'raw','BGRa').convert('RGBA')
        frame.save(dest/(key+'.png'))
        html+=f'<div class="{mode}">{label}<img src="{key}.png" alt="{label}"></div>'
    if len(frames)!=3:raise ValueError('Expected distinct masks')
    html+='</section>'
html+=f"""<h2>整窗重绘 · {rows[0]['dpi']} DPI · {w} × {h} px</h2>
<p>每组独立启动，预热 10 次，再对一张便签连续重绘 60 次。重绘含同步消息往返和 UpdateLayeredWindow 提交，未计显示器呈现时间。双窗组改为交替重绘两个窗口，same 为两个标准窗，mixed 为一大一小，large 为两个大窗。内存为采样结束时主进程私有字节与工作集。<a href="windows.csv">原始采样</a></p>
<table><tr><th>张数</th><th>背景</th><th>正文</th><th>中位 ms</th><th>P95 ms</th><th>私有 MiB</th><th>工作集 MiB</th><th>GDI 前后</th></tr>"""
cases=[('1','paper'),('5','paper'),('20','paper'),('1','glass')]
if any(r['notes']=='2' for r in rows):
    cases.extend([('2','same'),('2','mixed'),('2','large')])
for n,variant in cases:
    for mode,label in names.items():
        group=[r for r in rows if (r['notes'],r['variant'],r['engine'])==(n,variant,mode)]
        if len(group)!=60:raise ValueError('Missing frames')
        t=sorted(float(r['ms']) for r in group)
        r=group[0]
        values=[n,variant,label,round(statistics.median(t),3),round(t[56],3),round(int(r['private'])/2**20,2),round(int(r['ws'])/2**20,2),r['gdiStart']+' / '+r['gdiEnd']]
        print(*values)
        html+='<tr>'+''.join(f'<td>{x}</td>' for x in values)+'</tr>'
(dest/'整窗对照.html').write_text(html+'</table>',encoding='utf8')
