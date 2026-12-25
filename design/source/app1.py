from kit import *
import re
stx=lambda ic,t:f'<span class="st f2">{I(ic,14)}{t}</span>'
X='files.studio.example'
def nm(ic,a,b,href=''):
    pic=f'<span class="ico">{I(ic,16)}</span>' if ic in('server','laptop') else fi(a,ic)
    t=f'{pic}<span><b>{a}</b><small>{b}</small></span>'
    return f'<a class="nm" href="{href}.dc.html">{t}</a>' if href else f'<span class="nm">{t}</span>'
UB=[92,71,64,88,59,73,47,50]; BL=[52,38,44,30]
DL=[('disk','ubuntu-26.04-desktop-amd64.iso','5.9 GB from releases.ubuntu.com',UB,'','68%','31.4','1 min','pause'),
('zip','blender-5.0-linux-x64.tar.xz','412 MB from download.blender.org',BL,'','41%','12.1','20 s','pause'),
('folder','site-backup-2026-12-24','1,204 of 3,870 files from Studio server',[23],'','23%','4.7','6 min','pause'),
('ul','release-build.zip','640 MB to Studio server',[55],'','55%','3.1','2 min','pause'),
('film','nasa-earth-2026-8k.mp4','3.4 GB from images.nasa.gov',[24,9,11,4],'off','12%',stx('pause','Paused'),'','play'),
('zip','gutenberg-audio-collection.zip','1.8 GB from gutenberg.org',[0],'off','0%',stx('timer','02:00'),'Night','play'),
('file','stm32h7-datasheet.pdf','18 MB from docs.example.com',[37],'er','37%',st('warn','Link expired'),'','link')]
def dltable(rows=DL,sel=(0,),head_=True):
    r=[]
    for i,(ic,a,b,p,k,pc,sp,lf,act) in enumerate(rows):
        t=f'<span class="b">{sp}</span> <span class="f3 xs">MB/s</span>' if sp[0].isdigit() else sp
        lab={'pause':'Pause','play':'Resume','link':'Paste a new link'}[act]
        n=f'<span class="nm" style="gap:12px">{CK(i in sel,a)}{nm(ic,a,b,"DownloadOpen")}</span>'
        r.append([n,f'<div class="row" style="gap:10px"><div style="flex:1">{segs(p,k)}</div><span class="sm f2" style="width:32px;text-align:end">{pc}</span></div>',t,f'<span class="f2">{lf or "<br>"}</span>',ib(act,f'{lab} {a}',href='DlgNewLink' if act=='link' else '')])
    h=table([('<span class="nm" style="gap:12px">'+CK(False,'all')+'Name</span>',42,0),('Progress',23,0),('Speed',15,0),('Left',11,0),('',9,1)],r).replace('class="tb"','class="tb tall"')
    for i in sel: h=_pick(h,i)
    if not head_:
        h=re.sub(r'<thead>.*?</thead>','',h,flags=re.S)
        a,b=h.split('<tbody>',1); w=iter([42,23,15,11,9]); row,rest=b.split('</tr>',1)
        row=re.sub(r'<(th|td)\b',lambda m:f'<{m.group(1)} style="width:{next(w)}%"',row); h=a+'<tbody>'+row+'</tr>'+rest
    return h
def _pick(h,i):
    """Marks row i as chosen."""
    n=iter(range(10**6))
    return re.sub(r'<tr class="(?:sel)?">',lambda m:'<tr class="sel">' if next(n)==i else m.group(0),h)
def group(n,s_,right): return f'<div class="grp"><h2 class="h2">{n}</h2><span class="sm f3">{s_}</span><span style="flex:1"></span>{right}</div>'
MAIN=DL[:5]+DL[6:]; NIGHT=[DL[5]]
def lists(sel=(0,)):
    q=ib('edit','Edit the night queue',href='DlgQueue')+btn('Start now','sm q','play')
    return dltable(MAIN,sel)+'<div style="height:14px"></div>'+group('Tonight','from 02:00 to 07:00, full speed',q)+dltable(NIGHT,(),False)+f'<div style="padding:12px 6px 0">{btn("Add a queue","q sm","plus","DlgQueue")}</div>'
