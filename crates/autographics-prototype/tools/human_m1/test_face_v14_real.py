"""Synthetic quality, PLY safety and paired-metric checks without downloading study data."""
import unittest
import numpy as np
from face_v14_real_eval import (ACTORS, VERSIONS, PAIRS, plan, paired, header, audit, old)


class NewPanel(unittest.TestCase):
    def test_independent(self):
        choices=plan()['test']
        self.assertEqual(len(set(choices)),16)
        self.assertFalse(set(choices)&{1,2,3,4,5,88,96})

    def test_header(self):
        sample=b'ply\nformat ascii 1.0\nelement vertex 43210\nproperty float x\nproperty float y\nproperty float z\nelement face 76543\nproperty list uchar uint vertex_indices\nend_header\n123'
        self.assertEqual(header(sample),(43210,76543,b'123'))
        for bad in (b'',sample.replace(b'x\n',b'y\n'),sample.replace(b'43210',b'400'),
                    sample.replace(b'ascii',b'binary'), sample[:-7]):
            with self.assertRaises(ValueError):
                header(bad)

    def test_axes(self):
        with self.assertRaises(ValueError):
            audit(np.zeros((10,3)),np.zeros((10,3),dtype=int),np.array([0.,0.,.105]))

    def test_pair_individual_first(self):
        cfg=dict(seed=14,draws=80,pitch_sensitivity_deg=[],supports={})
        data=dict(subjects=['a','b','c'],measures={})
        for labels in PAIRS.values():
            for i,label in enumerate(labels):
                item={}
                for a in ACTORS:
                    for v in VERSIONS:
                        values={'v12':[1,1,1],'v13':[2,2,2],
                                'v14':[[1,1,5],[1,2,1]][i]}
                        item[v+'/'+a]=dict(per_subject=values[v])
                data['measures'][label]=dict(items=item,real_pair_mae=1.)
        y=paired(cfg,data)['metrics']['yaw']['actors']['m1']['0']
        np.testing.assert_allclose(y['per_subject'],[-1.,-.5,1.])
        self.assertEqual(y['improved'],2)
        self.assertEqual(y['worsened'],1)
        self.assertAlmostEqual(y['v14_minus_v13'],-1./6)

    def test_missing_ray(self):
        real=np.array([[1.,np.nan,2.],[3.,4.,5.]])
        test=np.array([[2.,3.,3.]])
        summary,rows,_=old.compare(real,test)
        self.assertEqual(summary['common'],2)
        self.assertAlmostEqual(rows[0]['mae'],1.25)

    def test_constant_plane(self):
        p=np.array([[-10.,-10.,-5.],[10.,-10.,-5.],[-10.,10.,-5.],[10.,10.,-5.]])
        f=np.array([[0,1,2],[2,1,3]])
        d=old.support(p,f,[-2.,2.],-48.,np.array([[1.,0.],[0.,1.]]))
        np.testing.assert_allclose(d,np.array([[10.,10.],[-5.,-5.]]))


if __name__=='__main__':
    unittest.main()
