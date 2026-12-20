"""Isolate V14 pigment, roughness and scattering on the final V14 mesh."""
import json
from pathlib import Path
from face_v13_skin_review import (BOXES,SUN,MODES,PORTRAIT,select_orm,verify_variants,
                                 relight,detail,differences)
from face_v14_hair_review import BASE,controls,capture,options
from face_v14_skin import bake
from face_v9_surface_review import record
from face_v10 import save
from mv_measure import digest,read_json,rgb
from verify import require


def examine(work,k,write,replay):
    exe,_,stage,_,cfg=controls(work,k)
    folder=work/'face-v14-lab/actors'/k
    dest=work/'face-v14-lab/skin'/k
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
    out=work/'face-v14-lab/skin'
    results=dict(lights=BOXES,portrait=PORTRAIT,actors={k:examine(work,k,write,replay) for k in BASE})
    save(out/'measurements.json',results,write)
    page=Path(__file__).with_suffix('.html').read_text(encoding='utf8')
    record(out/'index.html',page.replace('__DATA__',json.dumps(results,allow_nan=False)).encode(),write)


if __name__=='__main__':
    args=options()
    review(args.work.resolve(),args.write,args.replay)
