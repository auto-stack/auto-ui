"""Paired measurement on real and rendered RGB. Intermediate render modes are not fitting inputs."""
from argparse import ArgumentParser
import numpy as np
from face_v10 import save
from face_v1511 import ROOT, OLD, ACTORS, PLAN
from face_v1511_play import location
from face_v1510_source import subjects
from face_v1510_vision import FRONT, TEST, SENSE, observe
from face_v1510_solve import CFG
from mv_measure import read_json,digest
from verify import require

DEST=ROOT/'observations'
PAIRS=dict(front=('p',FRONT),high=('h',TEST))


def summary(real,pictures,mask):
    out={}
    for n in ['lip','width','eye','contour','teeth','iris']:
        a=np.array([r[n] for r in real])
        b=np.array([r[n] for r in pictures])
        t=np.asarray(mask,bool)
        if n=='iris':
            # Compare projected iris offset only when the lids in the source
            # expose the iris; identical visibility mask for both candidates.
            t=t&np.array([r['eye']>=3. for r in real])
        def mean(x):
            return float(np.mean(x)) if len(x) else None
        errors=np.abs(a-b)
        d=np.abs(np.diff(a-b,2,axis=0))
        out[n]=dict(mae=mean(errors[t]),acceleration=mean(d[t[:-2]&t[1:-1]&t[2:]]),
                    held=mean(errors[~np.asarray(mask,bool)]) if n!='iris' else None,
                    total=mean(errors) if n!='iris' else mean(errors[t]),count=int(t.sum()),
                    maximum=float(np.max(errors)) if n!='iris' else None)
    return out


def record(key,k,mode,write):
    base=location(key,k,mode)
    cap=read_json(base/'capture.json')
    reference=read_json(SENSE/(key+'.json'))
    info=read_json(location(key,k,'old' if mode=='prior' else 'bare')/'model.json')
    require(cap['input']==info['model'] and info['frames']==reference['tags'],'Changed performance')
    result={}
    for name,(prefix,cam) in PAIRS.items():
        if name=='high' and mode=='matched':continue
        pics=[]
        for tag in info['frames']:
            label=prefix+tag
            path=base/'studio'/(label+'.png')
            row=observe(path)
            require(row['sha']==cap['view']['frames'][label]['png'],'Unexpected image')
            pics.append(dict(tag=tag,sha=row['sha'],outside=row['outside'],metrics=row['metrics']))
        real=[s['metrics'] for s in reference['views'][cam]]
        mask=[i not in CFG['held_frames'] or name=='high' for i in range(len(real))]
        scores=summary(real,[s['metrics'] for s in pics],mask)
        result[name]=dict(summary=scores,frames=pics)
        print(key,k,mode,name,[(n,round(v['total'],3)) for n,v in scores.items()
                               if v['total'] is not None],flush=True)
    save(DEST/key/k/(mode+'.json'),dict(views=result,report=digest(base/'capture.json'),
            observer=reference['observer'],reference=digest(SENSE/(key+'.json'))),write)


def aggregate(write=False):
    cases={}
    for k in ACTORS:
        samples=cases[k]={}
        for key in subjects():
            ref=read_json(SENSE/(key+'.json'))
            samples[key]={}
            for mode in ('prior','matched','joint'):
                p=DEST/key/k/(mode+'.json')
                data=read_json(p)
                base=location(key,k,mode)
                require(data['reference']==digest(SENSE/(key+'.json')) and
                     data['report']==digest(base/'capture.json') and data['observer']==ref['observer'],
                     'Image report changed')
                samples[key][mode]={n:r['summary'] for n,r in data['views'].items()}
    require(digest(OLD/'comparison.json')==PLAN['comparison'],'Changed V15.10 observer')
    history=read_json(OLD/'comparison.json')['cases']
    for k in ACTORS:
        for key in subjects():
            require(cases[k][key]['prior']==history[k][key]['joint'],'Observer drift')
    result=dict(cases=cases,held_frames=CFG['held_frames'],held_camera=TEST,
       protocol='Absolute image discrepancies relative to detected face width in percentage points. '
       'Tooth candidates are chromatic/luminance coverage normalized by face width squared times 10000. '
       'Iris offsets in eye widths exclude occlusion; motion uses second differences per released step. '
       'Front total includes two unseen image times. High camera is excluded from the fit. '
       'Different identities; photometric and pose bias remain. Sign-off needs visual review.')
    save(ROOT/'comparison.json',result,write)
    return result


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--keys',nargs='+')
    cli.add_argument('--modes',nargs='+',default=['prior','joint','matched'])
    cli.add_argument('--write',action='store_true')
    cli.add_argument('--aggregate',action='store_true')
    opt=cli.parse_args()
    if opt.aggregate:aggregate(opt.write)
    else:
        for key in opt.keys or subjects():
            for k in ACTORS:
                for mode in opt.modes:record(key,k,mode,opt.write)
