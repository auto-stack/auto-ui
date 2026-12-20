"""V15.8 scalp-local cuticle field, soft edge and tufted roots on a V15.7 head."""
from pathlib import Path
import numpy as np
from scipy.ndimage import gaussian_filter

from face_v10_hair import TILE
from face_v11_hair import chart, unit, tile, normal, quads, P
from face_v11_skin import read_texture, texture
from face_v12_hair import seed, crown, flanks
from face_v153_hair import mantle, brow, follicles
from face_v154_hair import temples, divide, lower_knot, fiber as v154_tile
from face_v155_hair import fiber as v155_tile, fringe, curls
from face_v156_hair import (Scalp as BaseScalp, Layers as BaseLayers, check as prior_check,
                            fiber as old_fiber, undergrowth)
from mv_measure import read_json
from nose_v5_mesh import parse,channel,repack
from nose_views import CENTRES
from surface import smooth
from verify import require

SPEC=Path(__file__).with_suffix('.at')
EXTRA=dict(root_blend=(0.,1.),tuft_mm=(0.,4.),bend_mm=(0.,4.),occlusion=(.15,1.),
           roughness=(.44,1.),pigment=(.32,1.3),down_mm=(0.,5.))


def check(cfg):
    require(type(cfg) is dict and set(EXTRA)<=cfg.keys(),'Missing scalp controls')
    prior_check({k:v for k,v in cfg.items() if k not in EXTRA})
    for n,(lo,hi) in EXTRA.items():
        require(type(cfg[n]) in (int,float) and lo<=cfg[n]<=hi,'Unsafe hair '+n)


class Scalp(BaseScalp):
    def hairline(self,a):
        x=abs(a)
        w=smooth(1.22,.88,x)
        # Offset neighbouring clusters together, retaining the ear notches.
        rise=.73*np.sin(17.*a+.69)+.32*np.cos(41.*a-.45)+.13*np.sin(123*a)
        peak=.54*np.exp(-((a-self.c['part']*.23)/.17)**2)
        return super().hairline(a)+w*(self.c['tuft_mm']*rise+peak+self.c['down_mm'])/90.

    def depth(self,d):
        x,y,z=np.moveaxis(d,-1,0)
        t=smooth(.34,.79,y)*smooth(-.21,.43,z)
        # Skew the crest so that long and short sides lift at different depths.
        skew=.77*np.sin(20.*y+11.*x+17.*z)+.47*np.cos(19.*x+13.*z)
        return super().depth(d)+self.c['bend_mm']*t*skew


class Layers(BaseLayers):
    def part(self,p,f,n,dye,uv,name):
        super().part(p,f,n,dye,uv,name)
        p,_,n,c,uv=self.parts[-1]
        s=self.s
        ray=unit(p-s.center)
        angle=np.arctan2(ray[:,0],ray[:,2])
        area=smooth(1.36,.95,abs(angle))
        m=s.margin(ray)
        rim=smooth(13.,-2.,m)*area
        if name in ('strays','wisps','forelock','locks','filaments','comb','temple','children','halo','anchor'):
            # Move high detached root fragments into the backing surface.
            excess=np.linalg.norm(p-s.center,axis=1)-s.radius(ray)
            retract=.17*np.maximum(excess-.57,0.)*rim
            p[:]-=ray*retract[:,None]
        if name in ('follicles','rim','taper','temple_base','wisps'):
            merge=s.c['root_blend']*rim*smooth(7.,-2.,m)
            warm=np.array([.78,.43,.30]) if s.female else np.array([.66,.34,.22])
            c[:]=c*(1.-merge[:,None])+warm*merge[:,None]
        if name in ('scalp','shadow','temple','comb','rim','follicles'):
            # Thick undercoat across the recessed temporal angles.
            band=smooth(.23,.77,abs(angle))*smooth(1.25,.96,abs(angle))
            lift=(1.43 if s.female else 2.21)*band*smooth(27.,11.,m)*smooth(-2.,5.,m)
            p[:]+=ray*lift[:,None]
        if name in ('follicles','rim','parting','wisps','strays','anchor','children','taper','halo'):
            # The finest free ends are narrower than one pixel. A constant
            # footprint prevents sampling another atlas tile in coarse mips.
            zone=smooth(14.,2.,m)*smooth(1.28,1.,abs(angle))
            water=zone*s.c['root_blend']*.35
            warm=np.array([.67,.39,.27]) if s.female else np.array([.49,.26,.17])
            c[:]=c*(1.-water[:,None])+warm*water[:,None]
            if name in ('follicles','rim','parting'):
                uv[:]=chart(.077,.027)
        if name not in ('velvet','rim','follicles','shadow','taper','tendrils_wisp'):
            x,y,z=(p-s.center).T
            w=smooth(.24,.79,ray[:,1])
            # Spatially coherent normals emphasize broken transverse ridges.
            twist=.08*np.sin(.33*y+.39*z+.21*x)+.04*np.sin(.21*x-.18*z)
            n[:]=unit(n+np.column_stack([twist,w*.04,-w*.01])*w[:,None])
            c[:]*=(1.-.29*w[:,None])

    def ribbon(self,tracks,guides,width,relief,dye,name,cols=3):
        if name in ('forelock','locks','filaments','strays','wisps','halo','parting','children'):
            seed=sum((i+1)*ord(ch) for i,ch in enumerate(name))
            r=np.random.default_rng([seed,self.s.c['seed'],int(tracks[:,:,0].mean()>0.)])
            t=np.linspace(0.,1.,tracks.shape[1])[None,:]
            offset=r.uniform(-P,P,(len(tracks),1))
            wave=np.sin(P*t)**.8
            rise=.43*np.sin(10.*t+offset)+.33*np.sin(17.*t-.4*offset)
            sweep=.61*np.sin(8.*t+.43*offset)
            across=unit(np.cross(np.gradient(tracks,axis=1),guides))
            tracks=tracks+self.s.c['bend_mm']*wave[...,None]*(rise[...,None]*guides+sweep[...,None]*across)
        super().ribbon(tracks,guides,width,relief,dye,name,cols)


