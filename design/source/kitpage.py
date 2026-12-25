from kit import *
def kit():
    r=lambda *a:f'<div class="row wrap">{"".join(a)}</div>'
    b=panel('Buttons',r(btn('Main','pri'),btn('Plain'),btn('Quiet','q'),btn('Danger','dan'),btn('Small','sm'),btn('With icon','','dl'),btn('Off','','','','disabled'),ib('pause','Icon','')),cls='s2')
    p=panel('Progress',segs([92,71,64,88,59,73,47,50],h=8)+segs([24,9,11,4],'off',8)+segs([37],'er',8)+segs([100],'ok',8)+'<p class="xs f3">Running. Paused. Needs you. Ready.</p>',cls='s2')
    s=panel('Status and chips',r(st('good','Ready'),st('warn','Needs you'),st('bad','Failed'),st('gold','Running'))+r(chip('Neutral'),chip('Connected','good','check'),chip('Offline','warn','warn'),chip('Stopped','bad','x'),chip('Running','gold','pulse')),cls='s2')
    f=panel('Fields',r(inp('Typed text','Field','link',200),inp('','Empty','search',170,'Find'),sel('A choice','Choice',140))+r(seg(['One','Two','Three'],0),sw(True,'On'),sw(False,'Off'))+sl(1,16,8,'Slider'),cls='s2')
    t=panel('Type','<p class="hero">48.2<span class="u">MB/s</span></p><p class="h1">Page title</p><p class="h2">Panel title</p><p>Body, 14 px</p><p class="sm f2">Secondary, 12.5 px</p><p class="eb">Small label</p>',cls='s2')
    c=panel('Colours','<div class="g4" style="grid-template-columns:repeat(4,minmax(0,1fr));gap:10px">'+''.join(f'<div class="col" style="gap:5px"><span style="height:44px;border-radius:var(--r);border:1px solid var(--line-2);background:var(--{v})"></span><span class="xs f2">{n}</span></div>' for v,n in [('bg','Page'),('panel','Panel'),('raised','Raised'),('sunk','Sunk'),('gold','Accent'),('good','Good'),('warn','Warn'),('bad','Bad'),('fg','Text'),('fg-2','Text 2'),('fg-3','Text 3'),('primary','Main button')])+'</div>',cls='s2')
    return f'<div style="padding:40px;display:flex;flex-direction:column;gap:18px"><h1 class="h1">Kit</h1><div class="g4">{b}{p}{s}{f}{t}{c}</div></div>'
for n,t in [('KitDark','dark'),('KitLight','light')]: write(n,'Kit, '+t,kit(),'kit',w=1200,h=900,cls='app ov flat',fill=False,theme=t)
JS="""constructor(p){super(p);this.state={on:true}}
renderVals(){return{theme:this.props.theme??'dark',cls:this.state.on?'mo on':'mo',play:()=>{this.setState({on:false});setTimeout(()=>this.setState({on:true}),420)}}}"""
rows=[('Page changes','The new page fades in and rises 6 px.','180 ms','<div class="mx rise"><section class="p" style="padding:12px 14px"><p class="b">Downloads</p><p class="xs f3">4 running</p></section></div>'),
('A window opens','Settings and dialogs: fade, and grow from 98%. Closing is quicker.','180 ms, 120 ms','<div class="mx pop"><div class="dlg" style="padding:14px 16px;gap:6px"><p class="b">Add a link</p><p class="xs f3">Paste a link</p></div></div>'),
('Progress','The bar glides to its next value once a second. Numbers don’t roll.','1 s, even','<div class="mx bar2" style="width:100%"><div class="parts" style="height:8px"><i><b></b></i><i><b></b></i><i><b></b></i><i><b></b></i></div></div>'),
('A download finishes','The bar turns green once. The row then moves to Finished.','240 ms','<div class="mx done" style="width:100%"><div class="parts" style="height:8px"><i><b style="width:100%"></b></i></div></div>'),
('A message arrives','Slides in from the edge, stays 6 seconds.','220 ms','<div class="mx slide"><div class="toast"><span class="good">'+I('check',16)+'</span><span class="sm b">krita is ready</span></div></div>'),
('Switches and hover','Only colour and the knob move.','120 ms','<div class="mx knob"><span><i></i></span></div>')]
body=''
body+=f'<div class="{{{{ cls }}}}" style="padding:40px;display:flex;flex-direction:column;gap:18px"><div class="hd"><div><h1 class="h1">Motion</h1><p class="sub">Short and quiet. Nothing moves while you only look. No glass, no blur, no bounce.</p></div><button class="btn pri" onClick="{{{{ play }}}}">{I("play",15)}Play them</button></div><div class="g3">'+''.join(f'<section class="p"><div style="height:104px;display:grid;place-items:center">{d}</div><div style="border-top:1px solid var(--line);padding-top:12px"><div class="row between"><p class="b">{a}</p><span class="mono xs f3">{t}</span></div><p class="sm f3" style="margin-top:4px">{b}</p></div></section>' for a,b,t,d in rows)+'</div><p class="sm f3">When the computer asks for less motion, everything appears at once.</p></div>'
write('KitMotion','Motion',body,'kit',w=1200,h=720,cls='app ov flat',fill=False,js=JS)
