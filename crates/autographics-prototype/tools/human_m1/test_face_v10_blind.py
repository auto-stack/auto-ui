"""Small deterministic V10 fixtures. No network or downloaded geometry needed."""
from pathlib import Path
import json
import unittest
import numpy as np

from face_v10_blind import basis,charts,predict,DRIVERS
from face_v10_blind_data import protocol,GROUPS
from face_v10_blind_eval import score_depth
from face_v10_blind_explore import extend,kernel


class BlindTests(unittest.TestCase):
    def test_manifest_disjoint(self):
        spec=protocol()
        confirmation=json.loads(Path(__file__).with_name('face_v10_blind_confirm.at').read_text(encoding='utf8'))
        previous=set(GROUPS['train']+GROUPS['test'])|{f'ast{i:03d}' for i in range(1,5)}
        self.assertTrue(set(spec['train'])<=set(GROUPS['train']))
        self.assertEqual(len(previous|set(spec['blind'])|set(confirmation['test'])),66)
        self.assertEqual(len(spec['train']),12)
        self.assertEqual(len(set(spec['blind'])),8)
        self.assertEqual(len(set(confirmation['test'])),6)

    def test_fixed_regions(self):
        x,y=np.meshgrid(np.arange(-56.,57.),np.arange(-76.,70.))
        q=np.c_[x.ravel(),y.ravel(),np.zeros(x.size)]
        indices={k:5000+i*20 for i,k in enumerate(DRIVERS)}
        stable=q[:,1]>36.
        guides,masks=charts(q,stable,indices,3.)
        self.assertFalse(masks['all'][stable].any())
        for i in guides:
            self.assertFalse(masks['all'][np.linalg.norm(q-q[i],axis=1)<=3.].any())

    def test_sparse_input_contract(self):
        rng=np.random.default_rng(102)
        y=rng.normal(size=(12,41,3))
        mu,pcs,e=basis(y,np.ones(41),5)
        self.assertEqual(pcs.shape,(5,41,3))
        self.assertTrue(0.<e<=1.)
        guides=np.arange(13)
        zero=predict(mu,pcs,guides,mu[guides],.5)
        np.testing.assert_allclose(zero,mu)
        for invalid in (y[0],np.full((13,3),np.nan)):
            with self.assertRaises(ValueError):
                predict(mu,pcs,guides,invalid,.5)

    def test_kernel_uses_guides_only(self):
        rng=np.random.default_rng(22)
        q=rng.normal(size=(83,3))
        guides=np.arange(13)
        w=kernel(q,guides,2.,.03)
        truth=rng.normal(size=(5,83,3))
        prior=rng.normal(size=truth.shape)
        result=extend(truth[:,guides],guides,w,prior)
        truth[:,13:]=np.nan
        self.assertTrue(np.isfinite(result).all())
        np.testing.assert_allclose(extend(truth[:,guides],guides,w,prior),result)
        np.testing.assert_allclose(extend(prior[:,guides],guides,w,prior),prior)

    def test_points_cannot_disappear_from_denominator(self):
        x,y=np.meshgrid(np.arange(-100.,101.),np.arange(-100.,101.))
        scan=np.dstack([x,y,np.zeros_like(x)])
        shifted=scan.copy()
        shifted[:,:,2]=1.
        shifted[102,102,2]=np.nan
        result=score_depth(scan,shifted,scan,np.ones(x.shape,bool))
        row=result['all']
        self.assertEqual(row['requested'],row['shared']+1)
        self.assertLess(row['coverage'],1.)
        self.assertEqual(row['before'],1.)
        self.assertEqual(row['after'],0.)


if __name__=='__main__':
    unittest.main()
