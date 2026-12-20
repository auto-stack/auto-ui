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
from face_v1511_capture import ROOT,ACTORS,folder,REFERENCES

from mv_measure import digest, read_json
from verify import require

TIMES=[1.8,2.05,2.29,2.4,2.47,2.54,2.655,2.77,2.885,3.,3.15,3.3,3.45,3.6,3.75,3.9,4.05,4.2]
MODES=('prior','matched','fiber','styled')


def run(write=False,replay=False):
    exe=seal(WORK)
    cameras={}
    for k in ACTORS:
        files=source(WORK,k)
        groups=cameras[k]={}
        for mode in MODES:
            dest=ROOT/'motion'/k/mode
            peer=folder(k,mode)
            path=peer/(k+'.glb')
            require(digest(path)==read_json(peer/'model.json')['sha256'],'Changed motion source')
            record(dest/(k+'.glb'),path.read_bytes(),write)
            record(dest/'stage.age3d.at',files['stage'].read_bytes(),write)
            cfg=scene(files,k,'studio',REFERENCES[k]['yaw'])
            camera=cfg['shots'][0]
            require(camera['name']=='front','Expected front')
            cfg['shots']=[dict(camera,name='p'+str(i),time=t) for i,t in enumerate(TIMES)]
            view=run_view(exe,dest,'motion',cfg,write,replay)
            for i,tag in [(3,'blink'),(9,'smile')]:
                old=peer/'studio'/(tag+'.png')
                require(view['frames']['p'+str(i)]['png']==digest(old),'Motion frame mismatch')
            require(len({r['png'] for r in view['frames'].values()})>=12,'Frozen animation')
            groups[mode]=dict(model=digest(path),view=view)
            print(k,mode,len(view['frames']),flush=True)
        for name,rec in groups['fiber']['view']['frames'].items():
            require(rec['mask']==groups['styled']['view']['frames'][name]['mask'],'Camera shift')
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
