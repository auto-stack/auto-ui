"""Export one local, opt-in V15.5 face recipe without re-reading training scans."""
from argparse import ArgumentParser
from pathlib import Path

from face_v9_surface_review import record
from face_v155 import folder
from face_v155_identity import rebuild
from mv_measure import read_json
from verify import require


def export(recipe, dest, level='styled'):
    require(level in ('base','bare','styled') and dest.suffix.lower()=='.glb','Invalid export')
    cfg=read_json(recipe)
    k=cfg['actor']
    neutral=(folder(k,'old')/(k+'.glb')).read_bytes()
    result=rebuild(cfg,neutral)[('base','bare','styled').index(level)]
    record(dest,result,True)
    return len(result)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('recipe',type=Path)
    cli.add_argument('dest',type=Path)
    cli.add_argument('--level',choices=('base','bare','styled'),default='styled')
    args=cli.parse_args()
    print(args.dest,export(**vars(args)))
