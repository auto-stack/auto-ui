"""Paired HSRD development study on fixed V9 registrations and V15.2 optics.

Two previously seen neutral scans. These are local evaluation-only proxies.
The main fit disables both HSRD relief priors *before* using the five-fold
spatial masks; the production V15.5 starting shape is separately labeled.
"""
from argparse import ArgumentParser
from hashlib import sha256
import json
from pathlib import Path

import numpy as np
from scipy.ndimage import gaussian_filter

from bake import WORK
from face_v8_calibration import BOXES, raster, source
from face_v9_field import controls, sample, scan_mask, solve as fit_net, warp
from face_v9_inputs import mapped
from face_v9_measure import depth_scores
from face_v9_surface_review import record
from face_v10 import save
from face_v11_eye import socket
from face_v12_projection import mesh
from face_v15 import (BASE, CREDIT, PLAN, SPEC, anchors, detail, positions, rasterize,
                      report, safe, solve, split, weights)
from face_v15_appearance import CAMERA_SHA, render_controls, summarize
from face_v15_measure import load, packed
from face_v152 import bake as pigment
from face_v152_paired import FIELDS, FROZEN, models, landmarks
from face_v152_runtime import seal
from face_v153_lid import masks
from face_v155_base import PLAN as SOURCE, bake as transfer
from face_v155_lid import bake as eyelids
from mv_measure import digest, read_json
from nose_v5_mesh import parse, channel, repack
from face_v6_model import rotate
from surface import normals
from verify import require

PINS = dict(f1='f59161877a85af581bc98f749447ccb24b6c1a01a7dd1fe5a2942f3f55653ba9',
            m1='3377d422410cf49cddf3f5eb3cc0193a9102e360f22ecbd2fe00a112b416a8f4')
TARGET = '8db9ad2084ea491d046c082efd5347982eb38cef7f34dd14f164cc4f36f90c39'
DEPTH = 'b42ef17070fc90d05b34ce5488adc30ae090369b4aa6fed64047b2c038948364'
CONFIG = dict(half=23, pitch_mm=4., ridge=.035, bend=.29)
ROOT = WORK/'face-v15-6-lab'/'paired'
STAGES = ('v152','control','xyz')


def prior(work, k):
    """Remove direct HSRD relief from the V15.5 actor but keep the AST and eyelid fit."""
    prev = work/'face-v15-4-lab'/'actors'/k/'bare'/(k+'.glb')
    actor = work/'face-v15-5-lab'/'actors'/k/'bare'/(k+'.glb')
    require(digest(actor)==PINS[k] and digest(prev)==SOURCE[k]['bare'], 'Changed source')
    base, info = transfer(prev.read_bytes(),k,dict(SOURCE[k],scan=0.))
    require(info['scan_rms']==0., 'Direct source contribution')
    clean, _ = eyelids(base,k)
    return clean, actor.read_bytes()


def geometry(blob, rec):
    p,f = mesh(blob,rec['actor'])
    q = mapped(rec,p)
    doc,buf = parse(blob)
    attr = doc['meshes'][0]['primitives'][0]['attributes']
    eye,_ = masks(channel(doc,buf,attr['TEXCOORD_0']))
    groups=[eye&(sign*p[:,0]>0.) for sign in (-1.,1.)]
    centers=np.asarray([socket(q[mask])[0] for mask in groups])
    return q,f,groups,centers


def centers(inputs, recipe):
    _,_,_,eyes=inputs
    xy,z=controls(recipe['field'],BASE)
    rough=warp(eyes,eyes,xy,z,BASE)
    return detail(rough,rough,recipe['detail'])


def increments(grid, target, hidden, eyes):
    """Point-to-plane residual expressed as a coupled 3-D vector in the scan frame."""
    train = target.copy()
    train[hidden,2]=np.nan
    z = grid[...,2]
    valid=np.isfinite(z)
    # Differentiate only the current mesh. Never smooth source depth into held cells.
    smoothed=gaussian_filter(np.where(valid,z,0.),1.1)/np.maximum(
        gaussian_filter(valid.astype(float),1.1),1.e-5)
    dy,dx=np.gradient(smoothed)
    residual=train[...,2]-z
    use=scan_mask(train)&valid&(abs(residual)<7.)
    require(use.sum()>9200 and not np.any(use&hidden), 'Sparse training coverage')
    sites=grid[use]
    free,_=weights(sites,eyes)
    dirs=np.stack([-dx[use],-dy[use],np.ones(len(sites))],axis=1)
    # Least-norm tangent-plane correction for a projected depth residual.
    val = np.clip(residual[use],-2.,2.)[:,None] * dirs/(dirs*dirs).sum(1)[:,None]
    net=fit_net(sites[:,:2],val,free,CONFIG)
    return np.rint(np.clip(net,-1.2,1.2)*1000.).astype(int)


