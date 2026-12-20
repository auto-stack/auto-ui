"""Synchronized, unaltered AGE playback probes. Fixed animation times for each model."""
from argparse import ArgumentParser
from pathlib import Path
import json

from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v152_capture import source,run_view
from face_v152_runtime import seal
from face_v153 import scene
from face_v157 import ROOT,ACTORS,folder,REFERENCES
from face_v157_lights import PILOT
from mv_measure import digest, read_json
from verify import require

TIMES=[2.4,2.47,2.54,2.655,2.77,2.885,3.,3.15,3.3,3.45,3.6,3.75,3.9,4.05,4.2]
MODES=('prior','matched','hero','relit')


def run(write=False,replay=False):
    exe=seal(WORK)
    cameras={}
    for k in ACTORS:
        files=source(WORK,k)
        groups=cameras[k]={}
        for mode in MODES:
            dest=ROOT/'motion'/k/mode
            peer=folder(k,'hero' if mode=='relit' else mode)
            path=peer/(k+'.glb')
            require(digest(path)==read_json(peer/'model.json')['sha256'],'Changed motion source')
            record(dest/(k+'.glb'),path.read_bytes(),write)
            record(dest/'stage.age3d.at',files['stage'].read_bytes(),write)
            cfg=scene(files,k,'studio',REFERENCES[k]['yaw'])
            camera=cfg['shots'][0]
            require(camera['name']=='front','Expected front')
            if mode=='relit':
                cfg['environment']=read_json(PILOT/k/'lights.at')['lights']['studio']['environment']
            cfg['shots']=[dict(camera,name='p'+str(i),time=t) for i,t in enumerate(TIMES)]
            view=run_view(exe,dest,'motion',cfg,write,replay)
            for i,tag in [(0,'blink'),(6,'smile')]:
                old=peer/('fit_studio' if mode=='relit' else 'studio')/(tag+'.png')
                require(view['frames']['p'+str(i)]['png']==digest(old),'Motion frame mismatch')
            require(len({r['png'] for r in view['frames'].values()})>=12,'Frozen animation')
            groups[mode]=dict(model=digest(path),view=view)
            print(k,mode,len(view['frames']),flush=True)
        for name,rec in groups['hero']['view']['frames'].items():
            require(rec['mask']==groups['relit']['view']['frames'][name]['mask'],'Camera shift')
    save(ROOT/'motion/report.json',dict(times=TIMES,renderer=digest(exe),actors=cameras,
         frames=len(ACTORS)*len(MODES)*len(TIMES)),write)
    template=Path(__file__).with_suffix('.html').read_text(encoding='utf8')
    record(ROOT/'motion/index.html',template.replace('@@TIMES@@',json.dumps(TIMES)).encode('utf8'),write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    mode=cli.add_mutually_exclusive_group()
    mode.add_argument('--write',action='store_true')
    mode.add_argument('--replay',action='store_true')
    run(**vars(cli.parse_args()))
