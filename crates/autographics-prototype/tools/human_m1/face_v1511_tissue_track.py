"""Read back V15.11 motion against one calibrated, shared dental rest shape."""
from argparse import ArgumentParser
from concurrent.futures import ProcessPoolExecutor,as_completed
from copy import copy
from hashlib import sha256
from pathlib import Path

import numpy as np

from face_v10 import save
from face_v1510_source import subjects
from face_v1510_tissue_track import audit as audit_pose,decode
from face_v1511 import ROOT,OLD,ACTORS
from face_v1511_dental import reference,SPEC
from mv_measure import digest,read_json
from verify import require


def shell_rms(rest,poses):
    """Independent Kabsch fits for every time, rejecting reflections and scale."""
    a=rest-rest.mean(0)
    b=poses-poses.mean(1,keepdims=True)
    u,s,v=np.linalg.svd(a.T@b)
    require(np.min(s[:,1])>1.e-7,'Degenerate dental shell')
    u[:,:,2]*=np.sign(np.linalg.det(u@v))[:,None]
    delta=a@(u@v)-b
    return np.sqrt(np.mean(np.sum(delta**2,axis=2),axis=1))


def crowns(driver,positions):
    errors=[]
    for ids in driver.parts:
        samples=np.empty((len(positions)*2-1,len(ids),3))
        samples[::2]=positions[:,ids]
        samples[1::2]=.5*(samples[:-1:2]+samples[2::2])
        errors.append(shell_rms(driver.p[ids],samples))
    return np.column_stack(errors)


def audit(driver,positions,times=None,quick=False):
    # Keep the decoded positions intact. Change only the rest coordinates
    # used for triangle orientation and rigid error on the upgraded crowns.
    ref=copy(driver)
    ref.p=reference(driver)
    result=audit_pose(ref,positions,times,quick)
    rms=crowns(ref,np.asarray(positions))
    for row,errors in zip(result['oral']['poses'],rms,strict=True):
        row['crown_rms_mm']=errors.tolist()
    result['inserts']['max_crown_rms_mm']=rms.max(0).tolist()
    result['passed']=bool(result['passed'] and rms.max()<.01)
    return result


def analyze(blob,k,quick=False):
    driver,positions,time=decode(blob,k)
    result=audit(driver,positions,time,quick)
    result['sha256']=sha256(blob).hexdigest()
    rays=np.asarray([r['gaze_deg'] for r in result['margins'][::2]])
    result['max_gaze_step_deg']=float(np.linalg.norm(np.diff(rays,axis=0),axis=2).max())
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
    previous=OLD/'transfer'/path.parents[2].name/k/'joint'
    meta=read_json(previous/'model.json')
    require(meta['model']==info['source']==digest(previous/(k+'.glb')) and
            meta['frames']==info['frames'],'Changed V15.10 driver or time grid')
    limit=meta['driver']['config']['angular_step']
    require(result['max_gaze_step_deg']<=limit+1.e-5,'Ocular step')
    return result


def verify_clip(path,k,run_id,write,quick,resume):
    stamp=digest(path)
    cache=ROOT/'track/samples'/run_id/(stamp+'.json')
    if resume and cache.exists():
        report=read_json(cache)
        require(report['sha256']==stamp and report['intersections_checked'],'Cached motion mismatch')
    else:
        report=inspect(path,k,quick)
    require(report['sha256']==stamp==digest(path)==read_json(path.parent/'model.json')['model'],
            'Clip changed during audit')
    if write:
        save(cache,report,True)
    return report


def verification_id():
    # Optional resume during local iteration. The default always evaluates geometry.
    recipe=digest(SPEC)
    script=Path(__file__)
    pins=''.join(digest(script.with_name(name+'.py')) for name in
           ('face_v1511_dental','face_v1511_tissue_track','face_v1510_tissue_track',
            'face_v1510_tissue','face_v159_tissue_track','face_v8_contacts','verify_nose'))
    return sha256((recipe+pins).encode()).hexdigest()[:16]


def run(write=False,workers=2,quick=False,resume=False):
    require(not (quick and (write or resume)) and not (resume and not write),'Invalid audit mode')
    clips={s:{} for s in subjects()}
    paths={(s,k):ROOT/'transfer'/s/k/'joint'/(k+'.glb') for s in clips for k in ACTORS}
    run_id=verification_id()
    recipe=digest(SPEC)
    with ProcessPoolExecutor(max_workers=workers) as pool:
        jobs={pool.submit(verify_clip,path,k,run_id,write,quick,resume):(s,k) for (s,k),path in paths.items()}
        for job in as_completed(jobs):
            s,k=jobs[job]
            r=job.result()
            clips[s][k]=r
            print(s,k,r['passed'],r['min_lip_mm'],r['min_lid_mm'],
                  r['oral']['peak_counts'],r['orbital']['peak_counts'],r['oral']['peak_flips'],
                  r['orbital']['peak_flips'],max(r['inserts']['max_crown_rms_mm']),flush=True)
    passed=all(row['passed'] for group in clips.values() for row in group.values())
    result=dict(version='15.11',clips=clips,passed=passed,dental=recipe,
        frames=sum(r['frames'] for group in clips.values() for r in group.values()),
        samples=sum(r['samples'] for group in clips.values() for r in group.values()),
        protocol='Read back each GLB key and midpoint. Preserve the V15.10 gates for positive lip '
        'and central lid gaps, oral triangle intersections, orbital skin self-intersections, '
        'inversions, degenerates, nearest enamel to skin vertices over 0.60 mm, and Kabsch '
        'RMS below 0.01 mm per arch and globe. Require the same 0.01 mm limit independently '
        'on each of 12 crowns against the calibrated rest. Internal globe and lash contacts '
        'are counted separately. No claim about unsampled times or physical forces.')
    if write and not passed:
        code=''.join(clips[s][k]['sha256'] for s,k in paths)
        save(ROOT/'track/rejected'/(sha256(code.encode()).hexdigest()+'.json'),result,True)
    require(passed,'Unsafe pose')
    if not quick:
        save(ROOT/'track/report.json',result,write)
    return result


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    flags=cli.add_mutually_exclusive_group()
    flags.add_argument('--write',action='store_true')
    flags.add_argument('--quick',action='store_true')
    cli.add_argument('--resume',action='store_true')
    cli.add_argument('--workers',type=int,default=2)
    run(**vars(cli.parse_args()))
