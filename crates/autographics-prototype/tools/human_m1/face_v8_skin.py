"""V8 regional optical fields for the existing AGE dielectric skin BRDF."""
from io import BytesIO

import numpy as np
from PIL import Image
from scipy.ndimage import gaussian_filter
from scipy.spatial import cKDTree

from nose_portrait import png
from surface import smooth
from verify import require

ISLANDS={"globe":(.845,.045,.365),"enamel":(.895,.045,.57),"tongue":(.945,.045,.70),
         "detail":(.795,.045,.47)}


def material(m,doc,raw):
    block=doc["bufferViews"][doc["images"][0]["bufferView"]]
    addr=block["byteOffset"]
    prior=np.asarray(Image.open(BytesIO(raw[addr:addr+block["byteLength"]])))
    require(prior.shape==(1024,1024,4),"Expected AGE V7 scatter map")
    orm=prior.astype(float)/255.
    uv=m.facial_uv.copy()
    a,y,z=m.a,m.y,m.z
    chart=(uv[:,0]>.74)&(uv[:,0]<.936)&(uv[:,1]>.335)&(uv[:,1]<.69)&m.head
    # The nose and lip optics already have a measured V7 reference. Preserve
    # their inner surfaces. Continue across the forehead, temples and cheeks.
    zone=smooth(-61.,-27.,z)*smooth(85.,61.,a)*smooth(-65.,-48.,y)*smooth(147.,104.,y)
    zone*=1.-smooth(24.,18.,a)*smooth(-25.,-17.,y)*smooth(28.,17.,y)
    zone*=1.-smooth(30.,20.,a)*smooth(15.,10.,abs(y-m.seam))
    zone*=smooth(.08,.24,m.rest_colors[:,0])
    eye=np.exp(-((a-30.)/17.)**4-((y-29.)/10.)**2)
    cheek=np.exp(-((a-41.)/17.)**2-((y+6.)/24.)**2)
    oil=np.exp(-(a/32.)**2-((y-65.)/34.)**2)
    # Correlate gloss with the same physical patch used for diffusion.
    targets=np.stack([.99-.054*eye,.864-.106*oil-.033*cheek-.055*eye,
                      .14+.14*cheek+.10*eye,.73+.14*cheek-.35*eye],axis=1)
    xy=uv[chart]*1024.-.5
    low=np.floor(xy.min(0)).astype(int)-3
    high=np.ceil(xy.max(0)).astype(int)+4
    query=np.indices(tuple((high-low)[::-1]))[::-1].reshape(2,-1).T+low
    dist,ids=cKDTree(xy).query(query,k=5)
    w=np.exp(-.16*dist**2)
    data=np.column_stack([zone,zone[:,None]*targets])[chart]
    sample=np.einsum("ij,ijk->ik",w,data[ids])/np.maximum(.21,w.sum(1))[:,None]
    x0,y0=low
    x1,y1=high
    field=gaussian_filter(sample.reshape(y1-y0,x1-x0,5),(.85,.85,0.))
    region=orm[y0:y1,x0:x1]
    mask=field[:,:,:1]
    region[:]+=.93*(field[:,:,1:]-region*mask)
    # Modulate the roughness on a different wavelength from the pore normal.
    rng=np.random.default_rng(809 if m.actor=="f1" else 811)
    noise=rng.standard_normal(region.shape[:2])
    region[:,:,1]+=(.039*noise+.095*gaussian_filter(noise,1.40))*mask[:,:,0]
    # Isolate the previously overlapping globe, tooth and tongue UVs on
    # unused material tiles. Low globe roughness responds to moving lights.
    for name,(u,v,roughness) in ISLANDS.items():
        x,y=int(1024*u),int(1024*v)
        require(np.linalg.norm(m.facial_uv[m.head]-[u,v],axis=1).min()>.03,"UV island overlaps skin")
        orm[y-18:y+18,x-18:x+18]=[1.,roughness,0.,0.]
        if name!="detail":
            where=dict(globe=(m.moves[2]!=0).any(1),enamel=m.teeth,tongue=m.tongue)[name]
            uv[where]=[u,v]+.018*(uv[where]-.5)
    image=np.rint(255*orm.clip(0.,1.)).astype("u1")
    texture=png(image)
    block.update(byteOffset=len(raw),byteLength=len(texture))
    doc["images"][0]["name"]="v8_face_orm_thickness_scatter"
    return raw+texture,uv,dict(texels=int((image!=prior).any(2).sum()),
                              globe_roughness=.78*ISLANDS["globe"][2],original_scale=.78)
