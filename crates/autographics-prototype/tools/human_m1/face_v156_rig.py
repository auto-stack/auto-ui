"""Three-dimensional statistical cage and transport of AGE morph endpoints, in mm."""
from hashlib import sha256
from pathlib import Path

import numpy as np
from scipy.interpolate import RBFInterpolator
from scipy.ndimage import gaussian_filter, map_coordinates, spline_filter
from scipy.spatial import cKDTree

from face_v6_finish import area_vector
from face_v6_model import rotate, surface_component
from face_v8_topology import geometric
from face_v10_motion import marks
from face_v12_projection import mesh
from face_v153_lid import masks, socket
from face_v155_basis import load as geometry, reconstruct, ANCHORS, KEYS, BASE
from face_v156_motion import PLAN, OLD, BANK, DRIVERS, load as motion, predict
from mv_measure import digest,read_json
from nose_v5_mesh import parse,channel,repack
from surface import normalize,normals,smooth
from verify import require

SPEC=Path(__file__).with_suffix('.at')
SETUP=read_json(SPEC)
LIMIT=dict(guides=.65,surface=.65,band=1.,jaw=1.,orbit=1.,cheek=1.,smile=.35)
PITCH=3.
START=np.array([-78.,-90.,-78.])
NODES=(53,55,35)


def check(cfg):
    require(set(cfg)==set(LIMIT)|{'lock'} and type(cfg['lock']) is bool and all(type(cfg[n]) in (float,int) and 0.<=cfg[n]<=v
            for n,v in LIMIT.items()),'Outside cage limits')


def blurred(data,sigma):
    return gaussian_filter(data.reshape(*NODES,3),(sigma,sigma,sigma,0),mode='nearest').reshape(-1,3)


def kernel(grid):
    return [spline_filter(slot,order=3,mode='nearest') for slot in grid.reshape(*NODES,3).transpose(3,0,1,2)]


def sample(volume,q):
    coords=(q-START).T/PITCH
    return np.column_stack([map_coordinates(axis,coords,order=3,mode='nearest',prefilter=False)
                            for axis in volume])


def cage(source, target, faces, action):
    """Extend a vector field through subcutaneous volume, preserving both sides of a thin wall."""
    grid=np.indices(NODES).reshape(3,-1).T*PITCH+START
    # Landmark guidance lives in XYZ, never just a screen-space chart.
    key=source[[marks()[n] for n in KEYS]]
    disp=target[ANCHORS]-key
    fn=RBFInterpolator(key,disp,kernel='thin_plate_spline',smoothing=39.)
    slope=fn(grid)
    guide=5.*np.tanh((slope-fn(key[:1]))/5.)
    warped=grid+guide
    # Estimate signed normal corrections on the actual surface. Pull each
    # control node toward its neighbour planes, damp unreliable far nodes.
    tree=cKDTree(target)
    dist,near=tree.query(warped,k=12)
    weight=1./(dist**2+1.)
    weight/=weight.sum(1,keepdims=True)
    n=normals(target,faces)
    dn=normalize(np.einsum('ij,ijk->ik',weight,n[near]))
    pos=np.einsum('ij,ijk->ik',weight,target[near])
    signed=np.einsum('ij,ij->i',pos-warped,dn)
    correction=dn*(5.*np.tanh(signed/5.)*smooth(23.,5.,dist[:,0]))[:,None]
    field=blurred(correction,1.05)
    low=blurred(field,2.9)
    # Affine motion transport is imposed by composing each original endpoint
    # with this smooth warp. The donor-driven AU12 field adds a bounded residual.
    smile=blurred(np.einsum('ij,ijk->ik',weight,action[near]),1.48)
    return grid,guide,low,field-low,smile


