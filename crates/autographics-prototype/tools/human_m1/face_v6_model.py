"""AGE V6 continuous alar-cheek-lip rig. Units are millimetres in the neutral head.

Use the registered V5 shell and its actual action banks. Region weights depend
on the neutral anchors, so no texture or crease slides over a moving surface.
"""
from pathlib import Path
from io import BytesIO
import struct

import numpy as np
from PIL import Image
from scipy.sparse import coo_matrix
from scipy.sparse.csgraph import connected_components
from scipy.ndimage import gaussian_filter
from scipy.spatial import cKDTree

from mv_measure import read_json
from nose_report import rowmap
from nose_v5_mesh import parse,channel,repack
from nose_portrait import png
from nose_views import CENTRES
from surface import smooth,normals,normalize
from verify import require

PRIOR=Path(__file__).with_name("face_v6.at")
CREDIT="AGE Human V6. Procedural midface, vermilion, nasolabial deformation, contact and action shapes."
BOUNDS=dict(width=(-2.,3.),length=(-2.,3.1),projection=(-2.6,2.5),column=(0.,1.2),
            cupid=(0.,1.8),bow=(0.,1.8),fullness=(0.,2.2),lower=(0.,1.8),wing=(-.7,2.),
            fold=(0.,1.8),malar=(0.,2.5),lift=(0.,1.8),purse=(0.,1.5),
            contrast=(0.,1.3),detail=(0.,1.),recess=(-1.8,2.5))


def check(controls):
    require(set(controls)==set(BOUNDS),"Unknown or missing face control")
    for k,v in controls.items():
        lo,hi=BOUNDS[k]
        require(type(v) in (int,float) and lo<=v<=hi,"Invalid "+k)


def population_controls(summary):
    """Convert only the training-set distribution summaries to bounded gains."""
    s=summary["motion_amplitude"]
    ratios=summary["ratios"]
    require(summary["train_count"]>=20 and min(s.values())>0.,"Insufficient training data")
    def unit(x):
        return round(float(np.clip(x,.70,1.35)),6)
    return dict(arch=unit(ratios["cupid_alar"][1]/.35),length=unit(ratios["philtrum_alar"][1]/.35),
                span=unit(ratios["mouth_alar"][1]/1.30),alar=unit(s["alar_base"]/s["upper_lip"]),
                cheek=unit(s["cheek"]/s["upper_lip"]),fold=unit(s["fold"]/s["upper_lip"]),
                center=unit(s["philtrum"]/s["upper_lip"]))


def surface_component(p,f,seed):
    """Resolve the outer head independently of tooth, eye and tongue inserts."""
    _,unique,weld=np.unique(p,axis=0,return_index=True,return_inverse=True)
    weld=weld.ravel()
    tris=weld[f]
    a,b=tris.ravel(),np.roll(tris,-1,axis=1).ravel()
    graph=coo_matrix((np.ones(len(a),np.uint8),(a,b)),shape=(len(unique),)*2)
    _,cc=connected_components(graph,directed=False)
    return cc[weld]==cc[weld[seed]],unique,weld


def rotate(old_geom,new_geom,shade):
    axis=np.cross(old_geom,new_geom)
    dot=(old_geom*new_geom).sum(1)
    tang=np.cross(axis,shade)
    return normalize(shade+tang+np.cross(axis,tang)/np.maximum(.10,1.+dot[:,None]))


