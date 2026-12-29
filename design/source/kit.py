import random,html,json,re,os
OUT=os.environ.get('ZDM_CANVAS') or os.path.join(os.path.dirname(os.path.abspath(__file__)),'..','canvas','project')
P=dict(heart='M12 20S4 15 4 9a4 4 0 0 1 8-1 4 4 0 0 1 8 1c0 6-8 11-8 11',home='M3 11l9-8 9 8v9a1 1 0 0 1-1 1h-5v-7H9v7H4a1 1 0 0 1-1-1z',sliders='M4 6h10M18 6h2M4 12h2M10 12h10M4 18h8M16 18h4M16 4v4M8 10v4M14 16v4',curve='M3 20h18M3 20V4M6 17c4 0 5-9 9-9h6',fan='M12 12m-2 0a2 2 0 1 0 4 0a2 2 0 1 0-4 0M12 10c-3-7 5-8 5-4 0 3-3 4-3 6M14 12c7-3 8 5 4 5-3 0-4-3-6-3M12 14c3 7-5 8-5 4 0-3 3-4 3-6M10 12c-7 3-8-5-4-5 3 0 4 3 6 3',layers='M12 3l9 5-9 5-9-5zM3 13l9 5 9-5',overlay='M3 5h18v12H3zM8 21h8M6 8h5M6 11h3',game='M7 8h10a5 5 0 0 1 5 5c0 5-4 6-6 2H8c-2 4-6 3-6-2a5 5 0 0 1 5-5zM7 11v3M5.500 12.500h3M16 12h.01M18 14h.01',timer='M12 8v5l3 2M12 21a8 8 0 1 0 0-16 8 8 0 0 0 0 16M9 2h6',pulse='M3 12h4l3-8 4 16 3-8h4',gear='M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6M19 12l2-1-1-3-2 .3-1.300-1.300.3-2-3-1-1 2h-2l-1-2-3 1 .3 2L6 8.300 4 8l-1 3 2 1v2l-2 1 1 3 2-.3L7.300 19l-.3 2 3 1 1-2h2l1 2 3-1-.3-2 1.300-1.300 2 .3 1-3-2-1z',flag='M5 21V4h13l-3 4 3 4H5',check='M5 12.500l4.500 4.500L19 7.500',x='M6 6l12 12M18 6L6 18',warn='M12 4l9.500 16h-19zM12 10v4M12 17h.01',info='M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18M12 11v5M12 8h.01',lock='M6 11h12v9H6zM8.500 11V8a3.500 3.500 0 0 1 7 0v3',down='M6 9l6 6 6-6',right='M9 6l6 6-6 6',plus='M12 5v14M5 12h14',minus='M5 12h14',search='M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14M16 16l5 5',undo='M4 9h11a5 5 0 0 1 0 10H8M4 9l4-4M4 9l4 4',play='M7 5l12 7-12 7z',stop='M7 7h10v10H7z',dl='M12 4v11M7 11l5 5 5-5M5 20h14',ul='M12 16V5M7 9l5-5 5 5M5 20h14',edit='M4 20h4L19 9l-4-4L4 16z',trash='M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13',eye='M2 12c5-8 15-8 20 0-5 8-15 8-20 0M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6',eyeoff='M4 4l16 16M9 6c5-2 10 1 13 6l-2 3M6 8l-4 4c4 6 9 7 13 5',shield='M12 3l8 3v6c0 5-4 8-8 9-4-1-8-4-8-9V6z',palette='M12 21a9 9 0 1 1 9-9c0 3-3 3-5 3s-2 2-2 3-1 3-2 3M8 10h.01M12 7h.01M16 10h.01',key='M3 7h18v10H3zM7 11h.01M11 11h.01M15 11h.01M8 14h8',monitor='M3 5h18v11H3zM9 20h6M12 16v4',grip='M9 6h.01M9 12h.01M9 18h.01M15 6h.01M15 12h.01M15 18h.01',sun='M12 16a4 4 0 1 0 0-8 4 4 0 0 0 0 8M12 3v2M12 19v2M3 12h2M19 12h2M6 6l1 1M17 17l1 1M18 6l-1 1M7 17l-1 1',moon='M20 14A8 8 0 1 1 10 4a7 7 0 0 0 10 10',file='M6 3h8l5 5v13H6zM14 3v5h5',cpu='M7 7h10v10H7zM10 3v4M14 3v4M10 17v4M14 17v4M3 10h4M3 14h4M17 10h4M17 14h4',bell='M6 16V11a6 6 0 0 1 12 0v5l2 2H4zM10 21h4',box='M4 8l8-4 8 4v8l-8 4-8-4zM4 8l8 4 8-4M12 12v8',code='M8 7l-5 5 5 5M16 7l5 5-5 5',power='M12 3v9M7 6a8 8 0 1 0 10 0',refresh='M20 11a8 8 0 0 0-14-4L4 9M4 4v5h5M4 13a8 8 0 0 0 14 4l2-2M20 20v-5h-5',max='M5 5h14v14H5z',cam='M4 7h4l2-2h4l2 2h4v12H4zM12 16a3 3 0 1 0 0-6 3 3 0 0 0 0 6')
def I(n,s=16,c=''): return f'<svg width="{s}" height="{s}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.700" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" class="{c}" style="flex:none"><path d="{P[n]}"></path></svg>'
P.update(dockr='M4 5h16v14H4zM14 5v14M16.500 9h1M16.500 12h1',dockb='M4 5h16v14H4zM4 13h16M7 16h4',folder='M3 6h6l2 2h10v11H3z',server='M4 4h16v7H4zM4 13h16v7H4zM8 7.500h.01M8 16.500h.01',term='M3 5h18v14H3zM7 9l3 3-3 3M12 15h5',sync='M4 8h13M14 5l3 3-3 3M20 16H7M10 13l-3 3 3 3',link='M10 14a4 4 0 0 0 6 0l3-3a4 4 0 0 0-6-6l-1 1M14 10a4 4 0 0 0-6 0l-3 3a4 4 0 0 0 6 6l1-1',globe='M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18M3 12h18M12 3c5 5 5 13 0 18M12 3c-5 5-5 13 0 18',pause='M8 5v14M16 5v14',disk='M4 14h16v5H4zM4 14l3-9h10l3 9M16 16.500h.01',cal='M4 6h16v14H4zM4 10h16M8 3v4M16 3v4',copy='M9 9h11v11H9zM5 15H4V4h11v1',laptop='M5 5h14v10H5zM2 19h20',puzzle='M4 8h4a2 2 0 1 1 4 0h4v4a2 2 0 1 1 0 4v4H4z',film='M4 5h16v14H4zM8 5v14M16 5v14M4 10h4M4 14h4M16 10h4M16 14h4',music='M9 18V6l10-2v12M9 18a2.500 2.500 0 1 1-5 0 2.500 2.500 0 0 1 5 0M19 16a2.500 2.500 0 1 1-5 0 2.500 2.500 0 0 1 5 0',zip='M6 3h12v18H6zM12 3v2M12 7v2M12 11v2M10 15h4v3h-4z',more='M4 12a1 1 0 1 0 2 0a1 1 0 1 0-2 0M11 12a1 1 0 1 0 2 0a1 1 0 1 0-2 0M18 12a1 1 0 1 0 2 0a1 1 0 1 0-2 0',up='M6 15l6-6 6 6',left='M15 6l-6 6 6 6',list='M8 6h12M8 12h12M8 18h12M4 6h.01M4 12h.01M4 18h.01',filter='M4 5h16l-6 8v6l-4-2v-4z',user='M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8M4 21c0-5 4-7 8-7s8 2 8 7',tag='M4 4h8l8 8-8 8-8-8zM8 8h.01',wifi='M3 9c5-5 13-5 18 0M6 13c3-3 9-3 12 0M9 16.500c2-2 4-2 6 0M12 20h.01',bot='M5 8h14v11H5zM12 8V4M9 13h.01M15 13h.01M2 12v3M22 12v3',out='M14 4h6v6M20 4l-9 9M18 14v6H4V6h6',chart='M4 20V4M4 20h16M8 16v-4M12 16V8M16 16v-6')
def LOGO(s,st='',c=('#15171C','#2D3342','#FFFFFF','#C3C9FF','#9BA6FF','#6470E8')): return f'<svg width="{s}" height="{s}" viewBox="0 0 128 128" fill="none" aria-hidden="true" style="flex:none;{st}"><rect x="4" y="4" width="120" height="120" rx="28" fill="{c[0]}"></rect><rect x="4.75" y="4.75" width="118.5" height="118.5" rx="27.25" stroke="{c[1]}" stroke-width="1.5"></rect><rect x="28" y="25" width="72" height="11" rx="5.5" fill="{c[2]}"></rect><rect x="64" y="42" width="34" height="11" rx="5.5" fill="{c[3]}"></rect><rect x="47" y="59" width="34" height="11" rx="5.5" fill="{c[4]}"></rect><rect x="30" y="76" width="34" height="11" rx="5.5" fill="{c[5]}"></rect><rect x="28" y="93" width="72" height="11" rx="5.5" fill="{c[2]}"></rect></svg>'
MARK=LOGO(20)
MARK_WARN=LOGO(20,c=('#A8590F','#D98223','#FFFFFF','#FFE3BF','#FFD099','#F0A35E'));MARK_GREY=LOGO(20,c=('#4A515E','#636B7A','#ECEDF1','#D1D5DB','#B8BEC8','#9CA3AF'))
def st(k,t): return f'<span class="st {k}">{I(dict(good="check",warn="warn",bad="x",gold="pulse").get(k,"info"),14)}{t}</span>'
def chip(t,k='',ic=''): return f'<span class="chip {k}">{I(ic,12) if ic else ""}{t}</span>'
def btn(t,k='',ic='',href='',extra=''):
    b=(I(ic,15) if ic else '')+t
    return f'<a class="btn {k}" href="{href}.dc.html">{b}</a>' if href else f'<button class="btn {k}" {extra}>{b}</button>'
