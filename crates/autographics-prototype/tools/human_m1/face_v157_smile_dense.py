"""V15.7 dense AU12 transfer and surface-weighted motion check. All operations in nominal mm."""
from pathlib import Path
from scipy.spatial import cKDTree
from face_v157_smile import safety, influence

import numpy as np
from scipy.ndimage import gaussian_filter, map_coordinates
from scipy.interpolate import RBFInterpolator

from face_v6_finish import area_vector
from face_v6_model import rotate, surface_component
from face_v8_calibration import raster
from face_v8_topology import geometric
from face_v10_motion import marks
from face_v12_projection import mesh
from face_v155 import folder as historical
from face_v155_basis import ANCHORS, KEYS
from face_v155_base import register, warp_depth
from face_v156_motion import BANK
from mv_measure import digest, read_json
from nose_v5_mesh import parse, channel, repack
from surface import normalize, smooth
from verify import require

PLAN=read_json(Path(__file__).with_suffix('.at'))
LIMITS={'falloff':(2.,6.),'guide':(0.,1.),'velocity':(0.,1.),'depth':(0.,1.),'sigma':(2.,6.),'taper':(0.,.32)}


def check(cfg):
    require(isinstance(cfg,dict) and set(cfg)==set(LIMITS),'Invalid smile controls')
    for name,(lo,hi) in LIMITS.items():
        require(type(cfg[name]) in (float,int) and lo<=cfg[name]<=hi,'Unsafe smile '+name)


def shell_pair(k):
    prior,f=mesh((historical(k,'old')/(k+'.glb')).read_bytes(),k)
    prior-=prior[marks()['tip']]
    target=BANK/k/(k+'.glb')
    require(digest(target)==PLAN['shell'][k],'Unexpected AU12 shell')
    doc,buf=parse(target.read_bytes())
    pr=doc['meshes'][0]['primitives'][0]
    shell=channel(doc,buf,pr['attributes']['POSITION']).astype(float)*1000.
    delta=channel(doc,buf,pr['targets'][0]['POSITION']).astype(float)*1000.
    tri=channel(doc,buf,pr['indices']).reshape(-1,3)
    return prior,f,shell,delta,tri


def correspondence(prior,sel,shell,delta,tri):
    guides=prior[[marks()[n] for n in KEYS],:2]
    xy=register(prior[sel,:2],guides,shell[ANCHORS,:2])
    depths=raster(shell*2.,tri,160)[:,:,2]/2.
    points=np.c_[xy,warp_depth(depths,xy)]
    valid=np.isfinite(points).all(axis=1)
    sel=sel[valid]
    dist,idx=cKDTree(shell).query(points[valid],k=6)
    factors=1./(.25+dist**2)
    motion=np.einsum('ij,ijk->ik',factors/factors.sum(1,keepdims=True),delta[idx])
    return sel,motion


def measure(k,models):
    """Compare motion vectors at fixed visible V15.4 vertices in 3–9 mm rings.

    Area weighting is barycentric on the rest mesh. This compares against
    the fitted AU12 shell and shares its registration, not independent truth.
    """
    prior,f,shell,delta,tri=shell_pair(k)
    skin=surface_component(prior,f,520)[0]
    wt=np.bincount(f.ravel(),weights=np.repeat(np.linalg.norm(area_vector(prior,f),axis=1)/6.,3))
    corners=np.array([prior[marks()['mouth_corner_'+s],:2] for s in ('neg','pos')])
    radius=cKDTree(corners).query(prior[:,:2])[0]
    ids=np.flatnonzero(skin&(radius>=3.)&(radius<=9.))
    depths=raster(prior*2.,f,160)[:,:,2]/2.
    visible=abs(warp_depth(depths,prior[ids,:2])-prior[ids,2])<.75
    ids,motion=correspondence(prior,ids[visible],shell,delta,tri)
    out={}
    require(len(ids)>1000 and models,'Missing dense smile samples')
    for mode,blob in models.items():
        doc,buf=parse(blob)
        head=doc['meshes'][0]
        pr=head['primitives'][0]
        index=channel(doc,buf,pr['indices']).reshape(-1,3)
        require(doc['nodes'][0]['name']==k and head['extras']['targetNames'][1]=='expression_01'
                and np.array_equal(f,index[:len(f)]),'Unregistered rig')
        d=channel(doc,buf,pr['targets'][1]['POSITION']).astype(float)*1e3
        error=d[ids]-motion
        out[mode]=dict(error=float(np.average(np.linalg.norm(error,axis=1),weights=wt[ids])),
                       axes=np.average(abs(error),axis=0,weights=wt[ids]).tolist())
    return dict(vertices=len(ids),area_mm2=float(wt[ids].sum()),models=out)


def reference(k,chart,skin):
    prior,f,shell,delta,tri=shell_pair(k)
    require(len(prior)==len(skin),'Dense transfer expects a registered hairless rig')
    x,y,z=prior.T
    sel=np.flatnonzero(skin&(abs(x)<60.)&(y> -55.)&(y<6.)&(z> -48.))
    match=correspondence(prior,sel,shell,delta,tri)
    src=prior[[marks()[n] for n in KEYS],:2]
    xy=register(chart[:,:,:2].reshape(-1,2),src,shell[ANCHORS,:2])
    ref=np.stack([warp_depth(raster(q*2.,tri,160)[:,:,2]/2.,xy).reshape(chart.shape[:2])
                  for q in (shell,shell+delta)])
    return delta,ref,match


