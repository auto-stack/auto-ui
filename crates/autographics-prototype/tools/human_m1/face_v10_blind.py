"""V10 identity-separated AST-Face expression experiment. Keep all meshes and results local."""
from argparse import ArgumentParser
from pathlib import Path

import numpy as np
from scipy.spatial import cKDTree

from bake import WORK,write_json
from face_v6_stats import LM,align,reference,areas
from face_v10_blind_data import LAB,PIN,load,protocol
from mv_measure import digest,read_json
from verify import require

ACTIONS=('au12','au27','au43')
# Only these positions are control inputs. Everything within 3 nominal mm
# of these guide vertices is excluded from the motion regression score.
DRIVERS=('mouth_corner_neg','mouth_corner_pos','upper_lip','lower_lip','chin',
         'lid_upper_neg','lid_upper_pos','lid_lower_neg','lid_lower_pos',
         'alar_outer_neg','alar_outer_pos','cheek_neg','cheek_pos')


def guide_rows(mean):
    extra={'chin':(0.,-68.,-22.)}
    for side,sign in [('neg',-1.),('pos',1.)]:
        # Anatomical neighbourhoods, not the physical eyelid contact lines.
        extra['lid_upper_'+side]=(sign*31.,33.,-27.)
        extra['lid_lower_'+side]=(sign*31.,26.,-27.)
    tree=cKDTree(mean)
    refs=dict(LM)
    for key,pos in extra.items():
        d,i=tree.query(pos)
        require(d<5.,'Invalid landmark correspondence')
        refs[key]=int(i)
    require(len(refs)==len(set(refs.values())),'Duplicate control')
    return refs


def charts(mean,stable,refs,distance):
    x,y,z=mean.T
    control=np.array([refs[k] for k in DRIVERS])
    separation=cKDTree(mean[control]).query(mean)[0]
    face=(abs(x)<52.)&(y>-70.)&(y<54.)&(z>-53.)
    valid=face&~stable&(separation>distance)
    regions=dict(oral=(abs(x)<33.)&(y<-18.)&(y>-53.),
                 chin=(abs(x)<34.)&(y<=-53.),
                 eye=(abs(x)>13.)&(y>18.)&(y<44.),
                 cheek=(abs(x)>=24.)&(y>=-18.)&(y<=18.))
    masks={k:valid&m for k,m in regions.items()}
    masks['all']=valid
    require(not valid[control].any() and all(row.sum()>50 for row in masks.values()),
            'Invalid scoring charts')
    return control,masks


def displaced(raw,mean,stable):
    return {name:np.array([align(g['au0'],g[name],mean,stable)[1] for g in raw.values()])
            for name in ACTIONS}


def basis(data,area,rank):
    # Method of snapshots, retaining one standard deviation per component.
    # The returned columns are physical displacements, not whitened coordinates.
    mu=data.mean(0)
    centered=(data-mu).reshape(len(data),-1)
    gram=(centered*np.repeat(area,3))@centered.T
    e,u=np.linalg.eigh(gram)
    require(e[-rank]>1.e-10,'Rank deficient training cases')
    top=u[:,-rank:][:,::-1]
    sign=np.sign(top[np.argmax(abs(top),axis=0),np.arange(rank)])
    pcs=((top*sign).T@centered/np.sqrt(len(data)-1)).reshape(rank,*mu.shape)
    return mu,pcs,float(e[-rank:].sum()/e.sum())


def predict(mu,pcs,drivers,observations,ridge):
    # At inference the caller can supply only the 13 guide displacements.
    obs=np.asarray(observations)
    require(obs.shape==(len(drivers),3) and np.isfinite(obs).all(),'Expected sparse observations')
    x=pcs[:,drivers].reshape(len(pcs),-1)
    residual=(obs-mu[drivers]).reshape(-1)
    coeff=np.linalg.solve(x@x.T+ridge*np.eye(len(pcs)),x@residual)
    return mu+np.tensordot(np.clip(coeff,-3.,3.),pcs,axes=1)


