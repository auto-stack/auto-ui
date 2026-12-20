"""Read back all V10 targets. Test keys plus intermediate poses in the delivered clip."""
import numpy as np
from face_v8_contacts import evaluate,track
from face_v8_eyes import UPPER,LOWER,curve
from face_v9_surface_check import identify,load
from face_v10_motion import NAMES
from nose_v5_mesh import parse,channel
from nose_views import CENTRES
from verify import require


def readback(blob,actor,*,names=NAMES):
    doc,buf=parse(blob)
    mesh=doc['meshes'][0]
    pr=mesh['primitives'][0]
    require(mesh['extras']['targetNames']==list(names) and doc['nodes'][0]['name']==actor,'Bad rig')
    p=channel(doc,buf,pr['attributes']['POSITION']).astype(float)*1000.-np.array(CENTRES[actor])*1000.
    m=np.array([channel(doc,buf,t['POSITION']) for t in pr['targets']],float)*1000.
    f=channel(doc,buf,pr['indices']).astype(int).reshape(-1,3)
    require(m.shape==(len(names),*p.shape) and f.min()==0 and f.max()==len(p)-1 and
            np.isfinite(p).all() and np.isfinite(m).all(),'Invalid V10 geometry')
    return p,m,f,track(doc,buf,len(names))


def audit(blob,actor,template,regions=('oral','orbital'),*,performance=False,names=NAMES):
    data=readback(blob,actor,names=names)
    p,m,f,(time,keys)=data
    a,d,tri,(t,w)=load(template,actor)
    if performance:
        require(not keys[::2].any() and (np.count_nonzero(keys,axis=1)<=1).all(),
                'Unqualified mixed expression')
    else:
        require(np.array_equal(time[:len(t)],t) and np.array_equal(keys[:len(t),:4],w),
                'Changed V9 timing')
    require(np.array_equal(f[:len(tri)],tri) and (keys>=0.).all() and
            np.max(keys.sum(1))<1.00001,'Mesh or sampler changed')
    times=np.sort(np.r_[time,.5*(time[:-1]+time[1:])])
    results={}
    for name,tags in identify(a,d,tri):
        if name not in regions:
            continue
        tags=np.r_[tags,np.full(1212,1 if name=='oral' else -1),np.full(len(p)-len(a)-1212,-1)].astype(int)
        report=evaluate(data,name,tags,times,use_track=True)
        rows=report['poses']
        for stat in ('counts','flips'):
            report['peak_'+stat]={k:max(r[stat][k] for r in rows) for k in rows[0][stat]}
        report['degenerate']=max(r['degenerate'] for r in rows)
        results[name]=report
        print(actor,name,report['peak_counts'],report['peak_flips'],report['degenerate'],flush=True)
    gaps={}
    for s in (-1,1):
        q=p+m[3]
        middle=np.mean(p[LOWER[s],0])
        local=(q-[middle,0.,0.])*[s,1.,1.]
        xx=np.linspace(-7.,7.,57)
        gap=curve(local,UPPER[s],xx)[:,1]-curve(local,LOWER[s],xx)[:,1]
        gaps[str(s)]=[float(gap.min()),float(gap.max())]
    results['closed_mm']=gaps
    return results
