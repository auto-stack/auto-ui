"""Project soft-tissue modes out of dental arches and eye shells on the bare V15.9 rig."""
import numpy as np
from scipy.spatial import cKDTree

from face_v6_model import surface_component
from face_v156_lid import masks
from face_v158_oral import dental_parts
from face_v159 import load
from nose_v5_mesh import parse,channel
from verify import require


def grid(values):
    require(values.ndim==2 and len(values)>=2 and values.shape[1]>0 and np.isfinite(values).all(),
            'Expected a finite coefficient matrix')
    v=np.empty((2*len(values)-1,*values.shape[1:]),float)
    v[::2]=values
    v[1::2]=.5*(v[:-1:2]+v[2::2])
    return v


def clearance(teeth,skin,curve):
    """Shared posterior translation preserves the relative pose of the two arches.

    Fit a depth offset in the same clip coefficient span. Do not synthesize new keys
    or clamp signed coefficients. This nearest-vertex cue is followed by the actual
    triangle audits in face_v159_tissue_track.
    """
    require(curve.ndim==2 and teeth.ndim==skin.ndim==3 and teeth.shape[2]==skin.shape[2]==3
            and len(curve)==len(teeth)==len(skin)>0 and min(teeth.shape[1],skin.shape[1],curve.shape[1])>0
            and all(np.isfinite(v).all() for v in (curve,teeth,skin)),'Invalid clearance samples')
    trees=[cKDTree(row) for row in skin]
    coeff=np.zeros(curve.shape[1])
    history=[]
    for _ in range(5):
        depth=curve@coeff
        gaps=np.array([tree.query(arch-[0.,0.,z])[0].min()
                       for tree,arch,z in zip(trees,teeth,depth)])
        history.append(float(gaps.min()))
        if gaps.min()>=1.0 or len(history)==5:
            break
        step=np.maximum(1.16-gaps,0.)*1.4
        coeff=np.linalg.lstsq(curve,depth+step,rcond=1.e-6)[0]
    require(abs(depth).max()<4. and history[-1]>.60,'Outside dental clearance envelope '+str(history))
    return coeff,dict(min_vertex_mm=history,max_setback_mm=float(depth.max()),min_setback_mm=float(depth.min()))


def translation_modes(modes,groups):
    """Project each residual to a uniform translation per non-overlapping shell."""
    idx=np.concatenate(groups)
    require(all(len(g)>0 for g in groups) and np.issubdtype(idx.dtype,np.integer)
            and idx.min()>=0 and idx.max()<modes.shape[1] and len(np.unique(idx))==len(idx),
            'Invalid or overlapping rigid segments')
    result=np.array(modes,dtype=float,copy=True)
    for ids in groups:
        result[:,ids]=result[:,ids].mean(1,keepdims=True)
    return result


def project(k,p,f,moves,weights,curve,modes):
    require(curve.ndim==weights.ndim==2 and p.ndim==2 and p.shape[1]==3
            and modes.shape==(curve.shape[1],*p.shape) and moves.shape==(weights.shape[1],*p.shape)
            and len(curve)==len(weights) and all(np.isfinite(v).all() for v in (p,moves,weights,curve,modes)),
            'Bad tissue curves')
    doc,buf=parse(load(k,'bare'))
    uv=channel(doc,buf,doc['meshes'][0]['primitives'][0]['attributes']['TEXCOORD_0'])
    require(len(uv)==len(p),'Projection requires the bare rig')
    eye,_=masks(uv)
    dental,parts=dental_parts(p,f,uv)
    groups=[np.concatenate(parts[:6]),np.concatenate(parts[6:])]
    groups+=[np.flatnonzero(eye&(side*p[:,0]>0.)) for side in (-1,1)]
    require([len(g) for g in groups]==[2352,1212,3584,3584],'Changed rigid segments')
    # Native targets supply rotations. Least-squares translation of each local
    # residual carries the moving socket without shearing the cornea or enamel.
    result=translation_modes(modes,groups)
    lip=surface_component(p,f,520)[0]&(abs(p[:,0])<35.)&(abs(p[:,1]-p[520,1])<26.)&(p[:,2]>p[520,2]-35.)
    w,c=grid(weights),grid(curve)
    def points(mask):
        return p[mask]+np.einsum('ti,ivc->tvc',w,moves[:,mask])+np.einsum('ti,ivc->tvc',c,result[:,mask])
    depth,stats=clearance(points(dental),points(lip),c)
    result[:,dental,2]-=depth[:,None]
    require(np.array_equal(result[:,~(eye|dental)],modes[:,~(eye|dental)]),'Soft tissue changed')
    return result,stats