def filters(on=0,q=''): return f'<div class="row wrap between">{seg([("All, 7","Main"),("Running, 4","Main"),("Waiting, 2","Main"),("Needs you, 1","Main"),("Finished, 38","DownloadsFinished")],on,"Show")}{inp(q,"Find a download","search",230,"Find")}</div>'
LANES=[('5.2',92,'0 to 0.7 GB'),('4.4',71,'0.7 to 1.5 GB'),('3.9',64,'1.5 to 2.2 GB'),('5.0',88,'2.2 to 3.0 GB'),('3.6',59,'3.0 to 3.7 GB'),('4.3',73,'3.7 to 4.4 GB'),('2.6',47,'4.4 to 5.2 GB'),('2.4',50,'5.2 to 5.9 GB')]
def lanes(part=False): return ''.join(f'<div class="lane"><span class="sm f3" style="width:12px">{i+1}</span>{f"""<span class="xs f3" style="width:92px">{r}</span>""" if part else ""}<div style="flex:1">{meter(p)}</div><span class="xs f2" style="width:34px;text-align:end">{p}%</span><span class="xs f2" style="width:56px;text-align:end">{s} MB/s</span></div>' for i,(s,p,r) in enumerate(LANES))
def pieces(cls='w20',n=40):
    c=''
    for part in range(8):
        d=int(UB[part]*n/100); c+=''.join('<i class="d"></i>' if i<d else '<i class="a"></i>' if i==d else '<i></i>' for i in range(n))
    return f'<div class="map {cls}" role="img" aria-label="{8*n} pieces, 68% of them here">{c}</div>'
