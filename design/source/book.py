# every screen in one PDF: ../review/ZDM-layout-A.pdf
import json,html,glob,os,subprocess
os.chdir(os.path.dirname(os.path.abspath(__file__)))
d=json.load(open('../canvas/project/canvas.json')); b=d['boards']; o=[]
FULL={'pick','app','states','settings','server','map','kit'}
for p in d['pages']:
    if p['id']=='archive': continue
    L=[(k[:-8],v) for k,v in b.items() if v['page']==p['id']]; full=p['id'] in FULL
    o.append(f'<section class="t"><h1>{html.escape(p["name"].lstrip("0123456789 "))}</h1><p>{len(L)} screens</p></section>')
    g=''
    for n,v in L:
        im=f'<figure><figcaption>{html.escape(v["title"])}</figcaption><img src="../shots/{n}.png"{"" if full and v["w"]>800 else f" style=width:{int(v[chr(119)]*.68)}px"}></figure>'
        if full and v['w']>800: o.append(f'<section>{im}</section>')
        else: g+=im
    if g: o.append(f'<section class="g">{g}</section>')
open('book.html','w').write('<meta charset=utf-8><style>@page{size:1200px 860px;margin:0}body{margin:0;background:#050B17;color:#EEF3FC;font:14px sans-serif;-webkit-print-color-adjust:exact}section{break-before:page;padding:24px 30px;box-sizing:border-box}section:first-child{break-before:auto}.t{height:858px;display:flex;flex-direction:column;justify-content:center;align-items:center}.t h1{font-size:52px;font-weight:400;margin:0}.t p{color:#8596B5}figure{margin:0;break-inside:avoid;text-align:center}figcaption{color:#A9B8D3;padding:0 0 10px;font-size:15px;text-align:start}img{max-width:100%;max-height:770px;border-radius:8px}.g{display:block;text-align:start}.g figure{display:inline-block;vertical-align:top;margin:0 14px 20px 0}</style>'+''.join(o))
hs=glob.glob(os.path.expanduser('~/.cache/ms-playwright/chromium_headless_shell-*/*/chrome-headless-shell'))[0]
subprocess.run([hs,'--no-sandbox','--allow-file-access-from-files','--no-pdf-header-footer','--print-to-pdf=../review/ZDM-layout-A.pdf',f'file://{os.getcwd()}/book.html'],capture_output=True,timeout=100)

os.remove('book.html')
