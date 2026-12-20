"""Bake the three pinned CC0 MakeHuman data files to an AGE quad cage.
No MakeHuman code or runtime is required. Requires Python, numpy and scipy.
Usage: python age-hm08-bake.py <folder-with-inputs> <new-output.hmq>
"""
from pathlib import Path
from collections import Counter
from hashlib import sha1, sha256
import json, sys, struct
import numpy as np
from scipy.sparse import coo_matrix, diags
from scipy.sparse.linalg import spsolve

root, out = map(Path, sys.argv[1:])
sources = {"base.obj":"d26635e9326e3cca30778fd7b9c00062b03cce09",
           "default.mhskel":"b02cbecae00143856410d7561adf006d83bf9b3e",
           "default_weights.mhw":"66185806afacf87749be8e5cf6dbf66496b2a6b0"}
for path, expected in sources.items():
    data=(root/path).read_bytes()
    ident=sha1(b"blob "+str(len(data)).encode()+b"\0"+data).hexdigest()
    if ident!=expected: raise ValueError("Unexpected git blob for "+path)
sk=json.loads((root/'default.mhskel').read_bytes())
wt=json.loads((root/'default_weights.mhw').read_bytes())
assert sk['license']==wt['license']=='CC0'
vertices=[]; uvs=[]; faces=[]; indices=[]; group=None
for line in (root/'base.obj').read_text(encoding='utf8').splitlines():
    cols=line.split()
    if not cols: continue
    tag=cols[0]
    if tag=='v': vertices.append(list(map(float,cols[1:4])))
    if tag=='vt': uvs.append(list(map(float,cols[1:3])))
    if tag=='g': group=cols[1]
    if tag=='f' and group=='body':
        pairs=[list(map(int,x.split('/')[:2])) for x in cols[1:]]
        assert len(pairs)==4
        faces.append([v-1 for v,t in pairs])
        indices.append([t-1 for v,t in pairs])
n=13380
assert len(faces)==13378 and set(np.ravel(faces))==set(range(n))
uv_ids, tex=np.unique(indices,return_inverse=True)
tex=tex.reshape((-1,4))
uv=np.array(uvs)[uv_ids]
assert uv.min()>=-0.0001 and uv.max()<=1.0001
verts=np.array(vertices)
p=verts[:n]
F=np.asarray(faces)
edges=Counter(tuple(sorted((a,b))) for face in faces for a,b in zip(face,face[1:]+face[:1]))
assert all(count==2 for count in edges.values())
def joint(name, key='head'):
    return verts[sk['joints'][sk['bones'][name][key]]].mean(0)
def unit(v):
    return v/np.linalg.norm(v)
def axes(x,z):
    x=unit(x); y=unit(np.cross(z,x))
    return np.array([x,y,np.cross(x,y)])
def align(a,b,z=(0,0,1)):
    return axes(np.asarray(b),z).T@axes(np.asarray(a),z)
def mask(a,b,x):
    t=np.clip((x-a)/(b-a),0,1)
    return t*t*(3-2*t)
def apply(points, R, src, dest):
    return (points-src)@R.T+dest
# AGE humanoid rest frame in metres, X left, Y up, Z forward.
names=['pelvis','spine','chest','neck','head']
for side in ('left','right'):
    names += [side+'_'+s for s in ('clavicle','upper_arm','forearm','elbow_support',
        'forearm_twist','hand','thigh','shin','knee_support','foot','toe')]
names += ['jaw','left_eye','right_eye']
for side in ('left','right'):
    for d in ('index','middle','ring','little','thumb'):
        labels=('metacarpal','proximal','distal','tip') if d=='thumb' else ('proximal','intermediate','distal','tip')
        names += [side+'_'+d+'_'+k for k in labels]
# HMQ1 stores joint indices, so changing this order would silently reassign
# existing weights. Keep this digest in sync with asset3d_hm08_order.rs.
order_sha256=sha256('\n'.join(names).encode('ascii')).hexdigest()
if order_sha256!='7d389db9d6b53337d5b6b13d22b6dc460f98c8b6e33b015f1127697144959f71':
    raise ValueError("HMQ1 requires the original AGE 70-joint order")
