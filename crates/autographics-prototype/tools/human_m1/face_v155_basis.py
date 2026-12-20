"""Offline V15.5 shared 3D identity space and source-resolved surface priors."""
from argparse import ArgumentParser
from hashlib import sha256
from io import BytesIO
from pathlib import Path

import numpy as np

from bake import WORK
from face_v6_donors import GROUPS, LANDMARKS, CREDIT, LICENSE, load_group
from face_v8_calibration import raster, source
from face_v9_surface_review import record
from face_v10 import save
from face_v15 import PLAN as REAL, CREDIT as HSR
from mv_measure import digest, read_json
from verify import require

ROOT = WORK/'face-v15-5-lab'
BASE = ROOT/'basis'
RANK = 16
KEYS = tuple(LANDMARKS)
ANCHORS = np.asarray(list(LANDMARKS.values()))
PAIR = ('HSR0028-Body-058','HSR0081-Body-014')
# Visible skin guides. Exclude photographic nose tip (not a depth extremum).
GUIDES = dict(tip=None, inner_eye_neg='eye_inner_l',inner_eye_pos='eye_inner_r',
              outer_eye_neg='eye_outer_l',outer_eye_pos='eye_outer_r',
              alar_outer_neg='ala_l',alar_outer_pos='ala_r',subnasale='nose_base',
              mouth_corner_neg='mouth_l',mouth_corner_pos='mouth_r',lip_seam='mouth_center')


def factors(points, rank=RANK):
    """Snapshot PCA on registered XYZ rows. Keep asymmetry and the nominal scale."""
    require(points.ndim==3 and points.shape[2]==3 and 0<rank<len(points) and
            np.isfinite(points).all(), 'Invalid identity matrix')
    mean = points.mean(0)
    x = (points-mean).reshape(len(points),-1)
    evals, vectors = np.linalg.eigh(x@x.T/(len(points)-1))
    require(evals[-rank]>1.e-8, 'Insufficient independent identities')
    modes = vectors[:,-rank:][:,::-1].T@x/np.sqrt(len(points)-1)
    modes *= np.sign(modes[np.arange(rank),abs(modes).argmax(1)])[:,None]
    return mean, modes.reshape(rank,*mean.shape), float(evals[-rank:].sum()/evals.sum())


def fit(mean, modes, target, ridge=1.):
    """Estimate standard-deviation coefficients using only sparse 3D guides."""
    require(mean.shape==target.shape==modes.shape[1:] and np.isfinite(target).all()
            and ridge>0., 'Invalid fit data')
    mat = modes.reshape(len(modes),-1).T
    rhs = (target-mean).ravel()
    w = np.ones_like(rhs)
    for _ in range(5):
        coef = np.linalg.solve((mat.T*w)@mat+ridge*np.eye(len(modes)),(mat.T*w)@rhs)
        coef = np.clip(coef,-2.,2.)
        w = 1./np.maximum(1.,abs(mat@coef-rhs)/2.5)
    return np.round(coef,5)


def reconstruct(mean,modes,coef):
    u = np.asarray(coef)
    require(u.dtype.kind in 'if' and u.shape==(len(modes),) and np.isfinite(u).all()
            and np.max(abs(u))<=2., 'Unsafe identity coefficients')
    return mean + np.einsum('i,ijk->jk',u,modes)


