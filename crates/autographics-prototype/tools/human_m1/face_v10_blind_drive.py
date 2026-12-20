"""Local AU inference on the 33,390-row anonymous reference topology.

The controls are displacements in nominal mm after rigid motion removal.
Only the training basis and protocol are needed. An action label selects
the motion prior, so the zero control vector does not denote a neutral face.
Scale the final field by intensity to interpolate from rest.
"""
from pathlib import Path
import numpy as np

from face_v10_blind import DRIVERS,ACTIONS
from face_v10_blind_confirm import SPEC,HASH
from face_v10_blind_data import PIN,LAB
from face_v10_blind_explore import kernel
from mv_measure import read_json,digest
from verify import require


class ExpressionField:
    def __init__(self,lab=LAB):
        lab=Path(lab)
        cfg=read_json(SPEC)
        lock=lab/'lock.json'
        source=lab/'basis.npz'
        require(digest(SPEC)==HASH and digest(lock)==cfg['original_lock'] and
                read_json(lock)['protocol']==PIN and digest(source)==read_json(lock)['files']['basis.npz'],
                'Mismatched basis or parameters')
        self.fields={}
        with np.load(source,allow_pickle=False) as basis:
            rows=basis['control']
            for action in ACTIONS:
                s=cfg['settings'][action]
                maps=kernel(basis['template'],rows,s['length'],s['ridge'])
                prior=basis[action+'_mu']*s['prior']
                self.fields[action]=(maps,prior-maps@prior[rows])

    def __call__(self,action,displacements,intensity=1.):
        require(action in self.fields and set(displacements)==set(DRIVERS),
                'Supply exactly the 13 named controls for one of au12, au27, au43')
        q=np.array([displacements[k] for k in DRIVERS])
        require(q.shape==(len(DRIVERS),3) and q.dtype.kind in 'fiu' and np.isfinite(q).all(),
                'Invalid guide displacements')
        require(type(intensity) in (int,float) and 0.<=intensity<=1.,'Invalid intensity')
        maps,bias=self.fields[action]
        return intensity*(bias+maps@q)


if __name__=='__main__':
    from bake import WORK
    from face_v10_blind import guide_rows,charts,displaced
    from face_v10_blind_confirm import collection
    from face_v10_blind_data import protocol
    from face_v10_blind_explore import rms
    layer=ExpressionField()
    check=read_json(LAB/'confirm.json')
    with np.load(LAB/'basis.npz',allow_pickle=False) as model:
        mean=model['template']
        rows,masks=charts(mean,model['stable'],guide_rows(mean),protocol()['motion']['guide_exclusion_mm'])
        selected=masks['all']
        data=displaced(collection(WORK,LAB),mean,model['stable'])
        for action,deltas in data.items():
            predictions=[]
            for d in deltas:
                guide=dict(zip(DRIVERS,d[rows]))
                require(not np.any(layer(action,guide,0.)),'Nonzero rest')
                predictions.append(layer(action,guide))
            err=rms((deltas-np.array(predictions))[:,selected],model['area'][selected])
            require(np.allclose(err,check['actions'][action]['all']['individual']['fit'],atol=1.e-10,rtol=0),
                    'Disagreement with frozen confirmation')
            print(action,len(err),float(err.mean()))
