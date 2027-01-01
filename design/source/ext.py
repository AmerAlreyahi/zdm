from kit import *
# The extension only hands downloads to ZDM. It is always dark. extension/static/zdm.css has the same measures.
CSS="""<style>
.ex{--a:155,166,255;--glow:var(--a);color:#ECEDF1;background:#15171C;--tile:rgba(255,255,255,.055)}
.ex .pop{display:flex;flex-direction:column;gap:12px;flex:1;padding:14px 18px 20px;background:radial-gradient(ellipse 250px 220px at 50% -12px,rgba(var(--glow),.5),rgba(var(--glow),.17) 52%,rgba(var(--glow),0)) no-repeat}
.ex .warm{--glow:240,163,94}
.ex .hero{display:flex;align-items:center;justify-content:center;gap:13px;height:100px}
.ex .end{display:grid;place-items:center;width:52px;height:52px;border-radius:16px;background:rgba(255,255,255,.08);border:1px solid rgba(255,255,255,.16)}
.ex .ghost{display:grid;place-items:center;width:58px;height:58px;border-radius:15px;border:1.5px dashed #9095A2;color:#B3B7C2}
.ex .beam{display:flex;align-items:center;gap:5px;width:106px;color:#DDE1FF}.ex .beam.dim{color:#9095A2}
.ex .beam i{flex:1;height:4px;background:radial-gradient(circle,currentColor 1.4px,transparent 1.9px) 0 50%/10px 4px repeat-x}
.ex .mid{display:grid;place-items:center;width:28px;height:28px;border-radius:50%;background:rgba(var(--glow),.18);color:rgb(var(--glow))}
.ex .says{min-height:76px;margin-bottom:12px;text-align:center}.ex .says h1{font-size:25px;line-height:32px;font-weight:600}.ex .says p{color:#B3B7C2}
.ex .item{display:flex;align-items:center;gap:14px;min-height:64px;padding:12px 16px 12px 14px;border-radius:14px;background:var(--tile)}
.ex .ico2{display:grid;place-items:center;width:36px;height:36px;border-radius:11px;background:rgba(var(--a),.15);color:#9BA6FF;flex:none}
.ex .item p:first-child{font-weight:500}.ex .item p+p{font-size:12.5px;color:#9095A2}
.ex .big{height:48px;border-radius:14px}
.ex .page{width:100%;flex:1;padding:44px max(20px,calc(50% - 340px)) 56px;display:flex;flex-direction:column;gap:24px;background:radial-gradient(ellipse 620px 270px at 50% 0,rgba(var(--a),.42),rgba(var(--a),.14) 52%,rgba(var(--a),0)) no-repeat #0D0E11}
.ex .card{background:#15171C;border:1px solid rgba(255,255,255,.08);border-radius:16px;overflow:hidden}.ex .card .item{background:none;border-radius:0;min-height:70px}
.ex .card .item+.item{border-top:1px solid rgba(255,255,255,.08)}
</style>"""
def page(n,t,b,w=380,h=420,**k): write(n,t,CSS+b,k.pop('page','ext'),w=w,h=h,fill=False,cls='app ex',**k)
def item(ic,a,b='',r=''): return f'<div class="item"><span class="ico2">{I(ic,20)}</span><div style="flex:1;min-width:0"><p>{a}</p>{f"<p>{b}</p>" if b else ""}</div>{r}</div>'
def pop(mid,right,title,text,rest,warm=False,dim=True):
    return f'<div class="pop {"warm" if warm else ""}"><div class="row"><b style="flex:1;font-size:15px">ZDM</b>{ib("gear","Settings",href="ExtOptions")}</div><div class="hero"><span class="end">{I("globe",26)}</span><span class="beam {"dim" if dim else ""}"><i></i>{mid}</span>{right}</div><div class="says"><h1>{title}</h1><p>{text}</p></div>{rest}</div>'
