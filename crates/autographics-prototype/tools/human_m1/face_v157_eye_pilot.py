"""V15.7 ocular-only ablation. Use the unmodified V15.6 skin head per actor."""
from argparse import ArgumentParser
from pathlib import Path

import numpy as np

from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v152_capture import run_view, rig, source
from face_v152_runtime import seal
from face_v154_metrics import sample, OBLIQUE, NAMES, LAYOUT
from face_v154_glint import CENTERS,centroid
from face_v157_eye import bake, optics
from mv_measure import digest, read_json, rgb
from verify import require

OLD=WORK/'face-v15-6-lab'
ROOT=WORK/'face-v15-7-lab/pilot-eye'


def run(write=False, replay=False, pilot='fitted'):
    root=ROOT/pilot
    history=read_json(OLD/'scores.json')
    exe=seal(WORK)
    for key in ('f1','m1'):
        src=OLD/'actors'/key/'skin'/(key+'.glb')
        require(digest(src)==read_json(src.parent/'capture.json')['model'],'Unregistered head')
        files=source(WORK,key)
        angle='angle36' if key=='f1' else 'angle31'
        x,y=CENTERS[key]
        override=read_json(Path(__file__).with_suffix('.at'))[pilot][key] if pilot!='fitted' else {}
        blob,info=bake(src.read_bytes(),key,override.get('fixation'))
        for mode in ('native','optics'):
            dest=root/mode/key
            if mode=='optics':
                blob,info=optics(blob,key,override.get('optics'))
            record(dest/(key+'.glb'),blob,write)
            save(dest/'model.json',info,write)
            record(dest/'stage.age3d.at',files['stage'].read_bytes(),write)
            for light in ('studio','left','right'):
                shots=['front',angle,'smile','gaze','blink','down','up'] if light=='studio' else ['front']
                run_view(exe,dest,light,rig(files,light,shots),write,replay)
            values={}
            for i,name in enumerate(NAMES):
                tag=angle if name=='turn' else 'front'
                image=rgb(dest/LAYOUT[i]/(tag+'.png'))
                observed=sample(image,OBLIQUE[key] if i==1 else (512,y),1024-2*x,i==1)['orbit']
                ref=history['actors'][key]['views'][name]['reference']['orbit']
                values[name]=dict(abs_mean=abs(observed['mean']-ref['mean']),
                                  abs_detail=abs(observed['detail']-ref['detail']),
                                  sample=observed)
                if not i:
                    measured=centroid(image,[[x,y],[1024-x,y]])['mean128']
                    target=history['actors'][key]['views'][name]['reference']['glint']
                    values[name]['glint_error']=float(np.linalg.norm(np.subtract(measured,target)))
            save(dest/'metrics.json',values,write)
            print(key,mode,[float(np.mean([v[s] for v in values.values()]))
                            for s in ('abs_mean','abs_detail')],values['front']['glint_error'],flush=True)


if __name__=='__main__':
    parser=ArgumentParser(description=__doc__)
    parser.add_argument('--pilot',choices=['fitted','direct','final'])
    parser.set_defaults(pilot='fitted')
    flags=parser.add_mutually_exclusive_group()
    flags.add_argument('--write',action='store_true')
    flags.add_argument('--replay',action='store_true')
    run(**vars(parser.parse_args()))
