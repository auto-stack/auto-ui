"""Reconstruct the local contact pass using the same sampled V15.10 performances."""
from argparse import ArgumentParser
from hashlib import sha256
import numpy as np

from face_v9_surface_review import record
from face_v10 import save
from face_v1510_base import read,decode
from face_v1510_source import subjects
from face_v1510_tissue import Driver
from face_v1510_joint import encode,quality
from face_v1510_solve import Enamel
from face_v159_transfer import geometry
from face_v1511_balance import CFG,PEERS,estimate,support,transfer,compose,clearance,widen
from face_v1511 import ROOT,ACTORS,OLD,PLAN
from mv_measure import digest,read_json
from verify import require

DEST=ROOT/'transfer'


def original(key,k):
    baseline=OLD/'transfer'/key/k
    result=[]
    require(digest(OLD/'review.json')==PLAN['review'],'Changed reference experiment')
    for mode in ('prior','joint'):
        folder=baseline/mode
        path=folder/(k+'.glb')
        meta=read_json(folder/'model.json')
        require(meta['model']==digest(path),'Changed reference clip')
        result.append(path.read_bytes())
    require(meta['source']==sha256(result[0]).hexdigest() and
            meta['model']==read_json(OLD/'review.json')['actors'][k]['clips'][key]['hash'],
            'Different historical expression')
    require(meta['vision']==digest(OLD/'vision'/(key+'.json')),'Changed historical measurements')
    return result[0],result[1],meta


def build(key,k,write=False):
    _,f,cams,d=read(key,False)
    old,prior,meta=original(key,k)
    base=decode(old)[0]
    before,weights,times=decode(prior)
    require(np.allclose(times,d['times']) and d['tags']==meta['frames'],'Changed sampling grid')
    driver=Driver(k,*geometry(k,'joint'))
    predicted,idx,w,valid,ids=estimate(key,k,d,f)
    skin,_=support(driver)
    target=transfer(driver.p,base,predicted,idx,w,valid,skin)
    visual,cmd=widen(driver,before,base,meta,d,cams,key)
    positions=compose(driver,base,visual,target,d['times'])
    frames,teeth=clearance(driver,positions)
    blob=encode(prior,driver,weights,before,frames)
    after,keys,ts=decode(blob)
    diff=float(np.max(abs(after-frames)))
    require(np.array_equal(ts,times) and np.array_equal(keys,np.eye(16)) and diff<.00002,'Pose drift')
    score=quality(d,k,driver,after)
    enamel=Enamel(driver)
    realized=[]
    for q in after:
        realized.append(dict(driver.measure(q),visible_mm2=enamel.area(q)))
    log=dict(realized=realized,fields=meta['driver']['fields'],params=cmd.tolist(),mask=meta['driver']['mask'],
             config=CFG,train_peer=PEERS.get(key),teeth=teeth,vision=meta['vision'])
    out=DEST/key/k/'joint'
    record(out/(k+'.glb'),blob,write)
    save(out/'model.json',dict(version='15.11',subject=meta['subject'],action=meta['action'],
       source=meta['model'],model=sha256(blob).hexdigest(),frames=d['tags'],peak_diff_mm=diff,
       driver=log,scores=score,controls=len(ids)),write)
    print(key,k,'mouth/face/a',np.round([score['mouth']['mae'],score['face']['mae'],
         score['face']['acceleration']],4),teeth['offset_mm'],flush=True)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--keys',nargs='+')
    cli.add_argument('--actor',choices=ACTORS)
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    for key in args.keys or subjects():
        for k in ([args.actor] if args.actor else ACTORS):
            build(key,k,args.write)
