"""Render a private technique atlas from the local index via rustblock edit."""
from references import read
from pathlib import Path
import sqlite3, tempfile, json, subprocess, sys
from PIL import Image,ImageDraw,ImageFont
root,library,rb=map(Path,sys.argv[1:])
db=sqlite3.connect(library/'library.sqlite')
names='great_sword bamboo_spear amethyst_axe gargoyle_axe witch_scythe fire_mace gale_glaive_windreaver awakened_cleric_faithcrusher laser_beam_weapon_sword thor_hammer bee_dagger magma_blade'.split()
atlas=Image.new('RGB',(1600,4*430),'#131722')
d=ImageDraw.Draw(atlas)
for i,name in enumerate(names):
    path,stats=db.execute("select path,stats from assets where path like ? and kind='java' order by path limit 1",('%/'+name+'.json',)).fetchone()
    stats=json.loads(stats)
    with tempfile.TemporaryDirectory() as tmp:
        tmp=Path(tmp)
        source=tmp/(name+'.json')
        source.write_bytes(read(root,path))
        for slot,tex in stats['textures'].items():
            if slot=='particle':continue
            f=tex.split(':')[-1].split('/')[-1]+'.png'
            if Path(f).name!=f:raise ValueError(f)
            matches=[p for p, in db.execute("select path from assets where kind='texture' and path like ?",('%/'+f,)) if p.split('!')[0]==path.split('!')[0]]
            if not matches:print('missing',name,f);continue
            candidate=max(matches,key=lambda m:len(__import__('os').path.commonprefix([m,path])))
            (tmp/f).write_bytes(read(root,candidate))
            if db.execute('select 1 from assets where path=?',(candidate+'.mcmeta',)).fetchone():
                (tmp/(f+'.mcmeta')).write_bytes(read(root,candidate+'.mcmeta'))
        angles=[0,0,0] if name=='awakened_cleric_faithcrusher' else [90,0,0]
        ops=[dict(op='open',file=str(source))]
        for label,a in [('side',angles),('relief',[angles[0]-26,14,0]),('standard',[90,0,0])]:
            ops.append(dict(op='render',size=448,path=str(tmp/(label+'.png')),angles=a,**({'units':42} if label=='standard' else {})))
        first=next(v for k,v in stats['textures'].items() if k!='particle')
        (tmp/'texture.png').write_bytes((tmp/(first.split(':')[-1].split('/')[-1]+'.png')).read_bytes())
        subprocess.run([rb,'edit',tmp/'study.rb',json.dumps(ops)],stdout=subprocess.DEVNULL,check=True)
        x=i%3*532;y=i//3*430
        for j,k in enumerate(['side','relief','texture']):
            pic=Image.open(tmp/(k+'.png')).convert('RGBA')
            if j<2:
                from PIL import ImageChops
                bbox=ImageChops.difference(pic.convert('RGB'),Image.new('RGB',pic.size,'#131722')).getbbox()
                pic=pic.crop(bbox)
                pic.thumbnail((185,316),Image.Resampling.LANCZOS)
                atlas.paste(pic,(x+8+j*192+(192-pic.width)//2,y+49+(330-pic.height)//2),pic)
            else:
                if pic.height>pic.width*2:pic=pic.crop((0,0,pic.width,pic.width))
                pic=pic.resize((120,max(1,int(120*pic.height/pic.width))),0)
                atlas.paste(pic,(x+402,y+122),pic)
        d.text((x+20,y+14),name.replace('_',' ').title(),fill='#f3e6cf',font=ImageFont.truetype('DejaVuSans-Bold.ttf',19))
        d.text((x+20,y+388),f"{stats['cubes']} elements     {stats['planes']} planes     {stats['faces']} faces",fill='#8ebbc5',font=ImageFont.truetype('DejaVuSans.ttf',16))
        d.line((x+12,y+424,x+520,y+424),fill='#374250')
        if name in ('amethyst_axe','gargoyle_axe','great_sword'):
            (library/(name+'.png')).write_bytes((tmp/'standard.png').read_bytes())
atlas.save(library/'Atlas.png')
