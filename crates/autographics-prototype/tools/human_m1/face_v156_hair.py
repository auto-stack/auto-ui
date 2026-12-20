"""Redistribute V15.5 fibres over a curved part, temples and receding frontal edge."""
from pathlib import Path

import numpy as np
from scipy.ndimage import gaussian_filter, gaussian_filter1d

from face_v10_hair import TILE
from face_v11_hair import chart, unit, tile, normal, quads, P
from face_v11_skin import read_texture, texture
from face_v12_hair import seed, crown, flanks
from face_v153_hair import mantle, brow, follicles
from face_v154_hair import temples, divide, lower_knot, fiber as v154_tile
from face_v155_hair import (Scalp as BaseScalp, Layers as BaseLayers, check as prior_check,
                            fiber as v155_tile, fringe, curls)
from mv_measure import read_json
from nose_v5_mesh import parse, channel, repack
from nose_views import CENTRES
from surface import smooth
from verify import require

SPEC = Path(__file__).with_suffix('.at')
EXTRA = dict(bundle_mm=(.1, 4.), tip_fade=(0., 1.), return_mm=(.2, 4.))


def check(cfg):
    require(isinstance(cfg, dict) and set(EXTRA) <= cfg.keys(), 'Missing V15.6 controls')
    prior_check({k:v for k,v in cfg.items() if k not in EXTRA})
    for k,(a,b) in EXTRA.items():
        require(type(cfg[k]) in (float,int) and a <= cfg[k] <= b, 'Invalid guide '+k)


class Scalp(BaseScalp):
    def divide(self, u):
        # Dampen the sub-millimetre zig-zag at roots. The slower changing
        # tangent lets short guide bundles converge near the scalp.
        d = super().divide(u)
        d[..., 0] -= .008*np.sin(79.*u+.71)+.004*np.sin(193.*u)
        d[..., 0] += .014*np.sin(13.*u-.47)
        return unit(d)

    def depth(self, d):
        x,y,z = np.moveaxis(d,-1,0)
        base = super().depth(d)
        a = np.arctan2(x,z)
        # Fill the temporal corner under the longer forelock. Leave the
        # ear notch and sideburn clear.
        m = self.margin(d)
        cover = smooth(.2, .6, abs(a))*smooth(1.26, .94, abs(a))
        rise = (1.67 if self.female else 3.45)*smooth(-2., 6., m)*smooth(34., 10., m)*cover
        crest = smooth(.37,.76,y)*smooth(-.28,.38,z)
        return base+rise+self.c['bundle_mm']*crest*(.57*np.cos(12*x+7*z)+.39*np.sin(11*y-9*x))