def weights(grid,centers,cfg):
    x,y,z=grid.T
    u=abs(x)
    w=smooth(68.,46.,u)*smooth(-76.,-48.,y)*smooth(53.,29.,y)*smooth(-67.,-34.,z)
    # A shared region around the mouth moves upper and lower lips together.
    jaw=smooth(-26.,-48.,y)
    cheek=smooth(17.,31.,u)*smooth(59.,45.,u)*smooth(-46.,-25.,y)*smooth(20.,3.,y)
    orbital=smooth(3.,20.,y)
    w*=1.-(1.-cfg['jaw'])*jaw
    w*=1.-(1.-cfg['cheek'])*cheek
    w*=1.-(1.-cfg['orbit'])*orbital
    # Force zero through the brows and the upper cranium. Eye and tooth
    # inserts are excluded again when sampling the skin.
    for c in centers:
        dx,dy,dz=(grid-c).T
        w*=1.-smooth(26.,17.,abs(dx))*smooth(19.,9.,abs(dy))
    if cfg.get('lock',False):
        # Stay inside the skin of the inherited silhouette. Leave a broad
        # lateral transition to the ear and preserve vermilion closure.
        edge=smooth(46.,22.,u)*smooth(-48.,-25.,z)
        midline=smooth(1.,14.,u)
        oral=1.-.82*smooth(-14.,-29.,y)*(1.-midline)
        inset=smooth(15.,28.,u)*smooth(-47.,-25.,y)*smooth(17.,4.,y)
        w*=edge*oral*(1.-.65*inset)*(1.-.73*smooth(-26.,-45.,y))
    return w


def prepare(blob,k,coefficients=None):
    require(k in ('f1','m1') and sha256(blob).hexdigest()==PLAN[k]['bare'] and
            digest(BASE/'local.npz')==PLAN['basis'],'Changed rig source')
    file=OLD/'actors'/k/'identity.at'
    require(digest(file)==PLAN[k]['recipe'],'Unknown identity')
    coeff=read_json(file)['controls']['coefficients'] if coefficients is None else coefficients
    p,f=mesh(blob,k)
    pivot=p[marks()['tip']].copy()
    p-=pivot
    skin,unique,weld=surface_component(p,f,520)
    doc,buf=parse(blob)
    pr=doc['meshes'][0]['primitives'][0]
    attr=pr['attributes']
    eye,_=masks(channel(doc,buf,attr['TEXCOORD_0']))
    centers=np.stack([socket(p[eye&(p[:,0]*s>0)])[0] for s in (-1,1)])
    require(len(pr['targets'])==13 and doc['meshes'][0]['extras']['targetNames'][1]=='expression_01',
            'Unexpected morph layout')
    smile=channel(doc,buf,pr['targets'][1]['POSITION']).astype(float)*1000.
    controls=smile[[marks()[n] for n in DRIVERS]]
    _,au12,gain=predict(motion(),controls)
    m=geometry()
    shape=reconstruct(m['mean'],m['modes'],coeff)
    fields=cage(p,shape,m['faces'],au12)
    info=dict(coefficients=coeff,drivers=controls.tolist(),intensity=gain,identity=PLAN['basis'],
              motion=digest(BANK/'au12.npz'),parent=PLAN[k]['bare'])
    return dict(doc=doc,buf=buf,pr=pr,p=p,f=f,skin=skin,unique=unique,weld=weld,centers=centers,
                fields=fields,info=info,smile=smile,pivot=pivot)


def field(data,cfg):
    check(cfg)
    grid,guide,low,band,smile=data['fields']
    force=guide*cfg['guides']+low*cfg['surface']+band*cfg['band']
    # Stabilize the nasal origin rather than renormalizing the actor camera.
    w=weights(grid,data['centers'],cfg)
    extent=2.9
    nodes=blurred(w[:,None]*extent*np.tanh(force/extent),.80)
    return kernel(nodes)


def shift(volume,p,skin,centers):
    # A common smooth function moves all points at the same location,
    # including UV split vertices. Exclude socket insertions at all poses.
    out=np.zeros_like(p)
    ids=np.flatnonzero(skin & (abs(p[:,0])<74.) & (p[:,1]>-85.) & (p[:,1]<59.) & (p[:,2]>-76.))
    q=p[ids]
    mask=smooth(0.,12.,np.linalg.norm(q,axis=1))
    mask*=smooth(72.,63.,abs(q[:,0]))*smooth(-81.,-69.,q[:,1])*smooth(56.,39.,q[:,1])*smooth(-72.,-55.,q[:,2])
    for c in centers:
        dx,dy,dz=(q-c).T
        mask*=1.-smooth(21.,15.,abs(dx))*smooth(14.,7.,abs(dy))
    out[ids]=mask[:,None]*sample(volume,q)
    return out


