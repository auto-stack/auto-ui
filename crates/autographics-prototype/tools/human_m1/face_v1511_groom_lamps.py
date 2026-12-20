"""Build or verify the V15.11 four-lamp crop comparison on the original AGE files."""
import json
from argparse import ArgumentParser
from pathlib import Path

from face_v9_surface_review import record
from face_v1511 import ROOT,OLD,folder
from mv_measure import read_json,digest
from verify import require


def run(write=False):
    dest=ROOT/'stability'
    info=read_json(dest/'optics.json')
    require(info['version']=='15.11' and ROOT.parent==OLD.parent,'Unmatched laboratory')
    for k,actor in info['actors'].items():
        for stage,entry in actor.items():
            for lamp,frame in entry['lamps'].items():
                actual=folder(k,stage)/lamp/'front.png'
                require(digest(actual)==frame['source'],'Changed gallery image')
    body=json.dumps(info,allow_nan=False,sort_keys=True,separators=(',',':')).replace('<',r'\u003c')
    page=Path(__file__).with_suffix('.html').read_text(encoding='utf8')
    record(dest/'lamps.html',page.replace('@@DATA@@',body).encode('utf8'),write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    run(**vars(cli.parse_args()))
