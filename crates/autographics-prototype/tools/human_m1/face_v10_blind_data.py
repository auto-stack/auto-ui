"""Research only. Read pinned anonymous, untextured AST-Face OBJ members."""
from argparse import ArgumentParser
from concurrent.futures import ThreadPoolExecutor
from hashlib import sha256
from pathlib import Path
import json
import struct
import subprocess
import time
import zlib
import zipfile

import numpy as np
from bake import WORK,write_json
from face_v6_donors import GROUPS,inventory,CENTRAL_TIP,SCALE
from mv_measure import read_json
from verify import require

PLAN=Path(__file__).with_name("face_v10_blind.at")
PIN="b088fede4671233a8d7539731286a8d07d8ade32a5da6cbf66736c7067a55813"
LAB=WORK/'face-v10-lab'/'blind'


def protocol():
    raw=PLAN.read_bytes().replace(b'\r\n',b'\n')
    require(sha256(raw).hexdigest()==PIN,'Changed preregistration')
    spec=json.loads(raw)
    prior=set(GROUPS['train']+GROUPS['test'])|{f'ast{i:03d}' for i in range(1,5)}
    def order(names):
        return sorted(names,key=lambda k:sha256(('AGE/AST/V10/1/'+k).encode('ascii')).digest())
    require(len(prior)==52 and order(GROUPS['train'])[:12]==spec['train'] and
            order({f'ast{i:03d}' for i in range(1,99)}-prior)[:8]==spec['blind'],'Identity overlap')
    return spec


def entries(work,group):
    spec=protocol()
    tail=work/'nose-unseen/public.last'
    require(sha256(tail.read_bytes()).hexdigest()==spec['directory_sha256'],'Changed OSF archive tail')
    offset=spec['archive_bytes']-tail.stat().st_size
    with zipfile.ZipFile(tail) as z:
        directory=sorted(z.infolist(),key=lambda v:v.header_offset)
    ends={a.filename:b.header_offset-1 for a,b in zip(directory,directory[1:])}
    info={a.filename:a for a in directory}
    prior=inventory()['members']
    out={}
    for key in spec[group]:
        for au in spec['expressions']:
            name=f'ASTFace_Public/{key}/Standardized Meshes/{key}_{au}.obj'
            ziprow=info[name]
            lo=offset+ziprow.header_offset
            hi=offset+ends[name]
            require(500000<hi-lo<800000 and ziprow.compress_type==8 and ziprow.file_size<2500000,'Unexpected member')
            old=key if au=='au0' else key+'_'+au
            cached=prior.get(old)
            if cached:
                require(cached[:3]==[lo,hi,format(ziprow.CRC,'08x')],'V6 range drift')
            out[key+'_'+au]=dict(name=name,lo=lo,hi=hi,crc=ziprow.CRC,size=ziprow.file_size,
                                 compressed=ziprow.compress_size,cached=old if cached else None)
    return out


def decode(blob,row):
    require(len(blob)==row['hi']-row['lo']+1 and blob[:4]==b'PK\x03\x04' and
            struct.unpack_from('<H',blob,8)[0]==8,'Invalid compressed record')
    n,x=struct.unpack_from('<HH',blob,26)
    require(blob[30:30+n]==row['name'].encode('ascii'),'Wrong subject or action')
    start=30+n+x
    codec=zlib.decompressobj(-15)
    obj=codec.decompress(blob[start:start+row['compressed']],2500000)
    require(codec.eof and len(obj)==row['size'] and zlib.crc32(obj)==row['crc'],'Invalid standardized OBJ')
    return obj


def acquire(row,src):
    for attempt in range(3):
        args=['curl.exe','--silent','--show-error','--fail','--location','--max-time','40',
              '--max-filesize',str(row['hi']-row['lo']+1),'--range',f"{row['lo']}-{row['hi']}",src]
        result=subprocess.run(args,capture_output=True)
        if result.returncode==0:
            decode(result.stdout,row)
            return result.stdout
        if result.returncode==6:
            break
        time.sleep(2.+attempt)
    raise RuntimeError(result.stderr.decode(errors='replace'))


def path(work,lab,name,row):
    if row['cached']:
        return work/'face-v6-donors'/(row['cached']+'.entry')
    return lab/'data'/(name+'.entry')


def inspect(work,lab,group,fetch):
    spec=protocol()
    members=entries(work,group)
    if fetch:
        (lab/'data').mkdir(exist_ok=True,parents=True)
    def check(name):
        row=members[name]
        file=path(work,lab,name,row)
        if fetch and not file.is_file() and not row['cached']:
            raw=acquire(row,spec['source'])
            with file.open('xb') as dst:
                dst.write(raw)
        raw=file.read_bytes()
        obj=decode(raw,row)
        packed,plain=sha256(raw).hexdigest(),sha256(obj).hexdigest()
        if row['cached']:
            require(inventory()['members'][row['cached']][3:]==[plain,packed],'Wrong V6 member')
        return dict(**row,entry_sha256=packed,mesh_sha256=plain)
    with ThreadPoolExecutor(max_workers=4) as pool:
        result={k:r for k,r in zip(members,pool.map(check,members))}
    manifest=lab/(group+'.json')
    value=dict(protocol=PIN,members=result)
    if fetch and not manifest.exists():
        write_json(manifest,value)
    require(read_json(manifest)==value,'Changed V10 data inventory')
    print(group,len(result),'verified meshes',sum(v['hi']-v['lo']+1 for v in result.values() if not v['cached']),'new bytes',flush=True)


def load(work,lab,group):
    spec=protocol()
    manifest=read_json(lab/(group+'.json'))
    require(manifest['protocol']==PIN,'Outdated inventory')
    meshes={}
    for name,row in entries(work,group).items():
        raw=path(work,lab,name,row).read_bytes()
        obj=decode(raw,row)
        stamp=manifest['members'][name]
        require(sha256(raw).hexdigest()==stamp['entry_sha256'] and sha256(obj).hexdigest()==stamp['mesh_sha256'],
                'Changed AST-face record')
        points,faces=obj.split(b'\nf ',1)
        p=np.fromstring(points.replace(b'v ',b'').decode('ascii'),dtype=float,sep=' ').reshape(-1,3)
        f=np.fromstring(faces.replace(b'\nf ',b' ').decode('ascii'),dtype='<i4',sep=' ').reshape(-1,3)-1
        require(p.shape==(33390,3) and f.shape==(66190,3) and np.isfinite(p).all() and
                sha256(f.tobytes()).hexdigest()==spec['topology_i32_sha256'],'Topology drift '+name)
        key,au=name.split('_')
        meshes.setdefault(key,{})[au]=p*SCALE
    for actions in meshes.values():
        origin=actions['au0'][CENTRAL_TIP].copy()
        for p in actions.values():
            p-=origin
    return meshes,f


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('group',choices=['train','blind'])
    cli.add_argument('--fetch',action='store_true',help='Read only the missing, preregistered byte ranges')
    args=cli.parse_args()
    if args.group=='blind' and args.fetch:
        from face_v10_blind import verify_lock
        verify_lock(LAB)
    inspect(WORK,LAB,args.group,args.fetch)
