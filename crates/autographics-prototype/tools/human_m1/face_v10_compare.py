"""V10 optics ablation and independent, same-camera image and motion comparisons."""
from argparse import ArgumentParser
from pathlib import Path
import numpy as np
from bake import WORK
from face_v8_compare import portrait,errors,VIEWS
from face_v9_surface_check import load
from face_v9_surface_review import record
from face_v10 import PEOPLE,REAL,rig,render,sources,save
from face_v10_blind import heldout_motion
from face_v10_check import readback
from face_v10_motion import marks
from mv_measure import digest,read_json,rgb
from nose_v5_mesh import parse,channel,repack
from verify import require


def flat(blob):
    doc,buf=parse(blob)
    pr=doc['meshes'][0]['primitives'][0]
    idx=pr['attributes']['TEXCOORD_0']
    uv=channel(doc,buf,idx).copy()
    eye=(abs(uv[:,0]-.70)<.031)&(abs(uv[:,1]-.045)<.031)
    require(eye.sum()==7168,'Wrong optical chart')
    uv[eye,0]-=.10
    return repack(doc,buf,{idx:uv})


def controls(work,exe,write):
    lab=work/'face-v10-lab'
    for key,actor in PEOPLE.items():
        if key in REAL:
            continue
        src=lab/'actors'/key
        # The V8 profile ruler is normalised by bare crown height. A hairstyle
        # changes that ruler. Keep a separate, precisely matched bare capture.
        for mode in (('bare','flat') if key==actor else ('bare',)):
            dest=lab/mode/key
            cfg=rig(work,key)
            cfg['shots']=[s for s in cfg['shots'] if s['name'] in ('front','left','profile','down','up','gaze')]
            record(dest/'stage.age3d.at',(src/'stage.age3d.at').read_bytes(),write)
            blob=(src/'base.glb').read_bytes()
            record(dest/(actor+'.glb'),blob if mode=='bare' else flat(blob),write)
            render(exe,dest,cfg,write)
            print(mode,key,flush=True)


def ablation(lab,key):
    result={}
    for name in ('front','left','profile','down','up','gaze'):
        a,b=(rgb(lab/mode/key/'frames'/(name+'.png')).astype(float) for mode in ('bare','flat'))
        diff=np.abs(a-b)
        yy,xx=np.nonzero(diff.max(2)>1.)
        require(len(yy)>60 and yy.min()>340 and yy.max()<660 and len(yy)<20000,
                'Optics not confined to the eye region '+key+' '+name)
        result[name]=dict(changed=len(yy),bounds=[int(xx.min()),int(yy.min()),int(xx.max()),int(yy.max())],
                          sum_rgb=float(diff.sum()),max_dn=int(diff.max()))
    return result


def motion_residual(base,new,targets):
    # Shared nominal coordinates only. The aligned AST poses and AGE assets
    # are different identities. They are not an actor-by-actor likeness test.
    out={}
    ids=marks()
    for name,i in [('au12',1),('au27',0),('au43',3)]:
        labels=[k for k in ids if ('eye' in k)==(i==3)]
        actual=np.array([[row[name][k] for k in labels] for row in targets.values()])
        def gap(m):
            pred=m[i,[ids[k] for k in labels]]
            return float(np.linalg.norm(actual-pred[None],axis=2).mean())
        out[name]=dict(markers=labels,mean_mm_v9=gap(base),mean_mm_v10=gap(new))
    return out


def compare(work,write):
    lab=work/'face-v10-lab'
    old=work/'face-v9-lab'
    targets=heldout_motion(lab/'blind')
    previous=read_json(old/'surface/whole.json')
    report=dict(actors={},reference=previous['reference'],optics={},version=10)
    for key,actor in PEOPLE.items():
        dest=lab/'actors'/key
        _,path,ref,frames=sources(old,key)
        p,d,tri,_=load(path.read_bytes(),actor)
        q,m,f,_=readback((dest/(actor+'.glb')).read_bytes(),actor)
        moving=np.flatnonzero((p!=q[:len(p)]).any(1))
        require(len(moving)==392 and np.all(d[0,moving,1]<-2.),'Neutral exterior moved')
        row=dict(actor=actor,prior=frames.relative_to(work).as_posix(),matched={},
                 motion=motion_residual(d,m,targets),neutral_changed_rows=len(moving))
        report['actors'][key]=row
        if key in REAL:
            continue
        if key==actor:
            report['optics'][key]=ablation(lab,key)
        for view in VIEWS:
            original=previous['people'][key]['neutral']['after'][view]
            stats=previous['reference'][actor][view]
            shot=lab/'bare'/key/'frames'/(view+'.png')
            require(digest(frames/shot.name)==previous['files_sha256']['whole/after/'+key+'/'+shot.name],
                    'V9 frame changed')
            actual=portrait(rgb(shot),view)
            err=errors(view,stats,original,actual)
            if view!='profile':
                with_hair=portrait(rgb(dest/'frames'/shot.name),view)
                err['styled']=errors(view,stats,original,with_hair)['after']
            row['matched'][view]=err
        print(key,{k:[round(x['mae_pp'],3) for x in [s['before'],s['after'],s.get('styled',s['after'])]]
                   for k,s in row['matched'].items()},flush=True)
    save(lab/'comparison.json',report,write)
    return report


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--write',action='store_true')
    cli.add_argument('--only',choices=['controls','compare'])
    args=cli.parse_args()
    work=args.work.resolve()
    if args.only!='compare':
        controls(work,work/'face-v10-lab/runtime/age-asset.exe',args.write)
    if args.only!='controls':
        compare(work,args.write)
