"""Post-solve corrections for internally compressed tongues and a lowered outer canthus."""
import numpy as np
from scipy.spatial import cKDTree

from bake import WORK
from face_v9_surface_check import identify,load
from face_v156_lid import closure
from surface import smooth
from verify import require


def tongue_indices(driver):
    p,m,f,_=load((WORK/'face-v9-lab/surface/after'/(driver.k+'.glb')).read_bytes(),driver.k)
    require(np.array_equal(f,driver.f[:len(f)]),'Unknown oral chart')
    tags=next(tags for name,tags in identify(p,m,f) if name=='oral')
    rows=np.flatnonzero(tags==2)
    require(len(rows)==392,'Unexpected tongue shell')
    return rows


def inbetweens(x):
    out=np.empty((len(x)*2-1,*x.shape[1:]),float)
    out[::2]=x
    out[1::2]=(x[:-1]+x[1:])*.5
    return out


def retreat(enamel,tongue):
    """Find a constant small posterior offset over the clip, preserving local speed."""
    trees=[cKDTree(v) for v in inbetweens(enamel)]
    q=inbetweens(tongue)
    def minimum(d):
        return float(min(t.query(row-[0.,0.,d])[0].min() for row,t in zip(q,trees)))
    start=minimum(0.)
    if start>=1.:
        return 0.,start,start
    for depth in np.arange(.5,6.1,.5):
        gap=minimum(depth)
        if gap>=1.1:
            return float(depth),start,gap
    raise ValueError('Tongue motion needs a new oral solve')


def corner_gain(opening,lid,relative_drop):
    # Only the lower side of an asymmetrically displaced socket receives
    # support in a broad open expression, fading out before the eye opens.
    return float(.04*smooth(10.35,10.75,opening)*smooth(.72,.11,lid)*smooth(1.12,1.50,relative_drop))


def repair(driver,positions):
    q=np.asarray(positions,float)
    require(q.ndim==3 and q.shape[1:]==driver.p.shape and len(q)>0 and np.isfinite(q).all(),
            'Invalid motion to repair')
    ids=tongue_indices(driver)
    depth,before,after=retreat(q[:,driver.teeth],q[:,ids])
    out=q.copy()
    out[:,ids,2]-=depth
    gains=[]
    for row in out:
        eyes=driver.eyes
        state=[e.pose(row) for e in eyes]
        dy=[info[0][1]-e.c[1] for e,info in zip(eyes,state)]
        profile=[]
        for j,eye in enumerate(eyes):
            gain=corner_gain(row[468,1]-row[493,1],state[j][2],dy[1-j]-dy[j])
            if gain>0.:
                patch=eye.patch
                rest=driver.p[patch]+driver.m[3,patch]-eye.c
                row[patch,1]+=eye.envelope[:,0]*closure(rest*[eye.side,1.,1.],gain)
            profile.append(gain)
        gains.append(profile)
    return out,dict(tongue_retreat_mm=depth,min_vertex_before_mm=before,min_vertex_after_mm=after,
                    corner_gain=gains,changed=bool(depth or np.max(gains)>0.))


def check_pilot(write=False):
    """Optional comparison with the locally archived pre-correction experiment."""
    from face_v10 import save
    from face_v1510 import ROOT,ACTORS
    from face_v1510_source import subjects
    from face_v1510_tissue_track import decode
    from mv_measure import digest,read_json
    audit=ROOT/'track'
    old=audit/'pilot-unrepaired'
    unchanged=read_json(old/'unchanged.json')
    remaining={(s,k) for s in subjects() for k in ACTORS}
    for item in unchanged:
        s,k=item['key'],item['actor']
        remaining.remove((s,k))
        clip=ROOT/'transfer'/s/k/'joint'
        images=audit/'optics'/s/k
        require(item['model']==digest(clip/(k+'.glb'))==read_json(images/'cornea/meta.json')['model']
                and item['optical']==digest(images/'cornea/meta.json')
                and item['probe']==digest(images/'probe/meta.json') and item['meta']==digest(clip/'model.json'),
                'Unexpected motion or probe change')
    changed=[]
    for s,k in sorted(remaining):
        folder=ROOT/'transfer'/s/k
        history=old/s
        before=folder/'joint-before-contact'
        after=folder/'joint'
        original=read_json(before/'model.json')
        final=read_json(after/'model.json')
        initial=read_json(history/'geometry.json')
        optical=read_json(history/'optics.json')
        require(initial['sha256']==optical['sha256']==digest(before/(k+'.glb'))==original['model']
                and final['model']==digest(after/(k+'.glb')) and original['model']!=final['model']
                and original['driver']=={name:r for name,r in final['driver'].items() if name!='repair'},
                'Unexpected driver or clip change')
        driver,q,t=decode((before/(k+'.glb')).read_bytes(),k)
        _,actual,t2=decode((after/(k+'.glb')).read_bytes(),k)
        replay,stats=repair(driver,q)
        error=float(np.max(abs(replay-actual)))
        distance=np.linalg.norm(q-actual,axis=2)
        require(stats['changed'] and np.array_equal(t,t2) and error<2.e-5,'Correction did not replay')
        changed.append(dict(key=s,actor=k,prior=original['model'],model=final['model'],
                 touched_keys=np.flatnonzero(np.any(distance>0.,axis=1)).tolist(),
                 touched_vertices=int(np.count_nonzero(np.max(distance,axis=0)>0.)),
                 before_oral=initial['oral']['peak_counts'],before_optical=optical['signal'],
                 max_shift_mm=float(distance.max()),max_replay_error_mm=error))
    report=dict(unchanged=unchanged,corrected=changed)
    save(audit/'repairs.json',report,write)
    return report


if __name__=='__main__':
    from argparse import ArgumentParser
    cli=ArgumentParser(description=check_pilot.__doc__)
    cli.add_argument('--write',action='store_true')
    checked=check_pilot(**vars(cli.parse_args()))
    print(len(checked['unchanged']),'unchanged',checked['corrected'])