def evaluate(mean,modes,held):
    """Eight unseen-by-this-fit neutral meshes. Never score the observations themselves."""
    x,y,z = mean.T
    areas = dict(face=(abs(x)<60)&(abs(y)<64)&(z>-62),
                 cheek=(abs(x)>25)&(abs(x)<46)&(y>-25)&(y<15),
                 orbit=(abs(x)>15)&(abs(x)<48)&(y>18)&(y<43),
                 mouth=(abs(x)<28)&(y>-46)&(y< -18))
    rows = {}
    for name,(target,_,_) in held.items():
        observed = target[ANCHORS]
        guides = mean[ANCHORS]
        coef = fit(guides,modes[:,ANCHORS],observed)
        ratio = (observed*guides).sum()/(guides*guides).sum()
        predicted = reconstruct(mean,modes,coef)
        rows[name]={}
        for region, mask in areas.items():
            use = mask & areas['face']
            use[ANCHORS] = False
            require(use.sum()>100,'Invalid validation window')
            scores = {}
            for key,candidate in [('mean',mean),('scaled',mean*ratio),('basis',predicted)]:
                d = np.linalg.norm(candidate[use]-target[use],axis=1)
                scores[key]=float(d.mean())
            rows[name][region]=dict(n=int(use.sum()),**scores)
    result = {r:{s:float(np.mean([v[r][s] for v in rows.values()]))
                 for s in ('mean','scaled','basis')} for r in areas}
    return dict(scores=result,by_person=rows,protocol='Euclidean XYZ at unobserved registered vertices. '
                'Nominal mm. Eight historical test identities, not an independent population test.')


def scans(work):
    """Replay the original LOD0 face triangles, then cache 0.5 mm views with missing rays."""
    arrays,meta = {},{}
    for i,pose in enumerate(PAIR):
        src = work/'face-v9-lab'/'registered'/pose
        cfg = REAL['cases'][pose]
        require(digest(src/'anchors.json')==cfg['anchors'], 'Changed correspondence')
        rec = read_json(src/'anchors.json')
        folder, rig, _, p, tri = source(work/'nose-calibration',pose)
        require(rig['scan']['expression']=='Neutral' and rec['pose']==pose, 'Expected AU0')
        original = raster(p,tri,100)
        require(digest(src/'scan.npy')==cfg['scan'] and np.array_equal(original,
                np.load(src/'scan.npy',allow_pickle=False),equal_nan=True), 'Source registration drift')
        grid = raster(p*2.,tri,160)[...,2]/2.
        uv = np.array([[0.,0.] if key is None else rec['points'][key]['point'][:2]
                       for key in GUIDES.values()])
        arrays['depth'+str(i)]=grid.astype('<f4')
        arrays['land'+str(i)]=uv
        meta[pose]=dict(vertices=len(p),triangles=len(tri),depth_pin=cfg['scan'],
                        anchors=cfg['anchors'],sample_pitch_mm=.5,finite=int(np.isfinite(grid).sum()))
    return arrays,meta


def train(write=False):
    group = load_group(WORK/'face-v6-donors','train')
    require(tuple(group)==GROUPS['train'] and len(group)==40, 'Changed donor pool')
    mean,modes,share = factors(np.stack([item[0] for item in group.values()]))
    f = next(iter(group.values()))[1]
    arrays,meta = scans(WORK)
    packed = BytesIO()
    np.savez_compressed(packed,mean=mean.astype('<f4'),modes=modes.astype('<f4'),
                        faces=f.astype('<i4'),**arrays)
    record(BASE/'local.npz',packed.getvalue(),write)
    test = load_group(WORK/'face-v6-donors','test')
    require(tuple(test)==GROUPS['test'] and not set(test)&set(group),'Identity leakage')
    stats = evaluate(mean.astype('<f4').astype(float),modes.astype('<f4').astype(float),test)
    receipt = dict(sha256=sha256(packed.getvalue()).hexdigest(),bytes=len(packed.getvalue()),
             contributors={k:v[2]['sha256'] for k,v in group.items()}, scans=meta,
             variance=share,rank=RANK,vertices=len(mean),faces=len(f),credits=[CREDIT,LICENSE,HSR],
             guides=KEYS,held=stats)
    save(BASE/'report.json',receipt,write)
    print('basis',share,stats['scores'],receipt['bytes'],flush=True)


def load():
    receipt=read_json(BASE/'report.json')
    require(digest(BASE/'local.npz')==receipt['sha256'] and
            tuple(receipt['guides'])==KEYS and receipt['rank']==RANK, 'Changed shared shape space')
    with np.load(BASE/'local.npz',allow_pickle=False) as file:
        return {k:np.asarray(file[k],dtype=np.int32 if k=='faces' else float) for k in file.files}


if __name__=='__main__':
    p = ArgumentParser(description=__doc__)
    p.add_argument('--write',action='store_true')
    train(**vars(p.parse_args()))