def expression(data,cfg):
    p=data['p']
    # Use a C2-continuous volume for the measured displacement difference.
    # Avoid subtracting a separate offset per vertex across lip contact.
    grid,_,_,_,action=data['fields']
    valid=data['skin'] & (abs(p[:,0])<72.) & (p[:,1]>-87.) & (p[:,1]<60.) & (p[:,2]>-70.)
    dist,ids=cKDTree(p[valid]).query(grid,k=12)
    w=1./(dist**2+3.)
    w/=w.sum(1,keepdims=True)
    old=blurred(np.einsum('ij,ijk->ik',w,data['smile'][valid][ids]),1.48)
    x,y,z=grid.T
    ww=smooth(-68.,-42.,y)*smooth(25.,6.,y)*smooth(-56.,-26.,z)*smooth(61.,42.,abs(x))
    nodes=ww[:,None]*cfg['smile']*3.*np.tanh((action-old)/3.)
    return shift(kernel(nodes),p,data['skin'],data['centers'])

def bake(blob,k,config=None,coefficients=None):
    cfg=SETUP[k] if config is None else config
    data=prepare(blob,k,coefficients)
    doc,buf,pr=data['doc'],data['buf'],data['pr']
    p,f=data['p'],data['f']
    skin,centers=data['skin'],data['centers']
    unique,weld=data['unique'],data['weld']
    volume=field(data,cfg)
    offset=shift(volume,p,skin,centers)
    extra=expression(data,cfg)
    require(np.isfinite(offset).all() and not offset[~skin].any() and
            np.linalg.norm(offset[marks()['tip']])==0.,'Moved protected geometry')
    attr=pr['attributes']
    def read(idx):
        return channel(doc,buf,idx).astype(float)
    pos=read(attr['POSITION'])
    newpos=(pos+offset*.001).astype('<f4')
    actual=(newpos-pos)*1000.
    rows=[]
    def shade(source,delta,n,tag):
        moving=np.any(delta!=0.,axis=1)
        moving[f[moving[f].any(1)].ravel()]=True
        moving=np.isin(weld,weld[moving])
        require(not moving[~skin].any(),'Changed insert')
        faces=f[moving[f].any(1)]
        a,b=[area_vector(q,faces) for q in (source,source+delta)]
        ratio=np.linalg.norm(b,axis=1)/np.linalg.norm(a,axis=1)
        flips=int(((a*b).sum(1)<=0.).sum())
        rows.append(dict(name=tag,min_ratio=float(ratio.min()),max_ratio=float(ratio.max()),flips=flips))
        require(flips==0 and ratio.min()>.65 and ratio.max()<1.5,'Unsafe deformation '+str(rows[-1]))
        before,after=[geometric(q,f,weld,unique) for q in (source,source+delta)]
        result=n.copy()
        result[moving]=rotate(before[moving],after[moving],normalize(n[moving]))
        return result
    normal=read(attr['NORMAL'])
    rest=shade(p,actual,normal,'neutral').astype('<f4')
    patches={attr['POSITION']:newpos,attr['NORMAL']:rest}
    for i,target in enumerate(pr['targets']):
        delta=read(target['POSITION'])
        endpoint=p+delta*1000.
        corr=shift(volume,endpoint,skin,centers)-offset
        if i==1:
            corr+=extra
        # Carry the endpoint through the same warp. Freeze tiny interpolation
        # differences to avoid changing targets outside the cage.
        corr[np.linalg.norm(corr,axis=1)<.0001]=0.
        moved=(delta+corr*.001).astype('<f4')
        adjusted=actual+(moved-delta)*1000.
        dn=read(target['NORMAL'])
        changed=shade(endpoint,adjusted,normal+dn,doc['meshes'][0]['extras']['targetNames'][i])
        values=(changed-rest).astype('<f4')
        hold=np.all(dn==0.,1)&np.all(delta==0.,1)&np.all(corr==0.,1)
        values[hold]=0.
        patches[target['NORMAL']]=values
        patches[target['POSITION']]=moved
        rows[-1]['transport_mm']=float(np.linalg.norm(corr,axis=1).max())
    require(all(np.isfinite(v).all() for v in patches.values()),'Bad field')
    doc['asset']['copyright']+=' AGE V15.6 XYZ transfer and conditional AU12 from AST-Face pairs.'
    length=np.linalg.norm(actual,axis=1)
    return repack(doc,buf,patches),dict(data['info'],controls=cfg,areas=rows,
        max_mm=float(length.max()),axis_max_mm=abs(actual).max(axis=0).tolist(),
        moved=int((length>.01).sum()),smile_correction_mm=float(np.linalg.norm(extra,axis=1).max()))
