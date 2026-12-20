"""HSRD-100 body-scan nasal patches for the AGE geometry study, local use only.

Each *.first file contains exactly the bytes from zero through the end of
the first ZIP entry. No textures, source photographs or remote code are used.
The prepare operation emits cached numeric local geometry, not game assets.
"""
import struct, zlib
from hashlib import sha256
from io import BytesIO
from pathlib import Path
import numpy as np

from nose_scan import orient
from surface import normals

PAGE="https://huggingface.co/datasets/digitalrealitylab/HSRD-100"
LICENSE="https://creativecommons.org/licenses/by/4.0/"
CREDIT=("HSRD-100 by Digital Reality Lab (www.digitalrealitylab.com), "+PAGE+
        ", CC BY 4.0 "+LICENSE+". Cropped, reoriented and registered nasal geometry, "
        "local statistical shape fitting for AGE. No textures or photos.")

# Original neutral pose ID, metadata, coarse tip in source axes (mm),
# exact first-entry length and SHA-256. One capture per person.
SAMPLES={
    "HSR0015-Body-023": ("Female",23,(91, 114, 1545),35764219,
        "6105603513cd8ee5f1a3e922283a702b48aadc5bc2a6ff10ba66b767c319ee7d"),
    "HSR0023-Body-017": ("Male",62,(-5, 100, 1533),38061001,
        "a6e9835ad2403bf747adb8273eb13b9808243b9e571998ba867c3263455f1510"),
    "HSR0027-Body-004": ("Female",41,(4, 161, 1503),37707076,
        "392fb6f02b65f75321deeefd2cff587d9512e820294784a75a3998ed3f54c8d8"),
    "HSR0028-Body-058": ("Female",21,(35, 193, 1506),38842848,
        "71aac5fed3afa2ef8e59fb78e40d0dbe49520a7fd26088b65c0ea52d60415885"),
    "HSR0040-Body-004": ("Male",50,(6, 56, 1697),37932708,
        "a257f69d7334840145df5656f8f608ef91f8c6a287c1f1f3a19e2db1ff2bd66f"),
    "HSR0042-Body-002": ("Male",24,(52, 159, 1648),37048031,
        "60775b0a0b383dfe0d225542cb1ed0c7872578f0adc53a3f58558c698d95b764"),
    "HSR0081-Body-020": ("Male",25,(19, 261, 1578),37789748,
        "3aac909305e2a1bbaf4efe400347305a50457c2cdea8fdad140140411419ac26"),
    "HSR0102-Body-034": ("Female",22,(-2, -13, 1510),37272921,
        "f1c8aaefd691e1e82075d775a05cb6c0756f80b7c03b803a865a348f6a654560"),
    "HSR0112-Body-018": ("Female",60,(147, 145, 1527),37253716,
        "2dd4b59c5b78d5ab9271557c6b6d5174bd9a431a4a1f1b0ce56fef415ddb734b"),
    "HSR0161-Body-015": ("Male",64,(90, 21, 1630),37568136,
        "16fddfe3cbb122b0c285975f88b7dd83841626c67640d1877db58e9d5a5e63f6"),
}
# SHA-256 of the ROI array pair before symmetry registration.
CROP_HASHES={
    "HSR0015-Body-023": "9bc661ce58111fda913067e35a614a4865abe3980a8e148635b72b5666a39d2a",
    "HSR0023-Body-017": "a1350a436050b9929fff49d4d672ef3017315daef83dca3e0e195cb55eed590b",
    "HSR0027-Body-004": "87775a64a2f4be83790d3388da9c3fe87f1dc0204b617137edd1cdf545f59b1d",
    "HSR0028-Body-058": "02532acd4e5cbef46e58b40cad8d9ed1e9002f52b1a3b3a524469922d673b395",
    "HSR0040-Body-004": "e898682e580d7d0c8c68b6c03fde7047dbd2a2a55d1be46bcdefab05234e4934",
    "HSR0042-Body-002": "1dc3c24118baeda5557269c843174630f6dd2896b717dd1c657b10981f84f2b2",
    "HSR0081-Body-020": "a999e36b0e76946396479df8bb789f7cf46b4a2805d67b625d1f3dda27cab027",
    "HSR0102-Body-034": "d91c9c21ddfb71549f4f491dfe8eebbc4e3d62aee035c42be4bc37376a8ca635",
    "HSR0112-Body-018": "61a4ec10b89afdd23fd0e0dd26352619ce904df1f97f0610163f2f765d26df50",
    "HSR0161-Body-015": "2e16606a332c3b09194a7d708fd11976bb5febc92581d1daeaf5c23c2a2b5c4f",
}