def ib(ic,label,k='q sm',href=''): return btn('',f'ic {k}',ic,href,f'aria-label="{label}"') if not href else f'<a class="btn ic {k}" aria-label="{label}" href="{href}.dc.html">{I(ic,15)}</a>'
def sel(t,label='',w=''): return f'<button class="fld" aria-label="{label or t}" style="cursor:pointer;{f"width:{w}px" if w else ""}">{t}{I("down",14)}</button>'
def inp(v,label,ic='',w='',ph=''): return f'<label class="fld" style="{f"width:{w}px" if w else ""}">{I(ic,15,"f3") if ic else ""}<input type="text" aria-label="{label}" value="{v}" placeholder="{ph}"></label>'
def sw(on,label): return f'<input type="checkbox" role="switch" class="sw" aria-label="{label}" {"checked" if on else ""}>'
def seg(items,on,label=''): return f'<div class="seg" role="group" aria-label="{label}">'+''.join((f'<a class="{"on" if i==on else ""}" href="{x[1]}.dc.html">{x[0]}</a>' if isinstance(x,tuple) else f'<button class="{"on" if i==on else ""}">{x}</button>') for i,x in enumerate(items))+'</div>'
def sl(lo,hi,v,label,zero=None):
    f=lambda n:(n-lo)/(hi-lo)*100
    z=lo if zero is None else zero; a,b=sorted((f(z),f(v)))
    return f'<div class="sl"><div class="t"></div><div class="f" style="inset-inline-start:{a:.1f}%;width:{b-a:.1f}%"></div>'+(f'<div class="k" style="inset-inline-start:{f(z):.1f}%"></div>' if zero is not None else '')+f'<input type="range" aria-label="{label}" min="{lo}" max="{hi}" value="{v}"></div>'
