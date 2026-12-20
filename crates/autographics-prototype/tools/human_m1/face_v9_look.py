"""Local appearance study. Derive bounded pigment variation only from training cameras."""
from argparse import ArgumentParser
from pathlib import Path
import shutil
import numpy as np
from scipy.ndimage import gaussian_filter,map_coordinates
from PIL import Image

from bake import WORK,write_json,call
from face_v6_model import surface_component
from face_v9_inputs import ACTORS,split,to_world,camera,RIGS
from face_v9_model import geometry, bake
from face_v9_field import raster,usable,partition,CONFIG
from face_v9_measure import depth_scores
from mv_measure import digest, read_json
from nose_v5_mesh import channel,repack
from surface import smooth
from verify import require


def linear(rgb):
    return ((np.clip(rgb,0.,255.)/255.+.055)/1.055)**2.4


def palette(folder,rig,grid,obs):
    # Only visible training rays can contribute, and only on the anterior face.
    x,y,z=grid.transpose(2,0,1)
    keep=(abs(x)<61)&(y>-74)&(y<81)&(z>-71)&(z<12)
    cheek=(abs(x)>23)&(abs(x)<44)&(y>-9)&(y<15)
    lip=(abs(x)<12)&(abs(y-obs['points']['mouth_center']['point'][1])<4)
    xyz=to_world(grid[keep],rig['scan'])
    views=[]
    stats={}
    for name in split(rig):
        image=obs['training'][name]
        if not image['ok'] or abs(image['yaw'])>47:
            continue
        cam=camera(folder,name)
        uv=cam.project(xyz)
        lo=np.maximum(0,np.floor(uv.min(0)).astype(int)-2)
        hi=np.minimum(cam.size,np.ceil(uv.max(0)).astype(int)+3)
        with Image.open(folder/(name+'.jpg')) as im:
            pixels=np.asarray(im.crop(tuple([*lo,*hi])).convert('RGB'))
        # Approximate hidden point rejection on the 1 mm face lattice.
        depth=(xyz-cam.C)@cam.R[2]
        cells=np.rint(uv*np.median(depth)/(cam.f*1.75)).astype(int)
        _,ix=np.unique(cells,axis=0,return_inverse=True)
        ix=ix.ravel()
        near=np.full(ix.max()+1,np.inf)
        np.minimum.at(near,ix,depth)
        raw=linear(np.stack([map_coordinates(a,(uv-lo).T[::-1],order=1)
                             for a in pixels.transpose(2,0,1)],axis=1))
        good=(depth-near[ix]<2.8)&(raw[:,0]>.12)&(raw[:,0]<.98)
        base=np.median(raw[good&cheek[keep]],axis=0)
        require(np.all(base>.08),'No cheek reference')
        stats[name]=dict(visible=int(good.sum()),cheek_linear=base.tolist())
        samples=np.full(grid.shape,np.nan)
        samples[keep]=np.where(good[:,None],raw/base,np.nan)
        views.append(samples)
    require(len(views)>=2,'Insufficient photometric support')
    ref=np.median([v['cheek_linear'] for v in stats.values()],axis=0)
    # A median exposure ratio is not a measurement of absolute reflectance.
    from warnings import catch_warnings,filterwarnings
    with catch_warnings():
        filterwarnings('ignore',message='All-NaN slice encountered')
        field=np.nanmedian(views,axis=0)
    supported=np.isfinite(field).all(2)
    lips=np.median(field[supported&lip],axis=0)
    valid=keep&supported
    weight=gaussian_filter(valid.astype(float),1.2)
    field=np.where(valid[:,:,None],field,1.).clip(.35,1.65)
    lum=field.mean(2)
    local=np.clip(lum/np.maximum(.2,gaussian_filter(lum,3.5)),.69,1.22)
    chroma=gaussian_filter(field/lum[:,:,None],(.8,.8,0.))
    pigment=(.76*chroma+.24)*(.26+.74*local[:,:,None])
    return ref,lips,pigment,weight,stats


