"""Full-face checks on two pose-matched HSRD-100 rigs. No photo or mesh export.

Run after nose_inputs and both V4 nose_calibrated runs. Only AGE holds out
cameras. The provider may have reconstructed the reference with every camera.
"""
from argparse import ArgumentParser
from io import BytesIO
from pathlib import Path

import numpy as np
from PIL import Image
from scipy.ndimage import map_coordinates

from bake import write_json
from face_v6_external import bins
from face_v6_views import KEYS, pair
from nose_views import CENTRES
from mv_measure import read_json, digest
from nose_calibrated import camera, SECOND_POSE
from nose_donors import unpack_member, PAGE, LICENSE
from nose_inputs import run as check_inputs
from nose_v5_holdout import rigid
from nose_v5_mesh import channel, parse
from verify import require


# Existing V4 alignment and camera quality decisions, frozen before V8.
RIGS = {
    'HSR0028-Body-058': ('.', 'A05',
        '4ce05c1254610f8c6476f7d2a1fa3edcf3606218c10beee4c918fb52708f5be1',
        'adb4bc6cb8ae04660c3ccdf7f384c740512503c274b993018005f67cf6a48e38'),
    SECOND_POSE: ('hsr0081', 'A06',
        '7509e9115c3b8e0315660f8544102cf692e4f46bc56e4de228759fd448468f7c',
        'f43bb2386820fb69a9890f878830cc02dccfb8e7286f5a9d5fc9dddba8220218')
}
# Disjoint central windows in the scan's nasal frame, in mm. The eyes and
# cheeks include both sides. Skin windows are geometric proxies only.
BOXES = dict(eye=(14,48,18,40), cheek=(25,49,-17,14), nose=(0,20,-17,17),
             mouth=(0,29,-50,-23), chin=(0,22,-65,-54), forehead=(0,33,48,62))
OFFSET = np.array([0., -3., 17.])


def to_face(world, info):
    q = (world-info['seed_mm'])[..., [0,2,1]]*[-1.,1.,1.]
    return (q-info['origin_mm'])@np.array(info['frame']).T-info['translation_mm']


def to_world(local, info):
    q = (local+info['translation_mm'])@np.array(info['frame'])+info['origin_mm']
    return q[..., [0,2,1]]*[-1.,1.,1.]+info['seed_mm']


def source(base, pose):
    subdir, ref, result_hash, audit_hash = RIGS[pose]
    folder = base/subdir
    require(digest(folder/'result.json') == result_hash and digest(folder/'calibration.json') == audit_hash,
            'Expected the pinned V4 camera split, registration and audit')
    rig = read_json(folder/'result.json')
    audit = read_json(folder/'calibration.json')
    info = rig['scan']
    require(pose == rig['source_pose'] == audit['source_pose'] == info['pose'] and
            info['expression'] == 'Neutral' and digest(folder/'world.json') == rig['world_sha256'],
            'Camera, scan or expression mismatch')
    require(ref in rig['fit_cameras'] and not set(rig['fit_cameras']) & set(rig['test_cameras']) and
            not audit['incompatible_fit_cameras'], 'Invalid reference camera')
    path = folder if pose == SECOND_POSE else base.parent/'nose-donors'
    obj = unpack_member((path/(pose+'.first')).read_bytes(), pose)
    p = np.loadtxt((l for l in BytesIO(obj) if l.startswith(b'v ')), usecols=(1,2,3))*1000.
    stream = (l.replace(b'/', b' ') for l in BytesIO(obj) if l.startswith(b'f '))
    f = np.loadtxt(stream, dtype=np.int32, usecols=(1,3,5))-1
    require(len(p) == info['source_vertices'] and len(f) == info['source_faces'] and
            f.min() >= 0 and f.max() < len(p), 'Unexpected LOD0 mesh')
    p = to_face(p, info)
    x,y,z = p.T
    valid = (abs(x)<135)&(abs(y)<170)&(z>-270)&(z<30)
    ids,rev = np.unique(f[valid[f].all(1)], return_inverse=True)
    return folder,rig,audit,p[ids],rev.reshape(-1,3)


