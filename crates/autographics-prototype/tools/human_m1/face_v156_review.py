"""Publish the local V15.6 study only after replaying the decision against both heads."""
from argparse import ArgumentParser
import json
from pathlib import Path

from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v11 import contacts
from face_v152_runtime import seal
from face_v154_review import decision
from face_v156 import ACTORS, ROOT, MODES, MATERIAL, PLAN, REFERENCES, capture, folder
from face_v156_gate import run as scan_gate
from face_v156_contour import run as contours
from face_v156_metrics import run as measure
from face_v156_transfer import run as transfer
from face_v156_regions import run as regions
from face_v156_confirmation import run as confirmation
from face_v156_lid import CONFIG
from mv_measure import read_json, digest
from verify import require


def verify():
    gate=scan_gate()
    checks=decision(gate['bare'])
    profile=contours()
    images=measure()
    depths=transfer()
    regions()
    confirmation()
    stability=read_json(ROOT/'stability/report.json')
    contact=read_json(ROOT/'contact/report.json')
    bank=read_json(ROOT/'basis/report.json')
    identities=read_json(ROOT/'basis/actors.json')
    renderer=digest(seal(WORK))
    paired=read_json(ROOT/'paired/report.json')
    held=read_json(ROOT/'basis/filtered.json')
    require(digest(ROOT/'basis/au12.npz')==bank['pin']
            and identities['renderer']==contact['renderer']==renderer==paired['renderer']
            and contact['config']==digest(CONFIG)
            and paired['depth_sha256']==digest(ROOT/'paired/depth.json'),'Changed study input')
    require(len(paired['views'])==6 and len(paired['cases'])==2 and paired['frames']==18
            and len(held['bounds'])==8 and all(s['min_projected_ratio']>.42 for s in held['bounds'].values())
            and all(all(row[n]==v for n,v in bank['validation']['summary'][k].items())
                    for k,row in held['summary'].items()),'Missing independent controls')
    for rec in paired['views']:
        for stage in paired['stages']:
            pin=rec['stages'][stage]
            shot=ROOT/'paired'/rec['pose']/stage/(rec['key']+'.png')
            require(digest(shot)==pin['frame_sha256'] and pin['renderer_sha256']==renderer,
                    'Paired frame drift')
    primary=0
    actors={}
    for k in ACTORS:
        contacts(WORK,k,ROOT,False)
        capture(k,MODES+MATERIAL,False,False)
        metadata={}
        for mode in MODES+MATERIAL:
            folder_path=folder(k,mode)
            metadata[mode]=read_json(folder_path/'model.json')
            primary+=sum(len(v['frames']) for v in read_json(folder_path/'capture.json')['views'].values())
        head=metadata['bare']
        optical=contact['actors'][k]
        require(head['sha256']==gate['bare']['models'][k]['v156']==optical['sha256']
                and not optical['flips']['skin'] and not optical['peak']['skin_skin']
                and all(not optical['visibility'][tag]['pixels_ge2'] for tag in ('blink','blink35','blink60')),'Orbital skin or identity failure')
        require(digest(folder(k,'wide')/'with-lids.glb')==gate['wide']['models'][k]['v156'],
                'Lost wide registration')
        for name,item in optical['views'].items():
            for tag,pin in item['frames'].items():
                require(digest(ROOT/'contact'/k/name/(tag+'.png'))==pin['png'],'Changed iris probe')
        recipe=identities['actors'][k]
        base=ROOT/'basis'/k
        param=ROOT/'actors'/k/'color.at'
        spec=read_json(param)
        require(spec['basis']==PLAN['basis'] and spec['motion']==recipe['motion']==bank['pin']
                and spec['actor']==k and spec['controls']==head['shape']['controls']
                and spec['coefficients']==head['shape']['coefficients']
                and spec['skin']==metadata['color']['skin']['controls']
                and spec['optics']==metadata['color']['eye']['controls']
                and spec['hair']==metadata['styled']['hair']['config']
                and spec['eyes']==head['eyelid']['controls'],'Changed recipe')
        require(recipe['model']==digest(base/(k+'.glb')) and recipe['min_projected_ratio']>.42,
                'Changed face shell')
        for tag,pin in recipe['view']['frames'].items():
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
            contact=optical['visibility'],bound=recipe['min_projected_ratio'],recipe_bytes=param.stat().st_size)
    counts=dict(primary=primary,motion=stability['total'],contact=contact['frame_count'],shell=identities['count'],paired=paired['frames'])
    require(counts==dict(primary=720,motion=312,contact=36,shell=16,paired=18),'Unexpected frame count')
    return dict(actors=actors,counts=counts,checks=checks,held=held['summary'],paired=paired['overall']['means'],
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
