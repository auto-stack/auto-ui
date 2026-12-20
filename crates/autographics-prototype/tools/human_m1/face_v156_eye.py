"""Separate cornea V2 material study on an immutable V15.5 head."""
from pathlib import Path

import numpy as np

from face_v154_eye import CONFIG as PRIOR, BOX, optical_tile, read_texture, texture
from mv_measure import read_json
from nose_v5_mesh import parse, repack
from verify import require

CONFIG=Path(__file__).with_suffix('.at')


def bake(blob,k,config=None):
    require(k in ('f1','m1'),'Unknown orbital head')
    cfg=read_json(CONFIG)[k] if config is None else config
    require(set(cfg)=={'iris_gain','sclera_gain','shadow_relief','limbus_gain'},'Unexpected controls')
    old=read_json(PRIOR)[k]
    new=optical_tile(dict(old,**cfg))
    doc,buf=parse(blob)
    require(doc['nodes'][0]['name']==k and
            doc['materials'][0]['extras'].get('age_cornea_v2') is True,'Unregistered cornea')
    img=read_texture(doc,buf,0)
    x,y,r,b=BOX
    patch=img[y:b,x:r]
    require(np.array_equal(patch,optical_tile(old)),'Expected primary V15.5 optics')
    changed=int((patch!=new).any(2).sum())
    patch[:]=new
    return repack(doc,texture(doc,buf,0,img),{}),dict(controls=cfg,changed=changed,box=list(BOX))
