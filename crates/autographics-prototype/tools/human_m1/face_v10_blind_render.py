"""Local V10 blind review. Render with AGE at fixed poses; retain no source GLBs."""
from argparse import ArgumentParser
from pathlib import Path
from tempfile import TemporaryDirectory
import shutil

import numpy as np

from bake import WORK,atom,call,shot,write_json
from face_v6_scan_preview import emit_static
from face_v6_stats import align
from face_v8_calibration import raster
from face_v9_field import CONFIG,partition
from face_v10_blind_data import LAB,load,protocol
from face_v10_blind import ACTIONS,predict,verify_lock
from face_v10_blind_eval import identity,template,score_depth
from mv_measure import read_json,digest
from surface import normals
from verify import require

ANGLES=dict(front=0,left=40,profile=80)


def crop(p,faces):
    x,y,z=p.T
    inside=(np.abs(x)<81.)&(y>-92.)&(y<98.)&(z>-75.)&(z<40.)
    tri=faces[inside[faces].all(axis=1)]
    pts,back=np.unique(p[tri].reshape(-1,3),axis=0,return_inverse=True)
    f=back.reshape(-1,3)
    n=normals(pts,f)
    require(len(f)>30000 and np.all(np.linalg.norm(n,axis=1)>.8),'Insufficient clay geometry')
    return (pts*.001).astype('<f4'),n.astype('<f4'),f.astype('<u4')


def scene(studio):
    center=np.array([0.,1.575,-.025])
    env=read_json(studio/'m1.json')['environment']
    return dict(version=1,width=704,height=704,environment=env,
                entities=[dict(id='studio',asset=dict(source='stage.age3d.at')),
                          dict(id='face',asset=dict(source='face.glb'),position=[0.,1.575,0.])],
                shots=[dict(shot(k,ang,0.,center,1.,11.9),subjects=['face']) for k,ang in ANGLES.items()])


def capture(folder,studio,exe,points,faces,write):
    p,n,f=crop(points,faces)
    if write:
        folder.mkdir(exist_ok=True,parents=True)
    with TemporaryDirectory(dir=folder,prefix='age-') as tmp:
        root=Path(tmp)
        metadata=dict(id='face',title='AGE V10 surface evaluation',credit='AGE and Yaopu Zhao et al.',
                      source='https://osf.io/xk4f6/',license='Anonymous derived surface, local research only',
                      license_url='https://doi.org/10.17605/OSF.IO/XK4F6')
        emit_static(root/'face.glb',p,n,f,metadata)
        shutil.copyfile(studio/'stage.age3d.at',root/'stage.age3d.at')
        atom(exe,root,'static',scene(studio))
        report=call(exe,root,'check','static.age3d.at',root/'frames','--ssaa',2)
        require(report['passed'] and report['size']==[704,704] and report['ssaa']==2
                and [s['name'] for s in report['shots']]==list(ANGLES),'AGE capture mismatch')
        images={}
        for s in report['shots']:
            require(s['subjects']['face']>0 and not s['inspection']['failures'],'Insufficient coverage')
            name=s['name']+'.png'
            frame=root/'frames'/name
            target=folder/name
            if write and not target.exists():
                shutil.copyfile(frame,target)
            require(digest(frame)==digest(target),'Nonrepeatable render')
            images[name]=digest(frame)
        return dict(images=images,actor=digest(root/'face.glb'),scene=digest(root/'static.age3d.at'),
                    faces=len(f),adapter=report['adapter'],backend=report['backend'])


def variants(work,lab,results):
    settings=protocol()
    cfg=read_json(CONFIG)
    raw,f=load(work,lab,'blind')
    with np.load(lab/'basis.npz',allow_pickle=False) as data:
        model=dict(data)
    m,stable=model['template'],model['stable']
    geometry={a:template(work,a,m) for a in settings['neutral']['actors']}
    for actor,src in geometry.items():
        yield actor,src[0],src[1]
    for key,g in raw.items():
        neutral=g['au0']
        yield key+'/scan',neutral,f
        scan=raster(neutral,f,100)
        tile=partition(scan[:,:,0],scan[:,:,1],cfg['scan_split'])
        for actor,src in geometry.items():
            after,_,before,grid,_=identity(src,neutral,scan,cfg,tile)
            require(score_depth(scan,before,grid,tile)==results['items'][key][actor]['depth'],'Fit changed')
            yield key+'/'+actor,after,src[1]
        for action in ACTIONS:
            neutral,delta=align(g['au0'],g[action],m,stable)
            guides=model['control']
            est=predict(model[action+'_mu'],model[action+'_pcs'],guides,delta[guides],
                        settings['motion']['ridge'])
            yield key+'/'+action+'/scan',neutral+delta,f
            yield key+'/'+action+'/prior',neutral+model[action+'_mu'],f
            yield key+'/'+action+'/prediction',neutral+est,f


def run(work,lab,write=False):
    verify_lock(lab)
    exe=work/'nose-v4-work'/'age-asset.exe'
    studio=work/'face-v8-review'/'after'
    require(digest(exe)==read_json(studio.parent/'report.json')['renderer_sha256'],'Changed renderer')
    results=read_json(lab/'report.json')
    frames={}
    for name,pos,faces in variants(work,lab,results):
        frames[name]=capture(lab/'renders'/name,studio,exe,pos,faces,write)
        print(name,frames[name]['faces'],flush=True)
    data=dict(frames=frames,shots=len(frames)*len(ANGLES),renderer_sha256=digest(exe),
              scores=digest(lab/'report.json'))
    path=lab/'frames.json'
    if write:
        write_json(path,data)
    require(read_json(path)==data,'Frame drift')
    print(data['shots'],'AGE renders verified')


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    run(WORK,LAB,args.write)