def meter(p): return f'<div class="meter"><i style="width:{p}%"></i></div>'
def kb(s): return '<span class="kb">'+''.join(f'<kbd>{k}</kbd>' for k in s.split('+'))+'</span>'
def series(seed,n,base,amp,sm=.7):
    r=random.Random(seed);v=0;o=[]
    for _ in range(n): v=v*sm+r.uniform(-1,1)*amp*(1-sm)*2; o.append(base+v)
    return o
def path(v,lo,hi,h=100): return 'M'+' L'.join(f'{i/(len(v)-1)*100:.2f} {h-(x-lo)/(hi-lo)*h:.2f}' for i,x in enumerate(v))
def line(v,lo,hi,h,color='var(--gold)',area=True,grid=0,dash='',extra='',dot=True):
    d=path(v,lo,hi); g=''.join(f'<path d="M0 {i*100/grid:.1f}H100" stroke="var(--line)" stroke-dasharray="3 4" vector-effect="non-scaling-stroke"></path>' for i in range(grid+1)) if grid else ''
    y=100-(v[-1]-lo)/(hi-lo)*100
    return f'<div class="ch" style="height:{h}px;direction:ltr"><svg class="pl" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">{g}{f"""<path d="{d} L100 100 L0 100Z" fill="var(--gold-soft)"></path>""" if area else ""}{extra}<path d="{d}" fill="none" stroke="{color}" stroke-width="1.600" stroke-dasharray="{dash}" vector-effect="non-scaling-stroke"></path></svg>'+(f'<span class="dot" style="position:absolute;left:calc(100% - 4px);top:calc({y:.1f}% - 3px);box-shadow:none"></span>' if dot else '')+'</div>'