def roots(h,sign):
    """Fine tapered short fibres over a continuous, warm scalp transition."""
    s=h.s
    rng=seed(h,sign,1581)
    # Root lining is directly supported by the skull. Taper the pigment over
    # the first several millimetres and sink the trailing edge into the comb.
    angles=np.linspace(.0,1.245,134)[:,None]*sign
    d=np.linspace(0.,1.,10)[None,:]
    z=.013*np.cos(31.*angles)+.007*np.sin(117.*angles)
    span=-.024+.49*z+.011*np.sin(3.2*angles)**2
    rays=normal(angles+sign*.048*d*smooth(0.,.28,abs(angles)),s.hairline(angles)+span-d*.203)
    delta=-1.14+smooth(.0,.46,d)*2.58+np.sin(P*d)*.46-4.*d**3
    p=s.center+rays*(s.radius(rays)+delta)[...,None]
    size=p.shape[0]*p.shape[1]
    h.part(p.reshape(-1,3),quads(np.arange(size).reshape(p.shape[:2])),
           rays.reshape(-1,3),np.ones(size),np.tile(chart(.077,.027),(size,1)),'bed')
    base=h.parts[-1][3].reshape(*p.shape[:2],3)
    mix=smooth(-.14,.43,d+.036*np.sin(111.*angles))
    scalp=np.array([.47,.26,.17]) if s.female else np.array([.39,.23,.15])
    base[:]=scalp*(1.-mix[...,None])+s.c['tint']*mix[...,None]
    count=97 if h.full else 47
    a=sign*(np.arange(count)[:,None]+rng.random((count,1)))*1.18/count
    t=np.linspace(0.,1.,11)[None,:]
    drift=sign*t*rng.uniform(.051,.193,a.shape)
    wave=np.sin(P*t)
    bend=.024*wave*rng.uniform(-1.,1.,a.shape)
    i=s.hairline(a)+(rng.uniform(-.8,.56,a.shape)*(1.-t)-rng.uniform(8.,16.,a.shape)*t)/90.
    rays=normal(a+drift+bend,i)
    depth=-.84+wave*rng.uniform(.67,1.28,a.shape)+1.21*t
    p=s.center+rays*(s.radius(rays)+depth)[...,None]
    width=rng.uniform(.079,.118,a.shape)*(.13+wave)
    h.ribbon(p,rays,width,.0,1.,'velvet',2)
    _,_,n,c,u=h.parts[-1]
    u[:]=chart(.077,.027)
    pigment=c.reshape(count,len(t[0]),2,3)
    shade=smooth(.06,.78,t+rng.uniform(-.12,.12,a.shape))
    warm=np.array([.67,.39,.27]) if s.female else np.array([.52,.27,.19])
    pigment[:]=(1.-shade[...,None,None])*warm+shade[...,None,None]*s.c['tint']


