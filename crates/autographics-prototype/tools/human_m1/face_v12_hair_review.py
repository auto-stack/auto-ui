"""Isolated V12 groom experiment with V11 heads, lights and frozen renderer."""
from argparse import ArgumentParser
from pathlib import Path
import json

import numpy as np

from bake import WORK
from face_v9_surface_review import record
from face_v10 import render,save
from face_v11_runtime import face_rows
from face_v12_hair import bake
from face_v12_runtime import atlas
from mv_measure import digest,read_json,rgb
from verify import require

VIEWS=('portrait','turn','side','front','left','profile')
PART={'f1':535,'m1':605}


def parting(a,x,threshold):
    """First exposed skin in a 73-column crop centered on the V11 part."""
    c=a[230:400,x-36:x+37].astype(float)
    skin=(c[:,:,0]>threshold)&(c[:,:,0]-c[:,:,2]>16)
    require(skin.any(axis=0).all(),'Forehead outside fixed test window')
    y=np.argmax(skin,axis=0)
    shoulders=np.median(np.r_[y[:14],y[-14:]])
    return float(shoulders-y[18:55].min())


def measure(folder,bare,x):
    front=rgb(folder/'portrait.png')
    side=rgb(folder/'left.png')
    change=np.abs(side.astype(float)-bare).max(axis=2)>16
    return dict(part_px=[parting(front,x,t) for t in (110,120,130)],
                temple_pixels=int(change[500:650,600:745].sum()),
                cheek_pixels=int(change[490:690,250:625].sum()))


def examine(work,k,write):
    old=work/'face-v11-lab'
    root=work/'face-v12-lab/hair'
    config=read_json(Path(__file__).with_name('face_v12.at'))
    base=old/'actors'/k
    exe=old/'runtime/age-asset.exe'
    source=base/'bare'/(k+'.glb')
    rig=base/'styled/portrait.json'
    require(digest(source)==config['actors'][k]['bare']
            and digest(exe)==config['renderer_sha256']
            and digest(rig)==config['actors'][k]['rig'],'V11 portrait baseline drift')
    cfg=read_json(rig)
    cfg['shots']=[s for s in cfg['shots'] if s['name'] in VIEWS]
    require(len(cfg['shots'])==len(VIEWS),'V11 camera missing')
    for mode in ('styled','bare'):
        frame=base/mode
        cap=read_json(frame/'capture.json')
        require(cap['renderer']==digest(exe) and cap['source']==digest(frame/(k+'.glb')) and
                all(digest(frame/'frames'/(s+'.png'))==cap['png'][s] for s in VIEWS),'V11 frame drift')
        rig=read_json(frame/'portrait.json')
        rig['shots']=[s for s in rig['shots'] if s['name'] in VIEWS]
        require(rig==cfg,'V11 control rig mismatch')
    bare=source.read_bytes()
    image=rgb(base/'bare/frames/left.png')
    ref=measure(base/'styled/frames',image,PART[k])
    original=read_json(base/'build.json')
    require(original['assets']['styled']['sha256']==config['actors'][k]['styled']
            ==digest(base/'styled'/(k+'.glb')),'V11 groom drift')
    result=dict(styled=ref,part_x=PART[k],bare=digest(source),renderer=digest(exe))
    textures=[]
    for tier in ('full','medium'):
        out=root/k/tier
        model,stats=bake(bare,k,level=tier)
        face_rows(bare,model)
        textures.append(atlas(model))
        record(out/(k+'.glb'),model,write)
        record(out/'stage.age3d.at',(base/'bare/stage.age3d.at').read_bytes(),write)
        capture=render(exe,out,cfg,write)
        observed=measure(out/'frames',image,PART[k])
        result[tier]=dict(**observed,mesh=stats,capture=capture)
        print(k,tier,observed,flush=True)
    require(textures[0]==textures[1],'V12 hair atlas varies by tier')
    result['maps']=textures[0]
    return result


def main(work,write):
    results={k:examine(work,k,write) for k in PART}
    folder=work/'face-v12-lab/hair'
    save(folder/'measurements.json',results,write)
    for actor,data in results.items():
        data['styled']['mesh']=read_json(work/'face-v11-lab/actors'/actor/'build.json')['hair']
    template=Path(__file__).with_suffix('.html').read_text(encoding='utf8')
    html=template.replace('__DATA__',json.dumps(results,allow_nan=False))
    record(folder/'index.html',html.encode('utf8'),write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    main(args.work.resolve(),args.write)
