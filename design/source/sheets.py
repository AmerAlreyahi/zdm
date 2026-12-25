# one picture per canvas page, in parallel
import json,subprocess
from concurrent.futures import ThreadPoolExecutor as T
b=json.load(open('../canvas/project/canvas.json'))['boards']
C=dict(settings=(3,1800,1650),dialogs1=(5,2400,2100),dialogs2=(5,2400,2100),desktop=(4,1800,1100),setup=(2,1800,1400),client=(6,2400,1200),ext=(5,2200,1300),twins=(3,1800,2100),states=(3,1800,1500))
def go(p):
    n=[k[:-8] for k,v in b.items() if v['page']==p.rstrip('12')]
    if p[-1]=='1': n=n[:22]
    if p[-1]=='2': n=n[22:]
    c,w,h=C[p]; subprocess.run(['bash','sheet.sh',p,str(c),str(w),str(h),*n])
with T(9) as x: list(x.map(go,C))
