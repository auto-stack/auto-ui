"""Verify the small pinned subset of Multiface. Optional --fetch is for local noncommercial study only."""
from argparse import ArgumentParser
from hashlib import sha256

import requests

from face_v158_paired import SPEC,ROOT,unpack,source,record
from mv_measure import digest,read_json
from verify import require

LOCK='29ad78fec95c1e48d52d1420c5b8160d8ce63de89f41eaa3b73195b89d9656af'


def extract(member,raw):
    h=raw[:512]
    require(len(raw)==512+member['bytes'] and h[:100].rstrip(b'\0').decode()==member['member']
            and int(h[124:135],8)==member['bytes'] and h[156:157] in (b'0',b'\0')
            and int(h[148:156].rstrip(b' \0'),8)==sum(h[:148]+b' '*8+h[156:]),'Invalid TAR header')
    require(sha256(raw[512:]).hexdigest()==member['sha256'],'Unexpected asset')
    return raw[512:]


def retrieve(session,base,item):
    data=bytearray()
    n=512+item['bytes']
    for offset in range(0,n,360000):
        start=item['start']+offset
        end=start+min(360000,n-offset)-1
        with session.get(base+item['archive'],headers={'Range':f'bytes={start}-{end}'},
                         timeout=(15,90),stream=True) as response:
            require(response.status_code==206 and
                    response.headers.get('Content-Range','').startswith(f'bytes {start}-{end}/'),
                    'Expected matching byte range')
            data.extend(response.content)
    return extract(item,bytes(data))


def run(fetch=False):
    require(sha256(SPEC.read_bytes().replace(b'\r\n',b'\n')).hexdigest()==LOCK,'Changed subset manifest')
    spec=read_json(SPEC)
    items=[spec['krt'],spec['list']]
    for tag in spec['records']:
        row=unpack(spec,tag)
        items.extend([row['surface'],*row['photos'].values()])
    with requests.Session() as session:
        for item in items:
            dest=ROOT/'source'/item['name']
            if fetch and not dest.exists():
                record(dest,retrieve(session,spec['archive_root'],item),True)
            require(digest(dest)==item['sha256'],'Changed source file')
    source(spec)
    print('Verified',len(items),'members,',sum(i['bytes'] for i in items),'bytes')


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--fetch',action='store_true',help='Read missing published byte ranges. CC BY-NC 4.0.')
    run(**vars(cli.parse_args()))
