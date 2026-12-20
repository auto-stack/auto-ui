"""Local AU12 field on the shared V15.5 topology. Paired, disjoint subject splits."""
from argparse import ArgumentParser
from io import BytesIO
from pathlib import Path

import numpy as np

from bake import WORK
from face_v6_donors import GROUPS, LANDMARKS, load_pairs, CREDIT, LICENSE
from face_v6_stats import rigid, window
from face_v9_surface_review import record
from face_v10 import save
from face_v155_basis import load as geometry, BASE
from mv_measure import digest, read_json
from verify import require

ROOT=WORK/'face-v15-6-lab'
OLD=WORK/'face-v15-5-lab'
PLAN=read_json(Path(__file__).with_name('face_v156.at'))
DRIVERS=('mouth_corner_neg','mouth_corner_pos','upper_lip','lower_lip','alar_outer_neg','alar_outer_pos')
IDS=np.array([LANDMARKS[name] for name in DRIVERS])
BANK=ROOT/'basis'


def align(group, stable):
    out=[]
    for neutral, smile, _, _ in group.values():
        r,t=rigid(smile[stable],neutral[stable])
        out.append(smile@r+t-neutral)
    return np.stack(out)


def train(values):
    """Decompose intensity and residual motion with leave-identity-out evaluation downstream."""
    require(values.ndim==3 and np.isfinite(values).all() and values.shape[2]==3
            and len(values)>1 and values.shape[1]>max(IDS),'Invalid paired sample')
    average=values.mean(0)
    x=values[:,IDS].reshape(len(values),-1)
    axis=average[IDS].ravel()
    require(axis@axis>1.e-9,'Undriven AU12 sample')
    gain=np.clip(x@axis/(axis@axis),0.,1.6)
    d=x-gain[:,None]*axis
    residual=(values-gain[:,None,None]*average).reshape(len(values),-1)
    m=np.linalg.solve(d.T@d+42.*np.eye(d.shape[1]),d.T@residual)
    return dict(average=average.astype('<f4'),modes=m.reshape(len(axis),-1,3).astype('<f4'))


def predict(model, guides):
    x=np.asarray(guides,dtype=float)
    require(x.shape==(len(IDS),3) and np.isfinite(x).all(),'Invalid AU12 controls')
    avg=model['average'].astype(float)
    axis=avg[IDS].ravel()
    gain=float(np.clip(x.ravel()@axis/(axis@axis),0.,1.6))
    scaled=avg*gain
    d=np.clip(x.ravel()-gain*axis,-4.,4.)
    full=scaled+np.einsum('i,ijk->jk',d,model['modes'])
    return scaled, full, gain


def score(g, bank, test, stable, postprocess=None):
    x,y,z=g['mean'].T
    mask=(abs(x)<59)&(y> -62)&(y<34)&(z> -60)&~stable
    # Do not let measured guides or immediate neighbours dominate the test.
    for anchor in g['mean'][IDS]:
        mask &= np.linalg.norm(g['mean']-anchor,axis=1)>3.
    masks=dict(face=mask, cheek=mask&(abs(x)>23)&(y<12)&(y> -28),
               mouth=mask&(abs(x)<27)&(y< -19)&(y> -46),alar=mask&(abs(x)<23)&(y>= -19)&(y<9))
    results={}
    for key,move in zip(test,align(test,stable)):
        scaled,full,gain=predict(bank,move[IDS])
        fields=dict(mean=bank['average'],scaled=scaled,conditional=full)
        if postprocess:
            fields['filtered']=postprocess(test[key][0],g['faces'],full)[0]
        results[key]={label:{n:float(np.linalg.norm((v-move)[take],axis=1).mean())
                             for n,v in fields.items()} for label,take in masks.items()}
    summary={label:{n:float(np.mean([row[label][n] for row in results.values()]))
                    for n in fields} for label in masks}
    return dict(summary=summary,by_subject=results,count={key:int(take.sum()) for key,take in masks.items()})


def load():
    require(digest(BASE/'local.npz')==PLAN['basis'],'Changed identity basis')
    report=read_json(BANK/'report.json')
    require(digest(BANK/'au12.npz')==report['pin'] and tuple(report['drivers'])==DRIVERS,
            'Changed motion model')
    with np.load(BANK/'au12.npz',allow_pickle=False) as f:
        return {k:f[k] for k in f.files}


def run(write=False):
    g=geometry()
    stable=window(g['mean'])
    train_group=load_pairs(WORK/'face-v6-donors','train')
    require(tuple(train_group)==GROUPS['train'] and
            all(np.array_equal(v[2],g['faces']) for v in train_group.values()),'Topology mismatch')
    values=align(train_group,stable)
    model=train(values)
    data=BytesIO()
    np.savez_compressed(data,**model)
    record(BANK/'au12.npz',data.getvalue(),write)
    test=load_pairs(WORK/'face-v6-donors','test')
    require(tuple(test)==GROUPS['test'] and not set(train_group)&set(test),'Motion leakage')
    validation=score(g,model,test,stable)
    save(BANK/'report.json',dict(version='15.6',pin=digest(BANK/'au12.npz'),
         credit=CREDIT,limits=LICENSE,bytes=len(data.getvalue()),drivers=DRIVERS,
         train={name:item[-1]['expression_sha256'] for name,item in train_group.items()},
         validation=validation,protocol='Kabsch registration at forehead. Six observed AU12 3D deltas. '
         'Euclidean nominal mm outside drivers, 3 mm neighbours and stable region. Historical splits.'),write)
    print(len(data.getvalue()),validation['summary'])


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    run(**vars(cli.parse_args()))
