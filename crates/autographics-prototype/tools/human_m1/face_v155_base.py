"""Register the statistical surface to AGE and add multiscale HSRD curvature."""
from hashlib import sha256
from pathlib import Path

import numpy as np
from scipy.interpolate import RBFInterpolator
from scipy.ndimage import gaussian_filter as blur, map_coordinates

from face_v6_finish import area_vector
from face_v6_model import rotate, surface_component
from face_v8_calibration import raster
from face_v8_topology import geometric
from face_v10_motion import marks
from face_v12_projection import mesh
from face_v153_lid import masks, socket
from face_v155_basis import (BASE, CREDIT, HSR, LICENSE, ANCHORS, KEYS, GUIDES, fit,
                             load, reconstruct)
from mv_measure import read_json,digest
from nose_v5_mesh import parse, channel, repack
from surface import normalize, smooth
from verify import require

SPEC = Path(__file__).with_name('face_v155.at')
PLAN = read_json(SPEC)
LIMIT = dict(identity=(0.,1.),coarse=(0.,.5),fold=(0.,.9),scan=(0.,.85),
             mix=(0.,1.),cheek=(-.7,.7),orbit=(-.7,.7))


def check(cfg):
    require(set(cfg)==set(LIMIT)|{'bare','styled','coefficients','local'} and type(cfg['local']) is bool and
            all(type(cfg[n]) in (float,int) and lo<=cfg[n]<=hi for n,(lo,hi) in LIMIT.items()),
            'Invalid facial prior')


def register(xy, src, dst):
    """Bounded, smooth warp from AGE to source image plane in mm."""
    require(src.shape==dst.shape and len(src)>=10,'Invalid landmark correspondence')
    fn = RBFInterpolator(src,dst-src,kernel='thin_plate_spline',smoothing=36.)
    return xy + np.clip(fn(xy),-12.,12.)


def warp_depth(grid, xy):
    valid = np.isfinite(grid)
    weight = map_coordinates(valid.astype(float),[xy[:,1]*2.+160,xy[:,0]*2.+160],order=1)
    sample = map_coordinates(np.where(valid,grid,0.),[xy[:,1]*2.+160,xy[:,0]*2.+160],order=1)
    return np.where(weight>.995,sample/np.maximum(weight,.001),np.nan)


def filtered(grid, sigma):
    valid=np.isfinite(grid)
    weight=blur(valid.astype(float),sigma)
    return blur(np.where(valid,grid,0.),sigma)/np.maximum(weight,.001)


def surface_fields(p, f, model, cfg):
    # One stable frontmost sample per 1 mm XY ray on the target.
    center = p-p[marks()['tip']]
    chart = raster(center,f,68)
    xy = chart[:,:,:2].reshape(-1,2)
    base = chart[:,:,2]
    coords = center[[marks()[key] for key in KEYS]]
    mean,modes = model['mean'],model['modes']
    fitted=fit(mean[ANCHORS],modes[:,ANCHORS],coords,ridge=2.)
    coef = np.round(cfg['identity']*fitted,5) if cfg['coefficients'] is None else cfg['coefficients']
    shape = reconstruct(mean,modes,coef)
    # Warp guides before differencing depths so displaced eye and lip seams
    # do not double. The full 3D statistical face is kept separately.
    faces = model['faces']
    reference = raster(shape*2.,faces,160)[:,:,2]/2.
    target = warp_depth(reference,register(xy,coords[:,:2],shape[ANCHORS,:2])).reshape(base.shape)
    reliable = np.isfinite(base) & np.isfinite(target)
    weights = smooth(.65,.98,blur(reliable.astype(float),2.))
    diff = np.where(reliable,np.clip(target-base,-8.,8.),np.nan)
    low = filtered(diff,6.5)
    band = filtered(diff,1.7)-low
    detail = []
    for i in (0,1):
        src = center[[marks()[key] for key in GUIDES],:2]
        observed = warp_depth(model['depth'+str(i)],register(xy,src,model['land'+str(i)]))
        observed = observed.reshape(base.shape)
        use = reliable & np.isfinite(observed)
        residual = np.where(use,np.clip(observed-base,-7.,7.),np.nan)
        # Subtract broad depth to keep subject scale, tilt and head pose
        # out of the mid-frequency capture. Missing samples have no vote.
        high = filtered(residual,1.05)-filtered(residual,3.6)
        detail.append(high*smooth(.85,.99,blur(use.astype(float),1.5)))
    stats = dict(conditional=fitted.tolist(), coefficients=list(coef), coverage=int(reliable.sum()),
                 pc_delta_mm=float(np.mean(np.linalg.norm(shape-mean,axis=1))))
    return center,base,weights,low,band,detail,stats


