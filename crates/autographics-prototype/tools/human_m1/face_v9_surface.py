"""Bake a V9 orbital and labial surface from a registered adult V8 GLB."""
from io import BytesIO

import numpy as np
from PIL import Image
from scipy.ndimage import gaussian_filter
from scipy.spatial import cKDTree

from face_v6_model import surface_component,rotate
from face_v7_eyes import socket
from face_v8_eyes import UPPER,LOWER,curve
from face_v8_topology import geometric
from face_v9_surface_eye import cornea
from face_v9_surface_rings import contours
from face_v9_surface_tissue import oral,lips,lid_delta,feather_brow,bristles,g
from nose_portrait import png
from nose_v5_mesh import parse,channel,repack
from nose_views import CENTRES
from surface import smooth,normalize
from verify import require


def optics(doc,buf,skin,uv,p):
    """Add a bounded, seeded pore-scale response in the existing optical chart."""
    image=doc['images'][0]
    block=doc['bufferViews'][image['bufferView']]
    offset=block['byteOffset']
    prior=np.array(Image.open(BytesIO(buf[offset:offset+block['byteLength']])))
    require(prior.shape==(1024,1024,4),'Missing V8 optical atlas')
    x,y,z=p.T
    x=abs(x)
    front=skin*smooth(-55.,-15.,z)*smooth(74.,56.,x)*smooth(-64.,-56.,y)*smooth(131.,89.,y)
    front*=1.-smooth(31.,18.,x)*smooth(22.,14.,abs(y))
    active=skin&(uv[:,0]>.74)&(uv[:,0]<.98)&(uv[:,1]>.33)&(uv[:,1]<.68)
    pts=uv[active]*1024.-.5
    xx,yy=np.where(np.ones((256,400)))
    pix=np.stack([xx+768,yy+320],axis=1)
    dist,idx=cKDTree(pts).query(pix)
    def paint(value):
        a=(value[active][idx]*smooth(4.,1.,dist)).reshape(256,400)
        return gaussian_filter(a,1.05).T
    area=paint(front)
    wet=paint(front*g(x,21.)*g(y-p[520,1],7.))
    cheek=paint(front*g(x-40.,19.)*g(y+9.,24.))
    brow=paint(front*g(x-30.,15.)*g(y-39.,11.))
    result=prior.astype(float)
    slot=result[320:720,768:1024]
    noise=np.random.default_rng(927).standard_normal(area.shape)
    slot[:,:,1]+=area*(-10.+3.*noise+15.*gaussian_filter(noise,1.25))-30.*wet-8.*brow
    slot[:,:,2]+=12.*cheek+9.*area
    slot[:,:,3]+=17.*cheek-14.*brow
    # Existing non-overlapping optical islands for ocular and hair geometry.
    for u,rough in [(.845,.394),(.795,.70)]:
        x0=int(u*1024)
        y0=int(.045*1024)
        result[y0-18:y0+18,x0-18:x0+18,1]=255.*rough
    result=np.rint(np.clip(result,0.,255.)).astype('u1')
    texture=png(result)
    block.update(byteOffset=len(buf),byteLength=len(texture))
    image['name']='v9_regional_skin_cornea'
    return buf+texture,int((result!=prior).any(2).sum())


def blink_report(positions,sockets):
    out={}
    for side,(c,r) in sockets.items():
        local=(positions-c)*[side,1.,1.]
        x=np.linspace(-8.,8.,65)
        def gap(q):
            return curve(q,UPPER[side],x)[:,1]-curve(q,LOWER[side],x)[:,1]
        opened=gap(local[0])
        closed=gap(local[4])
        require(np.min(closed)>0. and np.max(closed)<.26,'Lid contact regression '+str((closed.min(),closed.max())))
        out[str(side)]=dict(rest_mm=float(opened[32]),blink_mm=float(closed[32]),
                            min_mm=float(closed.min()),max_mm=float(closed.max()))
    return out