def medians(fields,refs):
    return {a:{k:np.median(data[:,i],axis=0).tolist() for k,i in refs.items()}
            for a,data in fields.items()}


def motion(lab=LAB):
    """Population median motion in aligned nominal mm, +X right, +Y up, +Z front."""
    d=read_json(Path(lab)/'motion.json')
    require(d['protocol']==PIN and d['train']==protocol()['train'],'Wrong expression pool')
    return d['median']


def heldout_motion(lab=LAB):
    """Validation only. Do not use these targets for tuning or synthesis."""
    verify_lock(Path(lab))
    d=read_json(Path(lab)/'heldout.json')
    require(d['protocol']==PIN and list(d['targets'])==protocol()['blind'],'Wrong validation group')
    return d['targets']


def train(work,lab,write=False):
    cfg=protocol()
    raw,f=load(work,lab,'train')
    require(list(raw)==cfg['train'],'Changed roster')
    mean,stable=reference({k:(g['au0'],g['au12'],None,None) for k,g in raw.items()})
    refs=guide_rows(mean)
    settings=cfg['motion']
    control,masks=charts(mean,stable,refs,settings['guide_exclusion_mm'])
    area=areas(mean,f)
    fields=displaced(raw,mean,stable)
    stats=dict(protocol=PIN,train=list(raw),median=medians(fields,refs),landmarks=refs,
               explained={},drivers=list(DRIVERS),coverage={k:int(m.sum()) for k,m in masks.items()})
    arrays=dict(template=mean,stable=stable,area=area,control=control)
    for name,data in fields.items():
        mu,pcs,explained=basis(data,area*masks['all'],settings['rank'])
        stats['explained'][name]=explained
        arrays[name+'_mu']=mu
        arrays[name+'_pcs']=pcs
    archive=lab/'basis.npz'
    if write:
        with archive.open('xb') as stream:
            np.savez_compressed(stream,**arrays)
        write_json(lab/'motion.json',stats)
    with np.load(archive,allow_pickle=False) as saved:
        require(set(arrays)==set(saved.files) and all(np.allclose(v,saved[k],atol=1.e-10,rtol=0.)
                for k,v in arrays.items()),'Training basis drift')
    require(read_json(lab/'motion.json')==stats,'Training stats drift')
    print('train',stats['coverage'],stats['explained'],flush=True)


def lock(lab):
    here=Path(__file__).resolve().parent
    source=['face_v10_blind.py','face_v10_blind_data.py','face_v10_blind_eval.py',
            'face_v6_stats.py','face_v6_donors.py','face_v9_field.py','face_v9.at',
            'face_v8_calibration.py','face_v7_dense.py','face_v9_model.py',
            'face_v9_inputs.py','face_v8_base.py','nose_v5_mesh.py','nose_report.py',
            'nose_topology.py','surface.py','face_v6_model.py']
    return dict(protocol=PIN,files={name:digest(lab/name) for name in
                ('train.json','basis.npz','motion.json')},
                source={name:digest(here/name) for name in source},
                bases={phase+'/'+k:digest(lab.parent.parent/'face-v8-review'/phase/(k+'.glb'))
                       for phase in ['before','after'] for k in protocol()['neutral']['actors']})


def verify_lock(lab):
    require(read_json(lab/'lock.json')==lock(lab),'Pre-test inputs or implementation changed')


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('action',choices=['train','freeze','evaluate'])
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    if args.action=='train':
        train(WORK,LAB,args.write)
    elif args.action=='freeze':
        if args.write:
            require(not (LAB/'blind.json').exists() and
                    all(not list((LAB/'data').glob(k+'_*')) for k in protocol()['blind']),
                    'Already observed a holdout member')
            write_json(LAB/'lock.json',lock(LAB))
        verify_lock(LAB)
    else:
        from face_v10_blind_eval import evaluate
        evaluate(WORK,LAB,args.write)
