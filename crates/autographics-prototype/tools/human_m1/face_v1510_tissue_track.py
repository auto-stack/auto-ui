"""Decode delivered V15.10 trajectories. Examine every key and linear midpoint."""
from argparse import ArgumentParser
from concurrent.futures import ProcessPoolExecutor
from hashlib import sha256

import numpy as np

from bake import WORK
from face_v6_finish import area_vector
from face_v8_contacts import REGIONS,evaluate
from face_v8_eyes import curve
from face_v9_surface_check import identify,load
from face_v10 import save
from face_v10_check import readback
from face_v10_motion import marks
from face_v159_tissue_track import orbital_tags,inserts
from face_v159_transfer import geometry
from face_v1510 import ROOT,ACTORS
from face_v1510_tissue import Driver
from mv_measure import digest,read_json
from nose_v5_mesh import parse,channel
from verify import require


def charts(driver):
    a,d,tri,_=load((WORK/'face-v9-lab/surface/after'/(driver.k+'.glb')).read_bytes(),driver.k)
    require(np.array_equal(driver.f[:len(tri)],tri),'Changed topology')
    tags=dict(identify(a,d,tri))['oral']
    tags=np.r_[tags,np.full(1212,1)].astype(int)
    require(np.array_equal(np.flatnonzero(tags==1),driver.teeth),'Dental island drift')
    yield 'oral',tags
    yield 'orbital',orbital_tags(driver.p,driver.f,driver.uv)


def brief(data,name,tags,times):
    """Fast inversion screen for controller development. No intersection claims."""
    p,m,f,(time,weights)=data
    names=REGIONS[name]
    g=tags[f]
    keep=(g[:,0]>=0)&(g==g[:,:1]).all(1)
    groups=g[keep,0]
    ids,local=np.unique(f[keep].ravel(),return_inverse=True)
    tri=local.reshape(-1,3)
    p,m=p[ids],m[:,ids]
    ref=area_vector(p,tri)
    rows=[]
    for t in times:
        w=[float(np.interp(t,time,x)) for x in weights.T]
        q=p+sum(a*b for a,b in zip(w,m) if a)
        area=area_vector(q,tri)
        flips=(area*ref).sum(1)<0.
        rows.append(dict(time_s=float(t),weights=w,counts={},
            flips=dict(zip(names,np.bincount(groups[flips],minlength=len(names)).tolist())),
            degenerate=int((np.linalg.norm(area,axis=1)<2.e-10).sum())))
    return dict(poses=rows)


def sample(driver,q,t):
    row=driver.measure(q)
    gaps=[]
    for eye in driver.eyes:
        centre,_,_=eye.pose(q)
        local=(q[eye.guide]-centre)*[eye.side,1.,1.]
        x=np.linspace(-7.,7.,57)
        upper=curve(local,slice(0,eye.split),x)
        lower=curve(local,slice(eye.split,None),x)
        gaps.append(float((upper[:,1]-lower[:,1]).min()))
    return dict(time_s=float(t),min_arc_mm=gaps,**row)