def paint(blob,rec,field):
    d,b,pr,local,q,f,eye=geometry(rec,blob)
    ref,lips,pigment,weight,views=field
    h,_,_=surface_component(local,f,520)
    a=pr['attributes']['COLOR_0']
    rgb=channel(d,b,a).astype(float)
    tone=np.clip(ref/ref[0],[1.,.48,.31],[1.,.72,.56])
    # Retain authored occlusion, tint only skin, not clothing, enamel or sclera.
    x,y,z=local.T
    chin=smooth(-157.,-106.,y)
    tint=(h*chin)[:,None]
    color=rgb*(1.+tint*(tone*[1.32,1.23,1.20]-1.))
    u,v,w=q.T
    coord=q[:,:2].T[::-1]+100.
    sample=lambda layer:map_coordinates(layer,coord,order=1,cval=1.)
    tex=np.column_stack([sample(a) for a in pigment.transpose(2,0,1)])
    socket=smooth(23.,11.,abs(abs(x)-31.))*smooth(21.,8.,abs(y-35.))
    mouth=smooth(26.,18.,abs(x))*smooth(14.,8.,abs(y-local[520,1]))
    allow=h*smooth(60.,43.,abs(u))*smooth(78.,54.,v)*smooth(-76.,-52.,v)*smooth(-62.,-29.,w)
    mix=allow*(1.-socket)*(1.-mouth)*sample(weight)
    color*=1.+mix[:,None]*(tex-1.)
    # Pigment follows the model's vermilion border. Avoid projecting a
    # photographed lip seam onto an animated aperture.
    dy=y-local[520,1]
    border=7.2+1.3*np.exp(-((abs(x)-5.)/3.)**2)-.12*abs(x)
    ink=h*mouth*smooth(border+2.4,border-1.4,abs(dy))*smooth(-27.,-12.,w)
    red=np.clip(lips/lips[0],[1.,.38,.49],[1.,.72,.82])
    red=.70*red+.30*np.array([1.,.65,.72])
    color*=1.+ink[:,None]*(red*[1.12,.94,.98]-1.)
    # Approximate shadow from the orbital rim. Keep the sclera warmer
    # and darker at the corners, with a separate iris tint.
    sx=abs(abs(x)-31.)
    white=eye&(rgb[:,0]>=.125)
    color[white]*=(1.42-.66*smooth(5.,13.,sx[white]))[:,None]*[1.,.95,.9]
    color+=((h*socket*smooth(-33.,-16.,z))[:,None]*[.034,.014,.009])
    iris=eye&(rgb[:,0]<.125)
    color[iris]*=[1.1,.77,.59]
    brow=~h&~eye&(abs(x)<65.)&(y>42.)&(z>-45.)
    color[brow]*=[.7,.53,.43]
    # Fade the eyebrow support sheet into the skin. Bristles keep their
    # own fibre pigment and partially cover this support.
    for side in (-1,1):
        ids=np.flatnonzero(brow&(side*x>0))[:630]
        require(len(ids)==630,'Missing brow sheet')
        t=np.repeat(np.linspace(0.,1.,90),7)
        edge=np.tile(np.abs(np.linspace(-1.,1.,7)),90)
        blend=1.-smooth(0.,.2,t)*smooth(1.,.79,t)*(1.-.76*edge**2)
        color[ids]+=blend[:,None]*(.39*tone-color[ids])
    d['materials'][0]['name']='V9_estimated_skin_pigment'
    d['asset']['copyright']+=' Estimated pigment from selected fit cameras. No photograph embedded.'
    require(np.isfinite(color).all(),'Nonfinite pigment')
    return repack(d,b,{a:color.clip(.0005,1.).astype('<f4')}),dict(views=views,tone=tone.tolist(),
             lip_relative=red.tolist(),sampled_rows=int((mix>.2).sum()))


