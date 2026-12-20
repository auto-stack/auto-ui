"""Multiface synchronized RGB, tracked OBJ and native KRT on AGE's frozen renderer.

Isolated non-commercial method evaluation. Never load these assets into a
character recipe, distribute them or infer population or identity labels.
"""
from argparse import ArgumentParser
from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory

import numpy as np
from PIL import Image
from scipy.sparse import csr_matrix, diags
from scipy.sparse.linalg import spsolve
from scipy.spatial import cKDTree

from bake import WORK, call, atom
from face_v6_scan_preview import emit_static
from face_v6_stats import rigid
from face_v9_camera import observer
from face_v9_surface_review import record
from face_v10 import save
from face_v152_runtime import seal
from mv_measure import digest, read_json
from surface import normals
from verify import require

ROOT=WORK/'face-v15-8-lab/paired'
HERE=Path(__file__)
SPEC=HERE.with_suffix('.at')
STUDIO=WORK/'face-v8-review/before'
S=1024
VIEWPORT=1940.
CAMS=('400029','400019','400026')
BASIS='E003'
STAGES=('rigid','driven','measured')
CREDIT='C. Wuu et al., Multiface: A Dataset for Neural Face Rendering, Reality Labs Research (2022)'
URL='https://github.com/facebookresearch/multiface'
LICENSE='https://creativecommons.org/licenses/by-nc/4.0/'
GROUPS={'eye':['eye_outer_l','eye_inner_l','eye_inner_r','eye_outer_r'],
        'lip':['mouth_l','mouth_r','lip_top','lip_bottom'],
        'nose':['nose_root','nose_tip','ala_l','ala_r','nose_base'],
        'chin':['chin']}


def parse_krt(raw):
    cameras={}
    for block in raw.decode('ascii').strip().split('\n\n'):
        rows=block.strip().splitlines()
        require(len(rows)==8 and rows[0] not in cameras,'KRT layout')
        k=np.array([r.split() for r in rows[1:4]],float)
        distortion=np.array(rows[4].split(),float)
        t=np.array([r.split() for r in rows[5:]],float)
        require(k.shape==(3,3) and t.shape==(3,4) and np.isfinite(t).all()
                and np.isfinite(k).all() and np.allclose(k[2],[0,0,1])
                and np.allclose(t[:,:3].T@t[:,:3],np.eye(3),atol=1.e-5)
                and np.linalg.det(t[:,:3])>.999 and not distortion.any()
                and k[0,0]>0. and k[1,1]>0. and k[0,1]==k[1,0]==0.,'Unsupported projection')
        cameras[rows[0]]=(k,t)
    return cameras


def vertices(raw):
    lines=raw.splitlines()
    p=np.asarray([r.split()[1:] for r in lines if r.startswith(b'v ')],float)
    f=np.asarray([[int(s.split(b'/')[0])-1 for s in r.split()[1:]]
                  for r in lines if r.startswith(b'f ')],dtype='<i4')
    require(p.shape==(7306,3) and f.shape==(10936,3) and np.isfinite(p).all()
            and f.min()>=0 and f.max()<len(p),'Topology drift')
    used,idx=np.unique(f.ravel(),return_inverse=True)
    return p[used],idx.reshape(f.shape),used


def unpack(spec,tag):
    # Cross-check each TAR member name with the expression, camera and exact frame.
    row=spec['records'][tag]
    frame=row['frame']
    expr=row['expression']
    require(tag==expr[:4] and len(frame)==6 and frame.isdigit()
            and set(row['photos'])==set(CAMS),'Inconsistent expression request')
    for cam in CAMS:
        im=row['photos'][cam]
        require(im['member']==spec['take']+'/images/'+expr+'/'+cam+'/'+frame+'.png'
                and im['archive']=='images--'+expr+'_cam'+cam+'.tar','Mismatched RGB frame')
    mesh=row['surface']
    require(mesh['member']==spec['take']+'/tracked_mesh/'+expr+'/'+frame+'.obj'
            and mesh['archive']=='tracked_mesh--'+expr+'.tar','Mismatched mesh frame')
    return row


