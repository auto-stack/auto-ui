"""Read back local GLB triangle contacts in the V7 and V8 review meshes."""
from argparse import ArgumentParser
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import numpy as np

from bake import write_json
from face_v6_finish import area_vector
from face_v6_views import KEYS,pair
from face_v7_shape import POSES
from face_v8_base import Head
from face_v8_topology import Grid
from mv_measure import digest,read_json
from nose_v5_mesh import channel,parse
from verify import require
from verify_nose import _crosses


REGIONS={'oral':('skin','teeth','tongue'),'orbital':('skin','globe','brow','detail')}
TARGETS=['jaw_open','expression_01','gaze','blink']


def track(doc,buf,n):
    clip=doc['animations'][0]
    ids=[ch['sampler'] for ch in clip['channels'] if ch['target']==dict(node=0,path='weights')]
    require(len(ids)==1,'Expected a single morph track')
    sampler=clip['samplers'][ids[0]]
    require(sampler.get('interpolation','LINEAR')=='LINEAR','Unsupported interpolation')
    time=channel(doc,buf,sampler['input']).ravel().astype(float)
    values=channel(doc,buf,sampler['output']).reshape(len(time),n).astype(float)
    require(np.all(np.diff(time)>0) and np.isfinite(values).all(),'Invalid animation')
    return time,values


def regions(m,grid):
    """Assign source components before cropping. Select children of the same parents."""
    ball=(m.moves[2]!=0.).any(1)
    brow=(~m.head)&(~ball)&(m.y>46.)&(m.z>-40.)&(m.a<62.)
    require(ball.sum()==5120 and brow.sum()==1260,'Unregistered eye inserts')
    oral=m.head&(m.a<32.)&(m.y<-17.)&(m.y>-64.)&(m.z>-45.)
    orbit=m.head&(abs(m.a-30.)<19.)&(abs(m.y-38.)<19.)&(m.z>-24.)
    inputs={'oral':[oral,m.teeth,m.tongue],'orbital':[orbit,ball,brow]}
    for region,parts in inputs.items():
        tags=np.full(len(m.p),-1,dtype=int)
        for i,part in enumerate(parts):
            tags[part]=i
        if grid is not None:
            a,b=grid.edges.T
            tags=np.r_[tags,np.where(tags[a]==tags[b],tags[a],-1)]
        yield region,tags


def decode(m,grid,file):
    if grid is None:
        doc,buf=m.doc,m.buffer
    else:
        doc,buf=parse(file.read_bytes())
    mesh=doc['meshes'][0]
    prim=mesh['primitives'][0]
    n=3 if grid is None else 4
    require(mesh['extras']['targetNames']==TARGETS[:n] and len(prim['targets'])==n,'Wrong target order')
    read=lambda idx:channel(doc,buf,idx)
    p=read(prim['attributes']['POSITION']).astype(float)*1000.-m.origin
    moves=np.array([read(t['POSITION']) for t in prim['targets']],float)*1000.
    f=read(prim['indices']).reshape(-1,3).astype(int)
    require(moves.shape==(n,*p.shape) and np.isfinite(p).all() and np.isfinite(moves).all(),
            'Nonfinite or missing morph')
    require(f.min()==0 and f.max()==len(p)-1,'Index out of bounds')
    if grid is not None:
        tail=f[len(grid.faces):]
        require(np.array_equal(f[:len(grid.faces)],grid.faces) and len(tail)>0 and
                tail.min()==len(m.p)+len(grid.edges),'Unexpected V8 connectivity')
    return p,moves,f,track(doc,buf,n)


def count_pairs(groups,pairs,names):
    a,b=np.sort(groups[pairs],axis=1).T
    size=len(names)
    hits=np.bincount(size*a+b,minlength=size*size)
    return {names[i]+'_'+names[j]:int(hits[i*size+j]) for i in range(size) for j in range(i,size)}


