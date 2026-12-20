"""Cross-participant gaze comparison with four independent AGE image series."""
from argparse import ArgumentParser
import json
from pathlib import Path

import numpy as np
from PIL import Image

from face_v9_surface_review import record
from face_v1511_gaze import ROOT,FIT,REPORT,HELD,angular,observations,observe,predict,targets,vector
from mv_measure import digest,read_json
from verify import require

AIM=ROOT.parent/'aim'
ACTORS=('f1','m1')
MODES=('prior','joint')


def framing(obs):
    """Rectangles in percent, applied in the browser to untouched source files."""
    w,h=obs['size']
    x,y=np.mean([eye['origin'] for eye in obs['eyes']],axis=0)
    regions=[]
    for factor,aspect in ((1.34,2.75),(2.04,1.)):
        width=min(w,h*aspect,obs['breadth']*factor)
        height=width/aspect
        left=np.clip(x-width*.5,0.,w-width)
        top=np.clip(y-height*(.49 if aspect>1 else .405),0.,h-height)
        regions.append([round(a,5) for a in [100*w/width,-100*left/width,-100*top/height]])
    return regions


def control(obs,ref,model):
    ix,iy=vector(obs,'iris')
    legacy=np.clip([(ix+.01)*112.,(iy-.069)*166.],[-12.,-11.],[12.,11.])
    return dict(prior=legacy,joint=predict(obs,ref,calibration=model))


def samples():
    source=read_json(ROOT/'source.json')['records']
    report=read_json(REPORT)
    require(report['source_sha']==digest(ROOT/'source.json') and report['model_sha']==digest(FIT),'Gaze drift')
    machine=read_json(FIT)
    rows=observations(HELD,source)
    images={}
    for person in HELD:
        require(report['observations'][person]==digest(ROOT/'observations'/(person+'.json')),'Feature drift')
        images[person]=[]
        for h,v in targets():
            path=ROOT/'source'/f'{person}_2m_0P_{v}V_{h}H.jpg'
            require(source[path.name]['sha256']==digest(path),'Changed JPEG')
            obs=rows[person][h,v]
            angles=control(obs,rows[person][0,0],machine)
            images[person].append(dict(path=path.relative_to(ROOT).as_posix(),rects=framing(obs),
                                  **{k:a.tolist() for k,a in angles.items()}))
    return images


def actor_images(key,mode,stage):
    directory=AIM/key/mode/'studio'
    require(stage==read_json(directory.parent/'capture.json') and
            stage['model']==digest(directory.parent/(key+'.glb')),'Capture report drift')
    rects=framing(observe(directory/'p10.png'))
    rows=[]
    for i,((h,v),rec) in enumerate(zip(targets(),stage['rows'],strict=True)):
        path=directory/f'p{i}.png'
        require(rec['target']==[h,v] and digest(path)==stage['view']['frames'][f'p{i}']['png'],
                'Stale gaze frame')
        with Image.open(path) as img:
            require(img.format=='PNG' and img.size==(1024,1024),'Unexpected studio image')
            img.verify()
        angles={name:rec[name] for name in ('requested','actual','measured')}
        require(all(np.shape(pair)==(2,) and np.isfinite(pair).all() for pair in angles.values()),
                'Invalid AGE angles')
        errors={name:float(angular((h,v),pair)) for name,pair in angles.items()}
        rows.append(dict(path='../'+path.relative_to(ROOT.parent).as_posix(),sha256=digest(path),
                         errors=errors,**angles))
    return dict(rects=rects,rows=rows)


def build():
    raw=read_json(AIM/'report.json')
    require(raw['calibration']==digest(FIT) and tuple(raw['people'])==HELD and raw['frames']==84,
            'Different AGE controls')
    photos=samples()
    poses=raw['targets']
    for i,(target,row) in enumerate(zip(targets(),poses,strict=True)):
        require(tuple(target)==(row['h'],row['v']),'Unknown target order')
        for mode in MODES:
            mean=np.mean([photos[k][i][mode] for k in HELD],axis=0)
            require(np.allclose(mean,row[mode],atol=.0001),'Gaze control mismatch '+mode+' '+str(i))
    actors={k:{m:actor_images(k,m,raw['actors'][k][m]) for m in MODES} for k in ACTORS}
    for actor in actors.values():
        for m,stage in actor.items():
            for i,row in enumerate(stage['rows']):
                require(np.allclose(row['requested'],poses[i][m],atol=.0001),'Control mismatch')
    return dict(photos=photos,actors=actors,poses=poses,held=HELD,report=digest(AIM/'report.json'))


def run(write=False):
    data=build()
    page=Path(__file__).with_suffix('.html').read_text(encoding='utf8')
    raw=json.dumps(data,ensure_ascii=False,allow_nan=False,separators=(',',':')).replace('<',r'\u003c')
    record(ROOT/'age.html',page.replace('@@DATA@@',raw).encode(),write)
    print('Verified 231 GT photographs, 84 AGE frames, 21 independent target controls')


if __name__=='__main__':
    parser=ArgumentParser(description=__doc__)
    parser.add_argument('--write',action='store_true')
    run(**vars(parser.parse_args()))