def model(work,pose,layer,native=False):
    actor=ACTORS[pose]
    lab=work/'face-v9-lab'
    folder=work/'nose-calibration'/RIGS[pose][0]
    reg=lab/'registered'/pose
    fit=lab/'fit'/pose
    prior=work/'face-v8-review'/'after'/(actor+'.glb')
    rec=read_json(fit/'identity.at')
    obs=read_json(reg/'anchors.json')
    rig=read_json(folder/'result.json')
    require(digest(reg/'anchors.json')==rec['anchors_sha256'] and
            digest(reg/'scan.npy')==rec['grid_sha256'] and digest(folder/'result.json')==RIGS[pose][2],
            'Appearance input drift')
    scan=np.load(reg/'scan.npy',allow_pickle=False)
    if native:
        from face_v9_surface import bake as contour
        template,_=contour(prior.read_bytes(),actor,preserve_mouth=True)
    else:
        template=layer.read_bytes()
    gray,mesh,stats=bake(prior.read_bytes(),rec,surface=template)
    field=palette(folder,rig,scan,obs)
    blob,mat=paint(gray,rec,field)
    mask=partition(scan[:,:,0],scan[:,:,1],read_json(CONFIG)['scan_split'])
    keep=usable(mesh['v8'],mesh['faces'])
    depth=depth_scores(dict(scan=scan,**{k:raster(mesh[k],keep,100) for k in ('v8','v9')}),mask)
    from hashlib import sha256
    return blob,dict(pigment=mat,surface=sha256(template).hexdigest(),identity=digest(fit/'identity.at'),
                     vertex_count=len(mesh['v9']),face_count=len(mesh['faces']),shape=stats,
                     holdout_mm={k:d['holdout']['v9']['mean'] for k,d in depth.items()})


def process(work,out,surface,exe,write,check,native=False):
    from face_v9_surface_check import inspect
    for pose,actor in ACTORS.items():
        folder=out/pose
        layer=surface/(actor+'.glb')
        path=folder/layer.name
        if check:
            src=work/'face-v8-review'/'after'/layer.name
            result=inspect(path.read_bytes(),actor,src.read_bytes(),template=layer.read_bytes())
            for name in ('oral','orbital'):
                entry=result[name]
                require(not entry['degenerate'] and not entry['peak']['skin_skin'] and
                        not any(entry['flipped'].values()) and
                        (name!='oral' or not any(entry['peak'].values())),'Contact regression')
            result['model']=digest(path)
            dest=folder/'contacts.json'
            if write:
                write_json(dest,result)
            require(result==read_json(dest),'Contact drift')
            continue
        blob,record=model(work,pose,layer,native)
        scene=actor+'_whole.age3d.at'
        if write:
            folder.mkdir(parents=True,exist_ok=True)
            with path.open('xb') as h:
                h.write(blob)
            for name in ('stage.age3d.at',scene):
                shutil.copyfile(work/'face-v8-review'/'after'/name,folder/name)
            call(exe,folder,'check',scene,folder/'frames','--ssaa',2)
        report=read_json(folder/'frames'/'report.json')
        require(blob==path.read_bytes() and report['passed'] and len(report['shots'])==6 and
                all(s['subjects'][actor] and not s['inspection']['failures'] for s in report['shots']),
                'Missing visual evidence')
        record.update(model=digest(path),renderer=digest(exe),
            shots={s['name']:digest(folder/'frames'/s['file']) for s in report['shots']})
        if write:
            write_json(folder/'report.json',record)
        require(record==read_json(folder/'report.json'),'Appearance mismatch')
        print(pose,record['holdout_mm'],record['pigment']['tone'],flush=True)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--out',type=Path)
    cli.add_argument('--surface',type=Path)
    cli.add_argument('--write',action='store_true')
    cli.add_argument('--contacts',action='store_true')
    cli.add_argument('--native',action='store_true',help='Preserve fitted oral geometry, add support rings only')
    args=cli.parse_args()
    base=args.work.resolve()
    lab=base/'face-v9-lab'
    process(base,(args.out or lab/('native' if args.native else 'look')).resolve(),
            args.surface or lab/'surface'/'after',base/'nose-v4-work'/'age-asset.exe',
            args.write,args.contacts,args.native)
