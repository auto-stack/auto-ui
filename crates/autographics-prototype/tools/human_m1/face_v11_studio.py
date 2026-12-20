"""Independent portrait-light study, separate from all legacy-camera scores."""
from argparse import ArgumentParser
from pathlib import Path
import numpy as np
from bake import WORK,shot
from face_v9_surface_review import record
from face_v10 import render,save
from face_v11 import ACTORS,inputs
from nose_views import CENTRES
from mv_measure import read_json,digest
from verify import require

LAMPS=((-1.30,1.55,1.90,13.5,[1.,.96,.92]),(1.85,.24,2.13,2.50,[.85,.94,1.]),
       (1.04,1.83,-1.03,12.,[1.,.96,.9]),(-.19,.28,1.11,.76,[1.,1.,1.]))
VIEWS=(('front',0,.0,.032,1.42),('smile',14,2.72,.032,1.42),('three_quarter',33,0.,.032,1.42),
       ('eye',0,.0,.036,.63),('mouth',0,0.,-.036,.63),('detail',19,.0,.0,.86))


def run(work,write=False):
    lab=work/'face-v11-lab'
    exe=lab/'runtime/age-asset.exe'
    root=lab/'studio'
    result={}
    for actor in ACTORS:
        old=inputs(work,actor)
        config=read_json(old/'portrait.json')
        env=config['environment']
        centre=np.array(CENTRES[actor])
        env['lights']=[dict(position=[x,y+centre[1],z],energy=p,color=col,distance=5.1)
                       for x,y,z,p,col in LAMPS]
        env['exposure']=1.05
        config['shots']=[dict(shot(name,angle,0,centre+[0.,height,-.068],distance,11.8,t),subjects=[actor])
                         for name,angle,t,height,distance in VIEWS]
        backdrop=(old/'stage.age3d.at').read_text().replace('0.034, 0.04, 0.052','0.016, 0.016, 0.020')
        result[actor]={}
        for mode in ('styled10','styled'):
            dest=root/actor/mode
            record(dest/'stage.age3d.at',backdrop.encode(),write)
            name=actor+'.glb'
            record(dest/name,(lab/'actors'/actor/mode/name).read_bytes(),write)
            result[actor][mode]=render(exe,dest,config,write)
            require(digest(dest/'stage.age3d.at')==digest(root/actor/'styled10/stage.age3d.at') and
                    result[actor][mode]['world']==result[actor]['styled10']['world'],'Unmatched lighting')
            print(actor,mode,flush=True)
    save(root/'study.json',result,write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    run(args.work.resolve(),args.write)