def kpi(label,v,u,note,s,ic='',k='f3'): return f'<section class="p" style="gap:8px;justify-content:space-between"><p class="sm f2">{label}</p><div class="row between" style="gap:16px"><p class="kpi" style="white-space:nowrap">{v}<span class="u">{u}</span></p><div style="flex:0 1 96px;min-width:40px">{line(s,min(s)-1,max(s)+1,30)}</div></div><p class="xs {k}">{note}</p></section>'
def li(a,b='',right='',ic='',cls=''): return f'<div class="li {cls}">{I(ic,16,"f3") if ic else ""}<div class="x"><p>{a}</p>{f"""<p class="xs f3">{b}</p>""" if b else ""}</div>{right}</div>'
def panel(t,body,right='',sub='',cls='',eb=False): return f'<section class="p {cls}"><div class="row between"><div><h2 class="{"eb" if eb else "h2"}">{t}</h2>{f"""<p class="sm f3">{sub}</p>""" if sub else ""}</div>{right}</div>{body}</section>'
def table(cols,rows,selrow=-1):
    h=''.join(f'<th scope="col" class="{"r" if a else ""}" style="width:{w}%">{t or "<br>"}</th>' for t,w,a in cols)
    b=''
    for i,r in enumerate(rows): b+=f'<tr class="{"sel" if i==selrow else ""}">'+''.join((f'<th scope="row">{c}</th>' if j==0 else f'<td class="{"r" if cols[j][2] else ""}">{c}</td>') for j,c in enumerate(r))+'</tr>'
    return f'<div class="tw"><table class="tb"><thead><tr>{h}</tr></thead><tbody>{b}</tbody></table></div>'