def retune(core,opt,cfg):
    check(cfg)
    require((opt[:15,:13]==[143,236,0,0]).all() and (core[:30,:26]==209).all(),'Changed V15.7 atlas')
    # Keep UV-local variation stronger than the broad specular response.
    a=core[:,:,0].astype(float)
    fine=a-gaussian_filter(a,(8.,1.2),mode='wrap')
    value=cfg['pigment']*(a+.45*fine)
    core[:]=np.rint(value[...,None]*[1.,.955,.901]).clip(14,168)
    band=opt[:,:,0].astype(float)
    opt[:,:,0]=np.rint(cfg['occlusion']*band).clip(24,135)
    opt[:,:,1]=np.rint(255.*cfg['roughness']-.25*(band-60.)).clip(108,255)
    core[:30,:26]=212
    opt[:15,:13]=[164,238,0,0]


def fiber(blob,k,cfg):
    doc,buf=parse(blob)
    x,y,r,b=TILE
    alb=read_texture(doc,buf,2)
    orm=read_texture(doc,buf,0)
    retune(alb[y:b,x:r,:3],orm[y//2:b//2,x//2:r//2],cfg)
    buf=texture(doc,buf,2,alb)
    return repack(doc,texture(doc,buf,0,orm),{})


def groom(p, k, config, level):
    h = Layers(Scalp(p, k, config), level)
    h.lining()
    for sign in (-1., 1.):
        flanks(h, sign)
        mantle(h, sign)
        brow(h, sign)
        follicles(h, sign)
        temples(h, sign)
        fringe(h, sign)
        curls(h, sign)
        undergrowth(h,sign)
        roots(h,sign)
    part_index = len(h.parts)
    divide(h)
    # A warmer reveal in the root shadow between opposing flows.
    part_tint = h.parts[part_index][3]
    part_tint[:] = np.minimum(part_tint*.56,[.029,.018,.013])
    crown(h)
    lower_knot(h)
    for q, f, n, colour, _ in h.parts:
        # Transport can reverse very short split cells at a fold.
        a, b, c = q[f].transpose(1, 0, 2)
        reverse = (np.cross(b-a, c-a)*n[f].sum(1)).sum(1) < 0.
        f[reverse] = f[reverse, ::-1]
        np.clip(colour, .0, 1., out=colour)
    return h


def bake(blob: bytes, k: str, config=None, material='fiber', *, level='full'):
    """Append only typed hair streams and the reserved V11 fibre chart."""
    require(k in ('f1', 'm1') and level in ('full', 'medium'), 'Invalid hair style')
    cfg = read_json(SPEC)[k] if config is None else config
    check(cfg)
    require(material in ('fiber', 'matched'), 'Unknown fibre mode')
    doc, buf = parse(blob)
    mesh, = doc['meshes']
    prim, = mesh['primitives']
    require(doc['nodes'][0]['name'] == k and len(prim['targets']) == 13, 'Expected registered V15.7 head')
    attr = prim['attributes']
    require(set(attr) == {'POSITION', 'NORMAL', 'COLOR_0', 'TEXCOORD_0', 'JOINTS_0', 'WEIGHTS_0'},
            'Unknown vertex layout')
    def read(idx):
        return channel(doc, buf, idx)
    origin = np.array(CENTRES[k])*1000.
    points = read(attr['POSITION']).astype(float)*1000. - origin
    require(np.all(read(attr['JOINTS_0']) == [0, 1, 0, 0]), 'Unknown neck rig')
    faces = read(prim['indices']).reshape(-1, 3)
    h = groom(points, k, cfg, level)
    q, f, n, color, uv = h.finish()
    streams = {}
    def append(idx, values):
        old = read(idx)
        streams[idx] = np.vstack([old, values.astype(old.dtype)])
    append(attr['POSITION'], (q+origin)*.001)
    append(attr['NORMAL'], n)
    append(attr['COLOR_0'], color)
    append(attr['TEXCOORD_0'], uv)
    append(attr['JOINTS_0'], np.tile([0, 1, 0, 0], (len(q), 1)))
    append(attr['WEIGHTS_0'], np.tile([0., 1., 0., 0.], (len(q), 1)))
    streams[prim['indices']] = np.vstack([faces, f+len(points)]).reshape(-1, 1).astype('<u4')
    for target in prim['targets']:
        for i in target.values():
            append(i, np.zeros((len(q), read(i).shape[1]), dtype='<f4'))
    buf = tile(doc, buf, read(attr['TEXCOORD_0']), faces)
    doc['asset']['copyright'] += ' AGE procedural groom V15.8.'
    stats = dict(version='15.8', material=material, level=level, controls=cfg, vertices=len(q), triangles=len(f),
                 groups=h.counts, max_y_mm=float(q[:, 1].max()), min_y_mm=float(q[:, 1].min()))
    out = v155_tile(v154_tile(repack(doc, buf, streams), k), k)
    out=old_fiber(out,k)
    if material == 'fiber':
        out = fiber(out, k, cfg)
    return out, stats