GO=f'<span>{I("right",20)}</span>'
MID=lambda ic:f'<span class="mid">{I(ic,17)}</span><i></i>'
GLOW=LOGO(60,f'border-radius:14px;box-shadow:0 0 46px 10px rgba(155,166,255,.4)'); DIM=LOGO(60,'opacity:.5')
def popup(on=True,site=True): return pop(GO,GLOW if on and site else DIM,'Connected','Downloads stay in the browser' if not on else 'Downloads go straight to ZDM' if site else 'Downloads here stay in the browser',item('dl','Send downloads to ZDM','On for every site' if on else 'Off for every site',sw(on,'Send downloads to ZDM'))+item('globe','images.nasa.gov','On for this site' if site else 'Off for this site',sw(site,'images.nasa.gov')),dim=not(on and site))
SAFE=lambda t:item('check','Nothing is lost',t)
page('ExtPopup','Popup',popup())
page('ExtSiteOff','Popup, off on this site',popup(site=False))
page('ExtOff','Popup, ZDM is closed',pop(MID('power'),DIM,'ZDM is closed','It starts by itself with your next download, or start it now.',btn('Start ZDM','pri big','power','ExtPopup')+SAFE('If it can’t start, the browser takes the file'),warm=True))
page('ExtMissing','Popup, ZDM isn’t installed',pop(MID('x'),f'<span class="ghost">{I("dl",25)}</span>','Get the ZDM app','The extension sends your downloads to it. This panel connects by itself.',btn('Download ZDM','pri big','dl')+SAFE('The browser downloads as usual until then')))
page('ExtAccess','Popup, before it is allowed',pop(GO,DIM,'One step left','ZDM needs your permission to see downloads made by forms, so it can leave those alone, and to pass on a site’s sign-in.',btn('Allow','pri big','','ExtPopup'),warm=True))
write('ExtMenu','Right-click menu','<div class="menu" role="menu">'+''.join('<hr>' if x is None else f'<button>{x}</button>' for x in ['Open link in new tab','Save link as…','Copy link'])+'<hr><a href="DlgAddLink.dc.html">'+LOGO(15)+'Download with ZDM</a><a href="ExtLinks.dc.html">'+LOGO(15)+'Download all links</a></div>','ext',w=348,h=290,cls='app ov',fill=False)
page('ExtLinks','All links, from the right-click menu',f'<div class="pop" style="background:none"><h1 class="h2">42 links, 6 chosen</h1>{inp("frame-*.tif","Filter","filter")}{seg(["All","Images","Video","Files"],3,"Kind")}<div>'+''.join(f'<div class="li" style="min-height:38px"><input type="checkbox" class="ckb" aria-label="frame-0{i}.tif" {"checked" if i<7 else ""}><span class="sm" style="flex:1">frame-0{i}.tif</span></div>' for i in range(1,8))+f'</div>{btn("Send 6 to ZDM","pri big","","DlgAddMany")}</div>',w=400,h=560)
page('ExtCaught','Only when ZDM didn’t take a right-click download',f'<div class="row" style="padding:16px;gap:14px;flex:1">{LOGO(30)}<div style="flex:1;min-width:0"><p class="b">ZDM didn’t take it</p><p class="sm f3">No room on the disk.</p></div>{btn("Use the browser")}</div>',w=540,h=150)
def group(t,*rows): return f'<section><h2 class="sm f2" style="margin:0 4px 9px">{t}</h2><div class="card">{"".join(rows)}</div></section>'
page('ExtOptions','Settings',f'<div class="page"><div class="row" style="gap:18px">{GLOW}<div style="flex:1"><h1 class="h1">Settings</h1><p class="f2">Downloads go straight to ZDM</p></div>{st("good","Connected to ZDM 1.0.0")}</div>'
 +group('Downloads',item('dl','Send downloads to ZDM','Instead of the browser',sw(True,'Send downloads to ZDM')),item('sliders','Only files larger than','Smaller ones stay in the browser','<div class="fld" style="width:96px;justify-content:space-between"><span>5</span><span class="f3 xs">MB</span></div>'))
 +group('Sites to leave to the browser',item('globe','mail.example.com','Downloads here stay in the browser',ib('x','Remove mail.example.com')),f'<div class="row" style="padding:14px"><div style="flex:1">{inp("","Site","globe","","example.com")}</div>{btn("Add")}</div>')
 +group('Privacy',item('key','Pass on your sign-in','Only for the file you download, only to ZDM on this computer',sw(True,'Pass on your sign-in')),item('shield','Private windows','Off unless you also allow it in the browser',sw(False,'Private windows')))
 +f'<p class="row sm f2">{I("shield",18,"good")}Nothing leaves this computer. No account and no tracking.</p></div>',w=1100,h=900)
page('ExtWelcome','Page after installing',f'<div class="page" style="align-items:center;justify-content:center">{LOGO(72,"border-radius:16px;box-shadow:0 0 60px 12px rgba(155,166,255,.4)")}<div class="says" style="margin:0"><h1>Ready. Download as always.</h1><p style="max-width:460px">ZDM on this computer answered. The next file over 5 MB goes there by itself.</p></div><div class="card" style="width:440px">{item("dl","Press download","Big files go to ZDM.")}{item("link","Right-click a link","Send just that one.")}</div>{btn("Settings","","gear","ExtOptions")}</div>',w=1100,h=680)
