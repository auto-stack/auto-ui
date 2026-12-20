"""Matched AGE renders with the same colours, topology, camera and light."""
from argparse import ArgumentParser
from pathlib import Path
import numpy as np

from bake import WORK,atom,call
from face_v8_lights import SUN,scene_for,ablation
from face_v9_lights import BOXES
from face_v9_surface_review import record
from face_v10 import save
from mv_measure import digest,read_json,rgb
from verify import require


def run(work,write=False):
    lab=work/'face-v10-lab'
    exe=lab/'runtime/age-asset.exe'
    root=lab/'lights'
    evidence=dict(renderer=digest(exe),cases={},lights=SUN,boxes=BOXES)
    for key in ('f1','m1'):
        actor=lab/'actors'/key
        base=actor/'base.glb'
        prior=work/'face-v9-lab/surface/after'/(key+'.glb')
        frames={}
        for version,blob in [('v9orm',ablation(prior,base)),('v10',base.read_bytes())]:
            dest=root/key/version
            record(dest/prior.name,blob,write)
            record(dest/'stage.age3d.at',(actor/'stage.age3d.at').read_bytes(),write)
            frames[version]={}
            for light in SUN:
                cfg=scene_for(work/'face-v8-review',key,light)
                out=dest/light
                scene=light+'.age3d.at'
                if write and not (dest/scene).is_file():
                    atom(exe,dest,light,cfg)
                if write and not (out/'report.json').is_file():
                    call(exe,dest,'check',scene,out,'--ssaa',2)
                report=read_json(out/'report.json')
                shot,=report['shots']
                require(report['passed'] and report['ssaa']==2 and report['size']==[1024,768]
                        and shot['subjects'][key]>0 and not shot['inspection']['failures']
                        and read_json(dest/(light+'.json'))==cfg and
                        digest(dest/scene)==digest(root/key/'v9orm'/scene),'Failed lighting comparison')
                frames[version][light]=out/shot['file']
        values={}
        for light in SUN:
            a,b=[rgb(frames[v][light]).astype(float) for v in frames]
            diff=abs(a-b).mean(2)
            values[light]={k:float(diff[y:h,x:w].mean()) for k,(x,y,w,h) in BOXES.items()}
            require(values[light]['cheek']>.02 and values[light]['socket']>.02,'No optical effect')
        evidence['cases'][key]=dict(source=digest(base),windows=values,
            files={f.relative_to(root).as_posix():digest(f) for group in frames.values() for f in group.values()})
        print(key,values,flush=True)
    save(root/'lighting.json',evidence,write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    run(args.work.resolve(),args.write)
