"""Post-hoc tests of origin, global head scale, frame and clipping. No AGE updates."""
from argparse import ArgumentParser
import csv
from io import StringIO
import numpy as np
from face_v14_real_eval import (ACTORS, VERSIONS, KEYS, ROOT, plan, measured, seal,
                               digest, read_json, save, require, old)
from face_v8_calibration import raster

PIN = '2222b357a8739513bad5b12364b971b34de8efc1869fbcb17dcd3e782d977d2e'


def direct(p, f):
    """Vertical z rays at 30 distinct facial locations via independently solved triangle planes."""
    tri=p[f]
    lo,hi=tri.min(1),tri.max(1)
    grid=raster(p,f,65)
    errors=[]
    for y in (-51,-32,-16,0,21,30):
        keep=(lo[:,1]<=y)&(hi[:,1]>=y)
        q=tri[keep]
        for x in (-38,-21,0,21,38):
            a=q[(q[:,:,0].min(1)<=x)&(q[:,:,0].max(1)>=x)]
            # Solve for the three barycentric coordinates, rather than
            # reusing the edge-cross or raster index routines under test.
            matrices=np.concatenate([a[:,:,:2],np.ones((len(a),3,1))],2).transpose(0,2,1)
            ok=abs(np.linalg.det(matrices))>1.e-10
            w=np.linalg.inv(matrices[ok])@np.array([x,y,1.])
            inside=(w>=-1.e-8).all(1)
            require(np.any(inside),'Missing control ray')
            z=(w*a[ok,:,2]).sum(1)[inside].max()
            errors.append(abs(z-grid[65+y,65+x,2]))
    require(np.max(errors)<1.e-6,'Ray solver mismatch')
    return float(np.max(errors))


def condition(p,f,cfg):
    # Fit a nuisance depth plane to three independent support windows.
    # The face regions used for scoring are excluded entirely.
    x,y,z=np.moveaxis(raster(p,f,65),-1,0)
    valid=np.isfinite(z)&(((abs(x)<=27)&(y>=49)&(y<=57))|
                          ((abs(x)<=18)&(y>=-42)&(y<=-34))|
                          ((abs(x)<=9)&(y>=3)&(y<=13)))
    require(valid.sum()>700,'Insufficient support')
    coef=np.linalg.lstsq(np.stack([np.ones(valid.sum()),x[valid],y[valid]],1),z[valid],rcond=None)[0]
    out={}
    for name,(a,b,c,d) in cfg['regions_absx_y_inclusive'].items():
        region=(abs(x)>=a)&(abs(x)<=b)&(y>=c)&(y<=d)
        require(not np.any(region&valid),'Scoring against own support')
        out[name]=(z-coef[0]-coef[1]*x-coef[2]*y)[region]
    return out,coef.tolist()


def summary(rows,people):
    out={}
    for name in rows[KEYS[0]]:
        source=np.stack([rows[k][name] for k in people])
        actors=np.stack([rows[k][name] for k in KEYS])
        result,values,_=old.compare(source,actors)
        require(result['common']>=.90*result['requested'],'Sparse rays after normalization')
        out[name]={k:item['mae'] for k,item in zip(KEYS,values)}
    if 'plus45' in out:
        for name,a,b in [('yaw','plus45','minus45'),('front','front_pos','front_neg')]:
            out[name]={k:.5*(out[a][k]+out[b][k]) for k in KEYS}
    return out


def diagnostics(write=False):
    cfg=seal()
    src=ROOT/'Anthropometry.csv'
    require(digest(src)==PIN,'Changed SOFA table')
    tab={int(r['SubjectID']):[float(r['x1'])*10,float(r['x3'])*10]
         for r in csv.DictReader(StringIO(src.read_text())) if int(r['SubjectID']) in cfg['test']}
    original=read_json(ROOT/'results.json')
    panels={n:{} for n in ('head_only','common_tip','width160','crown160','common_plane','clip60')}
    details={}
    for key,p,f,meta,q in measured(cfg):
        if q is None:
            continue
        # Remove any body geometry (including limbs extending in front of the
        # face); retain the full depth behind the face and all measured rows.
        head=f[(p[f,1]>-90.).all(1)]
        mask=p[:,1]>-90.
        tip=p[mask][p[mask,2].argmax()]
        common=p-tip
        upper=common[common[:,1]>=50.]
        width=float(np.ptp(upper[:,0]))
        length=float(np.ptp(upper[:,2]))
        require(120<width<200 and 145<length<250,'Head-size sanity check')
        check=direct(p,head)
        panels['head_only'][key]=old.measure(p,head,cfg)
        require(all(np.allclose(q[n],a,equal_nan=True) for n,a in panels['head_only'][key].items()),
                'Unexpected body geometry in facial measurements')
        panels['common_tip'][key]=old.measure(common,head,cfg)
        panels['width160'][key]=old.measure(common*(160./width),head,cfg)
        # The 50 mm cut at the upper tip of the M1 ear confounds head
        # width. Keep that row and add a second, higher 65 mm cut.
        crown_width=float(np.ptp(common[common[:,1]>=65.,0]))
        panels['crown160'][key]=old.measure(common*(160./crown_width),head,cfg)
        panels['common_plane'][key],coef=condition(p,head,cfg)
        panels['clip60'][key]=old.measure(p,head,dict(cfg,depth_cutoff=-60))
        item=dict(upper_width_mm=width,upper_depth_mm=length,crown_width_mm=crown_width,anterior_tip_mm=tip.tolist(),
                  null_plane=coef,max_ray_gap_mm=check)
        if key not in KEYS:
            table=tab[int(key[2:])]
            item.update(x1_mm=table[0],x3_mm=table[1],width_ratio=width/table[0],depth_ratio=length/table[1])
        details[key]=item
    report={n:summary(rows,original['subjects']) for n,rows in panels.items()}
    for name,table in original['measures'].items():
        require(all(abs(t['mae']-report['head_only'][name][k])<1.e-8 for k,t in table['items'].items()
                    if k in KEYS),'Primary score mismatch')
    for k in ACTORS:
        for n,m in report.items():
            print(k,n,{name:[round(m[name][v+'/'+k],3) for v in VERSIONS[1:]]
                       for name in ('yaw','orbit','cheek','profile','chin') if name in m},flush=True)
    save(ROOT/'sensitivity.json',dict(code=digest(__file__),source=digest(ROOT/'results.json'),table=PIN,
                                    details=details,results=report),write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    diagnostics(cli.parse_args().write)
