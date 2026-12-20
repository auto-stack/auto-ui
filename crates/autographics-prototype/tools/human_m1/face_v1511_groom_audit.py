"""Pixel-level independence of V15.11 skin and fibre edits across four actual GLBs."""
from argparse import ArgumentParser
from hashlib import sha256

import numpy as np
from face_v10 import save
from face_v11_skin import read_texture,X0,Y0,W,H
from face_v153_stability import tile_changes
from face_v153 import validate_prefix
from face_v158 import verify_geometry
from face_v154_eye import BOX
from face_v1511 import ROOT,ACTORS,load,folder
from mv_measure import read_json
from nose_v5_mesh import parse,channel
from verify import require


def skin_changes(old,new,i):
    if i==0:
        l,t,r,b=BOX
        new=new.copy()
        new[t:b,l:r]=old[t:b,l:r]
    mask=(old!=new).any(axis=2)
    count=int(mask.sum())
    if i==1:
        require(count==0,'Relief atlas changed')
        return count
    scale=2 if i==0 else 1
    mask[Y0//scale:(Y0+H)//scale,X0//scale:(X0+W)//scale]=False
    require(not mask.any(),'Skin edit crossed the face chart')
    fixed=[0,2,3] if i==0 else [3]
    require(np.array_equal(old[...,fixed],new[...,fixed]),'Unexpected channel change')
    # The packed inner lip seam rectangle must survive, even inside the chart.
    r=2//scale
    require(np.array_equal(old[493*r:566*r,913*r:954*r],new[493*r:566*r,913*r:954*r]),
            'Lip contact rectangle changed')
    return count


def audit(k):
    names=('neutral','bare','fiber','styled')
    blobs=[load(k,n) for n in names]
    neutral,bare,fiber,styled=blobs
    verify_geometry(neutral,bare)
    verify_geometry(fiber,styled)
    validate_prefix(neutral,fiber)
    validate_prefix(bare,styled)
    rows=[parse(b) for b in blobs]
    v=rows[0][0]['meshes'][0]['primitives'][0]['attributes']['POSITION']
    head=rows[0][0]['accessors'][v]['count']
    def attr(row,n):
        a=row[0]['meshes'][0]['primitives'][0]['attributes']
        return channel(*row,a[n])[head:]
    normals=attr(rows[3],'NORMAL')
    require(np.allclose(np.linalg.norm(normals,axis=1),1.,atol=1.e-5),'Bad hair normal')
    require(np.array_equal(attr(rows[2],'COLOR_0'),attr(rows[3],'COLOR_0')),'Hair dye depends on skin')
    original=parse(load(k,'prior'))
    prim=rows[3][0]['meshes'][0]['primitives'][0]
    # The groom reuses V15.10 indices and zero motion targets byte for byte.
    for n in ('POSITION','JOINTS_0','WEIGHTS_0','TEXCOORD_0'):
        require(np.array_equal(attr(original,n),attr(rows[3],n)),'Changed hair stream '+n)
    require(np.array_equal(channel(*original,prim['indices']),channel(*rows[3],prim['indices'])),
            'Hair connectivity changed')
    for target in prim['targets']:
        for index in target.values():
            require(not channel(*rows[3],index)[head:].any(),'Animated hair offset')
    skin=[]
    hair=[]
    for i in (0,1,2):
        base,face,groom,full=[read_texture(*row,i) for row in rows]
        if i==0:
            l,t,r,b=BOX
            lenses=int((face[t:b,l:r]!=base[t:b,l:r]).any(2).sum())
        skin.append(skin_changes(base,face,i))
        hair.append(tile_changes(base,groom,i))
        require(tile_changes(face,full,i)==hair[-1] and
                np.array_equal(face.astype(np.int16)-base,full.astype(np.int16)-groom),
                'Non-independent skin and groom edits')
    stats=read_json(folder(k,'bare')/'model.json')['stats']
    require(skin==[stats['film'],0,stats['albedo']],'Inconsistent skin controls')
    require(lenses==stats['lenses'],'Inconsistent cornea tile')
    eye_attr=prim['attributes']
    mask=(abs(channel(*rows[3],eye_attr['TEXCOORD_0'])-[.04,.045])<.031).all(1)
    colors=channel(*rows[3],eye_attr['COLOR_0'])[mask]
    oldcolors=channel(*original,eye_attr['COLOR_0'])[mask]
    require(np.array_equal(colors[:,[0,2]],oldcolors[:,[0,2]]) and
            np.allclose(1.75+.82*colors[:,1],stats['controls']['pupil']),'Pupil proxy changed')
    return dict(cornea_changed=lenses,pupil_mm=stats['controls']['pupil'],
                models={n:sha256(b).hexdigest() for n,b in zip(names,blobs)},
                skin_changed=skin,hair_changed=hair,hair_vertices=len(normals),
                independent=True)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    data=dict(version='15.11',order=['orm','relief','albedo'],
              actors={k:audit(k) for k in ACTORS})
    save(ROOT/'stability/materials.json',data,args.write)
    print('Skin and groom isolation verified',*ACTORS)