def move(p,eyes,ticks):
    n=CONFIG['half']*2+1
    data=np.asarray(ticks)
    require(data.shape==(n,n,3) and data.dtype.kind in 'iu'
            and data.min()>=-1200 and data.max()<=1200,'Invalid XYZ residual')
    free,_=weights(p,eyes)
    return p+free[:,None]*sample(p,data*.001,CONFIG['pitch_mm'])


def adjust(inputs,recipe,initial,scan,hidden):
    original,f,groups,_=inputs
    eye=centers(inputs,recipe)
    field=increments(rasterize(initial,f),scan,hidden,eye)
    for scale in (1.,.75,.5,.25,.125,0.):
        ticks=np.rint(scale*field).astype(int)
        result=move(initial,eye,ticks)
        if safe(report(original,result,f,groups)):
            break
    else:
        raise ValueError('No safe XYZ step')
    return dict(scale=scale,controls=ticks.tolist(),axes_peak_mm=abs(result-initial).max(0).tolist()),result


def quantized(inputs, mapped_vertices, rec):
    raw=positions(mapped_vertices,rec)
    original,f,groups,_=inputs
    from nose_views import CENTRES
    out=mapped(rec,1000.*(raw.astype(float)-CENTRES[rec['actor']]))
    stats=report(original,out,f,groups)
    require(safe(stats),'Unsafe GLB coordinates after rounding')
    return out,stats


def dressed(v152, dest, rec):
    """V15.2 material control, neutral pose only. Preserve UVs and every texture bit."""
    k=rec['actor']
    p,f=mesh(v152,k)
    pos=positions(dest,rec)
    target=mapped(rec,dest,inverse=True)
    doc,buf=parse(v152)
    attr=doc['meshes'][0]['primitives'][0]['attributes']
    original=channel(doc,buf,attr['POSITION'])
    old=channel(doc,buf,attr['NORMAL']).astype(float)
    _,ids,rev=np.unique(original,axis=0,return_index=True,return_inverse=True)
    rev=rev.ravel()
    before,after=[normals(v[ids],rev[f]) for v in (p,target)]
    n=rotate(before[rev],after[rev],old)
    doc['asset']['copyright'] += ' V15.6 local neutral study. Same V15.2 material. '+CREDIT
    blob=repack(doc,buf,{attr['POSITION']:pos,attr['NORMAL']:n.astype('<f4')})
    observed,faces=mesh(blob,k)
    require(np.array_equal(faces,f) and np.max(abs(mapped(rec,observed)-dest))<.0002,
            'Unexpected proxy deformation')
    return blob