FONT='<link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=IBM+Plex+Mono:wght@400;500&family=IBM+Plex+Sans:wght@400;500;600&family=IBM+Plex+Sans+Arabic:wght@400;500;600&family=Instrument+Serif&display=swap">'
HT=json.load(open('heights.json')) if os.path.exists('heights.json') else {}
B={};PAGES=[('app','1 Main pages'),('states','2 Page states'),('settings','3 Settings window'),('dialogs','4 Dialogs'),('desktop','5 Menus, tray and alerts'),('setup','6 First run'),('server','7 ZDM Server on ZerOS'),('ext','8 Browser extension'),('twins','9 Light and Arabic'),('kit','10 Kit, motion and themes'),('map','11 How it fits together'),('pick','12 To choose from')]
NOTES={}
def write(name,title,body,page,w=1440,h=900,cls='app',theme='dark',skin='',fill=True,rtl=False,js='',props=None,inter=True,style='',attr=''):
    if name in HT: h=HT[name]
    body=body.replace('href="Computers.dc.html"','href="Servers.dc.html"').replace('href="DlgComputer.dc.html"','href="DlgConnectServer.dc.html"').replace('href="Downloads.dc.html"','href="Main.dc.html"').replace('href="Queues.dc.html"','href="Main.dc.html"').replace('href="SettingsCategories.dc.html"','href="SettingsDownloads.dc.html"')
    pr={'theme':{'editor':'enum','options':['dark','light'],'default':theme}}; pr.update(props or {}); pr['$preview']={'width':w,'height':h}
    js=js or "renderVals(){return{theme:this.props.theme??'%s'}}"%theme
    root=f'min-height:100vh' if fill else f'width:{w}px;height:{h}px;overflow:hidden'
    t=f'''<!doctype html>
<html lang="{'ar' if rtl else 'en'}">
<head>
<meta charset="utf-8">
<title>{title}</title>
<script src="./support.js"></script>
<link rel="stylesheet" href="./zdm.css">
</head>
<body>
<x-dc>
<helmet>
{FONT}
<style>
body{{margin:0}}
</style>
</helmet>
<div class="{cls}" data-theme="{{{{ theme }}}}" {f"data-skin={chr(34)}{skin}{chr(34)}" if skin else ""} {'dir="rtl"' if rtl else ''}{attr} style="{root};{style}">
{body}
</div>
</x-dc>
<script type="text/x-dc" data-dc-script data-props='{json.dumps(pr)}'>
class Component extends DCLogic {{
{js}
}}
</script>
</body>
</html>
'''
    open(f'{OUT}/{name}.dc.html','w').write(t)
    B[name]=dict(title=title,page=page,w=w,h=h,fill=fill,inter=inter)
CATS=[('Programs','box','14'),('Archives','zip','9'),('Video','film','6'),('Music','music','4'),('Documents','file','12')]
SRVS=[('Studio server','Files','good','ul'),('Home NAS','Files','good',''),('ZerOS','ZerosFiles','good',''),('Backups','Servers','',''),('Old hosting','DlgPassword','warn','key')]
def tree(rows,sub,add,href): return '<div class="tree">'+''.join(f'<a class="{"on" if n==sub else ""} {c}" href="{h}.dc.html">{p}{n}{e}</a>' for n,h,p,e,c in rows)+f'<a class="dim" href="{href}.dc.html">{I("plus",13)}{add}</a></div>'
def caps(client=False): return f'<button class="cap" aria-label="Minimise">{I("minus",15)}</button>'+('' if client else f'<button class="cap" aria-label="Maximise" style="margin-inline-start:-10px">{I("max",13)}</button>')+f'<button class="cap" aria-label="Close to tray" style="margin-inline-start:-10px">{I("x",15)}</button>'
def topbar(pill=None,search=True):
    return f'<header class="bar top"><span class="row">{MARK}<b>ZDM</b></span><a class="find" href="Palette.dc.html">{I("search",16)}Search downloads, servers and commands</a><span class="e">{pill or ""}{caps()}</span></header>'
