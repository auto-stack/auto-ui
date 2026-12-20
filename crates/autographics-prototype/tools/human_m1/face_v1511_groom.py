"""V15.11 actor-local corneal, complexion and fibre edits on registered V15.10 heads."""
from pathlib import Path
import numpy as np
from scipy.ndimage import gaussian_filter

from face_v6_model import surface_component
from face_v11_skin import X0,Y0,W,H,noise,read_texture,texture,local_chart
from face_v12_projection import mesh,ROWS
from face_v153 import validate_prefix
from face_v154_eye import CONFIG as EYES, BOX, optical_tile
from face_v158_hair import Scalp,unit,TILE,SPEC as GROOM
from face_v159_groom import coverage
from face_v1510_groom import ribbon_field,hair as restore
from mv_measure import read_json
from nose_v5_mesh import parse,channel,repack
from nose_views import CENTRES
from surface import smooth
from verify import require

SPEC=Path(__file__).with_suffix('.at')
LIMITS={
    'hair':dict(seed=(0,2**32-1),root=(0.,1.),darken=(-.45,.95),flow=(0.,1.),
                rough=(.52,1.),silk=(.52,1.),blend=(0.,1.)),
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
    # Couple pore contrast and oil breakup, preserving larger vessel patches.
    side=bell(45.,ey-25.,11.,18.)
    rng=np.random.default_rng(config['seed'])
    pores=noise(rng,x.shape,(.84,.59))
    bed=noise(rng,x.shape,(1.6,2.8))
    grain=config['relief']*(2.5*cheek+4.1*side+.72)*(pores+.4*bed)
    flush=config['blush']*(.87*cheek+.82*side+.75*bell(10.,ey-31.,10.,20.))
    brow=bell(11.,ey+29.,33.,21.)
    bridge=bell(7.,ey-14.,10.,25.)
    dye=grain[...,None]*[.97,1.,1.02]+flush[...,None]*[1.,-1.,-2.4]
    rough=8.+5.*brow+12.*bridge-3.*cheek+grain*2.8+4.2*bed
    return w,dye,rough


def tint(xyz,ey,mouth,config):
    x,y,z=xyz.transpose(2,0,1)
    a=abs(x)
    w,cheek=coverage(xyz,ey,mouth)
    rim=smooth(25.,50.,a)
    # Ambient occlusion of the supratarsal crease in rest coordinates.
    socket=np.exp(-((a-31.)/18.)**4-((y-ey-3.)/7.7)**2)*smooth(-58.,-28.,z)
    socket*=.08+1.2*smooth(-3.,4.,y-ey)
    plane=(.36+.81*rim)*cheek-.54*np.exp(-((a-48.)/18.)**2-((y-mouth)/14.)**2)
    gain=1.+w*plane*config['rim']-config['shade']*socket
    return gain


def cornea(cfg,k):
    base=read_json(EYES)[k]
    tile=optical_tile(dict(base,iris_gain=cfg['iris'],iris_variation=.24,tear_roughness=cfg['wet'],
                             edge_roughness=.206,limbus_gain=1.,sclera_gain=cfg['white'],
                             shadow_relief=cfg['relax']))
    # Medium-frequency stromal ridges and gradual wetting toward the limbus.
    l,t,r,b=BOX
    y,x=np.mgrid[t:b,l:r]
    x=((x+.5)/1024.-.04)*500.
    y=((y+.5)/1024.-.045)*500.
    radius=np.hypot(x,y)
    bands=smooth(1.9,3.,radius)*smooth(5.4,4.1,radius)
    theta=np.arctan2(y,x)
    ridge=np.sin(11.*theta+.88*radius)+.67*np.cos(18.*theta-.49*radius)
    tile[...,0]=np.rint(tile[...,0]+bands*ridge*24.).clip(0,255)
    return tile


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
    thin=smooth(180.,28.,size)
    brow=smooth(1.22,.94,abs(angle))*smooth(16.,0.,m)
    cap=smooth(.12,.64,ray[:,1])*(1.-brow)
    cap*=1.-smooth(.85,1.12,abs(angle))*smooth(18.,0.,m)
    # Soften the roots of short fibres, with separate absorption for the
    # backing shell. Preserve the long free ends that supply the silhouette.
    rootmix=(cfg['root']*brow*(.44+.56*thin)*smooth(12.,-1.,m))[:,None]
    tint=np.array([.45,.263,.185]) if scalp.female else np.array([.36,.184,.116])
    val=c[n:]*(1.-rootmix)+rootmix*tint*(.92+.21*grain[:,None])
    val*=1.+(cap*(cfg['flow']*grain*.58-cfg['darken']))[:,None]
    part_x=x-90.*scalp.c['part']
    gate=smooth(29.,8.,abs(part_x))*smooth(.40,.73,ray[:,1])
    val*=1.-(.57*gate*smooth(.04,.11,val[:,0]))[:,None]
    val+=(smooth(.85,1.25,abs(angle))*smooth(1.58,1.22,abs(angle))*thin*smooth(6.,-1.,m))[:,None]*[.016,.008,.005]
    # Alternate melanin density across a low frequency sweep. Each connected
    # fibre carries its own narrower contribution on the same patch.
    phase=.46*y+.38*z+.1*x+.38*np.sin(.13*x+.12*y)
    vein=.48*np.sin(phase)+.27*np.sin(1.73*phase+.27*z)+.25*grain
    copper=smooth(.41,.89,vein)*cap*smooth(.18,.69,ray[:,2])
    lit=smooth(.83,.96,grain)*thin*cap*smooth(.27,.64,ray[:,2])
    val+=(1.-.95*gate[:,None])*(copper[:,None]*[.153,.094,.060]+lit[:,None]*[.145,.098,.073])
    c[n:]=val.clip(0.,1.)
    # Keep the broad shell and individual ribbons in the same hemisphere.
    # Tilt shared normals across each lock, fading toward the hairline.
    tau=np.column_stack([.14*np.sin(.2*z+.15*y),ray[:,2],-ray[:,1]])
    angular=.27*grain+.29*np.sin(.4*y+.72*z+.21*x)+.15*np.sin(.93*y+.54*z+.29*x)
    broad=(cfg['blend']*cap)[:,None]
    roll=(cfg['flow']*cap*angular*(1.-.96*smooth(38.,7.,abs(part_x))))[:,None]*tau
    part=np.tanh((x-90.*scalp.c['part'])/31.)
    sweep=np.column_stack([-part,.38*np.cos(.17*x),np.full(len(x),.17)])
    sweep-=ray*(sweep*ray).sum(1)[:,None]
    pull=cfg['flow']*cap*smooth(.42,.86,ray[:,2])*(1.-.7*gate)
    normal[n:]=unit(normal[n:]*(1.-broad)+broad*ray+roll+(pull*.32)[:,None]*sweep)
    orm=read_texture(d,b,0)
    l,t,r,bt=TILE
    strip=orm[t//2:bt//2,l//2:r//2]
    strand=strip[...,2]>230
    detail=strip[...,1].astype(float)
    detail-=gaussian_filter(detail,(3.1,1.7))
    strip[...,1]=np.rint(255.*np.where(strand,cfg['rough'],cfg['silk'])+detail).clip(96,255)
    out=repack(d,texture(d,b,0,orm),{attr['COLOR_0']:c,attr['NORMAL']:normal})
    validate_prefix(blob,out)
    return out,dict(controls=cfg,roots=int((brow>.5).sum()),vertices=info['vertices'],
                    triangles=info['triangles'],groups=info['groups'])