def optical(data,doc,uv,weight,vermilion,detail):
    """Bake visibility, oil and scatter on the facial UV island. Retain V4 pores."""
    index=doc["images"][0]["bufferView"]
    block=doc["bufferViews"][index]
    start=block["byteOffset"]
    with Image.open(BytesIO(data[start:start+block["byteLength"]])) as src:
        orm=np.array(src)
    require(orm.shape==(1024,1024,4) and orm.dtype==np.uint8,"Missing V4 optical mask")
    points=uv*1024.-.5
    good=(weight>1.e-5)&(uv[:,0]>.79)&(uv[:,0]<.98)&(uv[:,1]>.38)&(uv[:,1]<.66)
    require(good.sum()>300,"Insufficient face UVs")
    xy=points[good]
    lo=np.maximum(0,np.floor(xy.min(0)-4).astype(int))
    hi=np.minimum(1024,np.ceil(xy.max(0)+5).astype(int))
    a,b=lo
    c,d=hi
    q=np.indices((d-b,c-a))[::-1].reshape(2,-1).T+lo
    dist,ids=cKDTree(xy).query(q,k=5)
    weights=np.exp(-.63*dist**2)
    layer=np.stack([weight,vermilion*weight],1)[good]
    blend=np.sum(weights[:,:,None]*layer[ids],axis=1)/np.maximum(weights.sum(1),.18)[:,None]
    img=gaussian_filter(blend.reshape(d-b,c-a,2),(.55,.55,0.))
    old=orm[b:d,a:c].astype(float)
    w,lip=img.transpose(2,0,1)
    old[:,:,1]*=1.-.04*w-.20*lip
    old[:,:,3]=np.maximum(old[:,:,3],255*detail*(.64*w+.26*lip))
    orm[b:d,a:c]=np.rint(old.clip(0,255)).astype("u1")
    return index,png(orm)