# pictures of files. The app shows the file's own icon or a thumbnail when the system has one; these stand for them
_PG='<path d="M7 3h15l7 7v21a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z" fill="{c}" fill-opacity=".2"></path><path d="M22 3l7 7h-5a2 2 0 0 1-2-2z" fill="{c}" fill-opacity=".55"></path><rect x="2" y="18" width="24" height="11" rx="3" fill="{c}"></rect><text x="14" y="26.300" text-anchor="middle" font-family="IBM Plex Sans,sans-serif" font-size="7.600" font-weight="600" fill="#101114">{t}</text>'
_DOC={'iso':('#8FB4FF','ISO'),'img':('#8FB4FF','IMG'),'zip':('#F2C063','ZIP'),'xz':('#F2C063','XZ'),'7z':('#F2C063','7Z'),'gz':('#F2C063','GZ'),'pdf':('#F08A84','PDF'),'flac':('#C9A3F5','FLAC'),'html':('#F0A07A','HTML'),'css':('#7DBFF0','CSS'),'toml':('#A9B1BE','TOML'),'txt':('#A9B1BE','TXT'),'xml':('#8CCFAE','XML'),'htaccess':('#A9B1BE','CONF'),'docx':('#7DA8F5','DOC'),'tif':('#8CCFAE','TIF'),'webp':('#8CCFAE','WEBP')}
def fi(name,ic='file',s=34):
    e=name.rsplit('.',1)[-1].lower() if '.' in name else ''
    w=lambda b:f'<svg class="fi" width="{s}" height="{s}" viewBox="0 0 34 34" aria-hidden="true">{b}</svg>'
    if e in('mp4','mkv','webm','mov'):
        k=sum(map(ord,name))%3; a,b,c=[('#12243F','#3E7CC4','#BFE3FF'),('#24163C','#7A5BC7','#9FF0C8'),('#3A2016','#C77B4A','#FFE0B0')][k]
        art=[f'<circle cx="21" cy="25" r="15" fill="{b}"></circle><path d="M12 22q6-7 13-3t9 0v15H10z" fill="{c}" fill-opacity=".55"></path>',f'<path d="M0 22Q9 6 17 15T34 8V18Q24 24 17 20T0 28z" fill="{c}" fill-opacity=".7"></path><path d="M0 30l9-8 8 6 9-9 8 8v7H0z" fill="#0D0A18"></path>',f'<circle cx="23" cy="13" r="6" fill="{c}"></circle><path d="M0 34V24l10-6 9 7 15-6v15z" fill="{b}"></path>'][k]
        return w(f'<clipPath id="v{k}"><rect width="34" height="34" rx="8"></rect></clipPath><g clip-path="url(#v{k})"><rect width="34" height="34" fill="{a}"></rect>{art}<path d="M14 12.500v9l7.500-4.500z" fill="#fff" fill-opacity=".95"></path></g>')
    if e in('exe','msi','appimage','dmg','deb'):
        k=0 if 'krita' in name else 1 if 'inkscape' in name else 2
        return w([ '<rect width="34" height="34" rx="9" fill="#E86FB0"></rect><path d="M9 25c1-6 4-5 6-7l9-10 3 3-10 9c-2 2-1 5-8 5z" fill="#fff"></path>','<rect width="34" height="34" rx="9" fill="#2E3440"></rect><path d="M17 6l11 11-7 4 2 5-6 2-6-2 2-5-7-4z" fill="#fff"></path>','<rect width="34" height="34" rx="9" fill="#5B8DEF"></rect><path d="M17 8l8 4.500v9L17 26l-8-4.500v-9zM9 12.500l8 4.500 8-4.500M17 17v9" fill="none" stroke="#fff" stroke-width="2" stroke-linejoin="round"></path>'][k])
    if e in _DOC and ic!='folder': c,t=_DOC[e]; return w(_PG.replace('{c}',c).replace('{t}',t))
    if ic in('folder',) : return w('<path d="M3 9a3 3 0 0 1 3-3h7l3 4h12a3 3 0 0 1 3 3v2H3z" fill="#D9A441"></path><path d="M3 13h28v12a3 3 0 0 1-3 3H6a3 3 0 0 1-3-3z" fill="#F2C063"></path>')
    return w(_PG.replace('{c}','#A9B1BE').replace('{t}',(e or 'file').upper()[:4]))
