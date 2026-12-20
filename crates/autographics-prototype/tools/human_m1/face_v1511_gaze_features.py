"""Per-image, target-blind eye observations used by real and AGE gaze studies."""
from argparse import ArgumentParser
from pathlib import Path

import numpy as np
from PIL import Image
from scipy.ndimage import map_coordinates

from face_observe import _model,MODEL_SHA256
from face_v1511_gaze_source import ROOT,IDENTITIES,members,photo,verify
from face_v10 import save
from mv_measure import digest,read_json
from verify import require


# Both pairs are ordered from image left to image right. Roll is anchored
# at the outer eye corners to avoid moving the ruler with the pupils.
EYES=((33,133,159,145,468),(362,263,386,374,473))
OBS=ROOT/'observations'
VERSION=1


def describe(img,p):
    horizontal=p[263]-p[33]
    breadth=np.linalg.norm(horizontal)
    require(breadth>=72,'Face too small')
    right=horizontal/breadth
    up=np.array([right[1],-right[0]])
    frame=np.stack([right,up],axis=1)
    gray=img.astype(float)@np.array([.299,.587,.114])
    eyes=[]
    for left,r,top,bot,iris in EYES:
        origin=.5*(p[left]+p[r])
        width=float(np.linalg.norm(p[r]-p[left]))
        require(width>18,'Insufficient eye detail')
        coords=(p-origin)@frame/width
        # A compact measured appearance profile alongside the landmarks.
        # Each eye is sampled in its own canthus-normalized frame.
        xx,yy=np.meshgrid(np.linspace(-.48,.48,36),np.linspace(.23,-.23,16))
        samples=origin+np.stack((xx,yy),axis=2)@frame.T*width
        require((samples>=0).all() and (samples<img.shape[1::-1]).all(),'Clipped eye patch')
        patch=map_coordinates(gray,samples.transpose(2,0,1)[::-1],order=1,mode='nearest')
        patch=(patch-patch.mean())/max(6.,patch.std())
        profile=patch.reshape(4,4,9,4).mean(axis=(1,3))
        pupil=coords[iris]
        eyes.append(dict(origin=origin.tolist(),width=width,iris=pupil.tolist(),
                         top=coords[top,1],bottom=coords[bot,1],gap=coords[top,1]-coords[bot,1],
                         profile=profile.round(5).ravel().tolist()))
    nose=(p[1]-.5*(p[263]+p[33]))@frame/breadth
    return dict(eyes=eyes,pose=nose.tolist(),breadth=float(breadth),size=list(img.shape[1::-1]))


def observe(path):
    """Read one frontal image. Path and filename never enter the predictors."""
    with Image.open(path) as im:
        if im.size==(5184,3456) and im.format=='JPEG':
            im.draft('RGB',(1296,864))
        rgb=np.asarray(im.convert('RGB'))
    h,w=rgb.shape[:2]
    mp,task=_model()
    for ratio in (1.,.90,.8):
        dx,dy=int((1-ratio)*w/2),int((1-ratio)*h/2)
        crop=np.ascontiguousarray(rgb[dy:h-dy,dx:w-dx])
        result=task.detect(mp.Image(image_format=mp.ImageFormat.SRGB,data=crop))
        if len(result.face_landmarks)!=1:
            continue
        p=np.array([(f.x,f.y) for f in result.face_landmarks[0]])*crop.shape[1::-1]+[dx,dy]
        if len(p)==478 and np.isfinite(p).all() and p[33,0]<p[263,0]:
            return dict(describe(rgb,p),crop=ratio)
    raise ValueError('No single frontal face in '+str(path))


def collect(person,table,write):
    data={}
    for k,member in table.items():
        if k[0]!=person:continue
        path=photo(member)
        verify(path.read_bytes(),member)
        try:
            result=observe(path)
        except ValueError as error:
            print(path.name,str(error),flush=True)
            result=None
        data[path.name]=dict(sha256=digest(path),features=result)
    require(len(data)==21,'Incomplete subject')
    result=dict(rows=data,version=VERSION,model=MODEL_SHA256)
    save(OBS/(person+'.json'),result,write)
    return result


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    cli.add_argument('--people',nargs='+',choices=IDENTITIES,default=IDENTITIES)
    args=cli.parse_args()
    tab=members()
    for person in args.people:
        collect(person,tab,args.write)
        print(person,flush=True)
