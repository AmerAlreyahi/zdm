from kit import *
import re
import kit,app1,themes
from app1 import downloads,js,lanes,pieces,KEY,WHY,F1,F2,NUMS,SCALE,LANES,UB,num,fact,crumb,ACTS,lists,detail,when,filters
PG='kit'
# ---- try every theme on the real page
sw_=''.join(f'<button class="tsw {{{{ on.{t[0]} }}}}" data-skin="{t[0]}" aria-label="{t[1]}, {t[2]}" onClick="{{{{ pk.{t[0]} }}}}"><i></i>{t[1]}</button>' for t in themes.T)
J=js().replace("d:'side',t:'general'","d:'side',t:'general',k:'copper'").replace("return{","const on={},pk={};%s.forEach(k=>{on[k]=s.k===k?'on':'';pk[k]=()=>this.setState({k})});return{on,pk,sk:s.k,"%json.dumps([t[0] for t in themes.T]))
write('ThemeTry','Try the themes, click one',f'<div style="display:flex;flex-wrap:wrap;gap:8px;padding:14px 18px;background:#08090B">{sw_}</div><div class="app" data-skin="{{{{ sk }}}}" style="flex:1;min-height:0">{shell(downloads(),"Downloads")}</div>',PG,js=J)
# ---- the extension is missing: two quiet ways
FX='<svg width="{0}" height="{0}" viewBox="0 0 40 40" aria-hidden="true" style="flex:none"><rect width="40" height="40" rx="11" fill="#2B2F3A"></rect><circle cx="20" cy="20" r="11" fill="none" stroke="#F0A35E" stroke-width="2.400"></circle><path d="M9 20h22M20 9c5 6 5 16 0 22M20 9c-5 6-5 16 0 22" fill="none" stroke="#F0A35E" stroke-width="1.700"></path></svg>'
kit.ASK=f'''<div class="ask"><div class="row" style="gap:10px;align-items:flex-start">{FX.format(30)}<div style="flex:1;min-width:0"><p class="b sm">Connect Firefox</p><p class="xs f3">So it can send downloads here.</p></div></div><div class="row" style="gap:6px;margin-top:10px">{btn("Get it","sm pri grow","","DlgBrowser")}{btn("Not now","sm q grow")}</div></div>'''
write('DownloadsNoExt','Extension missing, idea 1, in the sidebar',shell(downloads(),'Downloads'),'pick',js=js()); kit.ASK=''
pop=f'''<div class="float" style="inset-inline-end:34px;bottom:34px;width:384px"><div class="dlg" style="padding:20px;gap:14px;background:var(--raised)"><div class="row" style="justify-content:center;gap:14px;padding:14px 0 6px">{FX.format(52)}<span style="flex:0 1 92px;border-top:2px dashed var(--gold);position:relative"><span style="position:absolute;top:-14px;inset-inline-start:calc(50% - 13px);width:26px;height:26px;border-radius:50%;background:var(--gold);color:var(--bg);display:grid;place-items:center">{I("dl",14)}</span></span>{LOGO(52)}</div><div style="text-align:center"><h2 class="h2">Let Firefox send downloads here</h2><p class="sm f2" style="margin-top:4px">Add the ZDM extension once. You press download as always.</p></div><div class="row">{btn("Not now","grow")}{btn("Get the extension","pri grow","out","DlgBrowser")}</div></div></div>'''
write('DownloadsNoExtB','Extension missing, idea 2, a small window',f'<div class="over" style="display:flex;flex-direction:column;flex:1">{shell(downloads(),"Downloads")}{pop}</div>','pick',js=js())