CK=lambda on,l:f'<input type="checkbox" class="ckb" aria-label="Choose {l}" {"checked" if on else ""}>'
ASK='' # a quiet question above the speed
EXT_LINK='github.com/AmerAlreyahi/zdm' # this repository, later the browsers' stores
def shell(body,on,pill=None,speed=('48.2','3.1','No speed limit'),count=True,sub=''):
    top=lambda n,h,ic,c='':f'<a class="nav {"on" if n==on and not sub else ""}" href="{h}.dc.html">{I(ic,17)}{n}{f"""<span class="n cnt">{c}</span>""" if c else ""}</a>'
    chev=f'<span class="chev">{I("down",13)}</span>'
    n=top('Downloads','Main','dl','7' if count else '')
    n+=tree([(a,'DownloadsCategory','',f'<span class="n">{c if count else 0}</span>','') for a,_,c in CATS],sub,'Category','DlgCategory')
    n+=top('Servers','Servers','server').replace('</a>',chev+'</a>')
    n+=tree([(a,h,f'<span class="sdot {k}"></span>',f'<span class="n">{I(e,13,"gold" if e=="ul" else "warn")}</span>' if e else '','' if k else 'dim') for a,h,k,e in SRVS] if count else [],sub,'Server','DlgServer')
    live=speed[0]!='0'
    return topbar(pill)+f'''<div class="body"><nav class="side" aria-label="Main">{n}<span class="sp"></span>
{top("Log","Log","list")}{top("Settings","SettingsGeneral","gear")}
{ASK}<a class="speed" href="DlgLimit.dc.html"><span class="row between" style="align-items:flex-end"><span class="kpi">{speed[0]}<span class="u">MB/s</span></span><span class="row sm f2" style="gap:5px">{I("ul",13,"f3")}{speed[1]}</span></span><span style="display:block;margin:8px 0 6px">{line(series(7,40,46,16) if live else [1]*40,0,75,30,dot=live)}</span><span class="f3 xs">{speed[2]}</span></a></nav>
<main class="main">{body}</main></div>'''
def head(t,sub,right='',eb='',extra=''): return f'<div class="hd"><div>{f"""<p class="eb" style="margin-bottom:8px">{eb}</p>""" if eb else ""}<div class="row wrap" style="gap:14px"><h1 class="h1">{t}</h1>{extra}</div><p class="sub">{sub}</p></div><div class="row wrap">{right}</div></div>'

def segs(ps,k='',h=6):
    """One bar for the whole file. The parts of a download are only shown where connections are the subject."""
    p=round(sum(ps)/len(ps)); return f'<div class="parts {k}" style="height:{h}px" role="img" aria-label="{p}% done"><i style="border-radius:99px"><b style="width:{p}%;border-radius:99px"></b></i></div>'
def note(id,page,x,y,text,w=360,**k): NOTES[id]=dict(x=x,y=y,text=text,page=page,w=w,**k)
def field(label,ctl,hint=''): return f'<div class="col" style="gap:6px;flex:1;min-width:0"><span class="sm f2">{label}</span>{ctl}{f"""<span class="xs f3">{hint}</span>""" if hint else ""}</div>'
def grid2(*a): return '<div class="row" style="align-items:flex-start;gap:12px">'+''.join(a)+'</div>'
def toggle(label,on=True,hint=''): return f'<label class="row between" style="gap:20px"><span><span>{label}</span>{f"""<br><span class="xs f3">{hint}</span>""" if hint else ""}</span>{sw(on,label)}</label>'
def warnbox(t,k='warn'): return f'<div class="row sm {k} wb" style="align-items:flex-start">{I("warn" if k!="f2" else "info",16)}<span style="color:var(--fg-2)">{t}</span></div>'
