"""ZDM's themes: one list for the settings, the live board and zdm.css. Run it to check contrast and print the CSS."""
# key, name, words, light, bg, panel, card, raised, fg, fg2, fg3, accent
T=[('iris','Iris','ZDM’s own',0,'0D0E11','15171C','1B1E24','252932','ECEDF1','B3B7C2','9095A2','9BA6FF'),
('sapphire','Sapphire','Deep blue',0,'070F1F','0D1A33','12213F','1A2C52','EEF3FC','A9B8D3','8D9DBB','4CC2FF'),
('station','Station','Black and gold',0,'0A0D12','10141B','151A23','1E2430','ECE8E1','A9AFBA','8E95A2','E6C58F'),
('emerald','Emerald','Dark green',0,'06100D','0C1A16','11221D','193029','E8F1EC','A5B8AF','869B91','4FD6A0'),
('violet','Violet','Ink and lilac',0,'0D0A15','161122','1C162B','282039','F0ECF8','B5ACC8','988EAF','B99FFF'),
('black','Black','For OLED screens',0,'000000','000000','0C0C0D','1A1A1C','FFFFFF','B8B8BA','929295','7CB8FF'),
('graphite','Graphite','No colour at all',0,'0E0F10','17181A','1D1F21','292B2E','EDEDEC','B1B3B6','93969A','D5DAE1'),
('copper','Copper','Warm and dark',0,'110C09','1B1410','221A15','30251E','F3EAE3','C2B1A4','A08E81','F09A6B'),
('fjord','Fjord','Cold blue grey',0,'1B212B','222936','29313F','343E4F','E7ECF3','B7C1D0','A0ACBD','8FC7DE'),
('rose','Rose','Night and pink',0,'120B10','1C1219','241820','33232E','F6EAF0','C6B0BC','A58E9A','F59BC0'),
('lagoon','Lagoon','Deep teal',0,'051114','0A1C20','0F2429','17333A','E4F2F3','A3BBBF','839DA1','45D0D8'),
('cocoa','Cocoa','Brown and cream',0,'14100D','1E1915','26201B','342C25','F2EBDF','BFB3A4','A39687','DCC08A'),
('mist','Mist','ZDM’s own',1,'E9EAEE','FFFFFF','F6F7F9','ECEDF2','16181D','474C58','5A606D','4A4FD0'),
('daylight','Daylight','White and blue',1,'E9EEF6','FFFFFF','F4F7FC','E6ECF6','0F1B2E','435069','546078','1D5FD1'),
('sand','Sand','Warm and rust',1,'EFEAE1','FBF8F2','F5F0E7','EAE3D6','231D14','5A5040','675C4A','943E0B'),
('paper','Paper','Grey and bronze',1,'F1F2F4','FFFFFF','F7F8FA','ECEEF1','14171D','4B5261','5C636F','7D5210'),
('mint','Mint','Fresh green',1,'E4EFEA','FCFEFD','F2F8F5','E3EEE9','10211A','40574D','50665C','0B6E55'),
('blush','Blush','Soft pink',1,'F4E9ED','FFFCFD','FAF2F5','F1E4E9','27151D','5F4852','6D5560','A82C5F')]
def rgb(h): return tuple(int(h[i:i+2],16) for i in(0,2,4))
def lum(h):
    v=[x/255 for x in rgb(h)]; v=[x/12.92 if x<=.04045 else((x+.055)/1.055)**2.4 for x in v]; return .2126*v[0]+.7152*v[1]+.0722*v[2]
def con(a,b): a,b=sorted((lum(a),lum(b)),reverse=True); return (a+.05)/(b+.05)
def css():
    o='/* themes, made by themes.py */\n'
    for k,_,_,l,bg,pa,ca,ra,f1,f2,f3,ac in T:
        r,g,b=rgb(ac); w='22,24,29' if l else '255,255,255'
        sel={'iris':'.app,.ov,.mini,[data-skin=iris]','mist':'[data-theme=light],[data-skin=mist]'}.get(k,f'[data-skin={k}]')
        st='--good:#0B6243;--warn:#854206;--bad:#A32A36;' if l else '--good:#5AD4A3;--warn:#F0A35E;--bad:#EF7B84;'
        o+=f"{sel}{{--bg:#{bg};--panel:#{pa};--card:#{ca};--raised:#{ra};--sunk:#{ra if l else bg};--hover:rgba({w},.05);--line:rgba({w},{.09 if l else .08});--line-2:rgba({w},{.18 if l else .16});--fg:#{f1};--fg-2:#{f2};--fg-3:#{f3};--gold:#{ac};--gold-soft:rgba({r},{g},{b},{.12 if l else .16});{st}--primary:#{f1};--on-primary:#{pa if l else bg}}}\n"
    return o
if __name__=='__main__':
    bad=0
    for t in T:
        for n,f,bs in [('fg-3',t[10],t[4:8]),('fg-2',t[9],t[4:8]),('accent',t[11],t[4:7])]+[(n,h,t[4:7]) for n,h in ([('good','0B6243'),('warn','854206'),('bad','A32A36')] if t[3] else [('good','5AD4A3'),('warn','F0A35E'),('bad','EF7B84')])]:
            for b in bs:
                if con(f,b)<4.5: bad+=1; print(t[0],n,f,'on',b,round(con(f,b),2))
    print(len(T),'themes,',bad,'pairs under 4.5'); raise SystemExit(bool(bad))
