"""Matched HSRD photo/LOD0 camera check and cross-identity bare facial depth.

Pin the existing V4 camera split. Compare both actors to both subjects with
one translation to the nasal tip, no scale, ICP or detected image points.
"""
from argparse import ArgumentParser
from pathlib import Path
from tempfile import TemporaryDirectory
import numpy as np
from bake import WORK
from face_v8_cal_preview import CREDIT
from face_v8_calibration import RIGS,source,summary,raster
from face_v9_camera import crop,viewport,shot
from face_v9_surface_review import record
from face_v10 import save
from face_v12_projection import ACTORS,PLAN,ROWS,mesh
from mv_measure import digest,read_json
from nose_calibrated import camera
from verify import require


def grids(p,f):
    result={}
    for a in (-45,0,45):
        s,c=np.sin(np.radians(a)),np.cos(np.radians(a))
        result[str(a)]=raster(p@np.array([[c,0,s],[0,1,0],[-s,0,c]]),f,extent=68)
    return result


def compare(scan,bases):
    out={}
    for angle,grid in scan.items():
        x,y,z=np.moveaxis(grid,-1,0)
        # Same central window in the tip-centred orthographic frame. Avoid
        # ears, neck and the grazing-side background in the oblique views.
        zone=(abs(x)<=42 if angle=='0' else (x*np.sign(int(angle))>=-7)&(abs(x)<=45))
        zone&=(y>=-49)&(y<=43)
        ok=zone&np.isfinite(z)
        for sample in bases.values():
            ok&=np.isfinite(sample[angle][...,2])
        coverage=float(ok.sum()/zone.sum())
        require(coverage>.92,'Insufficient shared rays')
        stats={m:summary(abs(v[angle][...,2][ok]-z[ok])) for m,v in bases.items()}
        out[angle]=dict(coverage=coverage,depth_mm=stats)
    return out


def run(work,write,replay,version=12):
    require(version in (12,13,14),'Unknown portrait version')
    root=work/f'face-v{version}-lab'
    out=root/'calibration'
    age=root/'runtime/age-asset.exe'
    require(digest(age)==PLAN['age12_sha256'],'Wrong AGE build')
    bases={}
    result=dict(credit=CREDIT,renderer=digest(age),scans={},actors={})
    for k in ACTORS:
        folder=root/'actors'/k
        for mode in ('old','bare'):
            path=folder/mode/(k+'.glb')
            name=k+'_'+mode
            result['actors'][name]=digest(path)
            require(digest(path)==read_json(folder/'build.json')['assets'][mode]['sha256'],'Stale model')
            p,f=mesh(path.read_bytes(),k)
            bases[name]=grids(p-p[ROWS['tip']],f)
    for pose in RIGS:
        folder,rig,audit,p,f=source(work/'nose-calibration',pose)
        ids,tri=crop(p,f)
        scan=p[ids]
        info=rig['scan']
        archive=(folder if RIGS[pose][0]!='.' else work/'nose-donors')/(pose+'.first')
        require(digest(archive)==info['first_entry_sha256'],'Scan archive hash changed')
        require(np.linalg.norm(scan[scan[:,2].argmax()])<1.,'Scan tip registration drift')
        cameras=audit['qualified_holdout_cameras']
        require(set(cameras)=={k for k in rig['test_cameras'] if audit['cameras'][k]['status']=='ok'},
                'Changed camera list')
        item=dict(depth=compare(grids(scan,tri),bases),cameras={},
                  excluded=sorted(set(rig['test_cameras'])-set(cameras)),source=info['first_entry_sha256'])
        result['scans'][pose]=item
        for key in cameras:
            original=folder/(key+'.jpg')
            require(digest(original)==rig['input_sha256'][original.name],'Stale photo')
            cam=camera(folder,key)
            frame=viewport(cam,info)
            _,origin,window,start,end=frame
            dst=out/pose/key
            image=dst/'clay.png'
            rec=dst/'check.json'
            if write or replay:
                if write:
                    dst.mkdir(exist_ok=True,parents=True)
                with TemporaryDirectory(dir=out) as cache:
                    tmp=Path(cache)/'clay.png'
                    check=shot(age,work/'face-v8-review/before',cam,info,*frame,scan,tri,tmp)
                    record(image,tmp.read_bytes(),write)
                    save(rec,check,write)
            check=read_json(rec)
            require(digest(image)==check['frame_sha256'] and check['mask_iou']>.995,'Stale scan or bad mask')
            print(pose,key,check['mask_iou'],flush=True)
            item['cameras'][key]=dict(check=check,photo=digest(original),
                file='../../'+original.relative_to(work).as_posix(),size=list(map(int,cam.size)),
                origin=origin.tolist(),window=window.tolist(),start=start.tolist(),end=end.tolist())
    require(sum(len(s['cameras']) for s in result['scans'].values())==6,'Incomplete set')
    save(out/'report.json',result,write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--write',action='store_true')
    cli.add_argument('--replay',action='store_true')
    cli.add_argument('--version',type=int,choices=(12,13,14),default=12)
    args=cli.parse_args()
    run(args.work.resolve(),args.write,args.replay,args.version)