# Segment frames are independent of mesh indices. The hand basis uses the
# across-palm direction to preserve the index and thumb on the anterior side.
shoulder=joint('upperarm01.L')
elbow=joint('lowerarm01.L')
wrist=joint('wrist.L')
knuckles=np.array([joint('finger%d-1.L'%i) for i in range(1,6)])
arm=axes(elbow-shoulder,[0,0,1])*[1,1,1]
palm=axes(knuckles[1:].mean(0)-wrist,knuckles[1]-knuckles[4])
fore=axes(wrist-elbow,palm[2])
def seg(a,b,d0,d1,R):
    # Maintain transverse limb volume independently of the target bone length.
    return a,np.array(d0),np.diag([np.linalg.norm(np.subtract(d1,d0))/np.linalg.norm(b-a),.102,.102])@R
ua=seg(shoulder,elbow,[.19,1.456,0],[.477,1.456,0],arm)
fa=seg(elbow,wrist,[.477,1.456,0],[.737,1.456,0],fore)
hand=(wrist,np.array([.737,1.456,0]),np.diag([.104,.102,.108])@palm)
hip=joint('upperleg01.L'); knee=joint('lowerleg01.L'); ankle=joint('foot.L')
def leg(a,b,d0,d1):
    dest=np.subtract(d1,d0)
    return a,np.array(d0),align(b-a,dest)*(np.linalg.norm(dest)/np.linalg.norm(b-a))
upper=leg(hip,knee,[.093,.919,0],[.093,.505,.028])
lower=leg(knee,ankle,[.093,.505,.028],[.093,.09,-.022])
foot=(ankle,np.array([.093,.09,-.022]),np.diag([.096,.116,.103]))

# Match complete source bone names, including the side and segment. The
# orbital and upper facial surfaces stay attached to the head. AGE builds
# its own rotating eyeballs separately.
mapping={}
def bind(target, transform, *bones):
    index=names.index(target)
    for bone in bones:
        if bone not in sk['bones'] or bone in mapping:
            raise ValueError("Invalid or duplicate source bone: "+bone)
        mapping[bone]=(index,transform)

bind('head', None, 'head', 'oris05')
bind('jaw', None, 'jaw', 'oris01')
bind('neck', None, 'neck01', 'neck02', 'neck03')
bind('chest', None, 'spine01', 'spine02')
bind('spine', None, 'spine03', 'spine04')
bind('pelvis', None, 'spine05')
for suffix, side in [('.L','left_'),('.R','right_')]:
    def bilateral(target, transform, *bones):
        bind(target,transform,*(k+suffix for k in bones))
    bilateral('head', None, 'eye', 'levator05', 'levator06', 'oculi01',
              'orbicularis03', 'orbicularis04', 'oris03', 'risorius03')
    bilateral('jaw', None, 'oris07')
    bilateral('chest', None, 'breast')
    bilateral('pelvis', None, 'pelvis')
    bilateral(side+'clavicle', None, 'clavicle', 'shoulder01')
    bilateral(side+'upper_arm', ua, 'upperarm01', 'upperarm02')
    bilateral(side+'forearm', fa, 'lowerarm01')
    bilateral(side+'forearm_twist', fa, 'lowerarm02')
    bilateral(side+'hand', hand, 'wrist', 'metacarpal1', 'metacarpal2', 'metacarpal3', 'metacarpal4')
    bilateral(side+'thigh', upper, 'upperleg01', 'upperleg02')
    bilateral(side+'shin', lower, 'lowerleg01', 'lowerleg02')
    bilateral(side+'foot', foot, 'foot')
    bilateral(side+'toe', foot, *(f'toe{d}-{j}' for d in range(1,6)
                                  for j in range(1,3 if d==1 else 4)))
    for d, digit in enumerate(('thumb','index','middle','ring','little'),1):
        parts=('metacarpal','proximal','distal') if d==1 else ('proximal','intermediate','distal')
        for j, part in enumerate(parts,1):
            bilateral(side+digit+'_'+part,hand,f'finger{d}-{j}')

# These groups have no rows on the exported body. A future input with a
# body weight here must have an explicit mapping before it can be baked.
helpers={'root','special04','special05.L','special05.R',
         'tongue00','tongue01','tongue02','tongue03','tongue04',
         'tongue05.L','tongue05.R','tongue06.L','tongue06.R','tongue07.L','tongue07.R'}
unknown=set(wt['weights'])-mapping.keys()-helpers
if unknown:
    raise ValueError("Unmapped source weight groups: "+', '.join(sorted(unknown)))

