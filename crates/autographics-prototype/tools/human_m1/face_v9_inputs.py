"""V9 training-only correspondence extraction. Never observe validation photographs here."""
from argparse import ArgumentParser
from pathlib import Path
import numpy as np
from PIL import Image
from scipy.spatial.transform import Rotation

from bake import WORK, write_json
from face_observe import MODEL_SHA256, observe
from face_v8_calibration import (RIGS, OFFSET, source, to_face, to_world,
                                 raster, assets, align, check_inputs)
from mv_measure import read_json, digest, rgb
from nose_calibrated import camera, triangulate
from nose_views import CENTRES
from verify import require

ACTORS=dict(zip(RIGS,('f1','m1')))
POINTS=('eye_l','eye_r','eye_inner_l','eye_inner_r','eye_outer_l','eye_outer_r',
        'nose_root','nose_tip','nose_base','ala_l','ala_r','mouth_l','mouth_r',
        'mouth_center','lip_top','lip_bottom','brow_l','brow_r','chin')


def split(rig):
    fit=rig['fit_cameras']
    test=rig['test_cameras']
    require(len(set(fit))==len(fit)>=3 and test and not set(fit)&set(test),
            'Require distinct training and withheld cameras')
    return fit


def detect(folder,rig):
    cameras={}
    info=rig['scan']
    images={}
    mid=to_world(np.array([0.,22.,-30.]),info)
    for name in split(rig):
        cam=camera(folder,name)
        centre=cam.project(mid)
        radius=cam.f/np.linalg.norm(cam.C-mid)*148.
        box=np.r_[np.maximum(0,centre-radius),np.minimum(cam.size,centre+radius)].astype(int)
        with Image.open(folder/(name+'.jpg')) as im:
            arr=np.asarray(im.crop(tuple(box)).convert('RGB'))
        obs=observe(arr,'face')
        if obs['reason']=='view_mismatch':
            obs=observe(arr,'oblique')
        images[name]=dict(ok=obs['ok'],why=obs['reason'],yaw=obs['yaw_deg'],crop=box.tolist(),
                          points={k:(box[:2]+obs['points'][k]).tolist() for k in POINTS if obs['ok']})
        if obs['ok']:
            cameras[name]=cam
    require(len(cameras)>=3,'Not enough calibrated detections')
    xyz={}
    for n in POINTS:
        rays={k:images[k]['points'][n] for k in cameras}
        pos,angle=triangulate(cameras,rays)
        residual={k:float(np.linalg.norm(cam.project(pos)-rays[k])) for k,cam in cameras.items()}
        xyz[n]=dict(point=to_face(pos,info).tolist(),span_deg=angle,
                    residual_px=residual,median_px=float(np.median(list(residual.values()))))
    return images,xyz


def anchors(base,key,vertices,faces):
    # Back-project the V8 neutral frame onto the registered mesh itself.
    shot=read_json(base/'after'/(key+'_whole.json'))['shots'][0]
    im=base/'whole/after'/key/'front.png'
    obs=observe(rgb(im),'face')
    require(obs['ok'] and shot['name']=='front' and shot['time']==0 and
            shot['eye'][:2]==shot['target'][:2],'Expected front view')
    eye=1000.*(np.array(shot['eye'])-CENTRES[key])
    focal=512./np.tan(np.deg2rad(shot['fov']*.5))
    xy=(np.array([obs['points'][k] for k in POINTS])-512.)*[1.,-1.]/focal
    from scipy.ndimage import map_coordinates, median_filter
    # A 1 mm ray can land behind a submillimetre mouth opening. Only smooth
    # landmark back-projection, never the reference or evaluation depths.
    depth=median_filter(raster(vertices,faces,105)[...,2],size=3)
    z=np.zeros(len(xy))
    for _ in range(8):
        uv=eye[:2]+(eye[2]-z[:,None])*xy
        d=map_coordinates(depth,uv.T[::-1]+105.,order=1,cval=np.nan)
        z=np.where(np.isfinite(d),d,z)
    return np.c_[uv,z]


def load(work,pose):
    key=ACTORS[pose]
    base=work/'face-v8-review'
    folder,rig,audit,p,f=source(work/'nose-calibration',pose)
    old,faces,_=assets(work/'face-v7-review',key)
    rot,t=align(p,f,old,faces)
    v,tri,sha=assets(base,key)
    require(sha==read_json(base/'shape.json')[key]['glb_sha256'],'Changed V8 GLB')
    images,target=detect(folder,rig)
    src=rot.inv().apply(anchors(base,key,v,tri)-OFFSET-t)
    result=dict(pose=pose,actor=key,version=9,glb_sha256=sha,detector_sha256=MODEL_SHA256,
                baseline_frame=digest(base/'whole/after'/key/'front.png'),
                rotation_rad=rot.as_rotvec().tolist(),translation_mm=t.tolist(),
                training=images,points={k:dict(source=pt.tolist(),**target[k]) for k,pt in zip(POINTS,src)},
                inventory_sha256=digest(folder/'inventory.json'))
    return result,raster(p,f,100)


def mapped(rec,q,inverse=False):
    rot=Rotation.from_rotvec(rec['rotation_rad'])
    t=rec['translation_mm']
    return rot.apply(q)+OFFSET+t if inverse else rot.inv().apply(q-OFFSET-t)


def main(work,write):
    check_inputs(work/'nose-calibration')
    for pose in ACTORS:
        rec,grid=load(work,pose)
        dest=work/'face-v9-lab'/'registered'/pose
        if write:
            dest.mkdir(exist_ok=True,parents=True)
            write_json(dest/'anchors.json',rec)
            with (dest/'scan.npy').open('xb') as h:
                np.save(h,grid)
        require(read_json(dest/'anchors.json')==rec and
                np.array_equal(np.load(dest/'scan.npy',allow_pickle=False),grid,equal_nan=True),'Input drift')
        print(pose,{k:round(v['yaw'],1) if v['ok'] else v['why'] for k,v in rec['training'].items()})
        for k,v in rec['points'].items():
            print(k,np.round(v['source'],1),np.round(v['point'],1),round(v['median_px'],1))


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    main(args.work.resolve(),args.write)