def evaluate(data,region,tags,times,*,use_track=False):
    p,moves,f,(time,values)=data
    names=REGIONS[region]
    tags=np.pad(tags,(0,len(p)-len(tags)),constant_values=3 if region=='orbital' else -1)
    groups=tags[f]
    keep=(groups[:,0]>=0)&(groups==groups[:,:1]).all(1)
    groups=groups[keep,0]
    ids,local=np.unique(f[keep].ravel(),return_inverse=True)
    faces=local.reshape(-1,3)
    p,moves=p[ids],moves[:,ids]
    rest=area_vector(p,faces)
    rows=[]
    if region=='oral' and not use_track:
        poses=[(None,[a,b]+[0.]*(len(moves)-2)) for a,b in POSES]
    else:
        poses=[(float(t),[float(np.interp(t,time,x)) for x in values.T]) for t in times]
    saved={}
    for at,weights in poses:
        q=p+sum(w*d for w,d in zip(weights,moves) if w)
        code=q.tobytes()
        if code not in saved:
            n=area_vector(q,faces)
            flips=np.sum(rest*n,axis=1)<0.
            area=.5*np.linalg.norm(n,axis=1)
            pairs=_crosses(q[faces])
            saved[code]=dict(total=len(pairs),counts=count_pairs(groups,pairs,names),
                flips=dict(zip(names,np.bincount(groups[flips],minlength=len(names)).tolist())),
                minimum_area_mm2=float(area.min()),degenerate=int((area<1.e-10).sum()))
        rows.append(dict(time_s=at,weights=weights,**saved[code]))
    return dict(triangles=dict(zip(names,np.bincount(groups,minlength=len(names)).tolist())),poses=rows)


def inspect(root,key,override=None):
    actor,folder=pair(root,key)
    before=folder/(key+'.glb')
    after=(override or pair(root,key,True)[1])/(key+'.glb')
    m=Head(before,actor)
    grid=Grid(m)
    new=decode(m,grid,after)
    time,weights=new[-1]
    require(np.count_nonzero(weights[:,3]==1.)==1,'Missing blink')
    # Compare both versions at identical seconds. V7 stays neutral at 2.4 s.
    times=np.sort(np.r_[time,.5*(time[:-1]+time[1:])])
    out={}
    for version,data,selector,file in [('v7',decode(m,None,before),None,before),('v8',new,grid,after)]:
        out[version]=dict(sha256=digest(file))
        for region,tags in regions(m,selector):
            out[version][region]=evaluate(data,region,tags,times)
    summary=[]
    for region,title in [('oral','口腔'),('orbital','眼周')]:
        for version in ['v7','v8']:
            rows=out[version][region]['poses']
            for label,unit,fn in [ ('皮肤自交','对',lambda r:r['counts']['skin_skin']),
                ('皮肤翻转','片',lambda r:r['flips']['skin']),
                ('涉及附件的相交','对',lambda r:r['total']-r['counts']['skin_skin']),
                ('附件翻转','片',lambda r:sum(r['flips'].values())-r['flips']['skin'])]:
                summary.append(dict(label=version.upper()+' '+title+label+'峰值',unit=unit,value=max(map(fn,rows))))
    print(key,[(r['label'],r['value']) for r in summary if r['value']],flush=True)
    return dict(summary=summary,**out)


def run(root,write,workers=2):
    with ProcessPoolExecutor(max_workers=workers) as pool:
        tasks={k:pool.submit(inspect,root,k) for k in KEYS}
        cases={k:t.result() for k,t in tasks.items()}
    report=dict(cases=cases,targets=TARGETS,notes=[
        '以各自 GLB 的中性姿态为基准。统计头部局部坐标下形变后的三角面，未计骨骼缩放、光照法线与渲染可见性。',
        '口腔使用 V7 的 11 组张口和微笑权重，含联合极值。眼周使用 V8 全部关键帧和相邻中点，两版同秒读取，V7 无闭眼通道。',
        'V7 皮肤局部选区按原始顶点裁切，V8 沿用源顶点标签并检查导出索引。附件包括完整牙齿、舌、眼球、眉片及 V8 睫毛和泪线。',
        '相交按严格穿过三角形内部的三角面配对计数，排除共享顶点、共面、仅相切情形。皮肤与眼球接合、毛根插入和细带重叠也会被记录。',
        '翻转指几何面法线相对本版中性位旋转超过 90 度，可能包含正常转动。峰值为单个采样姿态最大值，不代表连续碰撞检测。',
        '网格细分会改变同一接触区域的三角对数。附件相交不等于可见穿帮，零相交也不能证明无间隙。'])
    dest=root/'contacts.json'
    if write:
        write_json(dest,report)
    else:
        require(read_json(dest)==report,'Contact evidence drift')
    return report


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('root',type=Path)
    cli.add_argument('--write',action='store_true')
    cli.add_argument('--workers',type=int,choices=range(1,6),default=2)
    args=cli.parse_args()
    run(args.root.resolve(),args.write,args.workers)
