// preview-only stand-in for the canvas runtime
class DCLogic{constructor(p){this.props=p||{}}setState(s){Object.assign(this.state,s);window.__r()}}
window.DCLogic=DCLogic;
document.addEventListener('DOMContentLoaded',()=>{const s=document.querySelector('script[data-dc-script]');const C=new Function('DCLogic',s.textContent+';return Component')(DCLogic);const c=new C({});c.state=c.state||{};
const x=document.querySelector('x-dc'),h=x.querySelector('helmet');[...h.children].forEach(e=>document.head.append(e));h.remove();const tpl=x.cloneNode(true);
const get=(v,p)=>{p=p.trim();if(p==='true')return true;if(p==='false')return false;return p.split('.').reduce((a,k)=>a==null?a:a[k],v)};
const go=(n,v,out)=>{if(n.nodeType===3){out.append(n.data.replace(/\{\{(.+?)\}\}/g,(_,p)=>{const r=get(v,p);if(r===undefined)console.error('HOLE',p);return r}));return}if(n.nodeType!==1)return;const t=n.localName;
if(t==='sc-if'){if(get(v,n.getAttribute('value').slice(2,-2)))n.childNodes.forEach(k=>go(k,v,out));return}
if(t==='sc-for'){for(const i of get(v,n.getAttribute('list').slice(2,-2)))n.childNodes.forEach(k=>go(k,{...v,[n.getAttribute('as')]:i},out));return}
const e=n.cloneNode(false);for(const a of [...n.attributes]){const m=a.value.match(/^\{\{(.+?)\}\}$/);if(m){const r=get(v,m[1]);if(/^on/i.test(a.name)){e.removeAttribute(a.name);if(a.name!=='onchange')e.addEventListener(a.name.slice(2).toLowerCase(),r)}else if(r===false)e.removeAttribute(a.name);else e.setAttribute(a.name,r)}else e.setAttribute(a.name,a.value.replace(/\{\{(.+?)\}\}/g,(_,p)=>get(v,p)))}n.childNodes.forEach(k=>go(k,v,e));out.append(e)};
window.__r=()=>{x.replaceChildren();tpl.childNodes.forEach(k=>go(k,c.renderVals(),x))};window.__r()});
// pictures use the bundled fonts, never the network
{const s=document.createElement('style');s.textContent=[['Instrument Serif','InstrumentSerif-Regular',400],...['Regular','Medium','SemiBold'].flatMap((w,i)=>[['IBM Plex Sans','IBMPlexSans-'+w,400+i*100],['IBM Plex Sans Arabic','IBMPlexSansArabic-'+w,400+i*100]]),['IBM Plex Mono','IBMPlexMono-Regular',400],['IBM Plex Mono','IBMPlexMono-Medium',500]].map(([f,n,w])=>`@font-face{font-family:"${f}";font-weight:${w};src:url(../../fonts/${n}.ttf)}`).join('');document.head.append(s);
document.addEventListener('DOMContentLoaded',()=>document.querySelectorAll('link[href*="fonts.googleapis"]').forEach(e=>e.remove()))}
