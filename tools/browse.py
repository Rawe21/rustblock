"""Generate an offline, searchable view of a reference index next to Atlas.png."""
import json, sqlite3, sys
from pathlib import Path

folder=Path(sys.argv[1])
with sqlite3.connect(folder/'library.sqlite') as db:
    rows=[[kind,path,json.loads(stats)] for kind,path,stats in db.execute(
        "select kind,path,stats from assets order by kind!='java',kind,path")]
data=json.dumps(rows,ensure_ascii=True).replace('<',r'\u003c')
page="""<!doctype html><meta charset=utf-8><meta name=viewport content="width=device-width,initial-scale=1">
<title>Rustblock · Reference library</title>
<style>
body{margin:auto;max-width:1120px;background:#131722;color:#edf0f5;font:16px/1.5 system-ui;padding:3vw}
h1{font-size:30px;margin-bottom:5px}summary,button,select{cursor:pointer}summary,small{color:#aec5db}
img{width:100%}header{display:flex;gap:10px;position:sticky;top:0;background:#131722;padding:16px 0;flex-wrap:wrap;align-items:center}
input,select,button{padding:10px;border:1px solid #465368;border-radius:6px;font:inherit;background:#212a39;color:white}
input{flex:1}button:disabled{opacity:.35}article{border-top:1px solid #344153;padding:12px 0;overflow-wrap:anywhere}
strong{color:#ffdb99}small{display:block}code{font-size:13px;color:#c8d2df}b{display:inline-block;width:22px;height:17px}
</style>
<h1>Rustblock reference library</h1>
<details><summary>View the 12-weapon technique atlas</summary><img src="Atlas.png" alt="Weapon silhouettes, turned views and texture samples"></details>
<header><input id=q type=search placeholder="Find a weapon, material, pack or texture" aria-label="Search">
<select id=k aria-label="Asset type"><option value="">All assets</option></select><span id=hits></span>
<button id=prev>Back</button><button id=next>Next</button></header>
<main></main><script>
const rows=DATA, q=document.querySelector('#q'), k=document.querySelector('#k'), list=document.querySelector('main');
const back=document.querySelector('#prev'),forward=document.querySelector('#next');
for(const kind of new Set(rows.map(r=>r[0])))k.add(new Option(kind,kind));
let start=0;
function draw(){
 const terms=q.value.toLowerCase().split(/\\s+/);
 const matches=rows.filter(r=>(!k.value||r[0]===k.value)&&terms.every(t=>JSON.stringify(r).toLowerCase().includes(t)));
 list.replaceChildren();
 document.querySelector('#hits').textContent=(matches.length?start+1:0)+'–'+Math.min(start+32,matches.length)+' of '+matches.length;
 back.disabled=!start; forward.disabled=start+32>=matches.length;
 for(const [kind,path,s] of matches.slice(start,start+32)){
  const a=document.createElement('article');
  function add(tag,text){const el=document.createElement(tag);el.textContent=text;a.append(el);return el}
  add('strong',path.split(/[!/]/).pop()+'  ·  '+kind);add('small',path);
  if(s.palette){for(const color of s.palette){const chip=add('b','');chip.style.backgroundColor=color;chip.title=color}add('br','')}
  add('code',JSON.stringify(s).replaceAll(',"',', "'));list.append(a)
 }
}
back.onclick=()=>{start-=32;draw();scrollTo(0,0)};forward.onclick=()=>{start+=32;draw();scrollTo(0,0)};
q.oninput=k.onchange=()=>{start=0;draw()};draw()
</script>"""
(folder/'Library.html').write_text(page.replace('rows=DATA','rows='+data),encoding='utf8')
