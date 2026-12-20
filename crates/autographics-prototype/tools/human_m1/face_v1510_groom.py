"""V15.10 actor-local corneal, complexion and fibre edits on registered V15.9 heads."""
from pathlib import Path
import numpy as np
from scipy.sparse import csr_matrix
from scipy.sparse.csgraph import connected_components

from face_v6_model import surface_component
from face_v11_skin import X0,Y0,W,H,noise,read_texture,texture,local_chart
from face_v12_projection import mesh,ROWS
from face_v153 import validate_prefix
from face_v154_eye import CONFIG as EYES, BOX, optical_tile
from face_v158_hair import Scalp,unit,TILE,SPEC as GROOM
from face_v159_groom import coverage,hair as restore
from mv_measure import read_json
from nose_v5_mesh import parse,channel,repack
from nose_views import CENTRES
from surface import smooth
from verify import require

SPEC=Path(__file__).with_suffix('.at')
LIMITS={
    'hair':dict(seed=(0,2**32-1),root=(0.,1.),darken=(-.45,.95),flow=(0.,1.),
                matte=(0.,1.),edge=(0.,1.),blend=(0.,1.)),
    'skin':dict(seed=(0,2**32-1),relief=(0.,1.),blush=(0.,1.),rim=(-.16,.16),shade=(0.,.18),
                iris=(1.,3.),relax=(0.,1.),white=(1.,2.5),wet=(.125,.18),pupil=(1.75,2.57))
}


def settings(k,kind,config=None):
    require(k in ('f1','m1') and kind in LIMITS,'Unknown portrait')
    cfg=read_json(SPEC)[k][kind] if config is None else config
    require(type(cfg) is dict and set(cfg)==set(LIMITS[kind]),'Incomplete '+kind+' controls')
    for name,(lo,hi) in LIMITS[kind].items():
        require(type(cfg[name]) in ((int,) if name=='seed' else (float,int)) and lo<=cfg[name]<=hi,
                'Invalid '+kind+' control '+name)
    return cfg


def complexion(xyz,ey,mouth,config):
    x,y,z=xyz.transpose(2,0,1)
    a=abs(x)
    w,cheek=coverage(xyz,ey,mouth)
    def bell(cx,cy,s,t):
        return np.exp(-((a-cx)/s)**2-((y-cy)/t)**2)
    # Mid-frequency relief and vellus pigment on the zygomatic plane.
    side=bell(45.,ey-27.,12.,22.)
    rng=np.random.default_rng(config['seed'])
    modulation=noise(rng,x.shape,(1.25,.87))+.36*noise(rng,x.shape,(3.9,3.1))
    grain=config['relief']*(1.8*cheek+4.7*side+.47)*modulation
    flush=config['blush']*(.64*cheek+.86*side+.6*bell(10.,ey-31.,10.,20.))
    dye=grain[...,None]*[.93,1.,1.05]+flush[...,None]*[4.,-1.,-2.]
    return w,dye,grain*2.4


def tint(xyz,ey,mouth,config):
    x,y,z=xyz.transpose(2,0,1)
    a=abs(x)
    w,cheek=coverage(xyz,ey,mouth)
    rim=smooth(25.,50.,a)
    # Ambient occlusion of the supratarsal crease in rest coordinates.
    socket=np.exp(-((a-31.)/18.)**4-((y-ey-3.)/7.7)**2)*smooth(-58.,-28.,z)
    socket*=1.+.8*smooth(-4.,3.,y-ey)
    plane=(-.94+2.8*rim)*cheek-.54*np.exp(-((a-48.)/18.)**2-((y-mouth)/14.)**2)
    gain=1.+w*plane*config['rim']-config['shade']*socket
    return gain


def cornea(cfg,k):
    base=read_json(EYES)[k]
    return optical_tile(dict(base,iris_gain=cfg['iris'],iris_variation=.24,tear_roughness=cfg['wet'],
                             edge_roughness=.206,limbus_gain=1.,sclera_gain=cfg['white'],
                             shadow_relief=cfg['relax']))


