"""Pinned AST-Face anonymous AU0/AU12 pairs, offline research use only.

The supplier publishes neutral and expressive non-textured, standardized
meshes. No photographs, textures or controlled scans are fetched here.
Do not bundle identities, meshes, fitted coefficients or learned bases.
"""
from argparse import ArgumentParser
from hashlib import sha256
import json
from pathlib import Path
import struct
import zlib

import numpy as np


INVENTORY=Path(__file__).with_suffix(".at")
MANIFEST_SHA256="eb07b94da1a22fb9453a5caa7932e4803340cb284160223f0444c42385a87d6f"
CREDIT="Yaopu Zhao et al., AST-Face (2026), doi:10.17605/OSF.IO/XK4F6"
LICENSE=("AST-Face public tier. No OSF node license specified. "
         "Local research use only; no redistribution or commercial permission assumed.")
SCALE=100.
CENTRAL_TIP=8191
# Zero-based vertices on the registered template, fixed in both expressions.
# Signs refer to the model X axis. Local alignment guides were checked on the
# training mean, not subject-specific annotations or clinical landmarks.
LANDMARKS=dict(
    tip=CENTRAL_TIP,subnasale=8204,philtrum=8210,upper_lip=8215,
    lip_seam=8227,lower_lip=8235,
    alar_base_neg=6137,alar_base_pos=10252,alar_outer_neg=6001,alar_outer_pos=10372,
    inner_eye_neg=6086,inner_eye_pos=10075,outer_eye_neg=1829,outer_eye_pos=14195,
    mouth_corner_neg=6167,mouth_corner_pos=10535,cupid_neg=7374,cupid_pos=9054,
    cheek_neg=4073,cheek_pos=12313,fold_neg=5371,fold_pos=11030)


def _groups():
    # Assigned before transfer. Missing or corrupt data abort the entire group.
    ids=[f"ast{i:03d}" for i in range(5,99)]
    ids.sort(key=lambda name:sha256(("AGE-V6-AU0-1/"+name).encode("ascii")).digest())
    return dict(train=tuple(sorted(ids[:40])),test=tuple(sorted(ids[40:48])))


GROUPS=_groups()


def inventory():
    data=INVENTORY.read_bytes().replace(b"\r\n",b"\n")
    if sha256(data).hexdigest()!=MANIFEST_SHA256:
        raise ValueError("V6 AST-Face input manifest changed")
    spec=json.loads(data)
    expected={k+suffix for ids in _groups().values() for k in ids for suffix in ("","_au12")}
    if set(spec["members"])!=expected:
        raise ValueError("Incorrect donor roster")
    return spec


def _mesh(path,spec,key,action):
    stem=key if action=="au0" else key+"_au12"
    start,last,crc,pin,packed=spec["members"][stem]
    src=(path/(stem+".entry")).read_bytes()
    if len(src)!=last-start+1 or sha256(src).hexdigest()!=packed:
        raise ValueError("Wrong AST-Face ZIP byte range "+stem)
    n,x=struct.unpack_from("<HH",src,26)
    expected=f"ASTFace_Public/{key}/Standardized Meshes/{key}_{action}.obj".encode("ascii")
    if (src[:4]!=b"PK\x03\x04" or struct.unpack_from("<H",src,8)[0]!=8
            or src[30:30+n]!=expected):
        raise ValueError("Unexpected compression, subject or expression "+stem)
    decoder=zlib.decompressobj(-15)
    data=decoder.decompress(src[30+n+x:],2_500_000)
    if not decoder.eof or zlib.crc32(data)!=int(crc,16) or sha256(data).hexdigest()!=pin:
        raise ValueError("Corrupt standardized mesh "+stem)
    # The pinned entries contain only unadorned OBJ v/f rows.
    points,faces=data.split(b"\nf ",1)
    p=np.fromstring(points.replace(b"v ",b"").decode("ascii"),dtype=float,sep=" ").reshape(-1,3)
    f=np.fromstring(faces.replace(b"\nf ",b" ").decode("ascii"),dtype="<i8",sep=" ").reshape(-1,3)-1
    if (p.shape!=(33390,3) or f.shape!=(66190,3) or not np.isfinite(p).all()
            or f.min()<0 or f.max()>=len(p) or
            sha256(f.astype("<i4").tobytes()).hexdigest()!=spec["topology_i32_sha256"]):
        raise ValueError("Invalid AST-Face geometry "+stem)
    return p*SCALE,f


def _load(path,group,paired):
    if group not in _groups():
        raise ValueError("Expected train or test")
    path=Path(path)
    spec=inventory()
    result={}
    tri=None
    for key in _groups()[group]:
        p,f=_mesh(path,spec,key,"au0")
        if tri is None:
            tri=f
            tri.setflags(write=False)
        elif not np.array_equal(tri,f):
            raise ValueError("Neutral topology drift")
        origin=p[CENTRAL_TIP].copy()
        p-=origin
        first,last,_,pin,packed=spec["members"][key]
        meta=dict(id=key,group=group,license=LICENSE,credit=CREDIT,units="nominal mm",
                  source=spec["source"],paper=spec["paper"],archive=spec["archive"],
                  range=[first,last],sha256=pin,entry_sha256=packed,expression="AU0",
                  origin_mm=origin.tolist(),tip_index=CENTRAL_TIP,
                  frame=np.eye(3).tolist(),translation_mm=[0.,0.,0.],
                  nominal_mm_per_unit=SCALE,metric_scale_verified=False,
                  topology_sha256=spec["topology_i32_sha256"],manifest_sha256=MANIFEST_SHA256,
                  source_type="AST-Face registered structured-light scan",
                  sample_vertices=len(p),sample_faces=len(tri))
        if paired:
            q,g=_mesh(path,spec,key,"au12")
            if not np.array_equal(tri,g):
                raise ValueError("Expression topology drift")
            first,last,_,pin,packed=spec["members"][key+"_au12"]
            meta.update(paired_expression="AU12",expression_sha256=pin,
                        expression_range=[first,last],expression_entry_sha256=packed)
            # Preserve rigid movement for the independent registration stage.
            result[key]=(p,q-origin,tri,meta)
        else:
            result[key]=(p,tri,meta)
    return result


def load_group(path,group):
    """Return {subject: (neutral, faces, metadata)} for exactly one split."""
    return _load(path,group,False)


def load_pairs(path,group):
    """Return {subject: (neutral, AU12, faces, metadata)} in one neutral frame."""
    return _load(path,group,True)


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("path",type=Path)
    cli.add_argument("group",choices=("train","test"))
    cli.add_argument("--inventory",action="store_true")
    args=cli.parse_args()
    spec=inventory()
    if args.inventory:
        for key in GROUPS[args.group]:
            for suffix in ("","_au12"):
                name=key+suffix
                first,last,_,_,pin=spec["members"][name]
                print(name+".entry",spec["archive"],f"{first}-{last}",pin)
    else:
        samples=load_pairs(args.path,args.group)
        print(args.group,len(samples),"AU0/AU12 pairs verified",spec["topology_i32_sha256"])
