"""Matched AGE cornea response probes at the widest and narrowest real clip poses."""
from argparse import ArgumentParser
from hashlib import sha256
from tempfile import TemporaryDirectory
from pathlib import Path

import numpy as np
from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v152_capture import source,rig,run_view
from face_v152_runtime import seal
from face_v153_lid_review import probe
from face_v1510 import ROOT,ACTORS
from face_v1510_source import subjects
from face_v1510_tissue_track import decode
from mv_measure import digest,read_json,rgb
from verify import require

DEST=ROOT/'track/optics'


def choose(driver,positions,times):
    gaps=np.asarray([driver.measure(q)['lid_mm'] for q in positions])
    narrow=int(np.argmin(np.mean(gaps,axis=1)))
    wide=int(np.argmax(np.mean(gaps,axis=1)))
    def sample(i):
        # AGE loops an animation at its exact end. Sample just inside the end.
        return dict(index=i,time_s=float(times[i]),capture_s=float(min(times[i],times[-1]-.00001)),
                    aperture_mm=gaps[i].tolist())
    return dict(narrow=sample(narrow),wide=sample(wide))


def receive(clip,k,exe,folder,files,camera,write,replay):
    if write:
        folder.mkdir(parents=True,exist_ok=True)
    if replay or (write and not (folder/'meta.json').is_file()):
        with TemporaryDirectory(dir=folder,prefix='probe-') as tmp:
            path=Path(tmp)
            (path/(k+'.glb')).write_bytes(clip)
            (path/'stage.age3d.at').write_bytes(files['stage'].read_bytes())
            report=run_view(exe,path,'studio',camera,True,False)
            for tag in report['frames']:
                record(folder/(tag+'.png'),(path/'studio'/(tag+'.png')).read_bytes(),write)
            record(folder/'studio.age3d.at',(path/'studio.age3d.at').read_bytes(),write)
            save(folder/'meta.json',dict(report,model=sha256(clip).hexdigest()),write)
    meta=read_json(folder/'meta.json')
    require(meta['model']==sha256(clip).hexdigest() and digest(folder/'studio.age3d.at')==meta['world']
            and set(meta['frames'])=={s['name'] for s in camera['shots']} and
            all(digest(folder/(tag+'.png'))==item['png'] for tag,item in meta['frames'].items()),
            'Changed optical probe')
    return meta


def compare(blob,k,exe,folder,write,replay=False):
    selected=choose(*decode(blob,k))
    files=source(WORK,k)
    scene=rig(files,'studio',('front','angle35','angle60'))
    front,a,b=scene['shots']
    scene['shots']=[dict(s,name=tag,time=selected[key]['capture_s'])
                    for s,tag,key in ((front,'wide','wide'),(front,'narrow','narrow'),
                                      (a,'narrow35','narrow'),(b,'narrow60','narrow'))]
    versions={name:receive(geometry,k,exe,folder/name,files,scene,write,replay)
              for name,geometry in (('cornea',blob),('probe',probe(blob)))}
    require(versions['cornea']['world']==versions['probe']['world'],'Mismatched optical cameras')
    signal={}
    for tag,view in versions['cornea']['frames'].items():
        require(view['mask']==versions['probe']['frames'][tag]['mask'],'Silhouette changed')
        x,y=[rgb(folder/n/(tag+'.png')).astype(float) for n in versions]
        diff=abs(x-y).max(2)
        hits=diff>=2.
        signal[tag]=dict(pixels_ge2=int(hits.sum()),max_rgb=float(diff.max()))
        if tag in ('wide','narrow'):
            signal[tag]['halves']=[int(h.sum()) for h in np.split(hits,2,axis=1)]
    closed=max(selected['narrow']['aperture_mm'])<.10
    clear=all(signal[tag]['pixels_ge2']==0 for tag in ('narrow','narrow35','narrow60'))
    positive=signal['wide']['pixels_ge2']>0
    passed=(positive or max(selected['wide']['aperture_mm'])<.10) and (not closed or clear)
    return dict(sha256=sha256(blob).hexdigest(),selected=selected,views=versions,signal=signal,
                closed=closed,occluded=clear,positive_control=positive,passed=passed)


def run(write=False,replay=False):
    exe=seal(WORK)
    clips={s:{} for s in subjects()}
    for s,group in clips.items():
        for k in ACTORS:
            path=ROOT/'transfer'/s/k/'joint'/(k+'.glb')
            result=compare(path.read_bytes(),k,exe,DEST/s/k,write,replay)
            require(result['sha256']==digest(path)==read_json(path.parent/'model.json')['model'],'Changed clip')
            print(s,k,result['selected'],result['signal'],flush=True)
            group[k]=result
    items=[r for group in clips.values() for r in group.values()]
    require(all(r['passed'] for r in items),'Unexpected closed cornea signal or missing positive control')
    save(DEST/'report.json',dict(version='15.10',renderer=digest(exe),clips=clips,
         frame_count=8*len(items),closed_count=sum(r['closed'] for r in items),passed=True,
         protocol='Per clip select the recorded keys with the lowest and highest mean central aperture. '
         'Compare cornea V2 against the identical mesh without V2 at 1024 squared and SSAA 2. '
         'A signal is an RGB difference of at least two codes in any channel. If both eyelids '
         'have gaps below 0.10 mm, require zero signal head on and at 35 and 60 degrees. '
         'A narrow open eye is not a failed closure. Zero response is not a geometric visibility proof.'),write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    flags=cli.add_mutually_exclusive_group()
    flags.add_argument('--write',action='store_true')
    flags.add_argument('--replay',action='store_true')
    run(**vars(cli.parse_args()))
