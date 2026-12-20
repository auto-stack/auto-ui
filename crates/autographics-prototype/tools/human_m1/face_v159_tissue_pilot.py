"""Reproduce V15.9 rigid projection from the coefficient archives without a separate pilot dataset."""
from argparse import ArgumentParser
import numpy as np

from face_v6_model import surface_component
from face_v159_basis import Basis,compress
from face_v159_rigid import project
from face_v159_source import subjects
from face_v159_tissue_track import analyze
from face_v159_transfer import geometry,DEST
from face_v159 import ACTORS
from mv_measure import digest,read_json
from nose_v5_mesh import parse,channel,repack
from verify import require


def check(subject,k,raw_contacts=False):
    folder=DEST/subject/k/'joint'
    path=folder/(k+'.glb')
    info=read_json(folder/'model.json')
    archive=folder/'curves.npz'
    require(digest(path)==info['model'] and digest(archive)==info['curves'],'Changed clip')
    p,f,m=geometry(k,'joint')
    doc,buf=parse(path.read_bytes())
    targets=doc['meshes'][0]['primitives'][0]['targets'][13:]
    with np.load(archive,allow_pickle=False) as saved:
        curve,field,_=compress(saved['coefficients'])
        require(np.array_equal(curve,saved['local']),'Compression changed')
        design=Basis(p,surface_component(p,f,520)[0]).design(p)
        raw=np.stack([design@row for row in field])
        del design
        modes,stats=project(k,p,f,m,saved['native'],curve,raw)
    require(stats==info['stats']['rigid'] and len(targets)==len(modes),'Changed rigid envelope')
    for t,delta in zip(targets,modes):
        require(np.array_equal(channel(doc,buf,t['POSITION']),(delta*.001).astype('<f4')),
                'Projected shape changed')
    print(subject,k,'verified',len(targets),'targets',stats,flush=True)
    if raw_contacts:
        # Only the contact code reads this in-memory position ablation. Normal
        # channels still belong to the projected render and are never written.
        patch={t['POSITION']:(v*.001).astype('<f4') for v,t in zip(raw,targets)}
        result=analyze(repack(doc,buf,patch),k)
        print(subject,k,'unconstrained',result['passed'],result['inserts'],
              result['oral']['peak_counts'],result['orbital']['peak_counts'],flush=True)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--raw-contacts',action='store_true')
    args=cli.parse_args()
    for subject in subjects():
        for k in ACTORS:
            check(subject,k,args.raw_contacts)
