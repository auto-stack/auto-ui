"""V14 independent depth controls on the registered V13 statistical surface."""
from pathlib import Path
import numpy as np
from scipy.ndimage import map_coordinates
from scipy.optimize import lsq_linear
from face_v6_model import surface_component,rotate
from face_v8_topology import geometric
from face_v12_projection import ROWS,mesh
from face_v12_real import prior
from face_v13_finish import bake as polish
from face_v13_shape import register
from mv_measure import read_json,digest
from nose_v5_mesh import parse,channel,repack
from nose_views import CENTRES
from surface import smooth,normalize
from verify import require

SPEC=Path(__file__).with_suffix('.at')
PLAN=read_json(SPEC)
NAMES=tuple(PLAN['controls'])
LIMIT=np.asarray(PLAN['bounds_mm'],float)


def fields(q):
    """Z fields and two additional X fields, in the tip-relative frame.

    Move the eye shell, tear strip and lash roots as a block. The two
    commissures, teeth and labial contact patch share the oral plateau.
    """
    x,y,z=q.T
    u=abs(x)
    def window(t,a,b,c,d):
        return smooth(a,b,t)*smooth(d,c,t)
    def bell(t,c,s):
        return np.exp(-((t-c)/s)**2)
    # The back of a registered globe reaches -54.1 mm and the crown
    # of the shell reaches +58.6 mm. Keep both inside the rigid interval.
    front=smooth(-94.,-58.,z)*smooth(79.,61.,u)*smooth(94.,62.,y)*smooth(-85.,-60.,y)
    socket=window(u,3.,15.,49.,64.)*window(y,8.,26.,59.,78.)
    lip=smooth(40.,26.,u)*window(y,-56.,-40.,-19.,-7.)
    free=(1.-lip)*(1.-socket)
    depth=np.empty((len(q),8))
    depth[:,0]=free*smooth(21.,8.,u)*bell(y,-1.,10.)
    depth[:,1]=free*smooth(26.,6.,u)*window(y,0.,19.,33.,58.)
    depth[:,2]=socket
    depth[:,3]=free*bell(u,40.,22.)*bell(y,11.,18.)
    depth[:,4]=free*bell(u,44.,21.)*bell(y,-15.,21.)
    depth[:,5]=free*bell(u,43.,22.)*bell(y,-41.,20.)
    depth[:,6]=free*smooth(40.,17.,u)*smooth(-33.,-57.,y)
    depth[:,7]=lip
    width=np.column_stack([bell(y,-33.,24.)*bell(u,53.,21.),
                           bell(y,25.,23.)*bell(u,56.,15.)])
    width*=((1.-lip)*smooth(32.,51.,u)*np.sign(x)*(1.-socket))[:,None]
    # Local gates are exactly zero at the nose tip except for its own control.
    depth[:,3:6]*=smooth(9.,27.,u)[:,None]
    return depth*front[:,None],width*front[:,None]


def move(fields,controls):
    c=np.asarray(controls,float)
    require(c.shape==LIMIT.shape and np.isfinite(c).all() and
            (abs(c)<=LIMIT+1.e-8).all(),'Invalid regional control')
    z,x=fields
    return np.column_stack([x@c[8:],np.zeros(len(z)),z@c[:8]])


def check(cfg):
    require(set(cfg) in (set(PLAN['m1']),set(PLAN['m1'])|{'controls_mm'}) and
            cfg['base'] in ('v13','equal') and 0.<cfg['fraction']<=.8 and .1<=cfg['ridge']<=2. and
            abs(cfg['block_mm'])<=2. and len(cfg['width_mm'])==2 and
            (np.abs(cfg['width_mm'])<=LIMIT[8:]).all(),'Invalid shape recipe')