class Midface:
    def __init__(self,path,key,driver):
        self.actor=key
        self.blob=path.read_bytes()
        self.doc,self.buffer=parse(self.blob)
        self.prim=self.doc["meshes"][0]["primitives"][0]
        self.attr=self.prim["attributes"]
        self.gain=driver
        require(set(driver)=={"arch","length","span","alar","cheek","fold","center"} and
                all(type(x) in (float,int) and .7<=x<=1.35 for x in driver.values()),"Invalid regional gain")
        self.origin=np.array(CENTRES[key])*1000.
        self.p=self.read(self.attr["POSITION"])*1000.-self.origin
        self.f=self.read(self.prim["indices"]).astype(int).reshape(-1,3)
        self.moves=[self.read(t["POSITION"])*1000. for t in self.prim["targets"]]
        self.ids=rowmap()
        p=self.p
        self.head,self.unique,self.weld=surface_component(p,self.f,self.ids[520])
        # The welded skin is separate from the six rounded tooth inserts.
        # Carry that rigid arch with a recessed upper jaw, never stretch it.
        a,b=self.f.ravel(),np.roll(self.f,1,axis=1).ravel()
        _,cc=connected_components(coo_matrix((np.ones(len(a),np.uint8),(a,b)),shape=(len(p),)*2),directed=False)
        count=np.bincount(cc)
        centers=np.stack([np.bincount(cc,weights=v)/count for v in p.T],axis=1)
        self.teeth=((count==392)&(abs(centers[:,0])<25.)&
                    (abs(centers[:,1]-p[self.ids[520],1]-2.)<3.))[cc]
        require(self.teeth.sum()==6*392,"Unexpected oral geometry")
        self.x,self.y,self.z=p.T
        self.a=abs(self.x)
        self.sign=np.sign(self.x)
        self.seam=float(p[self.ids[520],1])
        self.width=float(p[self.ids[7195],0])
        self.sn=float(p[self.ids[5072],1])
        self.root=p[self.ids[7119]].copy()
        require(-40.<self.seam<-28. and 18.<self.width<28. and -23.<self.sn<-12.,"Unregistered head")
        self.active=self.head*smooth(55.,43.,self.a)*smooth(-67.,-50.,self.y)*smooth(17.,7.,self.y)
        self.active*=smooth(-35.,-20.,self.z)
        self.active[(self.moves[2]!=0.).any(1)]=0.
        self.local=self.f[(self.active[self.f]>0.).any(1)]
        self.local_welded=self.weld[self.local]
        self.neutral_ns=self.geom(p)
        self.facial_uv=self.read(self.attr["TEXCOORD_0"])
        self.rest_colors=self.read(self.attr["COLOR_0"])
        require(self.read(self.attr["WEIGHTS_0"])[self.active>0,1].min()>.55,"Out of facial chart")
        self.guides=self.features()

    def read(self,index):
        return channel(self.doc,self.buffer,index).astype(float)

    def geom(self,p):
        return normals(p[self.unique],self.local_welded)[self.weld]

    def features(self):
        x,y,z,a=self.x,self.y,self.z,self.a
        W=self.width
        t=a/W
        # The lip margin rises toward both commissures. Use the signed
        # jaw displacement to distinguish nearly touching upper/lower banks.
        line=self.seam+1.55*np.exp(-((t-.86)/.31)**2)+.19*np.exp(-((t-.32)/.17)**2)
        u=y-line
        front=smooth(-7.,-2.,z+8.*t**2)
        upper=smooth(-5.6,-3.25,self.moves[0][:,1])
        seal=(2.*upper-1.)*smooth(7.,11.,a)*smooth(22.,19.,a)*np.exp(-(u/2.6)**2)
        seal*=smooth(-13.,-7.7,z)
        # A continuous cubic path from the registered wing root, past the
        # nasolabial inflection point, then lateral to the mouth corner.
        ax,ay,az=self.root
        tau=np.clip((ay+3.-y)/(ay-self.seam+10.),0.,1.)
        cx=ax+1.75+(W+5.4-ax-1.75)*(1.-(1.-tau)**1.85)
        cz=az-1.45-8.*tau
        window=smooth(ay+7.,ay+.5,y)*smooth(self.seam-12.,self.seam+2.,y)*smooth(-13.,-4.,z-cz)
        crease=window*np.exp(-((a-cx)/(1.74+1.32*tau))**2)
        pad=window*np.exp(-((a-cx-4.3)/(5.4+1.4*tau))**2)
        muzzle=window*np.exp(-((a-cx+4.)/4.9)**2)
        cheek=np.exp(-((a-33.)/14.)**2-((y+7.)/15.)**2-((z+14.)/23.)**2)
        alar=np.exp(-((a-ax+.35)/4.2)**2-((y-ay-2.)/5.4)**2-((z-az-2.)/5.5)**2)
        root=np.exp(-((a-ax+.7)/4.5)**2-((y-ay+1.4)/3.5)**2-((z-az+1.1)/5.3)**2)
        # Paired philtral columns diverge into the Cupid peaks.
        v=np.clip((self.sn-y)/(self.sn-self.seam-7.2),0.,1.)
        arch=(2.47+2.68*v**1.35)*self.gain["arch"]
        support=smooth(self.sn+2.2,self.sn-2.,y)*smooth(1.8,6.1,u)*front
        crest=np.exp(-((a-arch)/(1.55+.46*v))**2)*support
        channel=np.exp(-(a/(1.9+1.1*v))**2)*support
        tubercle=np.exp(-(a/4.2)**2-((u-3.3)/3.1)**2)*front
        peak=np.exp(-((a-5.35)/3.65)**2-((u-7.5)/2.82)**2)*front
        upper_pad=np.exp(-(t/.78)**4-((u-4.)/4.5)**2)*front
        lower_pad=np.exp(-(t/.74)**4-((u+5.3)/4.1)**2)*front
        corner=np.exp(-((a-W)/4.5)**2-(u/4.)**2)*front
        oral=np.exp(-(a/27.5)**4-(u/12.6)**2)*smooth(-18.,-7.,z)
        # A local fold is defined relative to adjacent soft tissue, not a painted line.
        return dict(t=t,u=u,front=front,upper=upper,seal=seal,crease=crease,pad=pad,muzzle=muzzle,
                    cheek=cheek,alar=alar,root=root,crest=crest,channel=channel,tubercle=tubercle,
                    peak=peak,upper_pad=upper_pad,lower_pad=lower_pad,corner=corner,oral=oral)

    def displacement(self,c):
        check(c)
        g=self.guides
        a,y,z,s=self.a,self.y,self.z,self.sign
        u,t=g["u"],g["t"]
        v=self.gain
        roll=g["alar"]
        fold=g["crease"]
        cheek=g["cheek"]
        corner=g["corner"]
        oral=g["oral"]
        cheek_mass=c["malar"]*(.90*cheek+.42*g["pad"])
        column=c["column"]*(.69*g["crest"]-.48*g["channel"])
        dx=c["width"]*t*oral*v["span"]+.37*c["wing"]*roll+.29*cheek_mass
        # Move the whole oral aperture, including both contact banks.
        dy=-c["length"]*oral*v["length"]+.44*c["cupid"]*g["peak"]-.40*g["tubercle"]
        dy+=.26*cheek_mass+.23*c["fold"]*g["pad"]-.28*c["wing"]*g["root"]
        dy+=.31*g["seal"]-.18*u*corner
        dy-=.97*np.exp(-((t-.91)/.26)**2)*np.exp(-(u/5.)**2)*g["front"]
        dz=c["projection"]*(.76*oral+.24*g["upper_pad"]+.22*g["peak"])+column
        dz+=c["cupid"]*(.27*g["peak"]+.33*g["tubercle"])
        dz+=.76*c["fullness"]*g["upper_pad"]+.88*c["lower"]*g["lower_pad"]-.39*corner
        dz+=c["fold"]*(.26*g["muzzle"]-.62*fold)+cheek_mass
        dz+=c["wing"]*(.72*roll-.23*g["root"])
        # Set the subnasal profile independently of the red-lip volume.
        # The axial offset fades before it reaches the inner nasal lining.
        recess=np.exp(-(a/9.1)**2-((y-self.sn+5.4)/6.0)**2)
        dz-=c["recess"]*recess*smooth(self.sn+2.2,self.sn-2.,y)*smooth(-9.,-4.,z)
        # The previous mesh has local opposing-bank penetrations. After
        # separation, compress both banks monotonically towards a common
        # curved contact line. The field decays at the lip roll and corners.
        line=self.seam-c["length"]*v["length"]-.12+.68*np.exp(-((a-10.)/6.2)**2)-.17*t
        axis=line+.16+.75*np.exp(-((t-.88)/.32)**2)
        rel=y+dy-axis
        seal=smooth(1.20,.94,t)*smooth(-16.,-9.,z)
        dy+=seal*(-.91*rel*np.exp(-(rel/2.18)**2)+(line-axis)*np.exp(-(rel/4.2)**2))
        # Prevent the lip line from becoming a broad bright strip in profile.
        dz-=.37*g["tubercle"]*np.exp(-(u/2.2)**2)
        neutral=np.stack([dx*s,dy,dz],1)
        # Two corrective fields for the jaw and smile. Moving the commissure
        # recruits the wing base and cheek. The upper philtrum stays anchored.
        smile=np.stack([s*(.59*oral*t+.33*roll*v["alar"]+.34*cheek),
                   (1.73*corner+.87*oral+.93*g["pad"]+1.85*cheek*v["cheek"]+
                    .49*roll*v["alar"]+.26*(g["crest"]+g["channel"])*v["center"]),
                   (1.02*cheek+.50*g["pad"]-.51*fold*v["fold"]-.19*g["root"])],1)*c["lift"]
        smile[:,2]+=c["purse"]*(2.12*oral+.36*g["peak"])
        smile[:,1]+=.48*g["upper_pad"]-.42*g["lower_pad"]
        jaw=np.stack([-s*(.37*corner+.18*cheek+.23*g["muzzle"]),
                      (-.41*g["root"]-.53*cheek-.54*g["muzzle"]+.47*g["upper_pad"]),
                      (.34*g["upper_pad"]+.62*g["lower_pad"]+.29*corner-.18*fold)],1)
        neutral*=self.active[:,None]
        neutral[self.teeth]=[0.,-.40*c["length"],min(-.45,c["projection"]-.65)]
        return neutral,jaw*self.active[:,None],smile*self.active[:,None]

    def appearance(self,c):
        g=self.guides
        u,t,a,z=g["u"],g["t"],self.a,self.z
        # Smooth approximation of wet/dry vermilion boundaries on the rest
        # pose. Colors live on the mesh and follow its own skin and morphs.
        arch=6.72+c["bow"]*(1.62*np.exp(-((a-5.7)/4.45)**2)-.55*np.exp(-(a/3.3)**2))
        top=arch*np.sqrt(np.maximum(0.,1.-t*t))+.36
        bottom=(9.9-.94*t)*np.sqrt(np.maximum(0.,1.-t**2))+.22
        lip=smooth(1.075,.88,t)*smooth(top+1.22,top-.72,u)*smooth(-bottom-1.36,-bottom+1.02,u)
        lip*=g["front"]
        layer=self.active*smooth(10.,.0,self.y)*smooth(-56.,-48.,self.y)
        blend=layer*smooth(1.25,.85,t)*smooth(15.,9.,abs(u))*g["front"]
        outer=.43*(1.-.125*g["corner"]-.09*g["channel"]+.04*g["crest"])
        border=np.exp(-((u-top-.32)/1.15)**2)*smooth(.94,.66,t)
        wet=np.exp(-((u+.35)/1.2)**2)*smooth(1.08,.87,t)
        grain=.012*np.cos(4.4*self.x+.56*np.sin(.69*self.x)+.04*self.x*u)*lip
        value=outer*(1.-lip*c["contrast"]*(.54+.03*smooth(-2.,1.,u))-.48*wet)+grain+.04*border
        value*=1.-.25*g["corner"]
        tone=value[:,None]*np.array([1.,.985,.966])
        color=self.rest_colors.copy()
        protected=smooth(.095,.195,color[:,0])
        alpha=blend*protected
        color+=(tone-color)*alpha[:,None]
        color*=1.-(.085*c["fold"]*g["crease"]+.095*g["root"])[:,None]*layer[:,None]
        # Keep near-cavity V4 illumination intact, extend micro detail to the cheeks.
        zone=layer*smooth(-23.,-12.,z)*smooth(8.,2.,z)
        color[self.teeth]*=.54
        return np.clip(color,.001,1.),lip,zone

    def glb(self,c,shape_only=False):
        doc,raw=parse(self.blob)
        neutral,jaw,smile=self.displacement(c)
        p=self.p
        new=p+neutral
        changed=self.active>0
        ids=self.attr
        streams={}
        def changed_rows(index,values,where=changed):
            out=channel(doc,raw,index).copy()
            out[where]=values[where]
            require(np.isfinite(out).all(),"Invalid vertex output")
            streams[index]=out
        changed_rows(ids["POSITION"],(new+self.origin)*.001,changed|self.teeth)
        oldn=self.read(ids["NORMAL"])
        newn=rotate(self.neutral_ns,self.geom(new),oldn)
        changed_rows(ids["NORMAL"],newn)
        for j,(target,extra) in enumerate(zip(self.prim["targets"],(jaw,smile,np.zeros_like(p)))):
            d=self.moves[j]
            if j<2:
                changed_rows(target["POSITION"],(d+extra)*.001)
                previous=self.geom(p+d)
                posed=self.geom(new+d+extra)
                ns=rotate(previous,posed,oldn+self.read(target["NORMAL"]))
                changed_rows(target["NORMAL"],ns-newn)
        if not shape_only:
            colors,lip,zone=self.appearance(c)
            changed_rows(ids["COLOR_0"],colors,changed|self.teeth)
            index,texture=optical(raw,doc,self.facial_uv,zone,lip,c["detail"])
            # Move the regenerated data to the end of the source stream,
            # then compact offsets along with the changed accessors.
            doc["bufferViews"][index].update(byteOffset=len(raw),byteLength=len(texture))
            raw=raw+texture
        doc["asset"]["copyright"]+=" "+CREDIT
        return repack(doc,raw,streams)