def solve_stage(work,pose,write=False):
    rec,scan,_,_=load(work,pose)
    k=rec['actor']
    _,rig,audit,raw,tri=source(work/'nose-calibration',pose)
    require(np.array_equal(scan,raster(raw,tri,100),equal_nan=True)
            and set(rig['fit_cameras'])==set(rec['training'])
            and not set(rec['training'])&set(rig['test_cameras']), 'Invalid registration')
    clean,exposed=prior(work,k)
    data=geometry(clean,rec)
    q,f,groups,eye=data
    actual=geometry(exposed,rec)
    require(np.array_equal(actual[1],f),'Incompatible heads')
    points=anchors(work,rec,q)
    exposed_points=anchors(work,rec,actual[0])
    folds=[]
    cross={name:scan.copy() for name in ('control','xyz')}
    seen=np.zeros(scan.shape[:2],int)
    reference=rasterize(q,f)
    for fold in range(BASE['scan_split']['modulus']):
        hidden=split(scan,fold)
        control,_,initial=solve(data,points,rec,scan,fold)
        correction,moved=adjust(data,control,initial,scan,hidden)
        one,checks=quantized(data,initial,rec)
        final,stats=quantized(data,moved,rec)
        grids=dict(scan=scan,start=reference,control=rasterize(one,f),xyz=rasterize(final,f))
        seen+=hidden
        for name,field in cross.items():
            field[hidden]=grids[name][hidden]
        model=dict(version='15.6',source=sha256(clean).hexdigest(),net=CONFIG,base=control,xyz=correction)
        if fold==BASE['scan_split']['fold']:
            poisoned=scan.copy()
            poisoned[hidden,2]=12345.
            other,_,test=solve(data,points,rec,poisoned,fold)
            require(other==control and adjust(data,other,test,poisoned,hidden)[0]==correction,
                    'Held observations reached fitting')
            # Quantify the exposure in the unmodified actor separately. It is not a holdout.
            contaminated,_,moved_dirty=solve(actual,exposed_points,rec,scan,fold)
            _,dirty=adjust(actual,contaminated,moved_dirty,scan,hidden)
            grids['exposed']=rasterize(quantized(actual,dirty,rec)[0],f)
            record(ROOT/pose/'identity.at',packed(model),write)
        depth={key:v['holdout'] for key,v in depth_scores(grids,hidden).items()}
        folds.append(dict(fold=fold,scale=correction['scale'],before=checks,after=stats,depth=depth,
                          axes_peak_mm=correction['axes_peak_mm'],sha256=sha256(packed(model)).hexdigest()))
        print(k,fold,correction['scale'],[round(depth['total'][key]['mean'],4)
              for key in ('control','xyz')],flush=True)
    require((seen==1).all(),'Overlapping holdout')
    pooled={key:v['all'] for key,v in depth_scores(dict(scan=scan,**cross),split(scan,2)).items()}
    require(pooled['total']['shared']==7842 and folds[2]['depth']['total']['shared']==1498,
            'Incomplete held surface')
    return dict(k=k,cameras=audit['qualified_holdout_cameras'],train=rig['fit_cameras'],folds=folds,
                pooled=pooled,poisoned_fold=2,production_source=PINS[k],source=sha256(clean).hexdigest())


def solve_all(work,write):
    history=read_json(work/'face-v15-lab/depth.json')
    require(history['config_sha256']==digest(SPEC) and digest(work/'face-v15-lab/depth.json')==DEPTH,
            'Unregistered historical fit')
    cases={pose:solve_stage(work,pose,write) for pose in PLAN['cases']}
    for pose,row in cases.items():
        prev=history['cases'][pose]
        row['previous']=dict(pooled=prev['pooled'],paired=prev['paired']['depth'])
    save(ROOT/'depth.json',dict(cases=cases,credit=CREDIT,previous=DEPTH),write)


def replay_models(work,pose,case,old):
    recipe=read_json(ROOT/pose/'identity.at')
    base=recipe['base']
    require(recipe['version']=='15.6' and recipe['net']==CONFIG and base['pose']==pose and
            recipe['source']==case['source'] and digest(ROOT/pose/'identity.at')==case['folds'][2]['sha256']
            and base['fold']==2 and base['config']==digest(SPEC), 'Wrong neutral controls')
    k=case['k']
    seed,_=prior(work,k)
    require(sha256(seed).hexdigest()==recipe['source'], 'Different V15.5 starting head')
    inputs=geometry(seed,base)
    q,f,_,eyes=inputs
    xy,z=controls(base['field'],BASE)
    initial=detail(warp(q,eyes,xy,z,BASE),warp(eyes,eyes,xy,z,BASE),base['detail'])
    corrected=move(initial,centers(inputs,base),recipe['xyz']['controls'])
    previous=models(work,pose,old,pigment)[0]['v152']
    versions={'v152':previous}
    for name,points,stage in [('control',initial,'before'),('xyz',corrected,'after')]:
        replay,stats=quantized(inputs,points,base)
        require(stats==case['folds'][2][stage],'Inconsistent model replay')
        versions[name]=dressed(previous,points,base)
        xyz,tri=mesh(versions[name],k)
        doc, buf = parse(versions[name])
        pos = doc['meshes'][0]['primitives'][0]['attributes']['POSITION']
        require(np.array_equal(tri,f) and np.array_equal(channel(doc,buf,pos),positions(points,base))
                and np.max(abs(mapped(base,xyz)-replay)) < 1.e-9,
                'Dressed mesh drift')
    return versions