def torso(q):
    x,y,z=q.T
    yc=np.interp(y,[-8.2,.4862,.7268,1.8666,2.7966,4.3285,5.2458,5.89,6.19,6.59,7.284,8.4913],
        [0.,.919,.936,1.073,1.18,1.342,1.456,1.513,1.549,1.599,1.672,1.793])
    neck=mask(5.6,6.5,y)
    center=np.interp(y,[.5,2.,4.,5.24,5.89,6.42,7.284,8.5],[.12,.15,.19,.145,.18,.69,.73,.73])
    width=.093+.018*mask(.7,5.25,y)-.011*neck
    return np.stack((x*width,yc,(z-center)*.103),1)
rest=torso(p)
weights=np.zeros((n,len(names)))
desired=np.zeros_like(p)
total=np.zeros(n)
rotations=np.zeros((n,3,3))
base=np.diag([.102,.105,.103])
for bone, values in wt['weights'].items():
    if not values: continue
    pairs=np.asarray(values)
    idx=pairs[:,0].astype(int)
    keep=idx<n
    if not keep.any(): continue
    if bone in helpers:
        raise ValueError("Helper unexpectedly influences the body: "+bone)
    w=pairs[keep,1]; idx=idx[keep]
    mirror=np.diag([-1.,1.,1.]) if bone.endswith('.R') else np.eye(3)
    target,tr=mapping[bone]
    if tr is not None:
        a,b,R=tr; R=mirror@R@mirror
        q=apply(p[idx],R,mirror@a,mirror@b)
    else: q=rest[idx];R=base
    desired[idx]+=q*w[:,None]
    rotations[idx]+=R*w[:,None,None]
    weights[idx,target]+=w
    total[idx]+=w
assert total.min()>0.95 and total.max()<1.07
desired/=total[:,None];rotations/=total[:,None,None];weights/=total[:,None]
# Screened differential reconstruction mitigates skin collapse at shoulders
# and wrists. Keep the fine facial loops and the toe contact plane pinned.
a,b=np.array(list(edges)).T
B=coo_matrix((np.tile([1.,-1.],len(a)),(np.arange(len(a)).repeat(2),np.stack([a,b],1).ravel())),shape=(len(a),n)).tocsr()
gradient=np.einsum('ijk,ik->ij',.5*(rotations[a]+rotations[b]),p[a]-p[b])
pin=.36+1000*mask(5.3,5.82,p[:,1])+5*mask(-6.8,-7.5,p[:,1])
rest=spsolve((B.T@B+diags(pin)).tocsc(),B.T@gradient+pin[:,None]*desired)
rest[:,1]-=min(0.,rest[:,1].min())*mask(.22,.05,rest[:,1])
# Store rest joint centers of the source fingers, matching the actual palm.
digits=[]
for num in [2,3,4,5,1]:
    for i in range(4):
        q=joint('finger%d-%d.L'%(num,min(i+1,3)),'tail' if i==3 else 'head')
        digits.append(apply(q,hand[2],hand[0],hand[1]))
keys=np.argsort(-weights,axis=1,kind='stable')[:,:4]
w=np.take_along_axis(weights,keys,axis=1)
w/=w.sum(1)[:,None]
encoded=np.rint(w*65535).astype(np.int32)
encoded[:,0]+=65535-encoded.sum(1)
assert encoded.min()>=0
# Store face-varying UV indices separately from welded control vertices.
# AGE derives smooth normals from the fitted cage before splitting UV seams.
buf=bytearray(struct.pack('<4sIII',b'HMQ1',n,len(faces),len(uv)))
buf+=np.asarray(digits,dtype='<f4').tobytes()
buf+=np.asarray(rest,dtype='<f4').tobytes()
buf+=keys.astype('u1').tobytes()+encoded.astype('<u2').tobytes()
buf+=np.rint(uv.clip(0,1)*65535).astype('<u2').tobytes()
buf+=F.astype('<u2').tobytes()+tex.astype('<u2').tobytes()
with out.open('xb') as f: f.write(buf)
print(json.dumps(dict(vertices=n,faces=len(F),edges=len(edges),uv=len(uv),bytes=len(buf),sha256=sha256(buf).hexdigest(),min=rest.min(0).tolist(),max=rest.max(0).tolist(),digits=np.round(digits,4).tolist())))