def fit(q,n,skin,fields,cfg):
    """Huber fit to the 40 training identities only. All rays share the moving tip origin."""
    check(cfg)
    d=prior()
    x,y,z=q.T
    ids=np.flatnonzero(skin&(abs(x)<55)&(y>=-61)&(y<=47)&(z>-54)&(n[:,2]>.52))
    uv=np.stack([y[ids]+80.,x[ids]+80.])
    lo,mid,hi=[map_coordinates(d[key],uv,order=1,cval=np.nan) for key in ('p10','z','p90')]
    valid=np.isfinite(lo+mid+hi)
    # Equalize by projected surface area, avoiding a bias from the dense lip tessellation.
    _,take=np.unique(np.rint(q[ids[valid],:2]/2.),axis=0,return_index=True)
    keep=np.flatnonzero(valid)[take]
    i=ids[keep]
    require(len(i)>1000,'Insufficient coverage')
    a,b=fields
    mat=np.column_stack([a[i]-a[ROWS['tip']],b[i]*n[i,:1]/n[i,2:3]])
    target=(mid[keep]-z[i]).clip(-6.,6.)*cfg['fraction']
    spread=np.clip((hi[keep]-lo[keep])*.5,2.4,8.)
    # The apex has its own conservative prior. Independent lateral
    # parameters keep projected width from soaking up a sagittal residual.
    c=np.zeros(len(NAMES))
    pull=np.r_[np.zeros(8),cfg['width_mm']]
    # Equal projected area otherwise undervalues the small chin patch.
    # Stabilize the lip plane against high-amplitude cheek corrections.
    area=1.+3.*smooth(-38.,-54.,y[i])*smooth(29.,15.,abs(x[i]))
    reg=np.diag(np.r_[.62,np.repeat(cfg['ridge'],5),.21,.56,1.10,1.10])
    for _ in range(5):
        w=(4./spread)*np.sqrt(area*np.minimum(1.,1.8/np.maximum(abs(mat@c-target),1.e-7))/len(i))
        result=lsq_linear(np.vstack([mat*w[:,None],reg]),np.r_[w*target,reg@pull],bounds=(-LIMIT,LIMIT))
        require(result.success,'Shape regression failed')
        c=result.x
    if 'controls_mm' in cfg:
        require(set(cfg['controls_mm'])==set(NAMES),'Unknown control')
        c=np.array([cfg['controls_mm'][name] for name in NAMES])
    error=lambda v:float(np.mean(abs(mat@v-target)))
    return c,dict(controls_mm=dict(zip(NAMES,c.tolist())),rays=len(i),
                  initial=error(np.zeros_like(c)),fitted=error(c))


def bake(work,k,blob,*,params=None):
    cfg=PLAN[k] if params is None else params
    check(cfg)
    root=work/'face-v13-lab'
    previous=root/'actors'/k
    require(cfg['base']!='equal' or k=='m1','Invalid equal-depth actor')
    base=(root/'equal/bare/m1.glb').read_bytes() if cfg['base']=='equal' else blob
    p,f=mesh(base,k)
    doc,buf=parse(base)
    pr=doc['meshes'][0]['primitives'][0]
    attrs=pr['attributes']
    skin,unique,weld=surface_component(p,f,520)
    n=channel(doc,buf,attrs['NORMAL']).astype(float)
    tip=p[ROWS['tip']]
    q=p-tip
    controls=fields(q)
    c,stats=fit(q,n,skin,controls,cfg)
    shift=move(controls,c)
    depth=cfg['block_mm']
    shift[:,2]+=register(q,dict(lower_z=depth,upper_z=depth))
    from face_v12_eye import CHART
    uv=channel(doc,buf,attrs['TEXCOORD_0'])
    globes=(abs(uv-CHART)<.031).all(1)
    require(globes.sum()==7168 and np.ptp(shift[globes],axis=0).max()<1.e-8,
            'Orbital registration must leave both globes rigid')
    length=np.linalg.norm(shift,axis=1)
    require(length.max()<=5. and np.isfinite(length).all(),'Unsafe excursion')
    outp=p+shift
    def update(x,y,normal):
        return rotate(geometric(x,f,weld,unique),geometric(y,f,weld,unique),normal)
    rest=update(p,outp,n)
    origin=np.asarray(CENTRES[k])*1000.
    out={attrs['POSITION']:((outp+origin)*.001).astype('<f4'),attrs['NORMAL']:rest.astype('<f4')}
    # Bind-space spatial weights keep local attachments together through the clip.
    for t in pr['targets']:
        delta=channel(doc,buf,t['POSITION']).astype(float)*1000.
        old=normalize(n+channel(doc,buf,t['NORMAL']))
        shade=update(p+delta,outp+delta,old)
        out[t['NORMAL']]=(shade-rest).astype('<f4')
    doc['asset']['copyright']+=' AGE V14. Regional depth, coherent orbital and oral displacement.'
    result=repack(doc,buf,out)
    # Apply the original differential correction to the inherited V13
    # transition. Never blur the underlying texture or moving lash geometry.
    if k=='f1':
        result,stats['finish']=polish((previous/'old/f1.glb').read_bytes(),
                                    (previous/'shape/f1.glb').read_bytes(),result,k)
    stats.update(config=digest(SPEC),params=cfg,max_mm=float(length.max()),
                 rows=int((length>.01).sum()),anchors={n:shift[j].tolist() for n,j in ROWS.items()})
    return result,stats