KEY=lambda t:f'<div class="row xs f3 wrap" style="gap:14px"><span class="row" style="gap:6px"><i style="width:9px;height:9px;border-radius:3px;background:color-mix(in srgb,var(--gold) 48%,var(--panel))"></i>Here</span><span class="row" style="gap:6px"><i style="width:9px;height:9px;border-radius:3px;background:var(--fg)"></i>Arriving now</span><span class="row" style="gap:6px"><i style="width:9px;height:9px;border-radius:3px;background:var(--line-2)"></i>To come</span><span style="margin-inline-start:auto">{t}</span></div>'
WHY='<p class="xs f3">ZDM cut this file in 8 parts and fetches them at the same time, one connection each. A slow part gets help from one that is done.</p>'
def fact(k,v,cp=False): return f'<div class="fact"><span>{k}</span><span class="v">{v}</span>{ib("copy","Copy: "+k) if cp else "<span></span>"}</div>'
F1=fact('Folder','C:/Users/amer/Downloads/Programs',True)+fact('Web page','<a href="DownloadOpen.dc.html">ubuntu.com/download/desktop</a>',True)+fact('File link','<a href="DownloadOpen.dc.html">releases.ubuntu.com/26.04/ubuntu-26.04-desktop-amd64.iso</a>',True)
F2=fact('Added','25 December 2026, 15:17, from Firefox')+fact('Queue','Main, normal priority')+fact('Can resume',st('good','Yes'))+fact('Checksum','SHA-256, checked at the end')
num=lambda k,v,u='':f'<div><p class="xs f3">{k}</p><p class="b">{v}{f"""<span class="u">{u}</span>""" if u else ""}</p></div>'
NUMS=num('Speed','31.4','MB/s')+num('Time left','1','min')+num('Average','29.8','MB/s')+num('Connections','8')
SCALE='<div class="scale"><span>0%</span><span>25%</span><span>50%</span><span>75%</span><span>100%</span></div>'
def tabs3(): return '<div class="tabrow" role="tablist">'+''.join(f'<button role="tab" class="{{{{ c.{k} }}}}" onClick="{{{{ go.{k} }}}}">{n}</button>' for k,n in [('general','General'),('progress','Pieces'),('parts','Connections')])+'</div>'
when=lambda k,b,on:f'<sc-if value="{{{{ {k} }}}}" hint-placeholder-val="{{{{ {str(on).lower()} }}}}">{b}</sc-if>'
def dockb(): return f'<button class="btn ic q sm" aria-label="Show the summary on the side" onClick="{{{{ side }}}}">{I("dockr",15)}</button><button class="btn ic q sm" aria-label="Show the summary at the bottom" onClick="{{{{ bottom }}}}">{I("dockb",15)}</button><button class="btn ic q sm" aria-label="Hide the summary" onClick="{{{{ hide }}}}">{I("x",15)}</button>'
def detail(tab='general'):
    return f'''<aside class="p d" aria-label="Summary" style="gap:14px"><div class="row" style="gap:0;margin-block:-6px -4px"><span class="sm f3" style="flex:1">Summary</span>{dockb()}</div><div class="row" style="gap:12px">{fi("ubuntu.iso",s=44)}<div style="flex:1;min-width:0"><h2 class="h2" style="overflow-wrap:anywhere;font-size:14.5px;line-height:19px">ubuntu-26.04-desktop-amd64.iso</h2><p class="xs f3">Disk image, 5.9 GB</p></div></div>
<div><div class="row between" style="align-items:flex-end;margin-bottom:12px"><p class="pct">68<span class="u">%</span></p><p class="sm f2" style="text-align:end"><span class="b" style="color:var(--fg)">4.0 of 5.9 GB</span><br>Ready at 15:21</p></div>{segs(UB,h=12)}{SCALE}</div>
<div class="nums">{NUMS}</div>{tabs3()}
<div style="flex:1;min-height:236px">{when("general",F1+F2,tab=="general")}{when("progress",f"""<div class="col">{pieces("w20",25)}{KEY("One is 30 MB")}</div>""",tab=="progress")}{when("parts",f"""<div>{lanes()}<div style="height:10px"></div>{WHY}</div>""",tab=="parts")}</div>
<div class="row">{btn("Pause","pri grow","pause")}{btn("Show folder","grow","folder")}{ib("more","More","sm",href="MenuDownload")}</div></aside>'''
def bottom(tab='general'):
    return f'''<section class="p d" aria-label="Summary" style="gap:14px"><div class="row"><div style="flex:1">{tabs3()}</div>{dockb()}</div>
<div style="display:grid;grid-template-columns:330px minmax(0,1fr);gap:30px;align-items:start"><div class="col" style="gap:14px"><div class="row" style="gap:12px">{fi("ubuntu.iso",s=44)}<div style="min-width:0"><h2 class="h2" style="line-height:20px">ubuntu-26.04-desktop-amd64.iso</h2><p class="xs f3">Disk image, 5.9 GB</p></div></div><div class="row between" style="align-items:flex-end"><p class="pct">68<span class="u">%</span></p><p class="sm f2" style="text-align:end"><span class="b" style="color:var(--fg)">4.0 of 5.9 GB</span><br>Ready at 15:21</p></div><div>{segs(UB,h=12)}{SCALE}</div></div>
<div style="min-height:178px">{when("general",f"""<div class="nums four" style="margin-bottom:12px">{NUMS}</div><div class="facts2"><div>{F1}</div><div>{F2}</div></div>""",tab=="general")}{when("progress",f"""<div class="col">{pieces("w64",64)}{KEY("One square is 12 MB")}</div>""",tab=="progress")}{when("parts",f"""<div class="facts2"><div>{lanes()[:lanes().index('<div class="lane"><span class="sm f3" style="width:12px">5')]}</div><div>{lanes()[lanes().index('<div class="lane"><span class="sm f3" style="width:12px">5'):]}</div></div><div style="height:12px"></div>{WHY}""",tab=="parts")}</div></div></section>'''
def js(dock='side',tab='general',theme='dark'): return """constructor(p){super(p);this.state={d:'%s',t:'%s'}}
renderVals(){const s=this.state,c={},go={};['general','progress','parts'].forEach(k=>{c[k]=s.t===k?'on':'';go[k]=()=>this.setState({t:k})});
return{theme:this.props.theme??'%s',c,go,general:s.t==='general',progress:s.t==='progress',parts:s.t==='parts',isSide:s.d==='side',isBot:s.d==='bot',isOff:s.d==='off',dk:'dk-'+s.d,side:()=>this.setState({d:'side'}),bottom:()=>this.setState({d:'bot'}),hide:()=>this.setState({d:'off'})}}"""%(dock,tab,theme)
ACTS=btn('Pause all','','pause')+btn('Add many','','list','DlgAddMany')+btn('Add a link','pri','plus','DlgAddLink')
def downloads(dock='side',tab='general',top=True): return (head('Downloads','4 running, all done in about 6 minutes. 1 needs you.',ACTS)+filters() if top else '')+f'<div class="split {{{{ dk }}}}"><section class="p a flat">{lists()}</section>{when("isSide",detail(tab),dock=="side")}{when("isBot",bottom(tab),dock=="bot")}</div>'
def menu(items,x,y,w=236): return f'<div class="menu float" role="menu" style="left:{x}px;top:{y}px;width:{w}px">'+''.join('<hr>' if a is None else f'<a class="{a[3] if len(a)>3 else ""}" href="{a[2] or "Main"}.dc.html">{I(a[1],15)}{a[0]}</a>' for a in items)+'</div>'
def bulk():
    m=menu([('Pause 3','pause',''),('Move to tonight','moon',''),('Move to another queue','cal','DlgQueue'),('Limit speed','gear','DlgLimit'),None,('Copy 3 links','copy',''),None,('Remove 3','trash','DlgRemove','bad')],300,196)
    ro=lambda n,p,k:f'<div style="padding:9px 0;border-top:1px solid var(--line)"><div class="row between sm"><span class="nm"><b style="font-weight:500">{n}</b></span><span class="b">{k}%</span></div><div style="padding-top:7px">{segs(p,h=5)}</div></div>'
    d=f'''<aside class="p d" aria-label="Summary of what is chosen" style="gap:14px"><div class="row" style="gap:12px"><span class="row" style="gap:0">{fi("a.iso",s=36)}<span style="margin-inline-start:-14px">{fi("a.xz",s=36)}</span><span style="margin-inline-start:-14px">{fi("site","folder",36)}</span></span><div><h2 class="h2">3 chosen</h2><p class="xs f3">8.6 GB together</p></div></div><div><div class="row between" style="align-items:flex-end;margin-bottom:12px"><p class="pct">55<span class="u">%</span></p><p class="sm f2" style="text-align:end"><span class="b" style="color:var(--fg)">4.7 of 8.6 GB</span><br>Ready at 15:26</p></div>{segs([55],h=12)}{SCALE}</div><div class="nums">{num("Speed","48.2","MB/s")}{num("Time left","6","min")}</div><div>{ro("ubuntu-26.04",UB,68)}{ro("blender-5.0",BL,41)}{ro("site-backup",[23],23)}</div><span style="flex:1"></span><div class="row">{btn("Pause 3","pri grow","pause")}{btn("Remove 3","dan grow","trash","DlgRemove")}</div></aside>'''
    return head('Downloads','4 running, all done in about 6 minutes. 1 needs you.',ACTS.replace('Pause all','Pause 3'))+filters()+f'<div class="split"><section class="p a flat over">{lists((0,1,2))}{m}</section>{d}</div>'
