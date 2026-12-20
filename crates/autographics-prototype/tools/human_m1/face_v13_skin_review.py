"""Isolate V13 regional pigment and optical maps on the delivered animated face."""
from pathlib import Path
from tempfile import TemporaryDirectory
import json
import numpy as np
from scipy.ndimage import gaussian_filter

from bake import call
from face_v9_surface_review import record
from face_v10 import save
from face_v11 import TARGETS,signed,illumination
from face_v12_runtime import atlas
from face_v13_hair_review import BASE,controls,capture,options,retry_incomplete
from face_v13_skin import bake
from mv_measure import digest,read_json,rgb
from nose_v5_mesh import parse,channel,repack
from verify import require

SUN=('left','right','grazing')
MODES=('old','pigment','optics','full')
# Pixel windows in the frozen V8 lighting setup. Keep the original boxes.
BOXES=dict(socket=(277,96,356,171),cheek=(201,260,312,403),upper_lip=(390,464,510,493),
           bridge=(430,190,481,268),forehead=(385,2,530,40))
PORTRAIT=dict(cheek=(300,551,381,625),forehead=(458,328,566,386),chin=(470,847,550,882))


def select_orm(source,other):
    """Replace only packed ORM pixels. Keep all attributes, normals and animation."""
    d,b=parse(source)
    new,buf=parse(other)
    target=d['bufferViews'][d['images'][0]['bufferView']]
    ref=new['bufferViews'][new['images'][0]['bufferView']]
    i=ref['byteOffset']
    target.update(byteOffset=len(b),byteLength=ref['byteLength'])
    return repack(d,b+buf[i:i+ref['byteLength']],{})


def signature(blob):
    d,b=parse(blob)
    pr=d['meshes'][0]['primitives'][0]
    color=channel(d,b,pr['attributes']['COLOR_0'])
    uv=channel(d,b,pr['attributes']['TEXCOORD_0'])
    return signed(blob,targets=len(TARGETS))['geometry'],atlas(blob),color,uv


def verify_variants(models):
    data={m:signature(blob) for m,blob in models.items()}
    base,a,old,uv=data['old']
    _,b,new,_=data['full']
    require(a[0]!=b[0] and a[1]==b[1] and a[2]!=b[2] and not np.array_equal(old,new),
            'Skin variants failed to separate')
    for m,(geometry,maps,color,tex) in data.items():
        pig=m in ('pigment','full')
        orm=m in ('optics','full')
        require(geometry==base and maps==[b[0] if orm else a[0],a[1],b[2] if pig else a[2]] and
                np.array_equal(uv,tex) and np.array_equal(new if pig else old,color),'Variant drift '+m)
    eye=(abs(uv-[.04,.045])<.031).all(axis=1)
    require(eye.sum()==7168 and np.array_equal(old[eye],new[eye]),'Eye optics changed')
    return base


def detail(image):
    y=image.astype(float)@[.2126,.7152,.0722]
    fine=gaussian_filter(y,.52)-gaussian_filter(y,2.1)
    return {key:dict(mean=float(y[b:d,a:c].mean()),fine_sd=float(fine[b:d,a:c].std()))
            for key,(a,b,c,d) in PORTRAIT.items()}


def relight(work,exe,out,k,light,write,replay):
    name='sun_'+light
    path=out/name/'report.json'
    def current():
        if write and path.exists() and read_json(path)==dict(passed=False,status='pending'):
            call(exe,out,'check',name+'.age3d.at',out/name,'--ssaa',2)
        return illumination(work,exe,out,k,light,write)
    result=retry_incomplete(current,path)
    if replay:
        with TemporaryDirectory(dir=out) as temp:
            target=Path(temp)/'frames'
            report=retry_incomplete(lambda:call(exe,out,'check',name+'.age3d.at',target,'--ssaa',2),
                                    target/'report.json')
            require(report['passed'] and digest(target/(light+'.png'))==result['png'],'Relighting drift')
    return result


def differences(folder,light):
    frames={m:rgb(folder/m/('sun_'+light)/(light+'.png')).astype(float) for m in MODES}
    rows={}
    for key,(a,b,c,d) in BOXES.items():
        tile={m:f[b:d,a:c] for m,f in frames.items()}
        rows[key]={m:float(abs(tile[m]-tile['old']).mean()) for m in MODES[1:]}
    require(rows['bridge']['optics']>.01 and rows['cheek']['pigment']>.02,'Inert skin material')
    return rows


def examine(work,k,write,replay):
    exe,_,stage,_,cfg=controls(work,k)
    folder=work/'face-v13-lab/actors'/k
    dest=work/'face-v13-lab/skin'/k
    spec=read_json(folder/'build.json')
    def read(mode):
        path=folder/mode/(k+'.glb')
        require(digest(path)==spec['assets'][mode]['sha256'],'Model drift')
        return path.read_bytes()
    old=read('eyes')
    full,stats=bake(old,k)
    require(full==read('bare') and stats==spec['skin'],'Skin recipe mismatch')
    models=dict(old=old,pigment=select_orm(full,old),optics=select_orm(old,full),full=full)
    result=dict(geometry=verify_variants(models),renderer=digest(exe),stats=stats,cases={})
    for mode,blob in models.items():
        out=dest/mode
        log=capture(exe,out,k,blob,stage,cfg,write,replay)
        lights={light:relight(work,exe,out,k,light,write,replay) for light in SUN}
        row=dict(capture=log,lights=lights,texture=detail(rgb(out/'frames/front.png')))
        result['cases'][mode]=row
        print(k,mode,flush=True)
    require(len({v['capture']['world'] for v in result['cases'].values()})==1,'Portrait rig drift')
    for light in SUN:
        require(len({v['lights'][light]['scene'] for v in result['cases'].values()})==1,'Sun rig drift')
    result['regions']={light:differences(dest,light) for light in SUN}
    return result


def review(work,write,replay):
    out=work/'face-v13-lab/skin'
    results=dict(lights=BOXES,portrait=PORTRAIT,actors={k:examine(work,k,write,replay) for k in BASE})
    save(out/'measurements.json',results,write)
    page=Path(__file__).with_suffix('.html').read_text(encoding='utf8')
    record(out/'index.html',page.replace('__DATA__',json.dumps(results,allow_nan=False)).encode(),write)


if __name__=='__main__':
    args=options()
    review(args.work.resolve(),args.write,args.replay)
