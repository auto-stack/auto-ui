"""Local synchronization viewer. Neither the AGE reconstruction nor a landmark detector is used."""
from argparse import ArgumentParser
import json
from pathlib import Path

import numpy as np
from PIL import Image

from face_v9_surface_review import record
from face_v158_paired import project
from face_v1510_source import CAMS,ROOT,SPEC,subjects,load,entry,check_clip
from mv_measure import digest,read_json
from verify import require


# Visual annotations in the frontal camera, numbered from 1 within each clip.
NOTES={
    'speech_a':('说话 A',11,6,[
        (1,'轻启双唇'),(6,'第一次合唇'),(9,'开口'),(11,'眨眼与再次合唇'),(15,'重新开口')]),
    'speech_b':('说话 B',1,6,[
        (1,'闭眼起始'),(4,'睁眼'),(6,'第一次合唇'),(9,'开口'),(12,'再次合唇'),(15,'重新开口')]),
    'gaze_a':('上视 A',9,3,[
        (3,'上视'),(7,'眼睑落下'),(9,'闭眼'),(13,'重新睁眼'),(16,'视线回落')]),
    'gaze_b':('上视 B',15,3,[
        (3,'上视'),(7,'上睑落下'),(11,'虹膜被遮挡'),(15,'闭眼，片段内未重开')]),
    'smile_c':('微笑 C',8,2,[
        (2,'露齿微笑'),(4,'眼睑落下'),(8,'闭眼，笑容保持'),(13,'重新睁眼'),(16,'持续露齿')]),
}

# Opposed samples of the compact capture topology. Their separation includes
# tissue thickness and registration error. It is not an air gap or contact label.
PAIRS=np.array([[1694,1684],[4611,4593],[3190,3652],[3134,3157]])


def samples(path,cam,p):
    xy,view=project(cam,p)
    centers=np.stack((xy[PAIRS[0]].mean(0),xy[PAIRS[1]].mean(0),xy[PAIRS[2:]].mean(axis=(0,1))))
    density=cam[0][0,0]/view[206,2]
    with Image.open(path) as im:
        gray=im.convert('L')
        patches=[]
        for i,(x,y) in enumerate(centers):
            w,h=density*(11 if i<2 else 17),density*10.
            require(x-w>=0 and x+w<im.width and y-h>=0 and y+h<im.height,'Patch outside original photo')
            raw=gray.resize((72,48),Image.Resampling.BILINEAR,box=(x-w,y-h,x+w,y+h))
            a=np.asarray(raw,float)
            require(a.std()>1,'Flat patch')
            patches.append((a-a.mean())/a.std())
    # Only presentation uses these rectangles. Measurements read all pixels
    # in the three smaller, independently tracked regions above.
    boxes=[]
    for center,mm in ((centers.mean(0),146.),(centers[:2].mean(0),112.),(centers[2],86.)):
        x,y=center
        width=min(1334.,mm*density)
        height=width*.95
        boxes.append([round(float(n),2) for n in
                     (np.clip(x-width*.5,0,1334-width),np.clip(y-height*.5,0,2048-height),width,height)])
    return np.stack(patches),boxes


def distance(patches,ref):
    # Regional zero-normalized cross-correlation dissimilarity, averaged
    # over two eyes where applicable. No camera aggregation or fitted gains.
    corr=np.mean(patches*patches[ref-1],axis=(1,2,3))
    return np.clip(1.-corr,0.,2.).round(5).tolist()


def describe(key):
    title,eye,mouth,events=NOTES[key]
    rec=entry(key)
    frames,_,cams=load(key,True)
    angles=check_clip(frames,cams)
    out=dict(label=title,subject=rec['subject'],action=rec['action'],events=events,angles=angles,
             tags=list(frames),eye=eye,mouth=mouth,views={})
    p=np.stack([q for q,_ in frames.values()])
    g=np.linalg.norm(p[:,PAIRS[:,1]]-p[:,PAIRS[:,0]],axis=2)
    out['mesh']={'eye':g[:,:2].mean(1).round(4).tolist(),'mouth':g[:,2:].mean(1).round(4).tolist()}
    for cam in CAMS:
        boxes=[]
        images=[]
        allpatch=[]
        for q,files in frames.values():
            patch,rects=samples(files[cam],cams[cam],q)
            allpatch.append(patch)
            boxes.append(rects)
            images.append(files[cam].relative_to(ROOT).as_posix())
        a=np.stack(allpatch)
        out['views'][cam]=dict(files=images,boxes=boxes,
             eye=distance(a[:,:2],eye),mouth=distance(a[:,2:],mouth))
    return out


def run(write=False):
    baseline=read_json(ROOT/'report.json')
    require(baseline['spec']==digest(SPEC) and baseline['photos']==240,'Invalid sources')
    clips={}
    for key in subjects():
        clips[key]=r=describe(key)
        require(r['tags']==baseline['subjects'][key]['frames'],'Incorrect release')
        print(key,r['tags'][r['eye']-1],r['tags'][r['mouth']-1],flush=True)
    doc=dict(clips=clips,cams=CAMS,manifest=baseline['spec'])
    raw=json.dumps(doc,allow_nan=False,ensure_ascii=False,separators=(',',':')).replace('<',r'\u003c')
    record(ROOT/'curves.json',(raw+'\n').encode(),write)
    template=Path(__file__).with_suffix('.html').read_text(encoding='utf8')
    record(ROOT/'index.html',template.replace('@@DATA@@',raw).encode(),write)


if __name__=='__main__':
    parser=ArgumentParser(description=__doc__)
    parser.add_argument('--write',action='store_true')
    run(**vars(parser.parse_args()))