def unpack_member(data, pose):
    """Read only the pinned local ZIP header and first raw deflate stream."""
    n,extra=struct.unpack_from("<HH",data,26)
    crc,size,plain=struct.unpack_from("<III",data,14)
    header=30+n+extra
    if (data[:4]!=b"PK\x03\x04" or struct.unpack_from("<H",data,8)[0]!=8
            or data[30:30+n]!=(pose+"_LOD0.obj").encode("ascii")
            or header+size!=len(data) or plain>120_000_000):
        raise ValueError("Unexpected HSRD member")
    obj=zlib.decompress(memoryview(data)[header:],-15)
    if zlib.crc32(obj)!=crc or len(obj)!=plain:
        raise ValueError("HSRD OBJ integrity failure")
    return obj


def make_crop(data,pose,seed):
    obj=unpack_member(data,pose)
    # Mesh blocks can be interleaved. Discard all UVs, vertex colours and material names.
    p=np.loadtxt((l for l in BytesIO(obj) if l.startswith(b"v ")),usecols=(1,2,3))*1000.
    faces=(l.replace(b"/",b" ") for l in BytesIO(obj) if l.startswith(b"f "))
    f=np.loadtxt(faces,dtype=np.int32,usecols=(1,3,5))-1
    if f.min()<0 or f.max()>=len(p) or not np.isfinite(p).all():
        raise ValueError("Invalid HSRD mesh")
    # Source +Z is up and +Y is anterior. Preserve winding.
    q=(p-seed)[:,[0,2,1]]*[-1.,1.,1.]
    mask=(abs(q[:,0])<65)&(abs(q[:,1])<54)&(q[:,2]>-63)&(q[:,2]<10)
    ids,ix=np.unique(f[mask[f].all(1)],return_inverse=True)
    return q[ids],ix.reshape(-1,3),len(p),len(f)


def signature(points,faces):
    body=np.asarray(points,"<f8").tobytes()+np.asarray(faces,"<i4").tobytes()
    return sha256(body).hexdigest()


def location(pose):
    return f"{PAGE}/resolve/main/data/{pose[:7]}/{pose}/scans/{pose}-Scan-LOD0.zip"


def _one(path,pose):
    sex,age,seed,size,digest=SAMPLES[pose]
    file=path/(pose+".first")
    if file.stat().st_size!=size:
        raise ValueError("HSRD length mismatch "+pose)
    data=file.read_bytes()
    if sha256(data).hexdigest()!=digest:
        raise ValueError("HSRD source mismatch "+pose)
    cache=path/"crops"/(pose+".npz")
    if cache.exists():
        with np.load(cache,allow_pickle=False) as item:
            q,f=item["p"],item["f"]
            count_p,count_f=map(int,item["size"])
    else:
        q,f,count_p,count_f=make_crop(data,pose,seed)
        if signature(q,f)!=CROP_HASHES[pose]:
            raise ValueError("Changed HSRD extraction "+pose)
        cache.parent.mkdir(parents=True,exist_ok=True)
        with cache.open("xb") as out:
            np.savez(out,p=q,f=f,size=[count_p,count_f])
    if q.ndim!=2 or f.ndim!=2 or q.shape[1]!=3 or f.shape[1]!=3 or signature(q,f)!=CROP_HASHES[pose]:
        raise ValueError("Changed cached HSRD crop "+pose)
    p,tri,registration=orient(q,f)
    if (len(p)<1500 or normals(p,tri)[:,2].mean()<.5
        or np.linalg.norm(registration["origin_mm"])>6.
        or np.linalg.norm(registration["translation_mm"])>6.):
        raise ValueError("Unexpected HSRD coordinates "+pose)
    # Reuse the geometric part of orient(), not Artec-specific provenance.
    info={k:registration[k] for k in ("origin_mm","frame","translation_mm",
                                       "sample_vertices","sample_faces")}
    info.update(id=pose[:7],pose=pose,sex=sex,age=age,expression="Neutral",
                source=location(pose),source_page=PAGE,license=LICENSE,credit=CREDIT,
                source_type="HSRD-100 LOD0 full-body photogrammetry",source_vertices=count_p,
                source_faces=count_f,first_entry_bytes=size,first_entry_sha256=digest,
                crop_sha256=CROP_HASHES[pose],seed_mm=list(seed),units="mm")
    return p,tri,info


def load_donors(path: Path):
    """Return one oriented (+Y up, +Z anterior, mm) triangular mesh per donor."""
    result={}
    for pose in SAMPLES:
        key=pose[:7]
        if key in result:
            raise ValueError("Repeated HSRD identity "+key)
        result[key]=_one(Path(path),pose)
    return result


if __name__=="__main__":
    from argparse import ArgumentParser
    import json
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("path",type=Path)
    cli.add_argument("--inventory",action="store_true",help="Print the required ranges without loading data")
    args=cli.parse_args()
    if args.inventory:
        for name,(_,_,_,size,digest) in SAMPLES.items():
            print(name+".first",location(name),"0-"+str(size-1),digest)
    else:
        print(json.dumps({k:m for k,(_,_,m) in load_donors(args.path).items()},allow_nan=False))