def source(spec):
    def read(asset):
        dest=ROOT/'source'/asset['name']
        require(dest.parent==ROOT/'source' and digest(dest)==asset['sha256']
                and dest.stat().st_size==asset['bytes'],'Changed source member')
        return dest
    cameras=parse_krt(read(spec['krt']).read_bytes())
    records=read(spec['list']).read_text(encoding='ascii').splitlines()
    inputs={}
    for tag in spec['records']:
        row=unpack(spec,tag)
        require(row['expression']+' '+row['frame'] in records,'Unknown timestamp')
        photos={c:read(entry) for c,entry in row['photos'].items()}
        for pic in photos.values():
            with Image.open(pic) as img:
                require(img.size==(1334,2048) and img.format=='PNG','Wrong frame size')
                img.verify()
        p,f,used=vertices(read(row['surface']).read_bytes())
        if inputs:
            require(np.array_equal(tri,f) and np.array_equal(ids,used),'Mesh registration mismatch')
        else:
            tri,ids=f,used
        inputs[tag]=(p,photos)
    return inputs,tri,cameras


def sample_indices(points,eligible,count):
    """Farthest point sampling on the baseline only, never on the posed scan."""
    choices=np.flatnonzero(eligible)
    require(len(choices)>count>0,'Insufficient controls')
    d=np.full(len(points),np.inf)
    first=choices[np.argmin(points[choices,2])]
    ids=[first]
    for _ in range(1,count):
        d=np.minimum(d,np.sum((points-points[ids[-1]])**2,axis=1))
        ids.append(choices[np.argmax(d[choices])])
    return np.array(ids)


def fit(base,tri,ids,controls,stable):
    """Only measured controls and a rigid anchor subset enter this solve."""
    r,t=rigid(base[stable[0]],stable[1])
    reference=base@r+t
    e=np.unique(np.sort(np.vstack([tri[:,[i,(i+1)%3]] for i in range(3)]),axis=1),axis=0)
    d=np.linalg.norm(base[e[:,1]]-base[e[:,0]],axis=1)
    w=1./np.maximum(d,.8)
    a=csr_matrix((w,e.T),shape=(len(base),len(base)))
    a=a+a.T
    lap=diags(1./np.asarray(a.sum(1)).ravel())@a-diags(np.ones(len(base)))
    strength=np.full(len(base),.00005)
    strength[ids]=16.
    rhs=np.zeros_like(base)
    rhs[ids]=16.*(controls-reference[ids])
    correction=spsolve((lap.T@lap+diags(strength)).tocsc(),rhs)
    require(np.isfinite(correction).all(),'Nonfinite expression')
    return reference,reference+correction


def setup(p):
    # Coordinates are native object-space millimetres in a calibrated camera.
    origin=p[p[:,2].argmin()]
    x,y,z=(p-origin).T
    roi=(abs(x)<65)&(y>-65)&(y<94)&(z<65)
    stable=np.flatnonzero((y< -59)&(y>-100)&(abs(x)<63)&(z<80))
    roi[stable]=False
    ids=sample_indices(p,roi,112)
    held=roi&(cKDTree(p[ids]).query(p)[0]>3.)
    masks=dict(face=held,eye=held&(y>=-38)&(y< -5),mouth=held&(abs(x)<38)&(y>17)&(y<60),
               chin=held&(abs(x)<37)&(y>=60)&(y<92))
    require(len(stable)>20 and min(m.sum() for m in masks.values())>=15,'Missing anatomical coverage')
    return ids,stable,masks


def project(cam,p):
    k,rt=cam
    q=p@rt[:,:3].T+rt[:,3]
    require(np.all(q[:,2]>0),'Point behind camera')
    xyz=q@k.T
    return xyz[:,:2]/xyz[:,2:],q


def world(cam,p):
    # Mapping into centred AGE pinhole coordinates. Correct the <0.1%
    # difference in focal axes by applying fx/fy in view-space X.
    k,rt=cam
    _,q=project(cam,p)
    return q*np.array([k[0,0]/k[1,1],-1.,-1.])*.001


def scene(cam):
    fov=float(np.degrees(2*np.arctan(VIEWPORT*.5/cam[0][1,1])))
    shot=dict(name='shot',eye=[0.,1.575,1.1],target=[0.,1.575,0.],fov=fov,time=0.,subjects=['face'])
    return dict(version=1,width=S,height=S,environment=read_json(STUDIO/'m1.json')['environment'],
                entities=[dict(id='studio',asset=dict(source='stage.age3d.at')),
                          dict(id='face',asset=dict(source='face.glb'),position=shot['eye'])],shots=[shot])


