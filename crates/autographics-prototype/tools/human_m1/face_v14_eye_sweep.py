"""Independent contact check at every displayed frame of the 128-frame eye trial."""
from argparse import ArgumentParser
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from hashlib import sha256
import numpy as np
from bake import WORK
from face_v8_contacts import evaluate
from face_v9_surface_check import identify,load
from face_v10 import save
from face_v10_check import readback
from face_v11 import TARGETS
from face_v13_eye_review import measure
from face_v14_eye_motion import COUNT,FPS,retime
from mv_measure import read_json,digest
from verify import require


def check(work,k,mode,write):
    folder=work/'face-v14-lab/eye/saccade'/mode/k
    src=work/('face-'+mode+'-lab/actors')/k
    model=folder/(k+'.glb')
    blob=retime((src/'bare'/(k+'.glb')).read_bytes(),work) if write and not model.exists() else model.read_bytes()
    require(blob==retime((src/'bare'/(k+'.glb')).read_bytes(),work),'Wrong diagnostic clip')
    a,d,tri,_=load((work/'face-v9-lab/surface/after'/(k+'.glb')).read_bytes(),k)
    data=readback(blob,k,names=TARGETS)
    p,m,f,(t,w)=data
    require(len(t)==COUNT+1 and np.allclose(t,np.arange(len(t))/FPS)
            and np.array_equal(f[:len(tri)],tri),'Wrong exercise timing or topology')
    tags=dict(identify(a,d,tri))['orbital']
    tags=np.r_[tags,np.full(len(p)-len(a),-1)].astype(int)
    poses=evaluate(data,'orbital',tags,t[:-1],use_track=True)['poses']
    peaks={name:max(row['counts'][name] for row in poses) for name in poses[0]['counts']}
    bad=[r['time_s'] for r in poses if any(r['flips'].values()) or r['degenerate']]
    geom=measure(blob,k,read_json(src/'build.json')['eye'])
    print(k,mode,peaks,bad,geom['shell_max_separation_mm'],flush=True)
    require(len(poses)==COUNT and not bad and not peaks['skin_skin'],'Dynamic contact regression')
    save(folder/'contacts.json',dict(source=sha256(blob).hexdigest(),poses=poses,peak_counts=peaks,
        max_separation_mm=geom['shell_max_separation_mm']),write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    with ProcessPoolExecutor(max_workers=4) as pool:
        jobs=[pool.submit(check,args.work.resolve(),k,mode,args.write)
              for mode in ('v14','v13') for k in ('m1','f1')]
        for job in jobs:
            job.result()