def raster(p, f, extent=84):
    """Frontmost intersection with integer XY rays. Winding agnostic, no hole fill."""
    side = 2*extent+1
    depth = np.full(side**2, -np.inf)
    t = p[f]
    lo = np.maximum(-extent, np.ceil(t[:,:,:2].min(1)).astype(int))
    hi = np.minimum(extent, np.floor(t[:,:,:2].max(1)).astype(int))
    width,height = np.maximum(0, hi-lo+1).T
    n = width*height
    tri = np.repeat(np.arange(len(t)), n)
    offset = np.arange(len(tri))-np.repeat(n.cumsum()-n,n)
    xy = lo[tri]+np.column_stack([offset%width[tri], offset//width[tri]])
    origin,u,v = t[tri].transpose(1,0,2)
    u,v = u-origin,v-origin
    dx,dy = (xy-origin[:,:2]).T
    det = u[:,0]*v[:,1]-u[:,1]*v[:,0]
    valid = abs(det)>1.e-10
    denom = np.where(valid,det,1.)
    a,b = (dx*v[:,1]-dy*v[:,0])/denom, (dy*u[:,0]-dx*u[:,1])/denom
    valid &= (a>=-1.e-8)&(b>=-1.e-8)&(a+b<=1.+1.e-8)
    z = origin[:,2]+a*u[:,2]+b*v[:,2]
    x,y = (xy[valid]+extent).T
    np.maximum.at(depth, x+side*y,z[valid])
    depth[~np.isfinite(depth)] = np.nan
    x,y = np.meshgrid(np.arange(-extent,extent+1),np.arange(-extent,extent+1))
    return np.dstack([x,y,depth.reshape(side,side)])


def regions(grid):
    x,y,z = np.moveaxis(grid,-1,0)
    return {k:(abs(x)>=a)&(abs(x)<=b)&(y>=c)&(y<=d) for k,(a,b,c,d) in BOXES.items()}


def align(p,f,old,faces):
    # Only the lateral jaw and temples support registration. Do not fit any
    # of the measured central bands or adjust V8 independently.
    x,y,z = p.T
    mask = (abs(x)>=51)&(abs(x)<62)&(abs(y)<44)&(z>-68)&(z<0)
    tri = p[f[mask[f].all(1)]]
    a,b,c = tri.transpose(1,0,2)
    u = np.cross(b-a,c-a)
    samples = bins(tri[u[:,2]>.15*np.linalg.norm(u,axis=1)], 2.)
    return rigid(*samples,old-OFFSET,faces)


def assets(root, key):
    actor,path = pair(root,key,True)
    file = path/(key+'.glb')
    doc,buf = parse(file.read_bytes())
    prim = doc['meshes'][0]['primitives'][0]

    p = channel(doc,buf,prim['attributes']['POSITION']).astype(float)*1000.-np.array(CENTRES[actor])*1000.
    f = channel(doc,buf,prim['indices']).reshape(-1,3)
    require(doc['nodes'][0]['name']==actor and len(p)>0 and np.isfinite(p).all() and
            f.max()<len(p), 'Unexpected AGE mesh')
    x,y,z = p.T
    keep = (abs(x)<96)&(abs(y)<103)&(z>-95)&(z<32)
    # Use all inserts, including the globe. Interior geometry is depth-tested.
    return p,f[keep[f].all(1)],digest(file)


def summary(values):
    a = np.asarray(values)
    require(np.isfinite(a).all(), 'Non-finite metric')
    return dict(n=len(a), mean=float(a.mean()), median=float(np.median(a)),
                p95=float(np.quantile(a,.95))) if len(a) else dict(n=0)


def silhouette(cam, path, p, center):
    """Project the entire scanned head including hair into 8 px horizontal strips."""
    with Image.open(path) as im:
        require(im.mode=='L' and im.size==cam.size, 'Invalid provider mask')
        mask = np.asarray(im)>127
    u,v = cam.project(p).T
    row = np.floor(v/8).astype(int)
    w,h = cam.size
    _,cy = cam.project(center)
    radius = 42*cam.f/np.linalg.norm(cam.C-center)
    err = []
    for i in range(max(0,int((cy-radius)/8)),min(h//8,int((cy+radius)/8))):
        xs = np.where(mask[i*8:(i+1)*8].any(0))[0]
        projected = u[row==i]
        if len(xs)>30 and len(projected)>20:
            for a,b in [(projected.min(),xs[0]),(projected.max(),xs[-1])]:
                if 8<b<w-8:
                    err.append(abs(a-b))
    require(len(err)>10, 'Insufficient visible head contour')
    return summary(err)


def photo(folder,name,info,grid,p):
    """Bilinear grayscale samples in an unmodified photograph, on the same mm lattice."""
    cam = camera(folder,name)
    center = to_world(np.zeros(3),info)
    u,v = cam.project(center)
    with Image.open(folder/(name+'.jpg')) as im:
        x,y = max(0,int(u)-900),max(0,int(v)-900)
        crop = im.crop((x,y,min(im.width,int(u)+900),min(im.height,int(v)+900)))
        gray = np.array(crop.convert('L'),dtype=np.float32)
    contour = silhouette(cam,folder/(name+'.mask.png'),to_world(p,info),center)
    def sample(xyz):
        uv = cam.project(to_world(xyz,info))
        return map_coordinates(gray, np.moveaxis(uv-[x,y],-1,0)[::-1],order=1,cval=np.nan)
    # Estimate self-occlusion from the front surface at 2 mm screen bins.
    # Nearest depth wins. This is a coarse visibility test, not exact ray tracing.
    world = to_world(grid,info)
    uv = cam.project(world)
    depth = (world-cam.C)@cam.R[2]
    cell = np.rint(np.nan_to_num(uv)*np.linalg.norm(center-cam.C)/(2*cam.f)).astype(int)
    _,inv = np.unique(cell.reshape(-1,2),axis=0,return_inverse=True)
    inv = inv.reshape(depth.shape)
    near = np.full(inv.max()+1,np.inf)
    np.minimum.at(near,inv,np.nan_to_num(depth,nan=np.inf))
    visible = depth<near[inv]+3.
    return cam, sample, visible, contour


def correlation(left,right,mask):
    """Unshifted 7x7 mm local ZNCC at 3 mm stride. No optical flow or view fitting."""
    def patches(a):
        return np.lib.stride_tricks.sliding_window_view(a,(7,7))[::3,::3].reshape(-1,49)
    ok = patches(mask).all(1)
    a,b = patches(left)[ok],patches(right)[ok]
    a,b = a-a.mean(1,keepdims=True),b-b.mean(1,keepdims=True)
    num = (a*b).sum(1)
    den = np.linalg.norm(a,axis=1)*np.linalg.norm(b,axis=1)
    # Flat patches provide no evidence of agreement. The denominator floor
    # corresponds to two patches with standard deviations of one gray level.
    return summary(num/np.maximum(49.,den))


def observe(folder,rig,audit,p,grid):
    ref = RIGS[rig['source_pose']][1]
    views = {}
    for name in [ref]+rig['test_cameras']:
        cam,sample,visible,contour = photo(folder,name,rig['scan'],grid,p)
        views[name] = cam,sample,visible,contour
    result = {}
    left = views[ref][1](grid)
    for name in rig['test_cameras']:
        cam,sample,visible,contour = views[name]
        right = sample(grid)
        valid = visible & views[ref][2] & np.isfinite(left+right)
        rho = {k:correlation(left,right,m&valid) for k,m in regions(grid).items()}
        require(all(s['n'] for s in rho.values()), 'Missing photo coverage '+name)
        result[name] = dict(camera_status=audit['cameras'][name]['status'],
                            contour_abs_px=contour,scan_zncc=rho)
    return views,result


def compare(grids,rig,views):
    # Use precisely the same area, including low-correlation patches, in both
    # versions. AGE points are evaluated on corresponding frontal rays.
    scan = grids['scan']
    masks = regions(scan)
    finite = {k:np.isfinite(g[...,2]) for k,g in grids.items()}
    common = np.logical_and.reduce(list(finite.values()))
    stats = {}
    for k,m in masks.items():
        cells = m&common
        require(cells.sum()>=.98*m.sum(), 'Incomplete common support '+k)
        stats[k] = dict(cells=int(m.sum()),missing={v:int((m&~ok).sum()) for v,ok in finite.items()},
                        abs_depth_mm={v:summary(abs(g[cells,2]-scan[cells,2]))
                                      for v,g in grids.items() if v!='scan'})
    ref = RIGS[rig['source_pose']][1]
    left = {v:views[ref][1](g) for v,g in grids.items()}
    camera_stats = {}
    for name in rig['test_cameras']:
        cam,sample,visible,_ = views[name]
        right = {v:sample(g) for v,g in grids.items()}
        valid = common & visible & views[ref][2]
        for v in grids:
            valid &= np.isfinite(left[v]+right[v])
        uv = {v:cam.project(to_world(g,rig['scan'])) for v,g in grids.items()}
        camera_stats[name] = {}
        for k,m in masks.items():
            cells = m&valid
            score = {v:correlation(left[v],right[v],cells) for v in grids}
            require(all(s['n'] for s in score.values()), 'Empty shared photo patches')
            camera_stats[name][k] = dict(zncc=score,
                projected_gap_px={v:summary(np.linalg.norm(p[cells]-uv['scan'][cells],axis=1))
                                  for v,p in uv.items() if v!='scan'})
    return dict(regions=stats,cameras=camera_stats)


def aggregate(cases):
    mean = lambda a: float(np.mean(a))
    out = {}
    for k in BOXES:
        data = [d for case in cases.values() for d in case['models'].values()]
        out[k] = dict(mae_mm={v:mean([d['regions'][k]['abs_depth_mm'][v]['mean'] for d in data])
                            for v in ('v7','v8')})
        for group in ['all','qualified']:
            samples = [d['cameras'][cam][k] for case in cases.values() for d in case['models'].values()
                       for cam,record in case['test'].items() if group=='all' or record['camera_status']=='ok']
            out[k][group] = dict(pairs=len(samples),
                projected_gap_px={v:mean([r['projected_gap_px'][v]['mean'] for r in samples]) for v in ('v7','v8')},
                zncc={v:mean([r['zncc'][v]['median'] for r in samples]) for v in ('scan','v7','v8')})
    return out


def run(root,scan_only=False):
    base = root.parent/'nose-calibration'
    check_inputs(base)
    cases = {}
    baseline = {} if scan_only else read_json(root/'baseline.json')
    for pose in RIGS:
        folder,rig,audit,p,f = source(base,pose)
        grid = raster(p,f)
        views,test = observe(folder,rig,audit,p,grid)
        models = {}
        cases[pose] = dict(test=test, reference=RIGS[pose][1], models=models,
            expression=rig['scan']['expression'], prior_basis_pose=pose!=SECOND_POSE,
            inventory_sha256=digest(folder/'inventory.json'), world_sha256=rig['world_sha256'],
            result_sha256=RIGS[pose][2], audit_sha256=RIGS[pose][3])
        for name,r in test.items():
            print(pose,name,r['camera_status'],'median contour px',round(r['contour_abs_px']['median'],2),
                  'median ZNCC',{k:round(v['median'],3) for k,v in r['scan_zncc'].items()},flush=True)
        if scan_only:
            continue
        for key in KEYS:
            old,faces,v7 = assets(root.parent/'face-v7-review',key)
            new,new_faces,v8 = assets(root,key)
            require(v7==baseline[key]['model'] and v7!=v8,'Expected distinct V7 and V8 assets')
            rot,t = align(p,f,old,faces)
            def mapped(x,tri):
                return raster(rot.inv().apply(x-OFFSET-t),tri)
            grids = dict(scan=grid,v7=mapped(old,faces),v8=mapped(new,new_faces))
            d = compare(grids,rig,views)
            d.update(v7_sha256=v7,v8_sha256=v8,rotation_rad=rot.as_rotvec().tolist(),translation_mm=t.tolist())
            models[key] = d
            print(pose,key,'mean absolute frontal depth (mm)',
                  {k:[round(s['mean'],3) for s in region['abs_depth_mm'].values()]
                   for k,region in d['regions'].items()},flush=True)
    return dict(version=8,source=PAGE,license=LICENSE,
        credit='HSRD-100 by Digital Reality Lab (www.digitalrealitylab.com), CC BY 4.0. '
               'Registered and resampled local geometry, calibrated photo comparison for AGE.',
        limits='Existing neutral full-body photogrammetry, both identities previously used. '
               'Held out for AGE only. The vendor could use all cameras. Models are different people. '
               'Window depth is sensitive to registration, pose and identity. No material or expression score.',
        method=dict(boxes_abs_x_y_mm=BOXES, grid_pitch_mm=1,
            pose='Fit only V7 by 12-step rigid ICP at 51<=abs(x)<62, abs(y)<44 mm, no scale. '
                 'Apply the same inverse pose and initial offset to both neutral GLB meshes.',
            initial_offset_mm=OFFSET.tolist(),
            depth='Frontmost triangle per shared frontal ray, inserts included. Counts for missing rays retained.',
            projected_gap_px='Brown3 distance in image between model and scan intersections on one frontal ray. '
                             'Not an independently annotated image landmark residual.',
            zncc='Median regularized 7x7 grayscale patch correlation at stride 3 mm between anchor and '
                 'test images sampled via each surface. Common approximate scan visibility. No alignment search.',
            contour='Absolute L/R extents of scan vertices vs original foreground mask in 8 px stripes '
                    'within nominal +/-42 mm of tip height. Includes hair and occlusion.',
            aggregation='Unweighted mean of model/scan pairs for depth and model/camera pairs for images. '
                        'Qualified excludes only V4 camera audit failures, all raw results retained.'),
        summary={} if scan_only else aggregate(cases),cases=cases)


if __name__ == '__main__':
    cli = ArgumentParser(description=__doc__)
    cli.add_argument('root',type=Path,help='face-v8-review')
    cli.add_argument('--write',action='store_true',help='Create a fresh result. Otherwise verify.')
    cli.add_argument('--scan-only',action='store_true',help='Check only matched real captures, no AGE assets')
    args = cli.parse_args()
    root = args.root.resolve()
    folder = root.parent/'face-v8-lab'/'calibration'
    dest = folder/('scan.json' if args.scan_only else 'report.json')
    data = run(root,args.scan_only)
    if not args.scan_only and (folder/'scan.json').exists():
        previous = read_json(folder/'scan.json')['cases']
        for pose,case in data['cases'].items():
            require(previous[pose]==dict(case,models={}), 'Changed scan-only evidence '+pose)
    if args.write:
        dest.parent.mkdir(parents=True,exist_ok=True)
        write_json(dest,data)
    else:
        import json
        require(json.loads(json.dumps(data,allow_nan=False))==read_json(dest),'Changed calibration results')
    print(dest)
