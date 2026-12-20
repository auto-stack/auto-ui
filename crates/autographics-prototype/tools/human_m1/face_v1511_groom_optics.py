"""V15.11 V2 shell visibility under four actual AGE lamps, on the two complete heads."""
from argparse import ArgumentParser
from hashlib import sha256

import numpy as np
from scipy.ndimage import binary_erosion

from face_v8_cal_preview import raster
from face_v10 import save
from face_v12_eye import CHART
from face_v12_projection import matrix,project,mesh,rig
from face_v152_metrics import LIGHTS,BANDS,distribution,LUMA,boxes,frame
from face_v1511 import ACTORS,ROOT,folder,load

CROWN=(318,115,706,214)
from mv_measure import digest,read_json,rgb
from nose_v5_mesh import parse,channel
from verify import require


def bands(k,old,new):
    """Reuse V15.2 shell-space radii but derive coverage from the actual V15.10/11 pair."""
    p,f=mesh(old,k)
    pos,tri=mesh(new,k)
    def uvs(blob):
        d,b=parse(blob)
        attrs=d['meshes'][0]['primitives'][0]['attributes']
        return channel(d,b,attrs['TEXCOORD_0'])
    uv=uvs(old)
    require(np.array_equal(f,tri) and np.array_equal(uv,uvs(new)),
            'Unmatched V15.10 projection')
    eye=(abs(uv-CHART)<.031).all(1)
    require(eye.sum()==7168,'Changed optical shell')
    xy,z=project(p,matrix(k,rig(k,0)))
    updated,_=project(pos,matrix(k,rig(k,0)))
    rad=np.linalg.norm(uv-CHART,axis=1)*500.
    corners=xy[f]-.5
    u,v=(corners[:,1:]-corners[:,:1]).transpose(1,0,2)
    facing=u[:,0]*v[:,1]<u[:,1]*v[:,0]
    lower,upper=corners.min(1),corners.max(1)
    size=(124,68)
    out={n:[] for n in BANDS}
    for x0 in (334,566):
        origin=np.array([x0,464])
        visible=f[facing & (lower<origin+size).all(1) & (upper>=origin).all(1)]
        # Dental fitting may relocate vertices outside the eye windows.
        included=updated[tri]-.5
        inside=(included.min(1)<origin+size).all(1)&(included.max(1)>=origin).all(1)
        affected=np.unique(np.r_[visible.ravel(),tri[inside].ravel()])
        require(np.array_equal(p[affected],pos[affected]),'Changed eye window geometry')
        def depth(indices):
            return raster(xy-origin,z,None,indices,size,depth_only=True)
        shell=visible[eye[visible].all(1)]
        full=depth(visible)
        open_eye=binary_erosion((full>0)&(full==depth(shell)),iterations=2)
        for key,(lo,hi) in BANDS.items():
            region=((rad[shell]>=lo)&(rad[shell]<=hi)).all(1)
            yy,xx=np.where(open_eye&(full==depth(shell[region])))
            require(len(yy)>=150,'Insufficient projected coverage '+key)
            out[key].append((yy+origin[1],xx+origin[0]))
    return out


def crown(image):
    l,t,r,b=CROWN
    lum=image[t:b,l:r]@LUMA
    return dict(mean=float(lum.mean()),p95=float(np.percentile(lum,95)),
                p99=float(np.percentile(lum,99)),above80_pct=float(100.*np.mean(lum>=80.)))


def study(k):
    heads={name:load(k,name) for name in ('prior','styled')}
    masks=bands(k,*heads.values())
    results={}
    worlds={}
    for name,blob in heads.items():
        path=folder(k,name)
        capture=read_json(path/'capture.json')
        require(capture['model']==sha256(blob).hexdigest(),'Unpaired optical head')
        result=results[name]=dict(model=capture['model'],lamps={})
        for light in LIGHTS:
            view=capture['views'][light]
            image=path/light/'front.png'
            scene=read_json(path/(light+'.json'))
            shot,=[s for s in scene['shots'] if s['name']=='front']
            pin=view['frames']['front']
            require(shot==dict(rig(k,0),name='front') and scene['width']==scene['height']==1024,
                    'Camera drift')
            match=(view['world'],view['adapter'],view['backend'],capture['renderer'],pin['mask'])
            require(worlds.setdefault(light,match)==match and digest(image)==pin['png'] and
                    digest(path/(light+'.age3d.at'))==view['world'],'Camera or lamp changed')
            pixels=rgb(image)
            skin=frame(pixels,boxes(k),masks)
            row=result['lamps'][light]=dict(source=pin['png'],crown=crown(pixels),
                skin={n:skin[n] for n in ('cheek','nose_cheek','lower_lid','bridge','brow')})
            for key,eyes in masks.items():
                selected=np.vstack([pixels[ids] for ids in eyes])
                row[key]=distribution(selected@LUMA,selected.max(axis=1))
            row['contrast']=row['sclera']['median']-row['iris']['median']
    return results


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    data=dict(version='15.11',bands_mm=BANDS,crown_box=CROWN,
              protocol='Neutral front portrait, visible shell eroded by two pixels. '
              'Chart-space bands approximate iris and sclera. Encoded luma on the projected shell '
              'does not measure gaze accuracy or refracted boundaries. The fixed crown window and '
              'L>=80 fraction summarize the upper tail of dark hair highlights under each lamp.',
              actors={k:study(k) for k in ACTORS})
    save(ROOT/'stability/optics.json',data,args.write)
    for k,row in data['actors'].items():
        for light in LIGHTS:
            print(k,light,[round(r['lamps'][light]['contrast'],3) for r in row.values()])
