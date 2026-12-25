import sys,glob,os,json,shutil
os.chdir(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0,'.')
from kit import *
os.makedirs(OUT,exist_ok=True); shutil.copy('zdm.css',OUT)
for f in glob.glob(OUT+'/*.dc.html'): os.remove(f)
for m in ('app1','app2','settings','dialogs','desktop','setup','server','ext','twins','pick','kitpage'):
    if os.path.exists(m+'.py'): __import__(m)
P0={};order=[];boards={}
for pid,_ in PAGES:
    x=y=0;rowh=0;col=0;maxw={'dialogs':3400,'desktop':3000,'setup':3200,'client':3000,'ext':3000,'map':3200}.get(pid,4640)
    for n,b in B.items():
        if b['page']!=pid: continue
        if x and x+b['w']>maxw: x=0;y+=rowh+120;rowh=0
        e=dict(x=x,y=y,w=b['w'],h=b['h'],title=b['title'],page=pid)
        if b['fill']: e['expand']='fill'
        if b['inter']: e['is_interactive']=True
        boards[n+'.dc.html']=e; order.append(n+'.dc.html');P0[n]=(x,y); x+=b['w']+80; rowh=max(rowh,b['h'])
have={b['page'] for b in B.values()}
idx=dict(v=3,createdOnFiles=dict(v=1,at='2026-12-25T17:38:00Z'),title='ZDM redesign',launch=dict(view='canvas',page='app'),pages=[dict(id=a,name=b) for a,b in PAGES if a in have],boards=boards,order=order,notes=NOTES,designSystems=json.load(open('canvas.local.json')) if os.path.exists('canvas.local.json') else [])
order.sort(key=lambda f:f!='Main.dc.html')
json.dump(idx,open(OUT+'/canvas.json','w'),ensure_ascii=False,indent=1)
# broken links check
import re
bad=0
for f in glob.glob(OUT+'/*.dc.html'):
    for h in set(re.findall(r'href="(\w+)\.dc\.html"',open(f).read())):
        if h not in B: bad+=1; print('MISSING',h,'in',os.path.basename(f))
print(len(B),'boards')
sys.exit(bool(bad))
