"""Offline review. Embed measurements only, never re-encode a photograph or AGE frame."""
from argparse import ArgumentParser
from pathlib import Path
import json
from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v12_projection import ACTORS,PLAN
from mv_measure import read_json,digest
from verify import require


def assemble(work,write):
    root=work/'face-v12-lab'
    data=dict(actors={},real={},cal=read_json(root/'calibration/report.json'))
    for k in ACTORS:
        folder=root/'actors'/k
        d=read_json(folder/'measurement.json')
        require(d['build']==digest(folder/'build.json') and d['renders']==digest(folder/'renders.json'),
                'Stale measurements')
        require(len(d['views'])==9 and all(set(r['iou'])=={'old','bare','geometry','styled11','groom11','styled'}
                for r in d['views'].values()),'Missing controls')
        data['actors'][k]=d
    source=work/'face-v9-lab/surface/refs/adult-face.png'
    require(digest(source)==PLAN['plate_sha256'],'Reference changed')
    m=read_json(root/'real/results.json')['measures']
    for name,keys in [('front',['front_pos','front_neg']),('yaw',['plus45','minus45']),
                      *[(n,[n]) for n in ('profile','cheek','orbit','chin')]]:
        row={item:sum(m[n]['items'][item]['mae'] for n in keys)/len(keys)
             for item in m[keys[0]]['items']}
        row['baseline']=sum(m[n]['real_pair_mae'] for n in keys)/len(keys)
        data['real'][name]=row
    template=Path(__file__).with_suffix('.html').read_text(encoding='utf8')
    page=template.replace('__DATA__',json.dumps(data,ensure_ascii=False,allow_nan=False,
                          separators=(',',':')).replace('<',r'\u003c'))
    record(root/'index.html',page.encode(),write)
    movie=read_json(root/'movie/manifest.json')
    require(movie['sha256']==digest(root/'movie/comparison.mp4'),'Video changed')
    evidence=['index.html','runtime/index.html','hair/index.html','eye/index.html','eye/report.json',
              'real/index.html','real/evidence.json','real/results.json','movie/manifest.json',
              'calibration/report.json','hair/measurements.json','../AGE-Face-12-local.zip']
    evidence.extend('actors/'+k+'/'+f+'.json' for k in ACTORS
                    for f in ('measurement','contacts','build','renders'))
    save(root/'review.json',{f:digest(root/f) for f in evidence},write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    assemble(args.work.resolve(),args.write)
