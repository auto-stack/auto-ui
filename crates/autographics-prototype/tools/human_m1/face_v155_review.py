"""Publish the local V15.5 study only after replaying the decision against both heads."""
from argparse import ArgumentParser
import json
from pathlib import Path

from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v152_runtime import seal
from face_v154_review import decision
from face_v155 import ACTORS, ROOT, MODES, PLAN, REFERENCES, capture, folder
from face_v155_gate import run as scan_gate
from face_v155_contour import run as contours
from face_v155_metrics import run as measure
from face_v155_transfer import run as transfer
from face_v155_lid import CONFIG
from mv_measure import read_json, digest
from verify import require


def verify():
    gate=scan_gate()
    checks=decision(gate['bare'])
    profile=contours()
    images=measure()
    depths=transfer()
    stability=read_json(ROOT/'stability/report.json')
    contact=read_json(ROOT/'contact/report.json')
    bank=read_json(ROOT/'basis/report.json')
    identities=read_json(ROOT/'basis/actors.json')
    renderer=digest(seal(WORK))
    require(digest(ROOT/'basis/local.npz')==bank['sha256']==PLAN['basis']
            and identities['renderer']==contact['renderer']==renderer
            and contact['config']==digest(CONFIG),'Changed study input')
    primary=0
    actors={}
    for k in ACTORS:
        capture(k,MODES,False,False)
        metadata={}
        for mode in MODES:
            folder_path=folder(k,mode)
            metadata[mode]=read_json(folder_path/'model.json')
            primary+=sum(len(v['frames']) for v in read_json(folder_path/'capture.json')['views'].values())
        head=metadata['bare']
        optical=contact['actors'][k]
        require(head['sha256']==gate['bare']['models'][k]['v155']==optical['sha256']
                and not optical['flips']['skin'] and not optical['peak']['skin_skin']
                and not optical['visibility']['blink']['pixels_ge2'],'Orbital skin or identity failure')
        require(digest(folder(k,'wide')/'with-lids.glb')==gate['wide']['models'][k]['v155'],
                'Lost wide registration')
        for name,item in optical['views'].items():
            for tag,pin in item['frames'].items():
                require(digest(ROOT/'contact'/k/name/(tag+'.png'))==pin['png'],'Changed iris probe')
        recipe=identities['actors'][k]
        require(recipe['preset']==digest(ROOT/'actors'/k/'identity.at'),'Changed recipe')
        for label,entry in recipe['variants'].items():
            base=ROOT/'basis'/k/label
            require(entry['pin']==digest(base/(k+'.glb')),'Changed face shell')
            for tag,pin in entry['view']['frames'].items():
                require(digest(base/'studio'/(tag+'.png'))==pin['png'],'Changed shell image')
        motion=stability['actors'][k]
        for mode,item in motion.items():
            require(item['renderer']==renderer and item['model']==metadata[
                    'prior' if mode=='baseline' else mode]['sha256'],'Mismatched motion')
            for sample,pins in item['frames'].items():
                for tag,pin in pins.items():
                    require(digest(ROOT/'stability'/k/mode/sample/(tag+'.png'))==pin,'Motion drift')
        actors[k]=dict(yaw=REFERENCES[k]['yaw'],shape=head['shape'],lid=head['eyelid'],
            comparison=images[k],motion={n:s['windows'] for n,s in motion.items()},
            contour=profile['actors'][k]['mean_pp'],transfer=depths[k]['score'],
            contact=optical['visibility'],impact=recipe['impact'],recipe_bytes=recipe['bytes'])
    counts=dict(primary=primary,motion=stability['total'],contact=contact['frame_count'],shell=identities['count'])
    require(counts==dict(primary=432,motion=312,contact=36,shell=12),'Unexpected frame count')
    return dict(actors=actors,counts=counts,checks=checks,rank=bank['rank'],held=bank['held']['scores'],
                gate=digest(ROOT/'gate.json'),wide_failures=len(gate['wide']['failures']),
                small_regressions=len(gate['bare']['regressions']),renderer=renderer,
                status='local_research_pending_review')


def run(write=False):
    summary=verify()
    template=Path(__file__).with_suffix('.html').read_text(encoding='utf8')
    save(ROOT/'review.json',summary,write)
    body=json.dumps(summary,sort_keys=True,allow_nan=False,separators=(',',':')).replace('<',r'\u003c')
    record(ROOT/'index.html',template.replace('@@DATA@@',body).encode(),write)
    print(summary['counts'],summary['status'])


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    run(**vars(cli.parse_args()))