def category():
    r=[('film','nasa-earth-2026-8k.mp4','images.nasa.gov','3.4 GB',stx('pause','Paused at 12%'),'25 December'),('film','aurora-timelapse.mp4','images.nasa.gov','2.0 GB',st('good','Ready'),'23 December'),('film','lecture-07.webm','ocw.example.edu','640 MB',st('good','Ready'),'20 December'),('film','tram-ride-4k.mkv','archive.org','5.1 GB',st('good','Ready'),'18 December'),('film','ferry-crossing.mp4','archive.org','1.2 GB',st('good','Ready'),'11 December'),('film','workshop-intro.mp4','Studio server','310 MB',st('warn','Moved or deleted'),'2 December')]
    return head('Video','6 files, 12.7 GB. New ones go to Videos.',btn('Open the folder','','folder')+btn('Change this category','','edit','DlgCategory'))+'<section class="p flat" style="flex:1">'+table([('Name',44,0),('Size',12,1),('State',22,0),('Added',14,0),('',8,1)],[[nm(a,b,c),d,e,f'<span class="f2">{f}</span>',ib('folder','Show in folder')] for a,b,c,d,e,f in r]).replace('class="tb"','class="tb tall"')+'</section>'
def crumb(*a): return '<span class="crumb">'+I('right',12,'f3').join(f'<a href="{h}.dc.html">{t}</a>' if h else f'<b>{t}</b>' for t,h in a)+'</span>'
def opened():
    name='ubuntu-26.04-desktop-amd64.iso'
    ring=f'<div style="position:relative;width:228px;height:228px"><svg width="228" height="228" viewBox="0 0 228 228" role="img" aria-label="68 percent"><circle cx="114" cy="114" r="106" fill="none" stroke="var(--line-2)" stroke-width="12"></circle><circle cx="114" cy="114" r="106" fill="none" stroke="var(--gold)" stroke-width="12" stroke-linecap="round" stroke-dasharray="{.68*666:.1f} 666" transform="rotate(-90 114 114)"></circle></svg><div style="position:absolute;inset:0;display:flex;flex-direction:column;align-items:center;justify-content:center;text-align:center"><p class="pct" style="font-size:70px;line-height:64px">68<span class="u" style="font-size:24px">%</span></p><p class="sm b" style="margin-top:8px">4.0 of 5.9 GB</p><p class="xs f3">1 minute left</p></div></div>'
    flow=''.join(f'<div class="row" style="gap:12px;min-height:16px"><span class="xs f3" style="width:84px">{r}</span><div style="flex:1;position:relative;height:7px;border-radius:99px;background:var(--line-2)"><span style="position:absolute;inset-block:0;inset-inline-start:0;width:{p}%;border-radius:99px;background:var(--gold)"></span><span style="position:absolute;top:-3px;inset-inline-start:calc({p}% - 7px);width:13px;height:13px;border-radius:50%;background:var(--fg);border:3.5px solid var(--gold);box-sizing:border-box"></span></div><span class="sm b" style="width:64px;text-align:end">{s} <span class="xs f3">MB/s</span></span></div>' for s,p,r in LANES)
    who=f'<div class="row" style="gap:16px">{fi("a.iso",s=56)}<div style="flex:1;min-width:0"><h1 class="h1">{name}</h1><p class="sub">Disk image, 5.9 GB, from releases.ubuntu.com</p></div>{btn("Copy link","q","copy")}{btn("Show folder","","folder")}{btn("Pause","pri","pause")}</div>'
    cap=lambda a,b:f'<div style="margin-bottom:14px"><h2 class="h2">{a}</h2><p class="xs f3">{b}</p></div>'
    trio=f'''<section class="p" style="padding:22px 24px 20px"><div class="trio"><div>{cap("8 parts","Each over its own connection to releases.ubuntu.com")}<div style="flex:1;display:flex;flex-direction:column;justify-content:space-between">{flow}</div><div class="row xs f3" style="padding-top:14px;height:30px">Fastest 5.2 MB/s, slowest 2.4 MB/s</div></div>
<div style="align-items:center;justify-content:center">{ring}</div>
<div>{cap("The whole file","344 of 512 squares are here. Two rows are one part.")}{pieces("w32",64)}<div style="padding-top:14px;height:30px">{KEY("")}</div></div></div></section>'''
    sp=panel('Speed',f'<div class="row" style="align-items:flex-end;gap:14px"><p class="kpi">31.4<span class="u">MB/s</span></p><span class="sm f3" style="padding-bottom:4px">29.8 on average</span></div>{line(series(4,70,31,6),8,46,150,grid=3)}<div class="row between ax"><span>2 min ago</span><span>Now</span></div>')
    done=panel('When it arrives',li('Check the file','SHA-256 from the site',sw(True,'Check the file'))+li('Open the folder','',sw(False,'Open the folder'))+li('Limit this one','',sel('No limit','Limit',104)))
    return crumb(('Downloads','Main'),(name,''))+who+trio+f'<div style="display:grid;grid-template-columns:minmax(0,1.2fr) minmax(0,1.1fr) minmax(0,.9fr);gap:16px">{sp}{panel("Details",f"<div>{F1+F2}</div>")}{done}</div>'
