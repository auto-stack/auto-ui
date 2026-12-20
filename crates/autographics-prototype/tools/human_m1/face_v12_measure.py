"""Independent subpixel contours, named 3D anchors and depth visibility vs actual AGE masks."""
from argparse import ArgumentParser
from pathlib import Path
from concurrent.futures import ProcessPoolExecutor
import numpy as np
from PIL import Image
from bake import WORK
from face_v8_cal_preview import raster
from face_v10 import save
from face_v12 import angles,view,MODES
from face_v12_projection import (ACTORS,ROWS,PLAN,SIDE,inputs,mesh,edges,reference,rig,
                                 matrix,project,frame,kind_for,score,yaw_calibration)
from mv_measure import read_json,digest
from verify import require


def depth(xy,z,f):
    a,b,c=xy[f].transpose(1,0,2)
    u,v=b-a,c-a
    front=u[:,0]*v[:,1]<u[:,1]*v[:,0]
    # Sample at raw 2x SSAA mask pixels 2, 6, ... (centres 2.5, 6.5, ...).
    return raster((2*xy-.5)/4,z,None,f[front],(SIDE//2,SIDE//2),depth_only=True)


def validate(dest,k,name,pred,checksum):
    folder=dest/'frames'
    report=read_json(folder/'report.json')
    row,=[r for r in report['shots'] if r['name']==name]
    path=folder/row['subject_masks'][k]
    require(digest(path)==checksum,'Mask changed')
    with Image.open(path) as im:
        observed=(np.asarray(im.convert('L'))>128)[2::4,2::4]
    require(pred.shape==observed.shape and observed.sum()>10000,'Bad coverage')
    iou=float((observed&pred).sum()/(observed|pred).sum())
    require(iou>=PLAN['mask_min_iou'],f'AGE vs CPU mask drift {dest} {name} {iou:.6f}')
    return iou


def anchors(xy,z,buffer):
    stats={}
    for name,i in ROWS.items():
        # Visibility is approximate at tangencies. Coordinates are the
        # original continuous projection, independent of this depth test.
        x,y=np.rint((xy[i]-1.25)/2.).astype(int)
        require(0<=x<buffer.shape[1] and 0<=y<buffer.shape[0],'Anchor out of bounds')
        d=buffer[y,x]
        gap=None if not d else float(z[i]-1./d)
        stats[name]=dict(xy=xy[i].tolist(),depth_mm=float(z[i]),gap_mm=gap,
                         visible=gap is not None and abs(gap)<=2.)
    return stats


def compare(work,k,write):
    root=work/'face-v12-lab/actors'/k
    inputs(work,k)
    measure(root,work,k,write,MODES,{'old':['styled11'],'bare':['groom11','styled']},['geometry'])


def measure(root,work,k,write,modes,pairs,identical,frozen=None):
    """Use the original camera frame for all descendants, never re-align a new variant."""
    build=read_json(root/'build.json')
    renders=read_json(root/'renders.json')
    require(renders['renderer']==PLAN['age12_sha256'],'Wrong renderer')
    def load(mode):
        path=root/mode/(k+'.glb')
        require(digest(path)==build['assets'][mode]['sha256']==renders['cases'][mode]['source'],
                'Mesh and masks are not paired')
        return mesh(path.read_bytes(),k)
    base,f=load('old')
    if frozen is None:
        calibration=yaw_calibration(work,k,base,f)
        require(calibration==build['shape']['yaw'],'Recalibration drift')
    else:
        calibration=frozen['calibration']
    ed=edges(f[(base[:,1]>-106)[f].all(1)])
    full={}
    for mode in modes:
        if mode in pairs:
            p,tri=load(mode)
            require(np.array_equal(tri,f),'Changed head topology')
            full[mode]=(p,f)
            for hair in pairs[mode]:
                q,g=load(hair)
                require(np.array_equal(q[:len(p)],p) and np.array_equal(g[:len(f)],f)
                        and g[len(f):].min()>=len(p),'Groom moved vertices')
                full[hair]=(q[len(p):],g[len(f):]-len(p))
    for mode in identical:
        g,faces=load(mode)
        require(np.array_equal(g,full['bare'][0]) and np.array_equal(faces,f),'Geometry changed with materials')
    shots={}
    def check(mode,d):
        return validate(root/mode,k,name,d>0,renders['cases'][mode]['masks'][name])
    for a in angles(calibration['yaw']):
        name=view(a)
        params=matrix(k,rig(k,a))
        kind=kind_for(a)
        r=reference(work,k,kind)
        reg=frame(k,a,base,ed) if frozen is None else np.array(frozen['views'][name]['frame'])
        record=dict(angle=a,kind=kind,frame=reg.tolist(),cases={},iou={},hair={})
        for mode,hairs in pairs.items():
            xy,z=project(full[mode][0],params)
            d=depth(xy,z,f)
            record['iou'][mode]=check(mode,d)
            if mode=='bare':
                for variant in identical:
                    record['iou'][variant]=check(variant,d)
                    require(renders['cases'][variant]['masks'][name]==renders['cases']['bare']['masks'][name],
                            'Material altered coverage')
            stats=score(xy,ed,reg,r,kind)
            stats['anchors']=anchors(xy,z,d)
            stats['malar_span_px']=float(abs(xy[ROWS['cheek_l'],0]-xy[ROWS['cheek_r'],0]))
            record['cases'][mode]=stats
            for hair in hairs:
                hairp,hairf=full[hair]
                hd=depth(*project(hairp,params),hairf)
                union=np.maximum(d,hd)
                record['iou'][hair]=check(hair,union)
                occluded=(hd>d)&(d>0)
                band=((np.arange(len(d))*2+1.25-reg[1])/reg[2])[:,None]
                mid=(band>=.435)&(band<.71)&(d>0)
                record['hair'][hair]=dict(cover_pct=float(100.*occluded.sum()/(d>0).sum()),
                    middle_pct=float(100.*occluded[mid].mean()),anchors=anchors(xy,z,union))
        if frozen is not None:
            require(record['cases']['old']==frozen['views'][name]['cases']['bare'],'Baseline projection drift')
        shots[name]=record
        print(k,name,*[round(x['mae_pp'],4) for x in record['cases'].values()],
              round(min(record['iou'].values()),6),flush=True)
    result=dict(actor=k,build=digest(root/'build.json'),renders=digest(root/'renders.json'),
                calibration=calibration,views=shots,refs={})
    for kind in ('front','oblique','profile'):
        ref=reference(work,k,kind)
        result['refs'][kind]={key:v.tolist() if isinstance(v,np.ndarray) else v for key,v in ref.items()}
    save(root/'measurement.json',result,write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    with ProcessPoolExecutor(max_workers=2) as pool:
        jobs=[pool.submit(compare,args.work.resolve(),k,args.write) for k in ACTORS]
        for job in jobs:
            job.result()