def displacement(p,skin,eyes,source,cfg):
    center,base,reliability,low,band,detail,stats = source
    x,y=np.meshgrid(np.arange(-68.,69.),np.arange(-68.,69.))
    a=abs(x)
    def sample(grid):
        return map_coordinates(grid,[center[:,1]+68.,center[:,0]+68.],order=1,cval=0.)
    def bell(cx,cy,w,h):
        return np.exp(-((a-cx)/w)**2-((y-cy)/h)**2)
    # Apply one smooth displacement per ray, including recessed skin. A hard
    # front-layer depth cut would tear the thin alar wall where rays diverge.
    w = reliability*smooth(57.,40.,a)*smooth(-64.,-43.,y)*smooth(55.,39.,y)
    w *= 1.-smooth(24.,13.,a)*smooth(7.,-4.,y)*smooth(-24.,-13.,y)
    mouth = center[marks()['lip_seam'],1]
    w *= 1.-smooth(31.,23.,a)*smooth(16.,8.,abs(y-mouth))
    cheek = bell(35.,-10.,12.,17.)
    orbit = bell(30.,24.,16.,11.)
    w *= (1.-.62*cheek)*(1.-.5*orbit)
    ds = low*cfg['coarse']+band*cfg['fold']
    dr = ((1.-cfg['mix'])*detail[0]+cfg['mix']*detail[1])*cfg['scan']
    raw=.77*(ds+dr)+.23*(ds+dr)[:,::-1]
    raw+=cfg['cheek']*cheek+cfg['orbit']*orbit
    grid=blur(w*1.45*np.tanh(raw/1.45),2.45)
    cover=skin*smooth(-68.,-38.,center[:,2])
    # Protect both insertions and their deforming margins after filtering.
    for c in eyes:
        ex,ey,_=(p-c).T
        cover *= 1.-smooth(24.,15.,abs(ex))*smooth(17.,7.,abs(ey))
    u,v=abs(center[:,0]),center[:,1]
    cover*=1.-smooth(19.,5.,u)*smooth(18.,5.,abs(v))
    cover*=1.-smooth(31.,21.,u)*smooth(16.,6.,abs(v-mouth))
    if cfg['local']:
        # Local transfer for an established identity. Remove slowly varying
        # depth and retain the old jaw profile, central vermilion and forehead.
        grid = grid-blur(grid,6.)
        cover *= smooth(-49.,-30.,v)*smooth(50.,32.,v)
        cover *= smooth(2.,16.,u)
        cover *= 1.-.57*np.exp(-((u-36.)/14.)**2-((v+13.)/18.)**2)
    field = cover*sample(grid)
    field[abs(field)<.0001]=0.
    require(np.isfinite(field).all() and not field[~skin].any() and field[marks()['tip']]==0.,
            'Invalid displacement')
    return field,dict(stats,stat_rms=float(np.sqrt(np.mean((w*ds)[w>.25]**2))),
                      scan_rms=float(np.sqrt(np.mean((w*dr)[w>.25]**2))))


def prepare(blob,k,cfg=None):
    require(k in ('f1','m1') and sha256(blob).hexdigest()==PLAN[k]['bare'] and
            digest(BASE/'local.npz')==PLAN['basis'],'Unexpected prior')
    cfg = PLAN[k] if cfg is None else cfg
    check(cfg)
    doc,buf=parse(blob)
    pr=doc['meshes'][0]['primitives'][0]
    uv=channel(doc,buf,pr['attributes']['TEXCOORD_0'])
    p,f=mesh(blob,k)
    eye,_=masks(uv)
    centers=[socket(p[eye&(p[:,0]*sign>0)])[0] for sign in (-1,1)]
    skin,unique,weld=surface_component(p,f,520)
    src=surface_fields(p,f,load(),cfg)
    return doc,buf,p,f,skin,unique,weld,centers,src


def bake(blob,k,cfg=None):
    cfg = PLAN[k] if cfg is None else cfg
    doc,buf,p,f,skin,unique,weld,eyes,source=prepare(blob,k,cfg)
    dz,stats=displacement(p,skin,eyes,source,cfg)
    pr = doc['meshes'][0]['primitives'][0]
    attr = pr['attributes']
    read = lambda i: channel(doc, buf, i)
    pos = read(attr['POSITION']).copy()
    pos[:, 2] = pos[:, 2].astype(float)+dz*.001
    dest = p+(pos.astype(float)-read(attr['POSITION']))*1000.
    moving = np.zeros(len(p), bool)
    moving[f[(dz[f] != 0.).any(1)].ravel()] = True
    moving = np.isin(weld, weld[moving])
    require(not moving[~skin].any(), 'Tissue touches internal insert')
    subset = f[moving[f].any(1)]
    area_range = []
    def transformed(src, dst, shade):
        before, after = [geometric(points, f, weld, unique) for points in (src, dst)]
        a, b = (area_vector(points, subset) for points in (src, dst))
        ratio = np.linalg.norm(b, axis=1)/np.linalg.norm(a, axis=1)
        require(ratio.min() > .65 and ratio.max() < 1.5 and ((a*b).sum(1)>0.).all(),
                'Soft tissue foldover')
        area_range.append((float(ratio.min()),float(ratio.max())))
        return rotate(before[moving], after[moving], shade[moving])
    n = read(attr['NORMAL']).astype(float)
    rest = n.copy()
    rest[moving] = transformed(p, dest, n)
    out = {attr['POSITION']: pos, attr['NORMAL']: rest.astype('<f4')}
    require(len(pr['targets']) == 13, 'Changed expression set')
    for target in pr['targets']:
        delta = read(target['POSITION']).astype(float)*1000.
        idx = target['NORMAL']
        dn = read(idx).copy()
        dn[moving] = transformed(p+delta, dest+delta, normalize(n+dn))-rest[moving]
        out[idx] = dn
    require(all(np.isfinite(a).all() for a in out.values()), 'Nonfinite tissue streams')
    doc['asset']['copyright'] += ' '+CREDIT+' '+LICENSE+' '+HSR
    return repack(doc,buf,out),dict(stats,controls=cfg,basis=PLAN['basis'],poses=len(area_range),
         changed=int((dz!=0.).sum()),max_mm=float(abs(dz).max()),
         area_ratio=[min(v[0] for v in area_range),max(v[1] for v in area_range)])