class Layers(BaseLayers):
    def part(self,p,f,n,dye,uv,name):
        s=self.s
        ray=unit(p-s.center)
        theta=np.arctan2(ray[:,0],ray[:,2])
        a=abs(theta)
        m=s.margin(ray)
        border=smooth(12.,-1.,m)*smooth(1.36,.91,a)
        if name in ('temple_base','taper'):
            # Converge and draw short tips back, keeping a thicker root bed.
            w=smooth(72.,27.,p[:,1])
            p=p.copy()
            p[:,2]-=w*(.16*(p[:,2]+60.)+s.c['return_mm'])
            p[:,1]+=w*6.
        if name in ('temple','comb','scalp','forelock'):
            p=p.copy()
            if name=='scalp':
                band=smooth(.34,.78,-theta)*smooth(1.20,.93,-theta)
                p+=ray*(1.75*band*smooth(31.,9.,m)*smooth(-1.,7.,m))[:,None]
            p[:,1]+=border*(1.54+.95*np.cos(11.*theta-.21)+.49*np.sin(25.*theta))
        if name in ('wisps','forelock','strays','anchor'):
            side=smooth(.48,.81,a)*smooth(1.52,1.13,a)*smooth(21.,2.,m)
            p=p-ray*(side*(2.22 if s.female else 2.84))[:,None]
        if name in ('comb','locks','filaments','children','forelock','wisps','strays'):
            # Looser long waves above the temples. Warp coherently across all
            # strand classes so the low-frequency silhouettes remain sealed.
            x,y,z=(p-s.center).T
            wave=.48*np.sin(.155*x+.106*y+.143*z)+.24*np.sin(.29*y-.22*z)
            env=smooth(.25,.94,ray[:,1])*smooth(-.4,.14,ray[:,2])
            p=p+ray*(s.c['bundle_mm']*wave*env)[:,None]
        super().part(p,f,n,dye,uv,name)
        q,_,normal,pigment,uv=self.parts[-1]
        if name in ('scalp','comb','temple','temple_base','temple_veil','taper','part','parting'):
            roll=(.28 if name in ('comb','temple','scalp') else .47)
            normal[:]=unit(ray*roll+normal*(1.-roll))
        if name in ('comb','temple','scalp','temple_base'):
            # Slightly darker at the centre, warm and graduated at the
            # cut line, with a wider field behind the ears.
            amount=smooth(14.,-2.,m)*(.33+.36*smooth(1.,1.8,a))
            pigment[:]+=amount[:,None]*[.56,.32,.20]
        if name=='scalp':
            # Fade a solid lining into the short tufts. A bright scalp
            # pigment seen between lower combs would look like a gap.
            coverage=smooth(.32,.74,a)*smooth(1.35,1.07,a)
            pigment[:]*=1.-.85*coverage[:,None]
        if name in ('parting','part'):
            uv[:]=chart(.077,.027)
            pigment[:]=np.clip(pigment,.009,.066)
        if name in ('taper','temple_base','tendrils_wisp'):
            w=s.c['tip_fade']*smooth(67.,27.,q[:,1])
            pigment[:]=pigment*(1.-w[:,None])+w[:,None]*[.46,.27,.18]
            uv[:]=chart(.077,.027)

    def veins(self, tracks, guides):
        # Reserve alternate children for longer arcs bracketing each
        # group. The reused vertex budget keeps both tiers compact.
        if not self.full:
            return
        super().veins(tracks[::2],guides[::2])
        rng=seed(self, np.sign(tracks[:,:,0].mean()), 661)
        p=tracks[1::2]
        d=guides[1::2]
        count,length=p.shape[:2]
        u=np.linspace(0.,1.,length)[None,:]
        phase=rng.uniform(-P,P,(count,1))
        env=np.sin(P*u)**.85
        tangent=unit(np.gradient(p,axis=1))
        across=unit(np.cross(tangent,d))
        bend=self.s.c['bundle_mm']*env*(1.18*np.sin(7.2*u+phase)+.36*np.cos(21.7*u-phase))
        height=env*(rng.uniform(.97,3.9,phase.shape)+1.47*np.sin(10.*u-phase))-.58
        lines=p+d*height[...,None]+across*bend[...,None]
        # The fine ribbons taper at both ends but keep their width through
        # the light-facing crest. Their angular hue is carried by vertex tint.
        w=rng.uniform(.094,.238,phase.shape)*(.06+env)
        self.ribbon(lines,d,w,0.,rng.uniform(.56,2.06,phase.shape),'halo',2)

    def ribbon(self,tracks,guides,width,relief,dye,name,cols=3):
        t=np.linspace(0.,1.,tracks.shape[1])[None,:]
        wave=np.sin(t*P)
        if name in ('parting','taper','rim','follicles'):
            if name=='parting':
                tracks=tracks-guides*(.73+.26*wave)[...,None]
                width=width*1.38
            if name=='taper':
                tracks=tracks-guides*(.36+.78*t)[...,None]
                width=width*1.39
            if name in ('rim','follicles'):
                # Keep elevated root fragments in contact with the scalp.
                tracks=tracks-guides*(.13+1.83*(1.-t)**2)[...,None]
        if name in ('locks','filaments','forelock','strays','wisps'):
            j=np.arange(len(tracks))[:,None]
            b=.67*np.sin(5.4*j+.68)+.52*np.sin(.84*j+9.*t)
            amplitude=self.s.c['bundle_mm']*wave*b
            tracks=tracks+guides*amplitude[...,None]
        super().ribbon(tracks,guides,width,relief,dye,name,cols)
        if name in ('locks','parting','strays','forelock','temple_veil','taper','halo'):
            _,_,n,c,_=self.parts[-1]
            field=n.reshape(len(tracks),-1,cols,3)
            n[:]=unit(gaussian_filter1d(field,.65,axis=1,mode='nearest')).reshape(-1,3)
            if name=='taper':
                c[:]=np.clip(c,.012,.47)