def audit(driver,positions,times=None,quick=False):
    q=np.asarray(positions,float)
    require(q.ndim==3 and q.shape[1:]==driver.p.shape and len(q)>0 and np.isfinite(q).all(),'Bad mesh array')
    t=np.arange(len(q),dtype=float) if times is None else np.asarray(times,float)
    require(t.shape==(len(q),) and np.isfinite(t).all() and np.all(np.diff(t)>0.),'Invalid timing')
    moments=np.sort(np.r_[t,.5*(t[1:]+t[:-1])])
    trace=[sample(driver,q[i//2] if i%2==0 else .5*(q[i//2]+q[i//2+1]),time)
           for i,time in enumerate(moments)]
    out=dict(frames=len(t),samples=len(moments),margins=trace,intersections_checked=not quick,
             min_lip_mm=min(r['lip_mm'] for r in trace),min_lid_mm=min(min(r['min_arc_mm']) for r in trace))
    data=driver.p,q-driver.p,driver.f,(t,np.eye(len(q)))
    for name,tags in charts(driver):
        if quick:
            report=brief(data,name,tags,moments)
        else:
            report=evaluate(data,name,tags,moments,use_track=True)
        rows=report['poses']
        if name=='oral':
            out['inserts']=inserts(driver.p,data[1],driver.uv,driver.parts,tags==0,rows)
        for stat in ('counts','flips'):
            report['peak_'+stat]={key:max(r[stat][key] for r in rows) for key in rows[0][stat]}
        report['degenerate']=max(r['degenerate'] for r in rows)
        counts=report['peak_counts']
        report['passed']=not (report['degenerate'] or sum(report['peak_flips'].values())
                              or counts.get('skin_skin') or (name=='oral' and sum(counts.values())))
        out[name]=report
    inserts_ok=(max(out['inserts']['max_rigid_rms_mm'].values())<.01 and
                min(out['inserts']['min_nearest_vertex_mm'].values())>.60)
    out['passed']=inserts_ok and out['min_lip_mm']>0. and out['min_lid_mm']>0. and all(
        out[n]['passed'] for n in ('oral','orbital'))
    return out


def decode(blob,k):
    doc,buf=parse(blob)
    mesh=doc['meshes'][0]
    names=mesh['extras']['targetNames']
    require(k in ACTORS and len(set(names))==len(names)==16 and not any(mesh['weights']),'Expected 16 frame poses')
    driver=Driver(k,*geometry(k,'joint'))
    attr=mesh['primitives'][0]['attributes']
    require(np.array_equal(channel(doc,buf,attr['TEXCOORD_0']),driver.uv),'Unexpected UVs')
    del doc,buf
    p,m,f,(time,keys)=readback(blob,k,names=names)
    p-=p[marks()['tip']].copy()
    require(np.array_equal(p,driver.p) and np.array_equal(f,driver.f),'Neutral topology drift')
    require(np.array_equal(keys,np.eye(16)),'Expected one-hot track')
    return driver,p+m,time


def analyze(blob,k,quick=False):
    driver,positions,time=decode(blob,k)
    result=audit(driver,positions,time,quick)
    result['sha256']=sha256(blob).hexdigest()
    return result


def inspect(path,k,quick):
    blob=path.read_bytes()
    info=read_json(path.parent/'model.json')
    require(info['model']==sha256(blob).hexdigest(),'Clip mismatch')
    result=analyze(blob,k,quick)
    measured=result['margins'][::2]
    planned=info['driver']['realized']
    require(len(planned)==len(measured)==len(info['frames']),'Wrong driver sample count')
    for name in ('lip_mm','width_mm','lid_mm','gaze_deg'):
        expected=np.asarray([r[name] for r in planned])
        actual=np.asarray([r[name] for r in measured])
        require(np.max(abs(actual-expected))<2.e-5,'Packed control drift '+name)
    speed=np.linalg.norm(np.diff([r['gaze_deg'] for r in measured],axis=0),axis=2)
    require(speed.max()<=info['driver']['config']['angular_step']+1.e-5,'Ocular speed limit')
    result['max_gaze_step_deg']=float(speed.max())
    return result


def run(write=False,workers=3,quick=False):
    from face_v1510_source import subjects
    clips={s:{} for s in subjects()}
    paths={(s,k):ROOT/'transfer'/s/k/'joint'/(k+'.glb') for s in clips for k in ACTORS}
    with ProcessPoolExecutor(max_workers=workers) as pool:
        jobs={(s,k):pool.submit(inspect,path,k,quick) for (s,k),path in paths.items()}
        for (s,k),job in jobs.items():
            r=job.result()
            require(r['sha256']==digest(paths[s,k]),'Track changed')
            clips[s][k]=r
            print(s,k,r['passed'],r['min_lip_mm'],r['min_lid_mm'],r['inserts'],
                  r['oral']['peak_counts'],r['orbital']['peak_counts'],r['oral']['peak_flips'],
                  r['orbital']['peak_flips'],flush=True)
    passed=all(row['passed'] for group in clips.values() for row in group.values())
    result=dict(version='15.10',clips=clips,passed=passed,frames=16*len(paths),samples=31*len(paths),
        protocol='Read back each GLB key and midpoint. Require positive central lip aperture, positive '
        'bilateral lid gaps over the central 14 mm in the moving socket, vertex separation above '
        '0.60 mm and rigid fit RMS below 0.01 mm per arch and eye. Reject oral intersections, '
        'skin self-crossings near each eye, inversions and degenerates. Internal globe and lash '
        'contacts are reported separately. Discrete samples do not certify continuous collision safety.')
    if write and not passed:
        keys=''.join(item['sha256'] for group in clips.values() for item in group.values())
        save(ROOT/'track/rejected'/(sha256(keys.encode()).hexdigest()+'.json'),result,write)
    require(passed,'Unsafe pose')
    if not quick:
        save(ROOT/'track/report.json',result,write)
    return result


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    flags=cli.add_mutually_exclusive_group()
    flags.add_argument('--write',action='store_true')
    flags.add_argument('--quick',action='store_true')
    cli.add_argument('--workers',type=int,default=3)
    run(**vars(cli.parse_args()))
