"""Optional V15.5 bare ablation of the V15.6 lid and material changes."""
from argparse import ArgumentParser

import numpy as np

from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v152_capture import run_view, rig, source
from face_v152_runtime import seal
from face_v154_metrics import sample, OBLIQUE, NAMES, LAYOUT
from face_v154_glint import CENTERS
from face_v156_lid import bake as lids
from face_v156_eye import bake as optics
from mv_measure import digest, read_json, rgb
from verify import require


def run(write=False, replay=False):
    previous=WORK/'face-v15-5-lab'
    root=WORK/'face-v15-6-lab/pilot-lid/final'
    history=read_json(previous/'reference.json')
    exe=seal(WORK)
    for key in ('f1','m1'):
        src=previous/'actors'/key/'bare'/(key+'.glb')
        require(digest(src)==read_json(src.parent/'capture.json')['model'],'Unregistered head')
        files=source(WORK,key)
        angle='angle36' if key=='f1' else 'angle31'
        x,y=CENTERS[key]
        blob,info=lids(src.read_bytes(),key)
        for mode in ('native','optics'):
            dest=root/mode/key
            if mode=='optics':
                blob,info=optics(blob,key)
            record(dest/(key+'.glb'),blob,write)
            save(dest/'model.json',info,write)
            record(dest/'stage.age3d.at',files['stage'].read_bytes(),write)
            for light in ('studio','left','right'):
                shots=['front',angle,'smile','gaze','blink'] if light=='studio' else ['front']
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
            save(dest/'metrics.json',values,write)
            print(key,mode,[float(np.mean([v[s] for v in values.values()]))
                            for s in ('abs_mean','abs_detail')],flush=True)


if __name__=='__main__':
    parser=ArgumentParser(description=__doc__)
    flags=parser.add_mutually_exclusive_group()
    flags.add_argument('--write',action='store_true')
    flags.add_argument('--replay',action='store_true')
    run(**vars(parser.parse_args()))