def undergrowth(h, sign):
    """An opaque, skin-matched transition anchored directly to the skull.

    Most strands are above the smooth rolled undercoat. The root lining
    bridges the remaining gaps with tapered pigment and follows a separate
    surface with no centre seam or stretched ribbon UVs.
    """
    s=h.s
    u=np.linspace(0.,1.,113 if h.full else 63)[:,None]
    t=np.linspace(0.,1.,12 if h.full else 8)[None,:]
    a=sign*(.09+1.31*u)
    edge=.009*np.sin(71.*a+sign)+.014*np.sin(22.*a)
    depth=.025+.014*np.cos(12.*a)
    roll=smooth(1.19,1.01,abs(a))*smooth(.16,.36,abs(a))
    i=s.hairline(a)+edge+depth*roll-t*.38-.028
    d=normal(a+sign*.09*t,i)
    lift=-1.85+4.76*smooth(.0,.33,t)-1.7*smooth(.59,.99,t)
    p=s.center+d*(s.radius(d)+lift)[...,None]
    rows,cols=p.shape[:2]
    h.part(p.reshape(-1,3),quads(np.arange(rows*cols).reshape(rows,cols)),
           d.reshape(-1,3),np.ones((rows,cols)),np.tile(chart(.077,.027),(rows*cols,1)),'shadow')
    c=h.parts[-1][3].reshape(rows,cols,3)
    w=smooth(.06,.46,t+.05*np.cos(67.*u)+.018*np.sin(173.*u))
    c[:]=s.c['tint']*w[...,None]+(1.-w[...,None])*[.177,.104,.073]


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


def fiber(blob,k,config=None):
    """Adjust the matched V15.5 fibre tile, preserving packed non-hair lanes."""
    cfg=read_json(SPEC)[k] if config is None else config
    check(cfg)
    doc,buf=parse(blob)
    require(doc['nodes'][0]['name']==k,'Unexpected hair actor')
    x,y,r,b=TILE
    alb=read_texture(doc,buf,2)
    orm=read_texture(doc,buf,0)
    core=alb[y:b,x:r,:3]
    opt=orm[y//2:b//2,x//2:r//2]
    require((opt[:15,:13]==[202,236,0,0]).all() and (core[:30,:26]==226).all(),
            'Expected V15.5 reference atlas')
    avg=core[:,:,0].astype(float)
    # Vary melanin and cuticle roughness along a shared longitudinal
    # field. Lead and trail the secondary lobes with slightly different
    # correlation lengths to avoid continuous plastic-looking bands.
    rng=np.random.default_rng([cfg['seed'],1726])
    noise=gaussian_filter(rng.standard_normal(avg.shape),(31.,1.22),mode='wrap')
    noise/=noise.std()
    slow=gaussian_filter(avg,(16.,1.85),mode='wrap')
    speed=(.88*(avg-98.)+.56*(slow-98.)+17.*noise)
    value=(71. if k=='f1' else 55.)+speed
    core[:]=np.rint(value[:,:,None]*[1.,.957,.923]).clip(28,181)
    band=speed.reshape(len(opt),2,opt.shape[1],2).mean((1,3))
    opt[:,:,0]=np.rint(57.+1.03*band).clip(26.,180.)
    opt[:,:,1]=np.rint(239.-cfg['sheen']*(16.+.54*band)).clip(184,251)
    core[:30,:26]=209
    opt[:15,:13]=[143,236,0,0]
    buf=texture(doc,buf,2,alb)
    return repack(doc,texture(doc,buf,0,orm),{})


def bake(blob: bytes, k: str, config=None, *, level='full', material='matched'):
    """Append only typed hair streams and the reserved V11 fibre chart."""
    require(k in ('f1', 'm1') and level in ('full', 'medium'), 'Invalid hair style')
    cfg = read_json(SPEC)[k] if config is None else config
    check(cfg)
    require(material in ('fiber', 'matched'), 'Unknown fibre mode')
    doc, buf = parse(blob)
    mesh, = doc['meshes']
    prim, = mesh['primitives']
    require(doc['nodes'][0]['name'] == k and len(prim['targets']) == 13, 'Expected registered V15.5 head')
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
    doc['asset']['copyright'] += ' AGE procedural groom V15.6.'
    stats = dict(version='15.6', material=material, level=level, config=cfg, vertices=len(q), triangles=len(f),
                 groups=h.counts, max_y_mm=float(q[:, 1].max()), min_y_mm=float(q[:, 1].min()))
    out = v155_tile(v154_tile(repack(doc, buf, streams), k), k)
    if material == 'fiber':
        out = fiber(out, k, cfg)
    return out, stats
