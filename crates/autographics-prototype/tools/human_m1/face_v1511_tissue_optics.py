"""Repeat the paired dynamic cornea probes with the V15.11 clips."""
from argparse import ArgumentParser
from hashlib import sha256

from bake import WORK
from face_v10 import save
from face_v152_runtime import seal
from face_v1510_source import subjects
from face_v1510_tissue_optics import compare
from face_v1511 import ROOT,ACTORS
from mv_measure import digest,read_json
from verify import require

DEST=ROOT/'track/optics'


def run(write=False,replay=False):
    exe=seal(WORK)
    clips={s:{} for s in subjects()}
    for s,group in clips.items():
        for k in ACTORS:
            path=ROOT/'transfer'/s/k/'joint'/(k+'.glb')
            result=compare(path.read_bytes(),k,exe,DEST/s/k,write,replay)
            require(result['sha256']==digest(path)==read_json(path.parent/'model.json')['model'],'Changed clip')
            print(s,k,'closed',result['closed'],'pass',result['passed'],
                  {tag:r['pixels_ge2'] for tag,r in result['signal'].items()},flush=True)
            group[k]=result
    items=[r for group in clips.values() for r in group.values()]
    passed=all(r['passed'] for r in items)
    report=dict(version='15.11',renderer=digest(exe),clips=clips,
        frame_count=8*len(items),closed_count=sum(r['closed'] for r in items),passed=passed,
        protocol='V15.10 calibrated cameras. Sample maximal mean aperture head-on and minimal mean '
        'aperture head-on and at 35 and 60 degrees. Identical meshes with cornea V2 enabled and disabled. '
        'If both central gaps are under 0.10 mm, require no pixel with an RGB channel difference of '
        'two or more codes. This is an optical signal test at selected poses, not a collision test.')
    if write and not passed:
        code=sha256(''.join(r['sha256'] for r in items).encode()).hexdigest()
        save(DEST/'rejected'/(code+'.json'),report,True)
    require(passed,'Unexpected cornea signal or missing positive control')
    save(DEST/'report.json',report,write)
    return report


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    flags=cli.add_mutually_exclusive_group()
    flags.add_argument('--write',action='store_true')
    flags.add_argument('--replay',action='store_true')
    run(**vars(cli.parse_args()))
