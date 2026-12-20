"""Use GazeMining participant P01's public screen-position samples, not the stimulus."""
from pathlib import Path
import json
import numpy as np
from bake import atom,call,shot,WORK
from face_v11 import TARGETS
from face_v11_eye_review import camera
from face_v11_video import BATCH,manifest,record
from face_v13_eye import GAZE
from mv_measure import read_json,digest
from nose_v5_mesh import parse,repack
from nose_views import CENTRES
from verify import require

SCRIPT=Path(__file__).with_suffix('.at')
SIZE=(704,240)
FPS=32
COUNT=128
START,END=8,104
CREDIT='R. Menges, GazeMining 1.0.2, CC0, doi:10.5281/zenodo.5031618, via Gaze Studio. Left gaze retimed to 32 fps. Blink is authored.'
CUES=((0,'起始过渡'),(START,'P01 · 实测左眼轨迹'),(END,'回正过渡'),(112,'程序化眨眼'))
PATH='eye/numeric.first'


def source(work=WORK,fetch=False):
    cfg=read_json(SCRIPT)
    path=work/'face-v14-lab'/PATH
    if fetch and not path.exists():
        from urllib.request import urlopen,Request
        request=Request(cfg['api'],headers={'Accept':'application/vnd.github.raw+json','Accept-Encoding':'identity'})
        with urlopen(request,timeout=30) as r:
            require(int(r.headers['Content-Length'])==cfg['file_bytes'],'Unexpected dataset size')
            data=r.read(cfg['prefix_bytes'])
        from hashlib import sha256
        require(sha256(data).hexdigest()==cfg['sha256'],'Unexpected data digest')
        record(path,data,True)
    require(path.stat().st_size==cfg['prefix_bytes'] and digest(path)==cfg['sha256'],'Changed gaze slice')
    raw=path.read_bytes()
    # Keep only complete records in this validated prefix, not the incomplete last row.
    data=json.loads(raw[:raw.rindex(b'},{"t":')+1]+b']}')
    require(data['recordedEye']=='left' and data['id']=='gazemining-p1-amazon'
            and [data['width'],data['height']]==[1024,768] and len(data['samples'])==1093,
            'Unexpected recording')
    rows=data['samples']
    require(all(p['participant']=='P01' and p['valid'] for p in rows),'Invalid recording')
    return np.array([[p['t']*1.e-6,p['x'],p['y']] for p in rows],float)


def keys(points):
    """Fixed screen-to-angle mapping. Solve consecutive two-target sectors including rest."""
    require(points.ndim==2 and points.shape[1]==3 and np.isfinite(points).all()
            and np.all(np.diff(points[:,0])>0.),'Invalid gaze timing')
    t=np.arange(COUNT+1)/FPS
    sample=6.25+np.arange(END-START)/FPS
    stamps=points[:,0]
    lo=np.searchsorted(stamps,sample[0])-1
    hi=np.searchsorted(stamps,sample[-1],side='right')
    require(lo>=0 and hi<len(points) and np.max(np.diff(stamps[lo:hi+1]))<.05,'Missing gaze support')
    xy=np.stack([np.interp(sample,stamps,a) for a in points[:,1:].T],axis=1)
    angles=(xy-[512,384])*[.012,-.012]+[3.2,0.]
    w=np.zeros((len(t),len(TARGETS)))
    found=np.zeros(len(sample),bool)
    for name in ('look_up','look_down'):
        a=np.array([GAZE['gaze'],GAZE[name]])
        z=angles@np.linalg.inv(a)
        ok=(z>=0.).all(1)&(z.sum(1)<=1.)
        ids=START+np.where(ok)[0]
        w[ids,TARGETS.index('gaze')]=z[ok,0]
        w[ids,TARGETS.index(name)]=z[ok,1]
        found|=ok
    require(found.all(),'Outside the calibrated channel span')
    def ramp(u):
        return u**3*(10.+u*(-15.+6.*u))
    w[:START]=w[START]*ramp(np.arange(START)/START)[:,None]
    w[END:112]=w[END-1]*ramp(np.arange(8,0,-1)/9)[:,None]
    w[112:117,TARGETS.index('blink')]=ramp(np.arange(5)/4.)
    w[117:126,TARGETS.index('blink')]=ramp(np.arange(8,-1,-1)/8.)
    require((w>=0.).all() and (w.sum(1)<=1.).all() and not w[[0,-1]].any(),'Invalid eye timing')
    info=dict(start_s=6.25,stop_s=9.25,measured_start_frame=START,measured_end_exclusive=END,
              retained=int(((stamps>=6.25)&(stamps<9.25)).sum()),source_rows=len(points),
              max_bracket_ms=float(np.max(np.diff(stamps[lo:hi+1]))*1000.),
              t=sample.tolist(),xy=xy.tolist(),design_deg=angles.tolist())
    return t.astype('<f4')[:,None],w.astype('<f4'),info


def retime(blob,work=WORK):
    t,m,_=keys(source(work))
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
    data=retime(old.read_bytes(),work)
    _,_,info=keys(source(work))
    manifest(folder.parent/'trajectory.json',dict(**info,source=digest(work/'face-v14-lab'/PATH),config=digest(SCRIPT)),write)
    dest=folder/mode/k
    if write:
        dest.mkdir(parents=True,exist_ok=True)
    model=dest/(k+'.glb')
    record(model,data,write)
    record(dest/'stage.age3d.at',(src/'bare/stage.age3d.at').read_bytes(),write)
    exe=work/'face-v14-lab/runtime/age-asset.exe'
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
    require(len(set(png))>30 and png[0]==png[-1] and png[116]==png[117] and png[0]!=png[116],
            'Eye exercise frozen, inconsistent or not loopable')
    hashes=dict(source=digest(old),rendered=digest(model),script=digest(SCRIPT),numeric=digest(work/'face-v14-lab'/PATH),
                renderer=digest(exe),png=png,batches=batches)
    manifest(dest/'capture.json',hashes,write)
    print(mode,k,len(png),len(set(png)),flush=True)
    return frames


if __name__=='__main__':
    from argparse import ArgumentParser
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--fetch',action='store_true')
    args=cli.parse_args()
    print(keys(source(fetch=args.fetch))[2]['retained'])