def capture(exe,p,f,cam,dest,write,replay):
    info=dest.with_suffix('.json')
    if not write and not replay:
        meta=read_json(info)
        require(digest(dest)==meta['png'] and meta['renderer']==digest(exe),'Changed AGE frame')
        return meta

    if write:
        dest.parent.mkdir(exist_ok=True,parents=True)
    with TemporaryDirectory(dir=dest.parent) as tmp:
        root=Path(tmp)
        xyz=world(cam,p)
        # Retain the original three-dimensional triangles and camera depth.
        metadata=dict(id='face',title='Multiface expression study',credit=CREDIT,
                      source=URL,license='CC BY-NC 4.0, isolated noncommercial evaluation',license_url=LICENSE)
        emit_static(root/'face.glb',xyz.astype('<f4'),normals(xyz,f).astype('<f4'),f.astype('<u4'),metadata)
        (root/'stage.age3d.at').write_bytes((STUDIO/'stage.age3d.at').read_bytes())
        atom(exe,root,'frame',scene(cam))
        report=call(exe,root,'check','frame.age3d.at',root/'frames','--ssaa',2)
        shot,=report['shots']
        require(report['passed'] and report['size']==[S,S] and report['ssaa']==2 and
                shot['subjects']['face']>0 and not shot['inspection']['failures'],'Failed AGE frame')
        img=root/'frames'/shot['file']
        record(dest,img.read_bytes(),write)
        meta=dict(png=digest(img),renderer=digest(exe),model=digest(root/'face.glb'),
                  scene=digest(root/'frame.age3d.at'),adapter=report['adapter'],backend=report['backend'])
        save(info,meta,write)
        return meta


def observed(photo):
    # Pad missing columns for the observer only. RGB and all AGE frames
    # remain untouched. Convert every measurement back to KRT coordinates.
    with Image.open(photo) as im:
        sample=np.asarray(im.convert('RGB'))
    d=observer(np.pad(sample,((0,0),(357,357),(0,0)),mode='constant'))
    if not d['ok']:
        return d
    d['points']={n:[x-357.,y] for n,(x,y) in d['points'].items()}
    return d


def attach(p,f,cam,markers):
    """Lock a point observed in the closed baseline to a frontmost face triangle."""
    xy,xyz=project(cam,p)
    a,b,c=xy[f].transpose(1,0,2)
    u,v=b-a,c-a
    cross=lambda i,j:i[:,0]*j[:,1]-i[:,1]*j[:,0]
    det=cross(u,v)
    nonzero=abs(det)>1.e-9
    det[~nonzero]=1.
    out={}
    for name in [n for names in GROUPS.values() for n in names]:
        xy=markers[name]-a
        s,t=cross(xy,v)/det,cross(u,xy)/det
        valid=np.flatnonzero(nonzero&(s>=0)&(t>=0)&(s+t<=1))
        require(len(valid)>0,'No baseline surface behind '+name)
        w=np.column_stack([1.-s-t,s,t])[valid]/xyz[f[valid],2]
        pick=w.sum(axis=1).argmax()
        out[name]=f[valid[pick]],w[pick]/w[pick].sum()
    return out


def score(p,cam,points,markers):
    if not markers['ok']:return None
    errors={}
    for n,(tri,w) in points.items():
        hit,_=project(cam,np.array([w@p[tri]]))
        errors[n]=float(np.linalg.norm(hit[0]-markers['points'][n])*100./markers['width_px'])
    return dict(total=float(np.mean(list(errors.values()))),**{
        n:float(np.mean([errors[x] for x in names])) for n,names in GROUPS.items()})


def mean(values):
    return {n:float(np.mean([v[n] for v in values])) for n in values[0]}


