"""Render the two native glyph masks on identical note backgrounds."""
import csv
import sys
from pathlib import Path
from PIL import Image

src, out = map(Path, sys.argv[1:])
out.mkdir(parents=True)
raw = (src/'frames.csv').read_bytes()
(out/'frames.csv').write_bytes(raw)
rows = list(csv.DictReader(raw.decode('utf-8-sig').splitlines()))
if len(rows)!=24:
    raise ValueError("Incomplete run")
html = """<!doctype html><meta charset=utf-8><title>轻笺 · 文字渲染对照</title>
<style>body{max-width:1340px;margin:4% auto;padding:0 3%;font:16px/1.7 'Microsoft YaHei UI',sans-serif;background:#f5f3ed;color:#243836}section{display:flex;gap:14px;overflow:auto}figure{margin:0}img{display:block;background:linear-gradient(130deg,#24456c,#187877)}h2{font-size:19px;margin:28px 0 6px}figcaption{font-size:14px;padding:6px 0}button{padding:6px 14px;margin:4px}small{color:#486963}nav{position:sticky;top:0;background:#f5f3ed;padding:8px 0}</style>
<small>LEAFNOTE　/　0.8.4　·　独立离屏实验</small><h1>小字号和斜线，哪种更清楚？</h1>
<p>从左到右依次为 GDI 四倍采样、DirectWrite 原生灰度、DirectWrite 两倍采样。字体均为 Microsoft YaHei UI。选择背景或放大原始像素，宽图可横向滚动。</p>
<nav><button onclick="bg('paper')">纸色</button><button onclick="bg('glass')">半透明底</button><button onclick="zoom()">原图 / 2 倍像素</button>　<a href="frames.csv">采样汇总</a></nav>
<select onchange="for(let f of document.querySelectorAll('figure'))f.hidden=f.dataset.mode===this.value"><option value="">三组并排</option><option value="dw">仅现有与两倍</option><option value="dw2">仅现有与原生</option><option value="gdi">两种 DirectWrite</option></select><script>function bg(kind){for(let i of document.images)i.src=i.dataset.id+'-'+kind+'.png'}function zoom(){for(let i of document.images){let z=i.width===i.naturalWidth;i.width=i.naturalWidth*(z?2:1);i.style.imageRendering=z?'pixelated':'auto'}}</script>"""
for r in rows:
    mode,dpi,size = [r[k] for k in ('engine','dpi','size')]
    ident=f'{mode}{dpi}-{size}'
    w,h=int(r['width']),int(r['height'])
    data=(src/(ident+'.mask')).read_bytes()
    if len(data)!=w*h or max(data)<128:
        raise ValueError(ident)
    if mode=='gdi':
        html+=f'<h2>{dpi} DPI · {size} 逻辑像素</h2><section>'
        data=bytes(a+((a*(255-a)*3)>>12) for a in data)
    elif r['hits']!=r['total'] or int(r['total'])==0:
        raise ValueError('Hit testing failed')
    alpha=Image.frombytes('L',(w,h),data)
    for kind,base,ink in [('paper',(255,249,234,255),(42,45,54,255)),('glass',(20,26,44,146),(249,250,255,255))]:
        canvas=Image.new('RGBA',(w,h),base)
        layer=Image.new('RGBA',(w,h),ink)
        layer.putalpha(alpha)
        Image.alpha_composite(canvas,layer).save(out/f'{ident}-{kind}.png')
    title='GDI' if mode=='gdi' else ('DirectWrite 2×' if mode=='dw2' else 'DirectWrite')
    html+=f"""<figure data-mode="{mode}"><figcaption>{title} · {r['median_us']} μs · {int(r['private'])/2**20:.2f} MiB</figcaption><img alt="{title}" data-id="{ident}" src="{ident}-paper.png"></figure>"""
    if mode=='dw2':
        html+='</section>'
html+="""<h2>如何读这些数据</h2><p>每组独立进程，预热 10 帧，采样 100 帧。数字为文字布局到灰度蒙版的中位耗时和进程私有字节。GDI 使用项目的 Rust 蒙版函数，DirectWrite 使用 Direct2D 软件目标。两倍采样组另用自然对称渲染参数与 2×2 均值缩小。三组复用字体和目标，每帧重新排版。测试不含最终颜色合成、窗口刷新和编辑器。半透明底使用相同的模拟背景。加粗、Markdown、输入法和真实桌面合成都未覆盖。</p>
<p>DirectWrite 按每个非空白字符的排版位置取点，再反查字符索引，所有组均通过。该检查不覆盖应用的任务框和分区点击。表内单位为微秒和 MiB。进程各自加载渲染资源，内存差额不能按便签数相乘。</p>"""
(out/'对照.html').write_text(html,encoding='utf8')
