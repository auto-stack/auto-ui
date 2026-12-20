"""Measure visible apertures and tooth candidates on original RGB. No color transfer."""
from argparse import ArgumentParser
from pathlib import Path
import numpy as np
from PIL import Image

from face_observe import _model,MODEL_SHA256
from face_v10 import save
from face_v1510 import ROOT
from mv_measure import digest,read_json
from verify import require

UP=[78,191,80,81,82,13,312,311,310,415,308]
DOWN=[78,95,88,178,87,14,317,402,318,324,308]
EYES=[(33,133,159,145,468),(362,263,386,374,473)]
FRONT,SECOND,TEST='400029','400019','400002'
SENSE=ROOT/'vision'


def polygon(xy,shape):
    lo=np.maximum(0,np.floor(xy.min(axis=0)).astype(int))
    hi=np.minimum(shape[:2][::-1],np.ceil(xy.max(axis=0)).astype(int))
    xx,yy=np.meshgrid(np.arange(lo[0],hi[0])+.5,np.arange(lo[1],hi[1])+.5)
    hits=np.zeros(xx.shape,bool)
    for (x,y),(a,b) in zip(xy,np.roll(xy,1,axis=0)):
        if y!=b:
            hits^=((yy<y)!=(yy<b))&(xx<(a-x)*(yy-y)/(b-y)+x)
    ys,xs=np.where(hits)
    return ys+lo[1],xs+lo[0]


def tooth_pixels(rgb,p,lip):
    # Normalize lamp chromaticity against the subject's own cheek and nose.
    # Reject red lip/tongue and the dark cavity within the inner-lip mask.
    centers=p[[50,280,4,123,352]].astype(int)
    radius=max(2,int(.012*np.linalg.norm(p[454]-p[234])))
    swatches=[np.median(rgb[max(0,y-radius):y+radius,max(0,x-radius):x+radius],axis=(0,1))
              for x,y in centers if 0<=x<rgb.shape[1] and 0<=y<rgb.shape[0]]
    require(len(swatches)>=2,'Insufficient skin reference')
    base=np.maximum(10.,np.median(swatches,axis=0))
    pixels=rgb[polygon(lip,rgb.shape)].astype(float)
    z=pixels/base
    light=(.2*z[:,0]+.62*z[:,1]+.18*z[:,2])
    neutral=(z[:,1]+z[:,2])*.5/np.maximum(.1,z[:,0])
    # Count continuous coverage, not a material or dental ground truth.
    w=np.clip((light-.42)/.32,0.,1.)*np.clip((neutral-.92)/.21,0.,1.)
    return float(w.sum()),len(pixels)


def features(rgb,p):
    width=np.linalg.norm(p[454]-p[234])
    require(width>80. and np.isfinite(p).all(),'Invalid projected scale')
    outer=p[[61,291]]
    mid=.5*(p[UP]+p[DOWN])
    unit=(p[263]-p[33])/np.linalg.norm(p[263]-p[33])
    down=np.array([-unit[1],unit[0]])
    eye=[]
    for l,r,top,bot,iris in EYES:
        w=np.linalg.norm(p[r]-p[l])
        v=p[iris]-.5*(p[l]+p[r])
        eye.append(dict(corners=p[[l,r]].tolist(),gap=(p[bot]-p[top]).tolist(),
                        height=float((p[bot]-p[top])@down),span=float(w),
                        iris=[float(v@unit/w),float(-v@down/w)]))
    area,mask=tooth_pixels(rgb,p,np.vstack((p[UP],p[DOWN][-2:0:-1])))
    opening=np.maximum(0.,(p[DOWN]-p[UP])@down)
    stats=dict(lip=float(opening[5]*100./width),width=float(np.linalg.norm(outer[1]-outer[0])*100./width),
               eye=float(np.mean([e['height'] for e in eye])*100./width),
               teeth=area*1.e4/(width*width),iris=np.mean([e['iris'] for e in eye],axis=0).tolist(),
               contour=(opening[1:-1]*100./width).tolist())
    return dict(metrics=stats,face=float(width),outer=outer.tolist(),eyes=eye,
                upper=p[UP].tolist(),lower=p[DOWN].tolist(),middle=mid.tolist(),
                tooth_px=area,cavity_px=mask,anchors=p[[1,33,263,61,291]].tolist())


def observe(path):
    with Image.open(path) as im:
        rgb=np.asarray(im.convert('RGB'))
    height,width=rgb.shape[:2]
    mp,task=_model()
    border=max(0,(height-width)//2)
    sample=np.pad(rgb,((0,0),(border,border),(0,0)),mode='constant')
    for trim in [0,.025,.05]:
        y,x=(np.array(sample.shape[:2])*trim).astype(int)
        img=np.ascontiguousarray(sample[y:len(sample)-y,x:sample.shape[1]-x])
        result=task.detect(mp.Image(image_format=mp.ImageFormat.SRGB,data=img))
        if len(result.face_landmarks)!=1:continue
        p=np.array([(q.x,q.y) for q in result.face_landmarks[0]])*img.shape[1::-1]+[x-border,y]
        # An oblique camera may crop an ear. Never extrapolate lip, tooth or eye samples.
        if len(p)!=478 or not np.isfinite(p).all():continue
        region=p[UP+DOWN+sum((list(e) for e in EYES),[])+[61,291]]
        if region.min()>=0 and (region<[width,height]).all():
            outside=int(np.any((p<0)|(p>=[width,height]),axis=1).sum())
            return dict(features(rgb,p),sha=digest(path),bounds=trim,outside=outside)
    raise RuntimeError('No face in '+str(path))


def reference(key,write):
    from face_v1510_source import load,entry
    frames,_,cams=load(key,True)
    result={}
    for cam in [FRONT,SECOND,TEST]:
        rows=[]
        for tag,(_,files) in frames.items():
            path=files[cam]
            rows.append(dict(observe(path),tag=tag,path=path.relative_to(ROOT).as_posix()))
        result[cam]=rows
        print(key,cam,len(rows),{n:np.round(np.percentile([r['metrics'][n] for r in rows],[0,50,100]),2).tolist()
                           for n in ('lip','eye','teeth')},flush=True)
    save(SENSE/(key+'.json'),dict(views=result,subject=entry(key)['subject'],action=entry(key)['action'],
             observer=MODEL_SHA256,tags=list(frames)),write)


if __name__=='__main__':
    from face_v1510_source import subjects
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--keys',nargs='+')
    cli.add_argument('--write',action='store_true')
    opt=cli.parse_args()
    for key in opt.keys or subjects():
        reference(key,opt.write)
