"""Fixed geometry, three lights. Compare new and old optical maps without changing pigment."""
from argparse import ArgumentParser
from pathlib import Path
import shutil
import numpy as np

from bake import WORK,atom,call,write_json
from face_v8_lights import ablation,scene_for,SUN
from face_v9_inputs import ACTORS
from mv_measure import read_json,digest,rgb
from verify import require


BOXES=dict(socket=(277,96,356,171),cheek=(201,260,312,403),upper_lip=(390,464,510,493),
           forehead=(385,2,530,40))


def run(work,write):
    lab=work/'face-v9-lab'
    root=lab/'lights'
    old=work/'face-v8-review'
    exe=work/'nose-v4-work'/'age-asset.exe'
    report=dict(renderer=digest(exe),cases={},sun=SUN,regions=BOXES)
    for case,key in ACTORS.items():
        src=lab/'native'/case/(key+'.glb')
        require(digest(src)==read_json(src.parent/'report.json')['model'],'Stale model')
        files={}
        for version,blob in [('native',src.read_bytes()),('control',ablation(old/'after'/src.name,src))]:
            folder=root/case/version
            if write:
                folder.mkdir(exist_ok=True,parents=True)
                with (folder/src.name).open('xb') as h:
                    h.write(blob)
                shutil.copyfile(src.parent/'stage.age3d.at',folder/'stage.age3d.at')
            require(blob==(folder/src.name).read_bytes() and
                    digest(folder/'stage.age3d.at')==digest(src.parent/'stage.age3d.at'),'Material drift')
            files[version]={}
            for light in SUN:
                desc=scene_for(old,key,light)
                out=folder/light
                scene=light+'.age3d.at'
                if write:
                    atom(exe,folder,light,desc)
                    call(exe,folder,'check',scene,out,'--ssaa',2)
                frame=read_json(out/'report.json')
                shot,=frame['shots']
                require(frame['passed'] and frame['ssaa']==2 and frame['size']==[1024,768] and
                        shot['subjects'][key]>0 and not shot['inspection']['failures'] and
                        read_json(folder/(light+'.json'))==desc and
                        digest(folder/scene)==digest(root/case/'native'/scene),'Lighting regression')
                files[version][light]=out/shot['file']
        values={}
        for light in SUN:
            a,b=[rgb(files[k][light]).astype(float) for k in ('native','control')]
            diff=abs(a-b).mean(2)
            values[light]={k:float(diff[y:h,x:w].mean()) for k,(x,y,w,h) in BOXES.items()}
            require(values[light]['cheek']>.02 and values[light]['socket']>.02,'No optical effect')
        report['cases'][case]=dict(windows=values,model=digest(src),
             files={p.relative_to(root).as_posix():digest(p) for group in files.values() for p in group.values()})
        print(case,values,flush=True)
    file=root/'lighting.json'
    if write:
        write_json(file,report)
    require(read_json(file)==dict(report,regions={k:list(v) for k,v in BOXES.items()}),'Changed lighting')


if __name__=='__main__':
    parser=ArgumentParser(description=__doc__)
    parser.add_argument('--work',type=Path,default=WORK)
    parser.add_argument('--write',action='store_true')
    args=parser.parse_args()
    run(args.work.resolve(),args.write)
