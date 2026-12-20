"""Synthetic CPU regressions for V12 scalp guides, topology and animation."""
import json
import unittest
from unittest.mock import patch

import numpy as np

from face_v10_hair import TILE
from face_v12_hair import SPEC,Scalp,bake,groom,unit
from nose_portrait import encode
from nose_v5_mesh import parse,channel
from nose_views import CENTRES


class V12HairTests(unittest.TestCase):
    def setUp(self):
        self.params=json.loads(SPEC.read_text(encoding='utf8'))
        base=unit(np.random.default_rng(90).normal(size=(920,3)))*[75.,101.,92.]
        self.heads={'f1':base+[0.,52.,-87.],'m1':base+[0.,52.,-100.]}

    def test_tiers(self):
        for k,p in self.heads.items():
            with self.subTest(actor=k):
                sizes=[]
                for tier in ('full','medium'):
                    h=groom(p,k,self.params[k],tier)
                    q,f,n,c,uv=h.finish()
                    self.assertEqual(len(f),sum(h.counts.values()))
                    np.testing.assert_array_equal(np.unique(f),np.arange(len(q)))
                    self.assertTrue(np.isfinite(q).all() and np.isfinite(c).all() and c.min()>0.)
                    np.testing.assert_allclose(np.linalg.norm(n,axis=1),1.)
                    cross=np.cross(q[f[:,1]]-q[f[:,0]],q[f[:,2]]-q[f[:,0]])
                    self.assertGreater(np.linalg.norm(cross,axis=1).min(),2.e-5)
                    self.assertTrue((uv*2048.>TILE[:2]).all() and (uv*2048.<TILE[2:]).all())
                    self.assertEqual('knot' in h.counts and 'coil' in h.counts,k=='f1')
                    self.assertTrue({'parting','comb_locks','temple_locks','roots',
                                     'forelock','flyaway','wisps','sideburn'}<=h.counts.keys())
                    sizes.append(len(f))
                self.assertLess(sizes[1],.31*sizes[0])
                for a,b in zip(h.finish(),groom(p,k,self.params[k],'medium').finish()):
                    np.testing.assert_array_equal(a,b)

    def test_hairline(self):
        for k,p in self.heads.items():
            a=np.linspace(-np.pi,np.pi,400)
            cfg=self.params[k]
            base=Scalp(p,k,cfg).hairline(a)
            high=Scalp(p,k,dict(cfg,hairline_mm=cfg['hairline_mm']+1.)).hairline(a)
            self.assertAlmostEqual(base[0],base[-1],places=8)
            np.testing.assert_allclose(base-high,.011)

    def test_arbitrary_targets(self):
        # The synthetic input deliberately omits textures. Actual atlas sharing
        # and bit-exact image recovery are exercised by face_v12_runtime.
        p=self.heads['m1']
        data=bytearray()
        attrs={}
        prim=dict(attributes=attrs)
        doc=dict(asset=dict(copyright='Synthetic'),meshes=[dict(primitives=[prim])],
                 nodes=[dict(name='m1')],buffers=[{}],accessors=[],bufferViews=[])
        def add(stream,dtype='<f4'):
            values=np.asarray(stream,dtype=dtype)
            i=len(doc['bufferViews'])
            doc['bufferViews'].append(dict(byteOffset=len(data),byteLength=values.nbytes))
            data.extend(values.tobytes())
            doc['accessors'].append(dict(bufferView=i,count=len(values),
                                         componentType={'<f4':5126,'<u4':5125,'u1':5121}[dtype]))
            return i
        attrs['POSITION']=add(p*.001+CENTRES['m1'])
        attrs['NORMAL']=add(unit(p))
        attrs['TEXCOORD_0']=add(np.zeros((len(p),2)))
        attrs['COLOR_0']=add(np.ones_like(p))
        attrs['JOINTS_0']=add(np.tile([0,1,0,0],(len(p),1)),'u1')
        attrs['WEIGHTS_0']=add(np.tile([0.,1.,0.,0.],(len(p),1)))
        prim['indices']=add([0,1,2],'<u4')
        for count in (0,17):
            prim['targets']=[dict(POSITION=add(p*(1+i)*1.e-6)) for i in range(count)]
            frozen=bytes(data)
            raw=encode(doc,frozen)
            with patch('face_v12_hair.tile',side_effect=lambda d,b,u,f:b):
                blob,stats=bake(raw,'m1',level='medium')
            dest,buf=parse(blob)
            for index in range(len(doc['accessors'])):
                x=channel(doc,frozen,index)
                y=channel(dest,buf,index)
                np.testing.assert_array_equal(x,y[:len(x)])
                if index>prim['indices']:
                    self.assertEqual(len(y)-len(x),stats['vertices'])
                    self.assertFalse(y[len(x):].any())
            indices=channel(dest,buf,prim['indices'])[3:]
            self.assertEqual(int(indices.min()),len(p))
            self.assertEqual(int(indices.max()),len(p)+stats['vertices']-1)
        with self.assertRaises(ValueError):
            bake(raw,'m1',level='unknown')


if __name__=='__main__':
    unittest.main()