def photo_scores(rows):
    require(rows,'Empty comparison')
    good=[r for r in rows if all(r['detector'][s]['ok'] for s in STAGES)]
    regions={s:{region:{key:float(np.mean([r['appearance'][s][region][key] for r in rows]))
                        for key in ('mae','bias','zncc')} for region in BOXES} for s in STAGES}
    det={s:{key:float(np.mean([r['detector'][s][key] for r in good])) if good else None
            for key in ('mean_pp','iris_pp')} for s in STAGES}
    return dict(frames=len(rows),paired_detections=len(good),regions=regions,
                detector=det,means=summarize(rows))


def capture_all(work,write=False,replay=False):
    exe=seal(work)
    frozen=work/'face-v15-lab/cameras.json'
    source_photos=work/'face-v10-lab/camera/report.json'
    previous=work/'face-v15-2-lab/paired/report.json'
    require(digest(frozen)==FROZEN and digest(source_photos)==CAMERA_SHA and
            digest(previous)==TARGET, 'Changed camera reference')
    history=read_json(previous)
    require(digest(exe)==history['renderer_sha256'], 'Changed renderer')
    cases=read_json(ROOT/'depth.json')['cases']
    photos=read_json(source_photos)['views']
    frames=[]
    for pose,case in cases.items():
        proxies=replay_models(work,pose,case,read_json(frozen))
        rows=render_controls(work,exe,pose,proxies,ROOT,write,replay,renderer_sha=digest(exe))
        require([r['key'] for r in rows]==case['cameras'],'Different camera set')
        for row in rows:
            key=row['key']
            reference,=[r for r in history['views'] if r['pose']==pose and r['key']==key]
            prior,=[r for r in photos if r['pose']==pose and r['key']==key]
            paths={name:ROOT/pose/name/(key+'.png') for name in STAGES}
            require(all(row[n]==reference[n]==prior[n] for n in FIELDS)
                    and row['stages']['v152']==reference['stages']['v152']
                    and row['appearance']['v152']==reference['appearance']['v152'],
                    'Changed V15.2 photo or render')
            for field in ('scene_sha256','adapter','backend','ssaa','faces','vertices','targets'):
                require(len({s[field] for s in row['stages'].values()})==1,'Changed '+field)
            row['detector']=landmarks(work,row,prior['photo'],paths)
            row['means']=summarize([row])
        frames.extend(rows)
    require(len(frames)==6,'Incomplete views')
    result=dict(version='15.6',credit=CREDIT,renderer=digest(exe),old=TARGET,
                depth_sha256=digest(ROOT/'depth.json'),cases=cases,views=frames,stages=STAGES,
                frames=len(frames)*len(STAGES),overall=photo_scores(frames),
                by_pose={pose:photo_scores([r for r in frames if r['pose']==pose]) for pose in cases},
                protocol='Known neutral HSRD subjects. Fixed V9 registration, optics and material from '
                'V15.2. All stages use the previously qualified cameras and studio. Photo light not '
                'calibrated. V15.5 with HSRD relief disabled uses historical coefficients, anchors and '
                'eyelids. Held data protect the fit only. Original V15.5 prior sees both subjects. '
                'Five independently solved block folds pooled by ray. Camera proxies use fold 2 only. '
                'Neutral static measurements, no permission to infer animation accuracy.')
    save(ROOT/'report.json',result,write)
    print(result['overall']['means'],result['overall']['detector'],flush=True)
    return result


def page(result):
    labels=dict(eye='眼周',nose='鼻部',mouth='口唇',cheek='面颊',chin='下巴',forehead='前额')
    keys=('pose','key','url','origin','window','start','end','image_size','appearance','detector','means')
    summary=dict(cases={name:dict(previous=case['previous'],pooled=case['pooled'])
                        for name,case in result['cases'].items()},labels=labels,
                 views=[{name:r[name] for name in keys} for r in result['views']],
                 stages=STAGES,overall=result['overall'],by_pose=result['by_pose'])
    body=json.dumps(summary,ensure_ascii=False,allow_nan=False,sort_keys=True,separators=(',',':'))
    template=Path(__file__).with_suffix('.html').read_text(encoding='utf8')
    return template.replace('@@DATA@@',body.replace('<',r'\u003c')).encode('utf8')


def run(write=False,replay=False):
    require(not (write and replay),'Use one action')
    solve_all(WORK,write)
    result=capture_all(WORK,write,replay)
    record(ROOT/'index.html',page(result),write)
    return result


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    mode=cli.add_mutually_exclusive_group()
    mode.add_argument('--write',action='store_true')
    mode.add_argument('--replay',action='store_true')
    run(**vars(cli.parse_args()))
