"""Sensitivity of the joint fit to the enamel and acceleration terms.

The acceleration ablation is on the first pass before dental linearization.
It tests control behaviour, not rendered performance.
"""
from argparse import ArgumentParser
import numpy as np
from face_v10 import save
from face_v1510 import ACTORS,ROOT
from face_v1510_base import DEST,read,subjects
from face_v1510_solve import CFG,system,measurements,train,SIGMA
from face_v1510_vision import SENSE
from mv_measure import digest,read_json
from verify import require


def case(k,key,cams,d):
    inp=SENSE/(key+'.json')
    ref=read_json(inp)
    path=DEST/key/k/'joint'/'model.json'
    doc=read_json(path)
    require(doc['vision']==digest(inp),'Stale observation')
    log=doc['driver']
    args,mask=train(d,ref,cams)
    rows=measurements(k,d,args)
    base=np.array(log['before'])
    from face_v159_transfer import geometry
    from face_v1510_tissue import Driver
    driver=Driver(k,*geometry(k,'joint'))
    from face_v1510_solve import design
    rr=[dict(lip_mm=q[0],width_mm=q[1],lid_mm=q[3:5]) for q in base]
    check,ll,hh=design(rr,driver)
    require(np.array_equal(check,base),'Invalid anchor')
    def first(cfg):return system(base,rows,mask,d['times'],ll,hh,cfg=cfg)
    y=first(CFG)
    require(np.max(abs(y-np.asarray(log['without_area'])))<1.e-6,'Cannot replay initial solve')
    noacc=first(dict(CFG,acceleration=0.,observed_acceleration=0.))
    area=np.array([r[0]['area'] for r,m in zip(rows,mask) if m])
    def distance(field):
        a=np.array([r[field] for r,m in zip(log['realized'],mask) if m])
        return float(np.mean(abs(area-a)))
    def delta(q):
        return float(np.linalg.norm(np.diff(q/SIGMA,n=2,axis=0),axis=1).mean())
    return dict(source=digest(path),area=[distance(f) for f in ('prior_area','no_area_term','predicted_area')],
                control_second_difference=[delta(noacc),delta(y)],max_command_difference=float(abs(noacc-y).max()),
                saturation=int(sum(x[0]>=10.999 for x in log['params'])),
                angular_step_deg=float(np.max(np.linalg.norm(np.diff(np.array(log['params'])[:,5:],axis=0),axis=1))))


def run(write=False):
    report={}
    for key in subjects():
        _,_,cams,d=read(key,False)
        report[key]={k:case(k,key,cams,d) for k in ACTORS}
        print(key,[v['saturation'] for v in report[key].values()],flush=True)
    save(ROOT/'ablation.json',dict(clips=report,protocol='Area MAE vs camera 400029 estimated enamel, nominal '
        'mm2 on fit frames only. Order: old geometry, no area term, full solver. Second differences are '
        'mean standardised 7D control magnitude before dental linearization: without and with both '
        'acceleration penalties. Neither quantity substitutes held-out images.'),write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    run(**vars(cli.parse_args()))
