# natural height of every board + harmony check (cards in one row share top AND bottom; columns end level; nothing cut off)
import json,glob,os,re,subprocess,tempfile,html,sys
from concurrent.futures import ThreadPoolExecutor
os.chdir(os.path.dirname(os.path.abspath(__file__)))
P='../canvas/project';B=json.load(open(P+'/canvas.json'))['boards']
HS=glob.glob(os.path.expanduser('~/.cache/ms-playwright/chromium_headless_shell-*/*/chrome-headless-shell'))[0]
CHK=open('dc.js').read()+r'''
window.addEventListener('load',()=>setTimeout(()=>{const o=[],R=e=>e.getBoundingClientRect(),n=e=>(e.className+'').slice(0,20)+':'+e.textContent.trim().slice(0,22);
document.querySelectorAll('.g2,.g3,.g4').forEach(g=>{const k=[...g.children];for(const a of k)for(const b of k)if(a!==b&&Math.abs(R(a).top-R(b).top)<2&&Math.abs(R(a).bottom-R(b).bottom)>1&&!a.classList.contains('r2')&&!b.classList.contains('r2')&&getComputedStyle(g).alignItems!=='center'&&(a.matches('.p,.col')||b.matches('.p,.col')))o.push('ROW '+n(a)+' | '+n(b));
k.filter(c=>c.classList.contains('col')&&c.lastElementChild).forEach(c=>{if(Math.abs(R(c.lastElementChild).bottom-R(c).bottom)>1)o.push('COL '+n(c.lastElementChild)+' '+(R(c).bottom-R(c.lastElementChild).bottom))})});
const s=document.querySelector('.setc');if(s){const v=s.previousElementSibling;if(Math.abs(R(v).bottom-R(s.lastElementChild).bottom)>1||Math.abs(R(v).top-R(s.firstElementChild).top)>1)o.push('SETTINGS')}
document.querySelectorAll('.p,.dlg,.btn,.chip,.seg,.fld,.pick,td,th,.row,.li,.side').forEach(e=>{if(e.scrollWidth>e.clientWidth+2&&e.clientWidth&&getComputedStyle(e).display!=='inline')o.push('WIDE '+n(e)+' +'+(e.scrollWidth-e.clientWidth))});
const d=document.querySelector('.dlg');const r=document.querySelector('.app,.ov');const kt=/^(kit|motion|the parts|who sees|four ideas)/i.test(document.title);const m=kt?Math.ceil(R(r.firstElementChild).height):d&&r.classList.contains('ov')?Math.ceil(R(d).height)+80:Math.ceil(document.documentElement.scrollHeight);
const q=document.createElement('pre');q.id='res';q.textContent=JSON.stringify({h:m,o:[...new Set(o)]});document.body.append(q)},700))'''
open(P+'/support.js','w').write(CHK)
def go(n):
    b=B[n]
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as t:
        w=str(b['w']);r=subprocess.run([HS,'--no-sandbox','--allow-file-access-from-files','--user-data-dir='+t,f'--window-size={w},{sys.argv[1] if len(sys.argv)>1 else 300}','--virtual-time-budget=2500','--dump-dom',f'file://{os.path.abspath(P)}/{n}'],capture_output=True,text=True,timeout=45).stdout
    m=re.search(r'<pre id="res">(.*?)</pre>',r,re.S);return n[:-8],json.loads(html.unescape(m.group(1))) if m else None
with ThreadPoolExecutor(12) as ex: res=dict(ex.map(go,B))
os.remove(P+'/support.js')
H={}
for n,r in res.items():
    if not r: print('NO RESULT',n);continue
    e=B[n+'.dc.html']
    if e.get('expand')=='fill': H[n]=max(r['h'],760)
    elif n.startswith(('Dlg','SideIdeas','Tray','Kit','Srv','AppMap','AccessMap')) and n!='SrvPhone' and n!='TrayIcons': H[n]=r['h']
    if r['o']: print(n,r['o'])
json.dump(H,open('heights.json','w'))
print(len(res),'measured')
