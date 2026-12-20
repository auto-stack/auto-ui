"""Check each control separately against the exact baked surface and the frozen portraits."""
from argparse import ArgumentParser
import numpy as np
from bake import WORK
from face_v8_calibration import raster
from face_v10 import save
from face_v12_eye import CHART
from face_v12_projection import mesh,ROWS
from face_v13_finish import valley
from face_v13_shape import register
from face_v14 import ACTORS,inputs
from face_v14_shape import SPEC,fields,move,NAMES,LIMIT
from mv_measure import read_json,digest
from nose_v5_mesh import parse,channel
from verify import require


def rays(p,f):
    rel=p-p[ROWS['tip']]
    return raster(rel,f,70)[6:135:2,5:136:2,2]


def measure(work,k):
    root=work/'face-v14-lab/actors'/k
    before=inputs(work,k)
    recipe=read_json(root/'build.json')
    info=recipe['shape']
    require(info['config']==digest(SPEC),'Shape specification drift')
    def source(mode):
        path=root/mode/(k+'.glb')
        require(digest(path)==recipe['assets'][mode]['sha256'],'Changed control '+mode)
        return path.read_bytes()
    old=source('old')
    start=old if k=='f1' else (before.parents[1]/'equal/bare/m1.glb').read_bytes()
    p,f=mesh(start,k)
    controls=fields(p-p[ROWS['tip']])
    blob=source('shape')
    end,tri=mesh(blob,k)
    require(np.array_equal(tri,f),'Changed topology')
    doc,buf=parse(blob)
    a=doc['meshes'][0]['primitives'][0]['attributes']
    uv=channel(doc,buf,a['TEXCOORD_0'])
    eyes=(abs(uv-CHART)<.031).all(1)
    c=np.array([info['controls_mm'][n] for n in NAMES])
    block=info['params']['block_mm']
    offset=np.zeros_like(p)
    offset[:,2]=register(p-p[ROWS['tip']],dict(lower_z=block,upper_z=block))
    response={}
    for i,name in enumerate(NAMES):
        single=move(controls,np.eye(len(c))[i]*c[i])
        # Perturb each control by half of its positive admissible amplitude.
        # This exercises off-axis isolation even for a tiny fitted coefficient.
        unit=move(controls,np.eye(len(c))[i]*LIMIT[i]*.5)
        require(np.ptp(unit[eyes],axis=0).max()<1.e-8,'Deformed globe shell')
        if name!='socket':
            require(not unit[eyes].any(),'Eye-control leakage')
        if name!='tip':
            require(not unit[ROWS['tip']].any(),'Tip-control leakage')
        offset+=single
        response[name]=dict(coeff_mm=float(c[i]),limit_mm=float(LIMIT[i]),
            max_mm=float(np.linalg.norm(single,axis=1).max()),rows=int((np.linalg.norm(single,axis=1)>.01).sum()),
            anchors={n:np.round(single[idx],6).tolist() for n,idx in ROWS.items()})
    error=float(np.linalg.norm(end-p-offset,axis=1).max())
    require(error<.0002,'Transfer inconsistent with control stack')
    prior,_=mesh(old,k)
    final,_=mesh(source('bare'),k)
    delta=rays(final,f)-rays(prior,f)
    valid=np.isfinite(delta)
    require(valid.mean()>.85,'Missing visible samples')
    # Store one depth difference per ray in micrometres. Missing values
    # are transparent in the viewer. Never encode a scanned subject.
    diff=np.where(valid,np.rint(1000.*np.nan_to_num(delta)),-32768).astype(int)
    require(np.max(abs(diff[valid]))<32768,'Unexpected depth')
    images=read_json(root/'renders.json')['cases']
    dips={}
    for key in ('old','shape','geometry','eyes','bare','styled13','styled'):
        path=root/key/'frames/front.png'
        require(images[key]['png']['front']==digest(path),'Unverified light response')
        dips[key]=valley(path)
    return dict(build=digest(root/'build.json'),response=response,closure_mm=error,
                coverage=float(valid.mean()),depth_um=diff.tolist(),valley=dips,
                unit='tip-relative orthographic depth delta, 2 mm grid, x=-65..65 y=-64..64')


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    results={k:measure(WORK,k) for k in ACTORS}
    save(WORK/'face-v14-lab/regions.json',results,args.write)
    for k,d in results.items():
        print(k,d['closure_mm'],d['coverage'],{n:round(z['dip'],3) for n,z in d['valley'].items()})