def filter_field(q,sel,target,ids,sigma):
    offset=np.array([-58.,-58.,-54.])
    shape=(118,72,61)
    nodes=np.rint(q[sel]-offset).astype(int)
    valid=np.all((nodes>=0)&(nodes<shape),axis=1)
    idx=np.ravel_multi_index(nodes[valid].T,shape)
    def grid(v):
        mass=np.bincount(idx,weights=v,minlength=np.prod(shape)).astype(float).reshape(shape)
        return gaussian_filter(mass,sigma)
    support=grid(None)
    shift=[grid(row[valid])/np.maximum(support,1.e-6) for row in target.T]
    return np.column_stack([map_coordinates(v,(q[ids]-offset).T,order=3) for v in shift])

def field(p,d,f,skin,delta,ref,chart,cfg,match):
    q=p+d
    weight=influence(q,skin)
    ids=np.flatnonzero(weight>0.)
    anchors=np.array([marks()[a] for a in KEYS])
    keys=q[anchors]
    shift=delta[ANCHORS]-d[anchors]
    guide=RBFInterpolator(keys,shift,kernel='thin_plate_spline',smoothing=18.)
    corr=np.zeros_like(d)
    sel,motion=match
    displacement=filter_field(q,sel,motion-d[sel],ids,cfg['falloff'])
    displacement=displacement*.78+.22*guide(q[ids])
    # Cap extrapolation outside the guides. Taper the opening at each
    # commissure where the statistical smile is held close to contact.
    corr[ids]=cfg['guide']*weight[ids,None]*2.5*np.tanh(displacement/2.5)
    ctr=q[marks()['lip_seam'],1]-1.35
    ends=q[[marks()['mouth_corner_'+s] for s in ('neg','pos')]]
    x,y,z=q[ids].T
    seam=ctr+(ends[:,1].mean()-ctr)*np.clip(abs(x)/np.mean(abs(ends[:,0])),0.,1.)**2
    gap=y-seam
    closure=cfg['taper']*smooth(7.,17.,abs(x))*smooth(31.,21.,abs(x))
    corr[ids,1]-=closure*gap*np.exp(-(gap/5.)**2)*smooth(-39.,-27.,z)
    moved=q+corr
    # Re-evaluate visibility after moving the corners laterally.
    current=raster(moved,f,68)[:,:,2]
    error=ref[1]-current - cfg['velocity']*(ref[0]-chart[:,:,2])
    # Reject silhouette holes and the uncovered mouth cavity.
    valid=np.isfinite(error)&(abs(error)<7.)
    window=cfg['sigma']
    def blur(v):
        return gaussian_filter(v,window)
    layer=blur(3.*np.tanh(np.where(valid,error,0.)/3.))/np.maximum(blur(valid.astype(float)),.12)
    xy=moved[ids,:2]
    depth=map_coordinates(layer,[xy[:,1]+68.,xy[:,0]+68.],order=3)
    corr[ids,2]+=weight[ids]*depth*cfg['depth']
    return corr

def bake(blob,k,config=None):
    require(k in ('f1','m1'),'Unknown head')
    cfg=PLAN[k] if config is None else config
    check(cfg)
    p,f=mesh(blob,k)
    p-=p[marks()['tip']]
    skin,unique,weld=surface_component(p,f,520)
    doc,buf=parse(blob)
    head=doc['meshes'][0]
    pr=head['primitives'][0]
    require(len(pr['targets'])==13 and head['extras']['targetNames'][1]=='expression_01',
            'Unexpected smile endpoint')
    target=pr['targets'][1]
    pos=channel(doc,buf,target['POSITION'])
    d=pos.astype(float)*1000.
    q=p+d
    chart=raster(p,f,68)
    delta,ref,match=reference(k,chart,skin)
    corr=field(p,d,f,skin,delta,ref,chart,cfg,match)
    require(np.isfinite(corr).all() and not corr[~skin].any(),'Smile insert movement')
    changed=np.any(corr!=0.,axis=1)
    if not changed.any():
        return blob,dict(controls=cfg,shell=PLAN['shell'][k],vertices=0,max_mm=0.)
    faces=f[changed[f].any(axis=1)]
    for gain in (1.,.9,.8,.65,.5,.35):
        moved=(pos.astype(float)+gain*corr*.001).astype('<f4')
        new=p+moved.astype(float)*1000.
        info=safety(p,faces,q,new)
        if (info['min_ratio']>.65 and info['max_ratio']<1.5 and
                info['min_projected']>0. and info['flips']==0):
            break
    else:
        raise ValueError('Cannot transfer AU12 without unsafe triangles')
    before,after=[geometric(v,f,weld,unique) for v in (q,new)]
    active=np.isin(weld,weld[faces.ravel()])
    require(not active[~skin].any(),'Unexpected mouth attachment')
    normal=channel(doc,buf,pr['attributes']['NORMAL']).astype(float)
    dn=channel(doc,buf,target['NORMAL']).copy()
    shading=normalize(normal[active]+dn[active])
    dn[active]=rotate(before[active],after[active],shading)-normal[active]
    require(np.isfinite(dn).all(),'Invalid smile normals')
    result=repack(doc,buf,{target['POSITION']:moved,target['NORMAL']:dn})
    endmove=new-p
    corners=[n for n in KEYS if n.startswith('mouth_corner_')]
    def mismatch(disp):
        return float(np.mean([np.linalg.norm(disp[marks()[n]]-delta[ANCHORS[KEYS.index(n)]])
                              for n in corners]))
    return result,dict(controls=cfg,shell=PLAN['shell'][k],gain=gain,vertices=int(np.any(moved!=pos,axis=1).sum()),
                       max_mm=float(np.linalg.norm(new-q,axis=1).max()),
                       anchor_mm=[mismatch(d),mismatch(endmove)],**info)
