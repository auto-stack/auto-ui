"""Columbia Gaze 0P subset. Non-commercial local research, Smith et al., UIST 2013."""
from argparse import ArgumentParser
from concurrent.futures import ThreadPoolExecutor
from hashlib import sha256
from io import BytesIO
from pathlib import Path
from struct import unpack_from
from zipfile import ZipFile,ZIP_DEFLATED
import threading
import time
import zlib

from PIL import Image

from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from verify import require

ROOT=WORK/'face-v15-11-lab/gaze'
SOURCE='https://ceal.cs.columbia.edu/columbiagaze/'
PAPER='https://doi.org/10.1145/2501988.2501994'
CREDIT='B. A. Smith, Q. Yin, S. K. Feiner, S. K. Nayar. Gaze Locking: Passive Eye Contact Detection for Human–Object Interaction. UIST 2013.'
URL='https://ceal.cs.columbia.edu/static/materials/columbiagaze/columbia_gaze_data_set.zip'
END=2378561401
FIRST=2377889429
LOCK='fbd3da3a11b4ca789dc664b335e5b5eb41b069d650f7ad3eda3d19b80ae48709'
IDENTITIES=tuple('%04d'%i for i in range(1,57))
LOCAL=threading.local()


def read_range(offset,stop):
    import requests
    require(0<=offset<stop<=END,'Invalid ZIP range')
    if not hasattr(LOCAL,'session'):
        LOCAL.session=requests.Session()
    expected='bytes %d-%d/%d'%(offset,stop-1,END)
    for attempt in range(5):
        try:
            with LOCAL.session.get(URL,headers={'Range':'bytes=%d-%d'%(offset,stop-1)},
                                   stream=True,timeout=(15,45)) as response:
                require(response.status_code==206 and response.headers.get('Content-Range')==expected,
                        'Archive changed or does not serve ranges')
                raw=response.content
                require(len(raw)==stop-offset,'Short ZIP response')
                return raw
        except (requests.RequestException,ValueError):
            if attempt==4:
                raise
            time.sleep(.5*2**attempt)


def members(fetch=False):
    path=ROOT/'directory.bin'
    if fetch and not path.exists():
        raw=read_range(FIRST,END)
        require(sha256(raw).hexdigest()==LOCK,'Unrecognized Columbia Gaze release')
        record(path,raw,True)
    raw=path.read_bytes()
    require(sha256(raw).hexdigest()==LOCK,'Changed ZIP directory')
    with ZipFile(BytesIO(raw)) as z:
        table={i.filename:i for i in z.infolist()}
    out={}
    for person in IDENTITIES:
        for v in (-10,0,10):
            for h in (-15,-10,-5,0,5,10,15):
                filename=f'{person}_2m_0P_{v}V_{h}H.jpg'
                m=table[f'Columbia Gaze Data Set/{person}/{filename}']
                require(m.compress_type==ZIP_DEFLATED and 0<m.file_size<8_000_000
                        and 0<=FIRST+m.header_offset<FIRST,'Invalid image header')
                out[(person,h,v)]=m
    return out


def extract(member):
    a=FIRST+member.header_offset
    b=a+member.compress_size+256
    raw=b''.join(read_range(i,min(i+740000,b)) for i in range(a,b,740000))
    n,m=unpack_from('<HH',raw,26)
    require(raw[:4]==b'PK\x03\x04' and raw[30:30+n].decode('ascii')==member.filename,
            'ZIP entry name mismatch')
    i=30+n+m
    compressed=raw[i:i+member.compress_size]
    data=zlib.decompress(compressed,-15)
    verify(data,member)
    return data


def verify(data,member):
    require(len(data)==member.file_size and zlib.crc32(data)==member.CRC,'Changed JPEG content')
    with Image.open(BytesIO(data)) as picture:
        require(picture.format=='JPEG' and picture.size==(5184,3456),'Unexpected photograph')


def photo(member):
    return ROOT/'source'/Path(member.filename).name


def run(fetch=False,write=False):
    table=members(fetch)
    def check(pair):
        key,member=pair
        path=photo(member)
        if fetch and not path.exists():
            record(path,extract(member),True)
        raw=path.read_bytes()
        verify(raw,member)
        return path.name,dict(id=key[0],raw_h=key[1],raw_v=key[2],sha256=sha256(raw).hexdigest(),
                              start=FIRST+member.header_offset,bytes=len(raw),crc=member.CRC)
    result={}
    with ThreadPoolExecutor(max_workers=12 if fetch else 4) as jobs:
        for n,(filename,row) in enumerate(jobs.map(check,table.items()),1):
            result[filename]=row
            if n%105==0:print(n,len(table),flush=True)
    require(len(result)==1176,'Incomplete frontal grid')
    report=dict(url=URL,source=SOURCE,paper=PAPER,credit=CREDIT,license='Non-commercial use only',
                directory=LOCK,count=len(result),bytes=sum(r['bytes'] for r in result.values()),
                records=result)
    save(ROOT/'source.json',report,write or fetch)
    print('Verified',len(result),report['bytes'])
    return report


if __name__=='__main__':
    parser=ArgumentParser(description=__doc__)
    parser.add_argument('--fetch',action='store_true',help='Fetch missing research-only members')
    parser.add_argument('--write',action='store_true')
    run(**vars(parser.parse_args()))