def finished():
    r=[('zip','krita-6.0-x64.appimage','download.kde.org','391 MB','Today, 14:02',st('good','Checked')),('disk','inkscape-1.5.msi','inkscape.org','118 MB','Today, 13:47',st('good','Checked')),('file','vlsi-lecture-notes.pdf','ocw.example.edu','22 MB','Today, 11:20',st('good','Here')),('music','field-recordings-vol2.flac','archive.org','1.1 GB','Yesterday',st('good','Here')),('folder','site-backup-2026-12-23','Studio server','2.3 GB','Yesterday',st('good','3,861 files')),('film','aurora-timelapse.mp4','images.nasa.gov','2.0 GB','Wednesday',st('warn','Moved or deleted')),('ul','release-build-1.4.zip','To Studio server','612 MB','Wednesday',st('good','Sent'))]
    return head('Downloads','38 finished this month, 61.4 GB.',btn('Clear the list','','x')+btn('Add a link','pri','plus','DlgAddLink'))+filters(4)+'<section class="p flat" style="flex:1">'+table([('Name',42,0),('Size',12,1),('Finished',18,0),('State',18,0),('',10,1)],[[nm(a,b,c),d,f'<span class="f2">{e}</span>',f,ib('folder','Show in folder')+ib('more','More',href='MenuDownload')] for a,b,c,d,e,f in r]).replace('class="tb"','class="tb tall"')+'</section>'
