"""Read back V9 morphs and evaluate masked intersections, winding, and contact."""
import numpy as np
from face_v6_model import surface_component
from face_v8_contacts import track,evaluate,TARGETS
from face_v8_topology import edge_audit
from face_v8_eyes import UPPER,LOWER
from face_v9_surface import blink_report
from face_v7_eyes import socket
from nose_v5_mesh import parse,channel
from nose_views import CENTRES
from verify import require


def load(blob,actor):
    doc,buf=parse(blob)
    mesh=doc["meshes"][0]
    prim=mesh["primitives"][0]
    require(mesh["extras"]["targetNames"]==TARGETS,"V9 morph order changed")
    def read(i):
        return channel(doc,buf,i).astype(float)
    p=read(prim["attributes"]["POSITION"])*1.e3-np.array(CENTRES[actor])*1.e3
    moves=np.array([read(t["POSITION"])*1.e3 for t in prim["targets"]])
    f=read(prim["indices"]).astype(int).reshape(-1,3)
    require(np.isfinite(p).all() and np.isfinite(moves).all() and f.min()==0 and f.max()==len(p)-1,
            "Invalid V9 readback")
    return p,moves,f,track(doc,buf,4)


def identify(p,moves,f):
    head,unique,weld=surface_component(p,f,520)
    x,y,z=p.T
    ball=(moves[2]!=0.).any(1)
    brow=(~head)&(~ball)&(y>46.)&(z>-40.)&(abs(x)<62.)
    oral=head&(abs(x)<32.)&(y<-17.)&(y>-64.)&(z>-45.)
    orbit=head&(abs(abs(x)-30.)<19.)&(abs(y-38.)<19.)&(z>-24.)
    insert=(~head)&(abs(x)<26.)&(y<-16.)&(y>-58.)&(z>-44.)
    # Upper teeth remain on the maxilla. Tongue follows mandibular motion.
    teeth=insert&(abs(moves[0,:,1])<.5)
    tongue=insert&(moves[0,:,1]<-2.)
    require(teeth.sum()==2352 and tongue.sum()==392,'Unexpected oral support counts '+str((teeth.sum(),tongue.sum())))
    detail=(~head)&(~ball)&(~brow)&(abs(y-36.)<15.)&(z>-26.)
    for name,components in (('oral',[oral,teeth,tongue]),('orbital',[orbit,ball,brow,detail])):
        tags=np.full(len(p),-1,dtype=int)
        for i,m in enumerate(components):
            tags[m]=i
        yield name,tags


def inspect(blob,actor,prior,template=None):
    """Compare animated GLBs. Supply an unwarped V9 template for identity variants."""
    old,delta,old_f,tr=load(prior,actor)
    data=load(blob,actor)
    p,moves,f,(time,values)=data
    require(np.array_equal(tr[0],time) and np.array_equal(tr[1],values),'Motion drift')
    def audit(p,f):
        mask,unique,weld=surface_component(p,f,520)
        return edge_audit(weld[f[mask[f].all(1)]])
    original=audit(old,old_f)
    updated=audit(p,f)
    require(original==updated and updated['nonmanifold']==updated['inconsistent']==0,'Invalid V9 topology')
    sockets={s:socket(old[(s*old[:,0]>0)&(delta[2]!=0.).any(1)]) for s in (-1,1)}
    times=np.sort(np.r_[time,.5*(time[:-1]+time[1:])])
    results=dict(head=updated)
    if template is None:
        results['blink']=blink_report(np.array([p,*[p+d for d in moves]]),sockets)
        labels=(p,moves,f)
    else:
        labels=load(template,actor)[:3]
        require(np.array_equal(labels[2],f) and len(labels[0])==len(p),'Template topology mismatch')
    for region,tags in identify(*labels):
        event=evaluate(data,region,tags,times)
        results[region]=event
        rows=event["poses"]
        event['peak']={k:max(r['counts'][k] for r in rows) for k in rows[0]['counts']}
        event['flipped']={k:max(r['flips'][k] for r in rows) for k in rows[0]['flips']}
        event['degenerate']=max(r['degenerate'] for r in rows)
        print(region,event['triangles'],event['peak'],event['flipped'],event['degenerate'],flush=True)
    return results


def verify_contact(root,prior,key):
    from face_v6_views import pair
    from mv_measure import digest
    actor,base=pair(prior,key,True)
    new=root/'after'/(key+'.glb')
    old=base/(key+'.glb')
    result=inspect(new.read_bytes(),actor,old.read_bytes())
    for region in ('oral','orbital'):
        d=result[region]
        require(not any(d['flipped'].values()) and not d['degenerate'] and
                not d['peak']['skin_skin'],'Triangle quality regression '+key)
    require(not any(result['oral']['peak'].values()),'Oral intersection '+key)
    result.update(source_sha256=digest(old),glb_sha256=digest(new))
    return result


def contacts(root,prior,write=False,workers=2):
    from concurrent.futures import ProcessPoolExecutor
    from face_v6_views import KEYS
    from bake import write_json
    from mv_measure import read_json
    with ProcessPoolExecutor(max_workers=workers) as pool:
        tasks={k:pool.submit(verify_contact,root,prior,k) for k in KEYS}
        records={k:v.result() for k,v in tasks.items()}
    path=root/'contacts.json'
    if write and not path.exists():
        write_json(path,records)
    require(read_json(path)==records,'V9 contact record changed')
    return records


if __name__=='__main__':
    from argparse import ArgumentParser
    from pathlib import Path
    from bake import WORK
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--write',action='store_true')
    cli.add_argument('--workers',type=int,choices=range(1,6),default=2)
    args=cli.parse_args()
    contacts(args.work/'face-v9-lab/surface',args.work/'face-v8-review',args.write,args.workers)
