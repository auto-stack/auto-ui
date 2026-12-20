"""Generate an offline review. Check original render, clip and measurement hashes."""
import json
from argparse import ArgumentParser
from pathlib import Path
import numpy as np
from face_v11 import ACTORS,CONFIG,MODES,LIGHTS,save
from face_v9_surface_review import record
from bake import WORK
from mv_measure import digest,read_json
from verify import require

TEMPLATE=Path(__file__).with_suffix('.html')


def fixed_width(study,refs):
    """After viewing the main results, re-evaluate only the ruler sensitivity."""
    out={}
    for k in ACTORS:
        out[k]={}
        for view in ('front','left'):
            rows={}
            for mode,base in [('styled10','old'),('groom10','bare'),('styled','bare')]:
                info=study[k]['neutral']
                ref=refs[k][view]['features']
                frame=info[mode][view]
                w=info[base][view]['width_px']
                ratio=frame['width_px']/w
                err=[abs(frame['features'][n]*ratio-ref[n]) for n in ref]
                rows[mode]=dict(own_width=frame['width_px'],bare_width=w,
                                mae_pp=float(np.mean(err)*100.))
            out[k][view]=rows
    return out


def review(work,write=False):
    lab=work/'face-v11-lab'
    files={}
    def pin(path,expected=None):
        result=digest(lab/path)
        require(expected is None or result==expected,'Changed evidence '+str(path))
        files[path]=result
        return result
    def read(path):
        pin(path)
        return read_json(lab/path)
    engine=pin('runtime/age-asset.exe')
    plate='../face-v9-lab/surface/refs/adult-face.png'
    pin(plate,CONFIG['reference'])
    comp=read('comparison.json')
    require(comp['renderer']==engine,'Changed shader build')
    fixed=fixed_width(comp['people'],comp['reference'])
    save(lab/'width.json',fixed,write)
    pin('width.json')
    studio=read('studio/study.json')
    angles=read('angles/report.json')
    eye=read('eye/study/report.json')
    cast={}
    def photos(root,cap):
        require(cap['renderer']==engine,'Shader drift')
        for name,value in cap['png'].items():
            pin(root+'/frames/'+name+'.png',value)
    for k in ACTORS:
        actor='actors/'+k+'/'
        renders=read(actor+'renders.json')
        asset=read(actor+'build.json')
        contact=read(actor+'contacts.json')
        for mode in MODES:
            cap=renders['cases'][mode]
            path=actor+mode
            pin(path+'/'+k+'.glb',cap['source'])
            require(cap['source']==asset['assets'][mode]['sha256'],'Stale actor')
            photos(path,cap)
            if mode in LIGHTS:
                for light,d in renders['lights'][mode].items():
                    pin(path+'/sun_'+light+'/'+light+'.png',d['png'])
            if mode in angles[k]['modes']:
                base='angles/'+k+'/'+mode
                angular=read(base+'/capture.json')
                require(angular['source']==cap['source'],'Stale oblique model')
                photos(base,angular)
            if mode in studio[k]:
                require(studio[k][mode]['source']==cap['source'],'Stale studio model')
                photos('studio/'+k+'/'+mode,studio[k][mode])
        for mode,s in eye[k]['modes'].items():
            photos('eye/study/'+k+'/'+mode,s['capture'])
        person=comp['people'][k]
        cast[k]=dict(projection=person['projection'],seam=person['seam'],texture=person['texture'],
                     box={view:row['box'] for view,row in comp['reference'][k].items()},
                     gap=contact['closed_mm'],angle=angles[k],width=fixed[k],
                     lights=person['lighting'])
        require(contact['source']==asset['assets']['styled']['sha256'],'Wrong contact evidence')
        rt=read('runtime/'+k+'/runtime.json')
        require(rt['renderer']==engine and rt['levels'][0]['sha256']==contact['source'],'Outdated LOD')
    pin('eye/study/index.html')
    pin('runtime/index.html')
    pin('../AGE-Face-11-local.zip',read('archive.json')['archive'])
    movie=read('movie/manifest.json')
    pin('movie/'+movie['movie'],movie['sha256'])
    require(movie['frames']==226 and not movie['audio'],'Video drift')
    data=dict(cast=cast,plate=plate,movie='movie/'+movie['movie'])
    template=TEMPLATE.read_text(encoding='utf-8')
    page=template.replace('__STUDY__',json.dumps(data,ensure_ascii=False,allow_nan=False,
                                                 separators=(',',':')).replace('<',r'\u003c'))
    record(lab/'index.html',page.encode(),write)
    pin('index.html')
    save(lab/'evidence.json',dict(version=11,engine=engine,files=files),write)
    print(len(files),'verified files,',sum(k.endswith('.png') for k in files),'PNG files')


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    review(args.work.resolve(),args.write)
