"""Index reference packs without extracting archive paths. Requires Pillow for artwork stats."""
import argparse, io, json, sqlite3, zipfile, base64
from pathlib import Path
from PIL import Image

def scan(root, out):
    out.mkdir(parents=True, exist_ok=True)
    db=sqlite3.connect(out/'library.sqlite')
    db.executescript('drop table if exists assets; create table assets(path text primary key,kind text,stats text);')
    def add(path,kind,**stats):
        db.execute("insert or replace into assets values(?,?,?)",(path,kind,json.dumps(stats)))
    def texture(path,data):
        with Image.open(io.BytesIO(data)) as im:
            im=im.convert('RGBA')
            colors=im.getcolors(65536) or []
            add(path,'texture',size=im.size,alpha=im.getchannel('A').getextrema(),colors=len(colors) or '>65536',
                palette=['#%02x%02x%02x'%c[:3] for n,c in sorted(colors,reverse=True) if c[3]][:8],
                emissive=path.lower().endswith('_e.png'))
    def walk(data,path,depth):
        if depth>10: raise ValueError('zip depth')
        with zipfile.ZipFile(data) as z:
            add(path,'archive',entries=len(z.infolist()))
            for f in z.infolist():
                if f.is_dir():continue
                p=path+'!'+f.filename
                ext=Path(f.filename).suffix.lower()
                try:
                    if ext not in {'.zip','.png','.bbmodel','.json','.mcmeta'}:continue
                    if f.file_size>128*1024**2:raise ValueError("oversize")
                    raw=z.read(f)
                    if ext=='.zip':walk(io.BytesIO(raw),p,depth+1)
                    elif ext=='.png':texture(p,raw)
                    elif ext=='.mcmeta':add(p,'metadata',data=json.loads(raw))
                    else:
                        obj=json.loads(raw.decode('utf-8-sig'))
                        if not isinstance(obj,dict):continue
                        cubes=[e for e in obj.get('elements',[]) if 'from' in e and 'to' in e]
                        if not cubes and ext!='.bbmodel':continue
                        faces=[v for e in cubes for v in e.get('faces',{}).values()]
                        tex=obj.get('textures',{})
                        if isinstance(tex,list):
                            for i,t in enumerate(tex):
                                if 'base64,' in t.get('source',''):texture(p+'!'+str(i)+'.png',base64.b64decode(t['source'].split(',')[1]))
                        add(p,'blockbench' if ext=='.bbmodel' else 'java',cubes=len(cubes),
                            span=[round(max(e['to'][i] for e in cubes)-min(e['from'][i] for e in cubes),2) for i in range(3)] if cubes else [],
                            rotated=sum(any(r) if isinstance(r,list) else bool(r.get('angle')) for r in (e.get('rotation') or {} for e in cubes)),planes=sum(any(a==b for a,b in zip(e['from'],e['to'])) for e in cubes),
                            faces=len(faces),uv_rotations=sum(bool(f.get('rotation')) for f in faces),
                            display=list(obj.get('display',{})),textures=tex if isinstance(tex,dict) else len(tex))
                except Exception as err:add(p,'error',reason=type(err).__name__)
    for f in sorted(root.rglob('*')):
        if f.suffix.lower()=='.zip':walk(f,str(f.relative_to(root)),0)
    db.commit()
    print(db.execute('select kind,count(*) from assets group by kind').fetchall())

def read(root,path):
    first,*parts=path.split('!')
    raw=(root/first).read_bytes()
    for part in parts:
        with zipfile.ZipFile(io.BytesIO(raw)) as z: raw=z.read(part)
    return raw

if __name__=='__main__':
    p=argparse.ArgumentParser()
    p.add_argument('library',type=Path)
    p.add_argument('--scan',type=Path)
    p.add_argument('--find',default='')
    p.add_argument('--kind')
    a=p.parse_args()
    if a.scan:scan(a.scan,a.library)
    else:
        for path,stats in sqlite3.connect(a.library/'library.sqlite').execute('select path,stats from assets where path like ? and kind like ? order by path',('%'+a.find+'%',a.kind or '%')):
            print(path,stats)
