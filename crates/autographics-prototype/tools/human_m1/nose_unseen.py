"""Locked AST-Face AU0 inputs for independent evaluation, never for training.

Only public non-textured standardized meshes are read. No subject-specific
registration, symmetry fit, rescaling, remeshing or surface filtering.
"""
from argparse import ArgumentParser
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import struct
import zlib

import numpy as np

PAGE = "https://osf.io/xk4f6/"
PAPER = "https://doi.org/10.1038/s41597-026-07098-2"
ARCHIVE = "https://osf.io/download/ym24q/"
LICENSE = ("AST-Face public tier, anonymized standardized meshes. OSF node_license "
           "unspecified. Local validation only. No redistribution grant assumed.")
# name: (inclusive archive byte range, uncompressed CRC-32 and OBJ digest).
# IDs and ranges were frozen before the first OBJ was read.
SELECTION = {
    "ast001": (5732999,6356012,0x2ebfac43,
               "829ec6f59d94a8b49a515c33877c50af4c838deb83f0ce713d8b38fff8c98397"),
    "ast002": (20798441,21423878,0x877b1fbb,
               "9dfbaf1245dd9cbc8961dbb181bd9b0d10a4c0a8dd29775d1ef570ee0d435a32"),
    "ast003": (35923588,36548569,0x45ac47b9,
               "02fce8008af28377aecbb473f7d78a2a6194ad06ca91148ecbd076a23b61074b"),
    "ast004": (51043370,51668207,0x8cc09e26,
               "666dbe1e13300308cc2f04004206bdc9cb190eedccb1eeb747db085b1b0a7a55"),
}
NOMINAL_MM_PER_UNIT = 100.
# One common index on the supplied topology, not the per-mesh highest point.
CENTRAL_TIP = 8191


def _obj(entry, key, crc, expected_hash):
    """Decode one range, with neither arbitrary ZIP paths nor extraction."""
    name = f"ASTFace_Public/{key}/Standardized Meshes/{key}_au0.obj"
    if len(entry)<30 or entry[:4]!=b"PK\x03\x04" or struct.unpack_from("<H",entry,8)[0]!=8:
        raise ValueError("Invalid AST-Face member header")
    n,extra = struct.unpack_from("<HH",entry,26)
    if entry[30:30+n]!=name.encode("ascii"):
        raise ValueError("Wrong AST-Face identity or expression")
    decoder = zlib.decompressobj(-15)
    data = decoder.decompress(entry[30+n+extra:],2_500_000)
    if not decoder.eof or zlib.crc32(data)!=crc or sha256(data).hexdigest()!=expected_hash:
        raise ValueError("AST-Face geometry failed integrity checks")
    return data


def load_unseen(path: Path):
    """Read all four subjects in order and keep original axes and topology."""
    samples = {}
    topology = None
    for key,(first,last,crc,pin) in SELECTION.items():
        file = Path(path)/(key+".entry")
        if file.stat().st_size!=last-first+1:
            raise ValueError("Truncated or incorrect calibration archive range: "+key)
        entry = file.read_bytes()
        data = _obj(entry,key,crc,pin)
        p = np.loadtxt((l for l in BytesIO(data) if l.startswith(b"v ")),usecols=(1,2,3))
        f = np.loadtxt((l for l in BytesIO(data) if l.startswith(b"f ")),dtype=np.int64,usecols=(1,2,3))-1
        if (p.shape!=(33390,3) or f.shape!=(66190,3) or not np.isfinite(p).all()
                or f.min()<0 or f.max()>=len(p)):
            raise ValueError("Invalid standardized mesh: "+key)
        if topology is not None and not np.array_equal(f,topology):
            raise ValueError("Inconsistent standardized topology: "+key)
        topology = f
        p *= NOMINAL_MM_PER_UNIT
        origin = p[CENTRAL_TIP].copy()
        p -= origin
        meta = dict(id=key,source=PAGE,source_type="AST-Face standardized structured-light scan",
                    license=LICENSE,paper=PAPER,archive=ARCHIVE,range=[first,last],
                    credit="Yaopu Zhao et al., AST-Face (2026), doi:10.17605/OSF.IO/XK4F6",
                    sha256=pin,entry_sha256=sha256(entry).hexdigest(),expression="AU0",
                    role="validation_only",origin_mm=origin.tolist(),tip_index=CENTRAL_TIP,
                    frame=np.eye(3).tolist(),translation_mm=[0.,0.,0.],
                    units="nominal mm",nominal_mm_per_unit=NOMINAL_MM_PER_UNIT,
                    metric_scale_verified=False,sample_vertices=len(p),sample_faces=len(f))
        samples[key] = p,f,meta
    return samples


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("path",type=Path)
    cli.add_argument("--inventory",action="store_true")
    args=cli.parse_args()
    if args.inventory:
        for name,(start,end,_,digest) in SELECTION.items():
            print(name+".entry",ARCHIVE,f"{start}-{end}",digest)
    else:
        print(json.dumps({name:meta for name,(_,_,meta) in load_unseen(args.path).items()},allow_nan=False))
