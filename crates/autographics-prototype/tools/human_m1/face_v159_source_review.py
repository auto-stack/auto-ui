"""Build the synchronized AGE Multiface review using verified local frames only."""
from argparse import ArgumentParser
import json
from pathlib import Path

import numpy as np

from bake import WORK
from face_v9_surface_review import record
from face_v152_runtime import seal
from face_v158_paired import VIEWPORT
from face_v159_source import ROOT,SPEC,subjects,CAMS,load
from mv_measure import digest,read_json
from verify import require

DEST=ROOT.parent/'sequences'
STAGES=('prior','joint','measured')


def inspect():
    result=read_json(DEST/'report.json')
    keys=subjects()
    require(result['inputs']==digest(SPEC) and result['renderer']==digest(seal(WORK)),
            'Changed sequence, camera or renderer')
    require(result['photos']==96 and result['frames']==288 and set(result['actors'])==set(keys),
            'Incomplete release')
    for key in keys:
        row=result['actors'][key]
        frames,_,cameras=load(key,photos=True)
        require(set(row['training'])==set(keys)-{key} and row['tags']==list(frames)
                and set(row['cameras'])==set(CAMS),'Incorrect holdout')
        for mode in ('prior','joint'):
            for area,scores in row['stats'][mode].items():
                curve=scores['per_frame']
                require(len(curve)==len(frames) and np.isfinite(curve).all()
                        and abs(np.mean(curve)-scores['mae'])<1.e-8,'Changed movement residual')
        for camera,entry in row['cameras'].items():
            obs=entry['photographs']
            require([x['time'] for x in obs]==row['tags']
                    and np.allclose(entry['principal'],cameras[camera][0][:2,2]),'Camera mismatch')
            for sample in obs:
                path=frames[sample['time']][1][camera]
                require(ROOT.parent/sample['path']==path and digest(path)==sample['sha256'],'Photo drift')
            keep=[s for s in obs[1:] if s['detected']]
            require(len(keep)==entry['count'] and keep,'Incorrect camera score count')
            for mode in STAGES:
                path=DEST/key/camera/mode
                rec=entry['views'][mode]
                require(rec['model']==digest(path/'face.glb') and rec['view']['world']==digest(path/'studio.age3d.at'),
                        'Changed AGE configuration')
                require(abs(np.mean([s['points'][mode]['total'] for s in keep])-entry['summary'][mode])<1.e-8,
                        'Photo summary mismatch')
                for frame in row['tags']:
                    tag='p'+frame
                    require(digest(path/'studio'/(tag+'.png'))==rec['view']['frames'][tag]['png'],'Stale projection')
            entry.pop('views')
    return dict(result,window=VIEWPORT,order=list(keys),cameras=list(CAMS))


def run(write=False):
    data=inspect()
    page=Path(__file__).with_suffix('.html').read_text(encoding='utf8')
    blob=json.dumps(data,sort_keys=True,allow_nan=False,separators=(',',':')).replace('<',r'\u003c')
    record(DEST/'index.html',page.replace('@@DATA@@',blob).encode('utf8'),write)
    print('Verified 96 photos and 288 renders')


if __name__=='__main__':
    args=ArgumentParser(description=__doc__)
    args.add_argument('--write',action='store_true')
    run(**vars(args.parse_args()))