def skin(blob,k,config=None):
    cfg=settings(k,'skin',config)
    d,b=parse(blob)
    require(d['nodes'][0]['name']==k and d['materials'][0]['extras'].get('age_cornea_v2'),'Expected V2 eye')
    attr=d['meshes'][0]['primitives'][0]['attributes']
    p,f=mesh(blob,k)
    ids=surface_component(p,f,520)[0]
    uv=channel(d,b,attr['TEXCOORD_0']).astype(float)
    color=channel(d,b,attr['COLOR_0']).copy()
    ey,mouth=p[ROWS['outer_r'],1],p[ROWS['seam'],1]
    gain=tint(p[ids,None],ey,mouth,cfg)
    color[ids]=np.minimum(1.,color[ids]*gain)
    eye=(np.abs(uv-[.04,.045])<.031).all(1)
    require(eye.sum()==7168,'Unexpected eye UV')
    color[eye,1]=(cfg['pupil']-1.75)/.82
    alb,orm=[read_texture(d,b,i) for i in (2,0)]
    l,t,r,bt=BOX
    lens=orm[t:bt,l:r]
    before=lens.copy()
    lens[:]=cornea(cfg,k)
    xyz,valid=local_chart(p,ids,uv)
    w,dye,rough=complexion(xyz,ey,mouth,cfg)
    area=orm[Y0//2:(Y0+H)//2,X0//2:(X0+W)//2]
    yy,xx=np.indices(area.shape[:2])
    protected=((xx+X0//2>=913)&(xx+X0//2<=953)&(yy+Y0//2>=493)&(yy+Y0//2<=565))|(area[...,3]==0)
    w*=valid*np.repeat(np.repeat(~protected,2,0),2,1)
    old=area.copy()
    delta=(w*rough).reshape(H//2,2,W//2,2).mean((1,3))
    area[...,1]=np.rint(old[...,1]+delta).clip(0,255)
    layer=alb[Y0:Y0+H,X0:X0+W,:3]
    prior=layer.copy()
    layer[:]=np.rint(prior+w[...,None]*dye).clip(0,255)
    out=repack(d,texture(d,texture(d,b,2,alb),0,orm),{attr['COLOR_0']:color})
    return out,dict(controls=cfg,albedo=int(np.any(layer!=prior,2).sum()),film=int(np.any(old!=area,2).sum()),
                    lenses=int(np.any(lens!=before,2).sum()),eye_samples=int(eye.sum()))


def ribbon_field(f,count,seed):
    # Neighbouring vertices of each disconnected strand share a pigment.
    i,j=f.reshape(-1),np.roll(f,1,axis=1).reshape(-1)
    graph=csr_matrix((np.ones(len(i),np.uint8),(i,j)),shape=(count,count))
    n,label=connected_components(graph,directed=False)
    rng=np.random.default_rng(seed)
    return np.bincount(label)[label],rng.uniform(-1.,1.,n)[label]


def hair(blob,k,config=None):
    cfg=settings(k,'hair',config)
    old,info=restore(blob,k)
    d,b=parse(old)
    prim=d['meshes'][0]['primitives'][0]
    attr=prim['attributes']
    n=d['accessors'][attr['POSITION']]['count']-info['vertices']
    p=(channel(d,b,attr['POSITION']).astype(float)-CENTRES[k])*1000.
    f=channel(d,b,prim['indices']).reshape(-1,3)[-info['triangles']:].astype(int)-n
    size,grain=ribbon_field(f,len(p)-n,cfg['seed'])
    c=channel(d,b,attr['COLOR_0']).copy()
    normal=channel(d,b,attr['NORMAL']).copy()
    scalp=Scalp(p[:n],k,read_json(GROOM)[k])
    q=p[n:]-scalp.center
    ray=unit(q)
    angle=np.arctan2(ray[:,0],ray[:,2])
    m=scalp.margin(ray)
    x,y,z=q.T
    thin=smooth(160.,38.,size)
    brow=smooth(1.33,.84,abs(angle))*smooth(16.,3.,m)
    cap=smooth(.27,.68,ray[:,1])*(1.-brow)
    # Spread the follicle shadow through the backing layer and vary its tint
    # between neighbouring hair clusters. Avoid noise along the fibre axis.
    glow=np.array([.22,.122,.081]) if scalp.female else np.array([.156,.086,.052])
    weight=(cfg['root']*brow*(.29+.71*thin)*smooth(9.,1.,m))[:,None]
    val=c[n:]*(1.-weight)+weight*glow
    val*=1.+(brow*thin*cfg['edge']*grain)[:,None]
    # Avoid a high-contrast transition where the wispy temple strands cross
    # the backing shell. Keep a small fraction of the warm underlayer.
    side=smooth(.72,1.10,abs(angle))*smooth(1.64,1.27,abs(angle))
    side*=thin*cfg['root']*smooth(12.,1.,m)
    val+=side[:,None]*np.array([.052,.026,.014])
    flow=.33*np.sin(.59*y+.41*z+.19*x)+.67*grain
    val*=1.+(cap*((1.-cfg['darken'])*(1.+cfg['flow']*flow)-1.))[:,None]
    # A sparse subset of whole fibres carries the lighter brown pigment.
    # This changes diffuse albedo only; no camera vectors or baked sheen.
    handful=smooth(.77,.99,grain)*thin*cap*smooth(.02,.57,ray[:,2])
    val+=(cfg['flow']*handful)[:,None]*np.array([.112,.071,.047])
    c[n:]=val.clip(0.,1.)
    # Reduce the contrast between the glossy individual locks and the cap.
    blend=(cfg['blend']*cap*(.42+.58*thin))[:,None]
    # Rotate around a smooth tangent following the natural cuticle arcs.
    # The small second lobe varies along each lock and fades at the part.
    part=smooth(3.,24.,abs(x-90.*scalp.c['part']))
    swale=.62*np.sin(.83*y+.81*z+.24*x)+.38*np.sin(.67*y+.93*z-.18*x+1.)
    spin=np.column_stack([.12*np.sin(.17*z+.33*y),ray[:,2],-ray[:,1]])
    curl=cap*part*smooth(.1,.62,ray[:,2])*(.13*cfg['darken']+.29*cfg['flow']*swale)
    normal[n:]=unit(normal[n:]*(1.-blend)+blend*ray+curl[:,None]*spin)
    orm=read_texture(d,b,0)
    l,t,r,bt=TILE
    strip=orm[t//2:bt//2,l//2:r//2]
    strand=strip[...,2]>230
    strip[...,1][strand]=np.rint(strip[...,1][strand]*(1.-cfg['matte'])+255.*cfg['matte'])
    out=repack(d,texture(d,b,0,orm),{attr['COLOR_0']:c,attr['NORMAL']:normal})
    validate_prefix(blob,out)
    return out,dict(controls=cfg,roots=int((brow>.5).sum()),vertices=info['vertices'],
                    triangles=info['triangles'],groups=info['groups'])
