"""Independent image diagnostics for the paired frontal motion and two rendered identities."""
from argparse import ArgumentParser
import numpy as np
from PIL import Image

from face_v9_camera import observer
from face_v10 import save
from face_v158_paired import observed
from face_v159 import ROOT,ACTORS
from face_v159_playback import DEST
from face_v159_source import subjects
from mv_measure import digest,read_json
from verify import require


def measure(path,sha,photo):
    require(digest(path)==sha,'Changed comparison image')
    if photo:
        d=observed(path)
    else:
        with Image.open(path) as im:
            d=observer(np.asarray(im.convert('RGB')))
    if not d['ok']:
        return dict(sha=sha,reason=d['reason'])
    p=d['points']
    gap=np.linalg.norm(np.subtract(p['lip_upper'],p['lip_lower']))
    return dict(sha=sha,values=dict(lip=float(gap*100./d['width_px']),
              eye=float(d['features']['eye_open']*100.),width=float(d['features']['mouth_width']*100.)))


def compare(rows):
    valid=np.array([all('values' in row[m] for m in ('real','prior','joint')) for row in rows])
    require(valid.sum()>=12,'Insufficient detections')
    pairs=valid[1:]&valid[:-1]
    require(pairs.any(),'No consecutive pairs')
    stats={}
    for feature in ('lip','eye','width'):
        vals=np.array([[row[m].get('values',{}).get(feature,np.nan) for m in ('real','prior','joint')]
                       for row in rows])
        residual=vals[:,1:]-vals[:,0:1]
        stats[feature]=dict(means=vals[valid].mean(0).tolist(),
             mae=np.abs(residual[valid]).mean(0).tolist(),
             difference=np.abs(np.diff(residual,axis=0)[pairs]).mean(0).tolist())
    return dict(valid=int(valid.sum()),intervals=int(pairs.sum()),stats=stats,rows=rows)


def run(write=False):
    path=ROOT/'sequences/report.json'
    ref=read_json(path)
    result={k:{} for k in ACTORS}
    for key in subjects():
        cam=ref['actors'][key]['cameras']['400029']
        rows=cam['photographs']
        photos=[measure(ROOT/m['path'],m['sha256'],True) for m in rows]
        for k in ACTORS:
            values=[dict(time=m['time'],real=d) for m,d in zip(rows,photos,strict=True)]
            for mode in ('prior','joint'):
                base=DEST/key/k/mode
                cap=read_json(base/'capture.json')
                require(cap['renderer']==ref['renderer'],'Incorrect renderer')
                for row in values:
                    name='p'+row['time']
                    row[mode]=measure(base/'studio'/(name+'.png'),cap['view']['frames'][name]['png'],False)
            result[k][key]=case=compare(values)
            print(k,key,case['valid'],{m:np.round(t['mae'],3).tolist() for m,t in case['stats'].items()},flush=True)
    save(ROOT/'aperture.json',dict(actors=result,source=digest(path),renderer=ref['renderer'],
        protocol='Observer only, no coefficient feedback. 400029 vs styled studio. Percent of estimated face '
        'width. Means ordered as source, previous, joint. MAE and absolute first-difference residual '
        'ordered as previous and joint. Different identity and camera. No contact ground truth.'),write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    run(**vars(cli.parse_args()))
