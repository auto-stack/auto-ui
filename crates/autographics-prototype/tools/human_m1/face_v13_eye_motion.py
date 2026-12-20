"""Independent V12/V13 eye exercise. Keep the original 13 deltas and both releases untouched."""
from pathlib import Path
import numpy as np
from bake import atom,call,shot
from face_v11 import TARGETS
from face_v11_eye_review import camera
from face_v11_video import BATCH,manifest,record
from mv_measure import digest,read_json
from nose_v5_mesh import parse,repack
from nose_views import CENTRES
from verify import require

SCRIPT=Path(__file__).with_suffix('.at')
SIZE=(704,240)
FPS=32
COUNT=128
CUES=((0,'注视'),(9,'侧向扫视'),(29,'眨眼'),(39,'下视'),(65,'转向上方'),(91,'眨眼'),(106,'横向追随'))


def keys(points):
    """Sample minimum-jerk ramps, including the neutral closing key."""
    a=np.asarray(points,dtype=float)
    require(a.ndim==2 and a.shape[1]==5 and len(a)>=2 and np.isfinite(a).all(),'Invalid waypoint')
    times=a[:,0]
    w=a[:,1:]
    require(times[0]==0. and times[-1]==COUNT and np.all(np.diff(times)>0.) and
            np.equal(times,np.rint(times)).all() and not w[[0,-1]].any() and (w>=0).all() and
            (w.sum(1)<=1.).all() and (np.count_nonzero(w,axis=1)<=1).all(),'Invalid eye timing')
    t=np.arange(COUNT+1)
    i=np.searchsorted(times,t,side='right').clip(1,len(times)-1)
    step=((t-times[i-1])/(times[i]-times[i-1]))[:,None]
    u=step**3*(10.+step*(-15.+6.*step))
    weights=w[i-1]*(1.-u)+w[i]*u
    require((np.count_nonzero(weights,axis=1)<=1).all(),'Use neutral before changing target')
    m=np.zeros((len(t),len(TARGETS)),dtype='<f4')
    m[:,[TARGETS.index(x) for x in ('gaze','look_up','look_down','blink')]]=weights
    return t.astype('<f4')[:,None]/FPS,m


def retime(blob):
    plan=read_json(SCRIPT)
    require(plan['fps']==FPS and plan['length']==COUNT,'Changed eye exercise')
    t,m=keys(plan['waypoints'])
    doc,buf=parse(blob)
    mesh,=doc['meshes']
    clip,=doc['animations']
    r,w=clip['samplers']
    require(mesh['extras']['targetNames']==list(TARGETS) and r['input']==w['input'] and
            [c['target']['path'] for c in clip['channels']]==['rotation','weights'] and
            all(s.get('interpolation','LINEAR')=='LINEAR' for s in (r,w)),'Unregistered rig')
    rotations=np.tile(np.array([0,0,0,1],dtype='<f4'),(len(t),1))
    return repack(doc,buf,{r['input']:t,r['output']:rotations,w['output']:m.reshape(-1,1)})


def sample(work,folder,k,mode,write):
    src=work/('face-'+mode+'-lab')/'actors'/k
    old=src/'bare'/(k+'.glb')
    require(digest(old)==read_json(src/'build.json')['assets']['bare']['sha256'],'Stale bare head')
    data=retime(old.read_bytes())
    dest=folder/mode/k
    if write:
        dest.mkdir(parents=True,exist_ok=True)
    model=dest/(k+'.glb')
    record(model,data,write)
    record(dest/'stage.age3d.at',(src/'bare/stage.age3d.at').read_bytes(),write)
    exe=work/'face-v13-lab/runtime/age-asset.exe'
    cfg=camera(work,k)
    cfg.update(width=SIZE[0],height=SIZE[1])
    center=np.array(CENTRES[k])+[0.,.039,-.010]
    ref=shot('eye',0,0,center,.27,10.4,0.)
    frames=[]
    batches=[]
    for start in range(0,COUNT,BATCH):
        name='eyes_'+str(start)
        cfg['shots']=[dict(ref,name='e'+str(i),time=i/FPS,subjects=[k]) for i in range(start,start+BATCH)]
        scene=dest/(name+'.age3d.at')
        if write and not scene.exists():
            atom(exe,dest,name,cfg)
        require(read_json(dest/(name+'.json'))==cfg,'Changed eye exercise camera')
        path=dest/name
        report=path/'report.json'
        if write and (not report.exists() or read_json(report).get('status')=='pending'):
            call(exe,dest,'check',scene.name,path,'--ssaa',2)
        rows=read_json(report)
        require(rows['passed'] and rows['size']==list(SIZE) and rows['ssaa']==2 and
                len(rows['shots'])==BATCH,'Invalid exercise batch')
        for obs,req in zip(rows['shots'],cfg['shots']):
            require(obs['name']==req['name'] and obs['file']==req['name']+'.png' and
                    abs(obs['time']-req['time'])<1.e-5 and obs['subjects'][k]>0 and
                    not obs['inspection']['failures'],'Invalid eye exposure')
            frames.append(path/obs['file'])
        batches.append(dict(scene=digest(scene),report=digest(report),
                            adapter=rows['adapter'],backend=rows['backend']))
    png=[digest(p) for p in frames]
    require(len(set(png))>30 and png[0]==png[-1] and png[32]==png[94] and png[0]!=png[32],
            'Eye exercise frozen, inconsistent or not loopable')
    hashes=dict(source=digest(old),rendered=digest(model),script=digest(SCRIPT),
                renderer=digest(exe),png=png,batches=batches)
    manifest(dest/'capture.json',hashes,write)
    print(mode,k,len(png),len(set(png)),flush=True)
    return frames