def empty(ic,t,s,b): return f'<section class="p flat fill" style="align-items:center;justify-content:center;text-align:center;min-height:460px;gap:14px"><span class="ico" style="width:56px;height:56px">{I(ic,24)}</span><h2 class="h2" style="font-size:19px;line-height:26px">{t}</h2><p class="f3" style="max-width:440px">{s}</p><div class="row" style="margin-top:6px">{b}</div></section>'
if __name__!='x':
    write('Main','Downloads',shell(downloads(),'Downloads'),'app',js=js())
    write('DownloadsPieces','Downloads, pieces on the side',shell(downloads('side','progress'),'Downloads'),'app',js=js('side','progress'))
    write('DownloadsBottom','Downloads, summary at the bottom',shell(downloads('bot'),'Downloads'),'app',js=js('bot'))
    write('DownloadsBottomPieces','Downloads, pieces at the bottom',shell(downloads('bot','progress'),'Downloads'),'app',js=js('bot','progress'))
    write('DownloadsBottomParts','Downloads, connections at the bottom',shell(downloads('bot','parts'),'Downloads'),'app',js=js('bot','parts'))
    write('DownloadsBulk','Downloads, several chosen and right-clicked',shell(bulk(),'Downloads'),'app')
    write('DownloadOpen','One download',shell(opened(),'Downloads'),'app')
    write('DownloadsFinished','Downloads, finished',shell(finished(),'Downloads'),'app')
    write('DownloadsCategory','Downloads, one category',shell(category(),'Downloads',sub='Video'),'app')
    write('DownloadsEmpty','Downloads, nothing yet',shell(empty('dl','No downloads yet','Paste a link, drop one on this window, or press download in your browser. ZDM takes it from there.',btn('Add a link','pri','plus','DlgAddLink')+btn('Connect a browser','','puzzle','SettingsBrowser')),'Downloads',speed=('0','0','Nothing is running'),count=False),'states')
    write('DownloadsOffline','Downloads, no internet',shell(head('Waiting for the internet','4 downloads stopped where they were. They go on by themselves when it is back.',btn('Try now','','refresh'),extra=chip('Offline','warn','warn'))+f'<section class="p flat" style="flex:1">{dltable([(a,b,c,d,"off" if e!="er" else e,f,stx("wifi","Waiting") if g[0].isdigit() else g,"",("play" if i=="pause" else i)) for a,b,c,d,e,f,g,h,i in DL],())}</section>','Downloads',chip('Offline','warn','warn'),('0','0','Waiting for the internet')),'states')
