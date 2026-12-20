"""Local-only V9 lab report. Distinguish archived geometry from explorations."""
from argparse import ArgumentParser
import json
from pathlib import Path
import numpy as np

from bake import WORK,write_json
from face_v9_inputs import ACTORS, raster
from face_v9_field import CONFIG,partition,usable
from face_v8_calibration import regions
from face_v9_model import geometry
from mv_measure import read_json,digest
from verify import require


def build(work):
    lab=work/'face-v9-lab'
    old=work/'face-v8-review'
    paths={}
    def record(p):
        url=p.relative_to(work).as_posix()
        paths[url]=digest(p)
        return read_json(p)
    fit=record(lab/'measures.json')
    light=record(lab/'lights/lighting.json')
    photo=[record(lab/where/'report.json') for where in ('camera','camera-final','camera-native')]
    require(all(f['summary']['paired']==6 for f in photo) and
            all(f['baseline_sha256']==digest(lab/'camera'/'report.json') for f in photo[1:]),
            'Camera mismatches')
    surface=record(lab/'surface/surface.json')
    old_shots=record(old/'report.json')['files_sha256']
    stats={}
    for pose,k in ACTORS.items():
        case=fit['cases'][pose]
        folder=lab/'fit'/pose
        identity=record(folder/'identity.at')
        scan=np.load(lab/'registered'/pose/'scan.npy',allow_pickle=False)
        require(digest(folder/'identity.at')==case['recipe_sha256'] and
                digest(lab/'registered'/pose/'scan.npy')==identity['grid_sha256'] and
                digest(old/'after'/(k+'.glb'))==case['source_sha256']==surface['cases'][k]['source_sha256'],
                'Identity mismatch')
        grid={}
        for name in ('fit','look','native'):
            sub=lab/name/pose
            shots=case['frames']
            glb=sub/(k+'.glb')
            sha=digest(glb)
            contact=record(sub/'contacts.json')
            if name!='fit':
                meta=record(sub/'report.json')
                require(sha==meta['model']==contact['model'] and
                        meta['identity']==case['recipe_sha256'],'Look mismatch')
                shots=meta['shots']
            else:
                require(sha==case['glb_sha256']==contact['sha256'],'Stale fit')
            for n,stamp in shots.items():
                base='whole/after/'+k+'/'+n+'.png'
                require(digest(sub/'frames'/(n+'.png'))==stamp and digest(old/base)==old_shots[base],
                        'Portrait drift')
            if name=='native':
                require(light['cases'][pose]['model']==sha,'Stale material')
                for p,h in light['cases'][pose]['files'].items():
                    require(digest(lab/'lights'/p)==h,'Lighting drift')
            for stage,blob in [(name,glb),('v8',old/'after'/glb.name)]:
                if stage in grid:
                    continue
                _,_,_,_,q,f,_=geometry(identity,blob.read_bytes())
                grid[stage]=raster(q,usable(q,f),100)
        tile=partition(scan[:,:,0],scan[:,:,1],read_json(CONFIG)['scan_split'])
        m=regions(scan)
        m['total']=np.logical_or.reduce(list(m.values()))
        values={}
        for label,mask in m.items():
            use=mask&tile
            values[label]={name:float(abs(g[use,2]-scan[use,2]).mean()) for name,g in grid.items()}
            for name in ('v8','fit'):
                req=case['depth'][label]['holdout']['v8' if name=='v8' else 'v9']['mean']
                require(abs(values[label][name]-req)<.00001,'Changed depth coverage')
        size=record(lab/'size/native'/k/'size.json')
        require(size['levels']['full']['sha256']==sha,'Unrelated size measurements')
        packet={}
        for level,info in size['levels'].items():
            af=lab/'size/standalone/native'/(k+'-'+level+'.af9')
            require(af.stat().st_size==info['standalone_bytes'],'Stale compressed data')
            packet[level]=info['standalone_bytes']
        one,two,three=[f['by_pose'][pose]['stages'] for f in photo]
        cam=[one['v8']['mean_pp'],one['v9']['mean_pp'],two['final']['mean_pp'],three['final']['mean_pp']]
        stats[k]=dict(pose=pose,depth=values,distances=cam,scan=one['scan']['mean_pp'],sizes=packet,
                      views=photo[0]['by_pose'][pose]['paired'],recipe=case['recipe_bytes'],
                      lights=light['cases'][pose]['windows'])
    return dict(cases=stats,files=paths)


def main(work,write):
    lab=work/'face-v9-lab'
    data=build(work)
    html=Path(__file__).with_suffix('.html').read_text(encoding='utf8')
    payload=json.dumps(data['cases'],ensure_ascii=True,allow_nan=False,separators=(',',':'))
    html=html.replace('__RESULTS__',payload)
    dest=lab/'index.html'
    if write:
        write_json(lab/'review.json',data)
        with dest.open('x',encoding='utf8') as h:
            h.write(html)
    require(read_json(lab/'review.json')==data and dest.read_text(encoding='utf8')==html,'Stale page')
    print(dest)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    main(args.work.resolve(),args.write)