def study(write=False,replay=False):
    spec=read_json(SPEC)
    inputs,tri,cams=source(spec)
    base,basephotos=inputs[BASIS]
    ids,stable,masks=setup(base)
    ref=observed(basephotos[CAMS[0]])
    require(ref['ok'],'Missing baseline')
    points=attach(base,tri,cams[CAMS[0]],ref['points'])
    cases={}
    exe=seal(WORK)
    for tag,(q,photos) in inputs.items():
        old,new=fit(base,tri,ids,q[ids],(stable,q[stable]))
        # The held vertices of the target cannot alter the inferred field.
        corrupt=q.copy()
        corrupt[masks['face']]=np.nan
        a,b=fit(base,tri,ids,corrupt[ids],(stable,corrupt[stable]))
        require(np.array_equal(old,a) and np.array_equal(new,b),'Holdout leakage')
        variants=dict(rigid=old,driven=new,measured=q)
        geo={stage:{n:float(np.linalg.norm((x-q)[m],axis=1).mean()) for n,m in masks.items()}
             for stage,x in variants.items()}
        rows={}
        for k in CAMS:
            data=observed(photos[k])
            frames={}
            for name,x in variants.items():
                pic=ROOT/tag/k/(name+'.png')
                frames[name]=capture(exe,x,tri,cams[k],pic,write,replay)
                require(frames[name] and frames[name]['png']==digest(pic),'Missing AGE frame receipt')
            intrinsic=cams[k][0]
            rows[k]=dict(photo=photos[k].name,sha256=digest(photos[k]),frames=frames,
                         principal=intrinsic[:2,2].tolist(),observed=data['ok'],reason=data['reason'],
                         points={n:score(x,cams[k],points,data) for n,x in variants.items()})
            if data['ok']:
                p=data['points']
                rows[k].update(mouth_pct=100.*float(np.linalg.norm(np.subtract(p['lip_lower'],p['lip_upper'])))/data['width_px'],
                               eye_pct=data['features']['eye_open']*100.,width_pct=data['features']['mouth_width']*100.)
        cases[tag]=dict(views=rows,geometry=geo,frame=spec['records'][tag]['frame'],
                        surface=digest(ROOT/'source'/spec['records'][tag]['surface']['name']))
        print(tag,geo['rigid']['face'],geo['driven']['face'],sum(r['observed'] for r in rows.values()),flush=True)
    require(len(cases)==5,'Incomplete expression set')
    rows=[view for tag,case in cases.items() if tag!=BASIS for view in case['views'].values() if view['observed']]
    offaxis=[view for tag,case in cases.items() if tag!=BASIS for key,view in case['views'].items()
             if key!=CAMS[0] and view['observed']]
    require(len(rows)>=8 and len(offaxis)>=4,'Insufficient photo measurements')
    overall={n:dict(surface=mean([v['geometry'][n] for tag,v in cases.items() if tag!=BASIS]),
                    photo=mean([row['points'][n] for row in rows]),
                    oblique=mean([row['points'][n] for row in offaxis])) for n in STAGES}
    report=dict(version='15.8',actor=spec['take'],license=LICENSE,credit=CREDIT,source=URL,
                spec=digest(SPEC),cases=cases,overall=overall,renderer=digest(exe),
                cameras=list(CAMS),window=VIEWPORT,frames=45,photos=15,detected=len(rows),
                obliques=len(offaxis),controls=len(ids),stable=len(stable),
                held={n:int(m.sum()) for n,m in masks.items()},baseline=BASIS,triangles=len(tri),points=len(base),
                protocol='Same subject, synchronized within each selected frame. Five distinct clips. '
                         'First archive member in center camera, exact frame key in two side views. '
                         'Input is the tracked surface, not a raw laser scan. No game model fitting. '
                         'Only measured controls and rigid anchor vertices enter fit. 3 mm exclusion. '
                         'Observations on RGB as a secondary diagnostic. The tracked surfaces '
                         'originate from the same camera rig. No independent camera or identity claim.')
    save(ROOT/'report.json',report,write)
    return report


def publish(report,write):
    payload=json.dumps(report,sort_keys=True,allow_nan=False,separators=(',',':')).replace('<',r'\u003c')
    template=HERE.with_suffix('.html').read_text(encoding='utf8')
    record(ROOT/'index.html',template.replace('@@DATA@@',payload).encode(),write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    a=cli.add_mutually_exclusive_group()
    a.add_argument('--write',action='store_true')
    a.add_argument('--replay',action='store_true')
    args=cli.parse_args()
    publish(study(**vars(args)),args.write)