def bake(blob:bytes,actor:str,*,preserve_mouth=False):
    """Preserve every V8 source row, motion sampler, joint and underlying UV seam."""
    doc,buf=parse(blob)
    mesh=doc['meshes'][0]
    prim=mesh['primitives'][0]
    targets=prim['targets']
    require(actor in ('f1','m1') and doc['nodes'][0]['name']==actor and
            mesh['extras']['targetNames']==['jaw_open','expression_01','gaze','blink'] and
            doc['images'][0]['name']=='v8_face_orm_thickness_scatter','Expected V8 adult source')
    a=prim['attributes']
    def read(i):
        return channel(doc,buf,i)
    origin=np.array(CENTRES[actor])*1.e3
    p=read(a['POSITION']).astype(float)*1.e3-origin
    f=read(prim['indices']).reshape(-1,3).astype(int)
    x,y,z=p.T
    female=actor=='f1'
    motions=np.array([read(t['POSITION']) for t in targets],float)*1.e3
    require(f.max()==len(p)-1 and f.min()==0 and np.isfinite(p).all(),'Invalid V8 surface')
    head,_,_=surface_component(p,f,520)
    globe=(motions[2]!=0.).any(1)
    balls={s:np.flatnonzero(globe&(s*x>0)) for s in (-1,1)}
    require(all(len(i)==2560 for i in balls.values()),'Ocular registration')
    sockets={s:socket(p[ids]) for s,ids in balls.items()}
    brow=(~head)&(abs(x)<63.)&(y>45.)&(z>-42.)&~globe
    detail=np.arange(len(p))>=len(p)-4084
    require(not (head&detail).any() and brow.sum()==1260,'V8 appendage registration')
    edges,w,faces,stats=contours(p,f,head,balls,sockets)
    i,j=edges.T
    def extend(values):
        return np.vstack([values,(1.-w)*values[i]+w*values[j]])
    base_count=len(p)
    q=extend(p)
    head=np.r_[head,head[i]&head[j]]
    detail=np.r_[detail,np.zeros(len(i),bool)]
    color=extend(read(a['COLOR_0']))
    old=np.array([q]+[q+extend(d) for d in motions])
    d=np.array([lid_delta(v,head,detail,sockets,female,color if not idx else color.copy())
                for idx,v in enumerate(old)])
    seam=q[520,1]
    lips(q,seam,color,head)
    # A calibrated identity already owns the mouth position and width. Do
    # not apply the independent portrait preset on top of these constraints.
    adjusted=(old if preserve_mouth else np.array([oral(pos,seam,female) for pos in old]))+d
    center=smooth(9.85,7.9,np.abs(np.abs(q[:,0])-sockets[1][0][0]))
    adjusted[4]+=.0105*(adjusted[4]-adjusted[0])*center[:,None]
    _,unique,weld=np.unique(q,axis=0,return_index=True,return_inverse=True)
    weld=weld.ravel()
    n0=extend(read(a['NORMAL']))
    shade=[]
    for idx,(v,t) in enumerate(zip(old,adjusted)):
        n=n0 if not idx else n0+extend(read(targets[idx-1]['NORMAL']))
        before=geometric(v,faces,weld,unique)
        after=geometric(t,faces,weld,unique)
        shade.append(rotate(before,after,normalize(n)))
    shade=np.array(shade)
    # Move the ocular cap as one rigid surface, including all refined samples.
    for sign,(centre,r) in sockets.items():
        ids=np.r_[balls[sign],base_count+np.where(globe[i]&(sign*x[i]>0.))[0]]
        neutral,gaze,ns,ng,val=cornea(q[ids],old[3,ids],centre,r)
        adjusted[:,ids]=neutral
        adjusted[3,ids]=gaze
        shade[:,ids]=ns
        shade[3,ids]=ng
        color[ids]=val
    stats['contact']=blink_report(adjusted,sockets)
    # The old eyebrow bed remains attached. Each new hair samples one fixed
    # UV location for the whole clip and inherits the same head weighting.
    extras=[]
    for side in (-1,1):
        ids=np.flatnonzero(brow&(x*side>0.))
        for n in shade:
            feather_brow(ids,p,color,n,actor)
        extras.append(bristles(ids,side,actor,adjusted,shade[0]))
    body_count=len(q)
    for poses,tri,n,rgb in extras:
        faces=np.vstack([faces,tri+adjusted.shape[1]])
        adjusted=np.concatenate([adjusted,poses],axis=1)
        shade=np.concatenate([shade,np.tile(n,(5,1,1))],axis=1)
        color=np.vstack([color,rgb])
    new=len(color)-body_count
    require(np.isfinite(adjusted).all() and np.abs(np.linalg.norm(shade,axis=2)-1.).max()<1.e-5,
            'Invalid shaded normal')
    stats.update(vertices=len(color),triangles=len(faces),brow_fibres=int(new//6))
    uv=read(a['TEXCOORD_0'])
    buf,stats['optical_texels']=optics(doc,buf,head[:base_count],uv,p)
    joints=read(a['JOINTS_0'])
    require(np.all(joints==[0,1,0,0]),'Joint layout changed')
    out={a['POSITION']:((adjusted[0]+origin)*.001).astype('<f4'),
         a['NORMAL']:shade[0].astype('<f4'),
         a['TEXCOORD_0']:np.vstack([extend(uv),np.tile([.795,.045],(new,1))]).astype('<f4'),
         a['COLOR_0']:np.clip(color,.001,1.).astype('<f4'),
         a['JOINTS_0']:np.tile(joints[0],(len(color),1)),
         a['WEIGHTS_0']:np.vstack([extend(read(a['WEIGHTS_0'])),np.tile([0.,1.,0.,0.],(new,1))]).astype('<f4'),
         prim['indices']:faces.astype('<u4').reshape(-1,1)}
    for idx,t in enumerate(targets,1):
        out[t['POSITION']]=((adjusted[idx]-adjusted[0])*.001).astype('<f4')
        out[t['NORMAL']]=(shade[idx]-shade[0]).astype('<f4')
    doc['asset']['copyright']+=' AGE Face V9. Orbital and labial support rings, corneal cap, brow fibres.'
    return repack(doc,buf,out),stats
