"""Second-pass groom contrast. Preserve initial material results and all head pixels."""
from argparse import ArgumentParser
from hashlib import sha256

import numpy as np

from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v11_skin import read_texture, texture
from face_v153 import validate_prefix
from face_v153_stability import tile_changes
from face_v154 import ROOT, ACTORS, folder, capture, verify_pair
from face_v154_hair import TILE
from face_v154_stability import evaluate
from mv_measure import digest, read_json
from nose_v5_mesh import parse, repack
from verify import require


def darken(alb, orm):
    # Compress pigment midtones while varying occlusion and roughness along
    # individual fibres. Keep the alpha cutout, dispatch flags and UVs intact.
    x,y,r,b = TILE
    core = alb[y:b,x:r,:3]
    shade = np.clip((core[...,0].astype(float)-144.)*2.8+61.,28.,230.)
    core[:] = np.rint(shade[...,None]*[1.,.965,.943])
    layer = orm[y//2:b//2,x//2:r//2]
    offset = layer[...,0].astype(float)-202.
    layer[...,0] = np.rint(np.clip(111.+6.*offset,40.,231.))
    layer[...,1] = np.rint(np.clip(212.-4.*offset,155.,250.))


def build(k, write):
    src = folder(k,'styled')
    blob = (src/(k+'.glb')).read_bytes()
    pin = sha256(blob).hexdigest()
    require(pin == read_json(src/'capture.json')['model'], 'Changed first-pass source')
    doc, buf = parse(blob)
    alb, orm = (read_texture(doc,buf,i) for i in (2,0))
    darken(alb,orm)
    changes = [tile_changes(read_texture(doc,buf,i),tile,i) for i,tile in ((2,alb),(0,orm))]
    out = repack(doc,texture(doc,texture(doc,buf,2,alb),0,orm),{})
    verify_pair((folder(k,'matched')/(k+'.glb')).read_bytes(),out)
    validate_prefix((folder(k,'bare')/(k+'.glb')).read_bytes(),out)
    dest = folder(k,'finish')
    record(dest/(k+'.glb'),out,write)
    save(dest/'model.json',dict(parent=pin,sha256=sha256(out).hexdigest(),bytes=len(out),
         changed_texels=changes),write)


def run(write=False, replay=False):
    report = read_json(ROOT/'stability/report.json')
    rows = {}
    for k in ACTORS:
        build(k, write)
        capture(k,['finish'],write,replay)
        row = rows[k] = evaluate(WORK,k,'finish',write,replay)
        base = report['actors'][k]['baseline']
        require(all(row[key]==base[key] for key in ('renderer','adapter','backend','scene','stage')),
                'Unpaired motion replay')
    save(ROOT/'stability/finish.json',dict(actors=rows,previous=digest(ROOT/'stability/report.json'),
         count=sum(len(fs) for row in rows.values() for fs in row['frames'].values())),write)


if __name__ == '__main__':
    cli = ArgumentParser(description=__doc__)
    action = cli.add_mutually_exclusive_group()
    action.add_argument('--write',action='store_true')
    action.add_argument('--replay',action='store_true')
    run(**vars(cli.parse_args()))
