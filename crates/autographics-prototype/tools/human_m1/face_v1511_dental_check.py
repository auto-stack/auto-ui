"""Endpoint and opening sweep on the reference dental rig and the frozen V15.10 smile clip."""
from argparse import ArgumentParser
from concurrent.futures import ProcessPoolExecutor

import numpy as np
from scipy.spatial import cKDTree

from face_v6_finish import area_vector
from face_v8_contacts import evaluate
from face_v10 import save
from face_v159_tissue_track import inserts
from face_v159_transfer import geometry
from face_v1510_base import decode
from face_v1510_tissue import Driver
from face_v1510_tissue_track import charts
from face_v1511 import ACTORS,ROOT,OLD
from face_v1511_dental import SPEC,calibrate,reference
from mv_measure import digest,read_json
from verify import require

LEVELS=(11.,12.,13.,13.5,14.)


def summary(driver,poses,tag):
    ref=reference(driver)
    t=np.arange(len(poses),dtype=float)
    # Each isolated endpoint interpolates from rest. The smile follows clip order.
    if tag=='native':
        w=np.eye(len(t))
        values=np.vstack([w[0],*[a for a in w[1:] for a in (.5*(a+w[0]),a)]])
        times=np.arange(len(values),dtype=float)
        data=(ref,poses-ref,driver.f,(times,values))
    else:
        times=np.sort(np.r_[t,(t[:-1]+t[1:])*.5])
        data=(ref,poses-ref,driver.f,(t,np.eye(len(t))))
    _,tags=next(charts(driver))
    report=evaluate(data,'oral',tags,times,use_track=True)
    rows=report['poses']
    segments=inserts(ref,data[1],driver.uv,driver.parts,tags==0,rows)
    for key in ('counts','flips'):
        report['peak_'+key]={n:max(r[key][n] for r in rows) for n in rows[0][key]}
    report.update(samples=len(rows),max_degenerate=max(r['degenerate'] for r in rows),
                  inserts=segments,passed=not any(r['total'] or sum(r['flips'].values()) or r['degenerate']
                    for r in rows) and min(segments['min_nearest_vertex_mm'].values())>.60
                    and max(segments['max_rigid_rms_mm'][g] for g in ('upper','lower'))<.01)
    return report


def study(k,tag):
    d=Driver(k,*geometry(k,'joint'))
    if tag=='native':
        poses,stats=calibrate(d,[d.p,*[d.p+r for r in d.m]])
        result=dict(summary(d,poses,tag),calibration=stats)
    else:
        folder=OLD/'transfer/smile_c'/k
        source=folder/'prior'/(k+'.glb')
        path=folder/'joint/model.json'
        control=read_json(path)['driver']['params']
        q,_,_=decode(source.read_bytes())
        _,tags=next(charts(d))
        tri=d.f[(tags[d.f]==0).all(1)]
        base=area_vector(d.p,tri)
        denom=(base*base).sum(1)
        sweep=[]
        for opening in LEVELS:
            posed=np.stack([d.drive(v,lip_mm=opening,width_mm=z[1],teeth_mm=z[2])[0]
                            for v,z in zip(q,control,strict=True)])
            poses,_=calibrate(d,posed)
            areas=[];gaps=[];tongue=[]
            for v in poses:
                areas.append(float(((area_vector(v,tri)*base).sum(1)/denom).min()))
                tree=cKDTree(v[d.teeth])
                gaps.append(float(tree.query(v[tags==0])[0].min()))
                tongue.append(float(tree.query(v[tags==2])[0].min()))
            sweep.append(dict(opening_mm=opening,area_ratio_min=min(areas),lip_vertex_mm=min(gaps),
                              tongue_vertex_mm=min(tongue)))
        result=dict(summary(d,poses,tag),sweep=sweep,certified_mm=LEVELS[-1],model=digest(source),
                    controls=digest(path))
    print(k,tag,result['passed'],result['peak_counts'],result['peak_flips'],flush=True)
    return result


def run(write=False,workers=4):
    with ProcessPoolExecutor(max_workers=workers) as pool:
        jobs={(k,tag):pool.submit(study,k,tag) for k in ACTORS for tag in ('native','smile')}
        result={k:{tag:jobs[k,tag].result() for tag in ('native','smile')} for k in ACTORS}
    require(all(r['passed'] for group in result.values() for r in group.values()),'Dental collision or inversion')
    save(ROOT/'dental/report.json',dict(version='15.11',recipe=digest(SPEC),actors=result,
      protocol='Per actor 13 native endpoints with 13 rest-to-endpoint midpoints and rest. V15.10 smile '
      'with original mouth widths and dental offsets. Screen five apertures at keys. At the highest '
      'supported aperture perform oral triangle audits for 16 keys and 15 midpoints. Results apply '
      'only to this test and do not establish an anatomical maximum.'),write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    cli.add_argument('--workers',type=int,default=4)
    run(**vars(cli.parse_args()))
