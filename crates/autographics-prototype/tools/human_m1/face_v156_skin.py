"""V15.6 optional dermis pass. Keep the rig, optics and exposure isolated."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path

import numpy as np
from scipy.ndimage import gaussian_filter as blur

from face_v6_model import surface_component
from face_v9_surface_review import record
from face_v10 import save
from face_v11_skin import X0,Y0,H,W,local_chart,read_texture,texture
from face_v12_projection import mesh,ROWS
from face_v153 import validate_prefix
from face_v156 import folder,ACTORS,capture,ROOT
from face_v156_eye import bake as eye
from face_v156_hair import bake as groom
from mv_measure import read_json,digest
from nose_v5_mesh import parse,repack,channel
from surface import smooth
from verify import require

SPEC=Path(__file__).with_suffix('.at')
LIMITS=dict(pigment=1.2,diffuse=.12,sebum=.10,scatter=.09)


def retune(alb,orm,chart,eye_height,mouth,cfg):
    require(set(cfg)-{'linear'}==set(LIMITS) and all(type(cfg[n]) in (float,int) and 0<=cfg[n]<=v
            for n,v in LIMITS.items()), 'Invalid skin controls')
    xyz,valid=chart
    x,y,z=xyz.transpose(2,0,1)
    a=abs(x)
    cheek=np.exp(-((a-36.)/24.)**2-((y-eye_height+26.)/21.)**2)
    bridge=np.exp(-(a/12.)**2-((y-13.)/21.)**2)
    forehead=np.exp(-(a/37.)**2-((y-68.)/16.)**2)
    w=valid*smooth(68.,51.,a)*smooth(-65.,-39.,z)*smooth(106.,84.,y)*smooth(-58.,-36.,y)
    w*=1.-smooth(31.,21.,a)*smooth(18.,9.,abs(y-mouth))
    w*=1.-smooth(24.,15.,abs(a-31.))*smooth(11.,6.5,abs(y-eye_height))
    w*=1.-smooth(24.,15.,a)*smooth(3.,-7.,y)
    # Band-pass in albedo space, independent of the AGE camera. Change neither
    # the directional lighting nor the AO. Reject occluded chart texels.
    slot=orm[Y0//2:(Y0+H)//2,X0//2:(X0+W)//2]
    yy,xx=np.indices(slot.shape[:2])
    protected=((xx+X0//2>=913)&(xx+X0//2<=953)&(yy+Y0//2>=493)&(yy+Y0//2<=565))|(slot[...,3]==0)
    w*=np.repeat(np.repeat(~protected,2,0),2,1)
    layer=alb[Y0:Y0+H,X0:X0+W,:3]
    original=layer.copy()
    y0=layer@[.2126,.7152,.0722]
    high=blur(y0,.47)-blur(y0,2.8)
    relief=11.*np.tanh(high/11.)
    value=w*(.73*cheek+.18*bridge+.27*forehead)
    tint=cfg['pigment']*relief[...,None]*[.92,1.,1.07]
    bias=-cfg['diffuse'] if 'linear' in cfg else cfg['diffuse']
    layer[:]=np.rint(original+value[...,None]*(original*bias+tint)).clip(0,255)
    old=slot.copy()
    def pool(v):
        return v.reshape(H//2,2,W//2,2).mean((1,3))
    film=w*(.69*cheek+.41*bridge+.24*forehead)
    for idx,change in [(1,-cfg['sebum']*film*(1.+.42*np.tanh(high/4.))),
                       (3,cfg['scatter']*value)]:
        updated=np.rint(old[...,idx]+255.*pool(change)).clip(1,255)
        use=(~protected)&(pool(w)>.001)
        slot[...,idx][use]=updated[use]
    require(np.array_equal(old[protected],slot[protected]) and
            np.array_equal(old[...,[0,2]],slot[...,[0,2]]),'Protected material changed')
    return dict(albedo=int(np.any(original!=layer,2).sum()),orm=int(np.any(old!=slot,2).sum()),controls=cfg)


def bake(blob,k,cfg=None):
    cfg=read_json(SPEC)[k] if cfg is None else cfg
    doc,data=parse(blob)
    attr=doc['meshes'][0]['primitives'][0]['attributes']
    p,f=mesh(blob,k)
    skin=surface_component(p,f,520)[0]
    uv=channel(doc,data,attr['TEXCOORD_0']).astype(float)
    chart=local_chart(p,skin,uv)
    alb,orm=[read_texture(doc,data,i) for i in (2,0)]
    ey,mouth=p[ROWS['outer_r'],1],p[ROWS['seam'],1]
    changes={}
    if 'linear' in cfg:
        # A near-white multiplier saturates before it brightens skin. Reserve
        # highlight headroom in sRGB, carry the broad gain in linear colour.
        gain=cfg['linear']
        require(type(gain) in (float,int) and 0.<gain<=.30,'Unsafe skin luminance')
        col=channel(doc,data,attr['COLOR_0']).copy()
        x,y,z=p.T
        a=abs(x)
        area=np.exp(-((a-36.)/24.)**2-((y-ey+26.)/21.)**2)
        area*=smooth(65.,51.,a)*smooth(-65.,-39.,z)*smooth(-58.,-36.,y)
        area*=1.-smooth(31.,21.,a)*smooth(18.,9.,abs(y-mouth))
        area*=1.-smooth(24.,15.,abs(a-31.))*smooth(11.,6.5,abs(y-ey))
        area*=smooth(12.,24.,a)
        col[skin]=np.minimum(1.,col[skin]*(1.+gain*area[skin,None]))
        changes[attr['COLOR_0']]=col
    stats=retune(alb,orm,chart,ey,mouth,cfg)
    return repack(doc,texture(doc,texture(doc,data,2,alb),0,orm),changes),stats


def run(write=False,replay=False,portrait=False,color=False):
    pair=('skin','color') if color else ('dermis','portrait') if portrait else ('clean','finish')
    spec=read_json(SPEC.with_name('face_v156_color.at') if color else
                   SPEC.with_name('face_v156_portrait.at') if portrait else SPEC)
    for k in ACTORS:
        old=(folder(k,'bare')/(k+'.glb')).read_bytes()
        bare,params=eye(old,k)
        clean,stats=bake(bare,k,spec[k])
        styled,_=groom(clean,k,material='fiber')
        validate_prefix(clean,styled)
        control=folder(k,'optics')/(k+'.glb')
        # Skin chart must commute with adding the hair island, including the
        # same head UVs and the full set of morph and animation accessors.
        before,x=parse(control.read_bytes())
        after,y=parse(styled)
        skip=before['meshes'][0]['primitives'][0]['attributes']['COLOR_0'] if color else None
        require(before['meshes']==after['meshes'] and before['animations']==after['animations']
                and all(np.array_equal(channel(before,x,i),channel(after,y,i))
                        for i in range(len(before['accessors'])) if i!=skip),'Unexpected change outside skin')
        for mode,blob in zip(pair,(clean,styled)):
            dest=ROOT/'actors'/k/mode
            record(dest/(k+'.glb'),blob,write)
            save(dest/'model.json',dict(sha256=sha256(blob).hexdigest(),bytes=len(blob),
                 parent=sha256(old).hexdigest(),eye=params,skin=stats),write)
        capture(k,pair,write,replay)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    mode=cli.add_mutually_exclusive_group()
    mode.add_argument('--portrait',action='store_true')
    mode.add_argument('--color',action='store_true')
    action=cli.add_mutually_exclusive_group()
    action.add_argument('--write',action='store_true')
    action.add_argument('--replay',action='store_true')
    run(**vars(cli.parse_args()))
