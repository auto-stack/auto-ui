"""Post-hoc camera sensitivity test. Use V10 alone to select one common oblique angle."""
from argparse import ArgumentParser
from pathlib import Path

import numpy as np
from bake import WORK,shot
from face_observe import observe
from face_v8_compare import errors
from face_v9_surface_review import record
from face_v10 import save,render
from face_v11 import ACTORS,inputs
from mv_measure import read_json,rgb
from verify import require

ANGLES=(25,30,35,40,45)
MODES=('old','geometry','bare','styled10','styled')


def select_angle(rows,ref):
    valid=[angle for angle in ANGLES if rows[str(angle)]['ok']]
    require(bool(valid),'No observed V10 yaw')
    return min(valid,key=lambda angle:abs(rows[str(angle)]['yaw']-ref))


def run(work,write=False):
    lab=work/'face-v11-lab'
    engine=lab/'runtime/age-asset.exe'
    results={}
    refs=read_json(work/'face-v10-lab/comparison.json')['reference']
    for k in ACTORS:
        ref=refs[k]['left']
        result=dict(reference_yaw=ref['yaw_deg'],modes={})
        cfg=read_json(inputs(work,k)/'portrait.json')
        orig=cfg['shots'][1]
        require(orig['name']=='left','Missing V10 camera')
        cfg['shots']=[dict(shot('angle'+str(a),a,0,np.array(orig['target']),1.35,orig['fov'],0.),
                           subjects=[k]) for a in ANGLES]
        for mode in MODES:
            src=lab/'actors'/k/mode
            dest=lab/'angles'/k/mode
            for file in (k+'.glb','stage.age3d.at'):
                record(dest/file,(src/file).read_bytes(),write)
            capture=render(engine,dest,cfg,write)
            require(capture['png']['angle45']==read_json(src/'capture.json')['png']['left'],
                    '45-degree control does not reproduce')
            stats={}
            for a in ANGLES:
                image=rgb(dest/'frames'/('angle'+str(a)+'.png'))
                obs=observe(image,'oblique')
                item=dict(ok=obs['ok'],reason=obs['reason'])
                if item['ok']:
                    score=errors('left',ref,obs,obs)['after']
                    item.update(yaw=obs['yaw_deg'],width=obs['width_px'],mae_pp=score['mae_pp'],
                                regions=score['regions_pp'])
                stats[str(a)]=item
            result['modes'][mode]=stats
            if mode=='old':
                result['common_angle']=select_angle(stats,ref['yaw_deg'])
            print(k,mode,result['common_angle'],[round(s['mae_pp'],3) if s['ok'] else s['reason']
                                                 for s in stats.values()],flush=True)
        results[k]=result
    save(lab/'angles/report.json',results,write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    run(args.work.resolve(),args.write)
