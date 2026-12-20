"""Synthetic regression checks for the V3 sample-space basis and ray diagnostics."""
import unittest

import numpy as np

from nose_basis import fit_pca, leave_one_out
from nose_shape3 import Nasal, RANGES, paths


class BasisTests(unittest.TestCase):
    def setUp(self):
        # Three known variances on this fixture alone, in a larger chart.
        self.center = np.array([7.,2.,-1.,0.,3.])
        d = np.diag([3.,1.,.4])
        self.x = self.center + np.pad(np.r_[d,-d],((0,0),(0,2)))

    def test_rank_retention_and_one_standard_deviation_modes(self):
        pristine = self.x.copy()
        center,modes,report = fit_pca(self.x)
        np.testing.assert_array_equal(self.x,pristine)
        np.testing.assert_allclose(center,self.center)
        self.assertEqual((report["rank"],report["kept"]),(3,2))
        np.testing.assert_allclose(report["variance_fractions"],np.array([9.,1.])/10.16)
        self.assertAlmostEqual(report["retained"],10./10.16)
        # A unit coordinate encodes one sample standard deviation.
        np.testing.assert_allclose(modes@modes.T,np.diag([18./5.,2./5.]),atol=1.e-12)
        expected = np.zeros((2,5))
        expected[0,0],expected[1,1] = np.sqrt([18./5.,2./5.])
        np.testing.assert_allclose(modes,expected,atol=1.e-12)
        np.testing.assert_allclose(fit_pca(self.x[::-1])[1],modes,atol=1.e-12)

    def test_rank_one_reconstruction_and_explicit_cap(self):
        _,modes,report = fit_pca(self.x,maximum=1)
        self.assertEqual(modes.shape,(1,5))
        self.assertAlmostEqual(report["retained"],9./10.16)
        data = self.center + np.arange(-3.,4.)[:,None]*np.array([1.,-4.,.3,0.,1.])
        mu,w,stats = fit_pca(data)
        self.assertEqual(stats["rank"],1)
        self.assertEqual(stats["kept"],1)
        coeff = ((data-mu)@w.T)/np.sum(w*w,axis=1)
        np.testing.assert_allclose(mu+coeff@w,data,atol=1.e-12)
        self.assertAlmostEqual(np.std(coeff,ddof=1),1.)

    def test_bad_training_sets(self):
        for data in (np.eye(2),np.ones((4,3)),np.ones(4),np.ones((3,1,1)),
                     [[0.],[1.],[np.inf]],[[0.],[np.nan],[1.]]):
            with self.subTest(shape=np.shape(data)), self.assertRaises(ValueError):
                fit_pca(data)
        for data in (np.empty((0,4)),np.eye(3),np.ones(5),np.full((5,2),np.nan)):
            with self.subTest(shape=np.shape(data)),self.assertRaises(ValueError):
                leave_one_out(data)

    def test_invalid_mode_count(self):
        for limit in (0,-1,False,True,2.3,None,np.inf):
            with self.subTest(limit=limit),self.assertRaises(ValueError):
                fit_pca(self.x,maximum=limit)

    def test_leave_one_out_excludes_sample_and_clips(self):
        x = np.array([[0.],[1.],[2.],[3.],[10.]])
        observed = np.asarray(leave_one_out(x))
        self.assertEqual(observed.shape,(5,2))
        self.assertTrue(np.all(observed[:,1]<=observed[:,0]+1.e-12))
        # With 10 omitted, the fit sees only 0,1,2,3. Its center is 1.5
        # and the highest reconstruction allowed is 1.5 + 2*sqrt(5/3).
        np.testing.assert_allclose(observed[-1],[8.5,8.5-2.*np.sqrt(5./3.)])
        np.testing.assert_allclose(observed[:-1,1],0.,atol=1.e-12)
        horizontal = np.array([[0.,0.],[1.,0.],[2.,0.],[3.,0.],[1.,3.]])
        # The last row's new vertical component cannot be recovered.
        self.assertAlmostEqual(leave_one_out(horizontal)[-1][1],3./np.sqrt(2.))


class VisibilityTests(unittest.TestCase):
    @staticmethod
    def triangles(shift=0.,step=1.):
        # Each projected triangle covers six grid points with i+j <= 2.
        xy = np.array([[-.25,-.25],[2.30,-.25],[-.25,2.30]])
        back = np.c_[step*xy,np.zeros(3)]
        front = np.c_[step*(xy+[shift,0.])*(427./457.),np.full(3,30.)]
        return np.r_[back,front],np.arange(6).reshape(2,3),np.repeat([1.,0.],3)

    def test_front_triangle_blocks_lining_regardless_of_order(self):
        p,f,lining = self.triangles()
        for triangles in (f,f[::-1],f[:,::-1]):
            hit = paths(p,triangles,lining,0.,0.,1.)
            self.assertEqual(hit["total_samples"],6)
            self.assertEqual(hit["visible_samples"],0)
            self.assertEqual(hit["visible_mm2"],0.)
            near_lining = paths(p,triangles,1.-lining,0.,0.,1.)
            self.assertEqual(near_lining["visible_samples"],6)

    def test_partial_occlusion_area_and_background(self):
        p,f,lining = self.triangles(shift=1.,step=.5)
        hit = paths(p,f,lining,0.,0.,step=.5)
        self.assertEqual((hit["visible_samples"],hit["total_samples"]),(3,6))
        self.assertAlmostEqual(hit["visible_mm2"],.75)
        # The nine occupied grid cells do not contribute if all labels are background.
        background = paths(p,f,np.zeros(6),0.,0.,step=.5)
        self.assertEqual((background["visible_samples"],background["total_samples"]),(0,0))
        p,f,lining = self.triangles(shift=4.)
        clear = paths(p,f,lining,0.,0.,step=1.)
        self.assertEqual((clear["visible_samples"],clear["total_samples"]),(6,6))

    def test_camera_rotation_and_raster_budget(self):
        p,f,lining = self.triangles(shift=1.)
        # At 90 degrees the camera is on +X and screen right is -Z.
        rotated = np.c_[p[:,2],p[:,1],-p[:,0]]
        self.assertEqual(paths(rotated,f,lining,90.,0.,1.),paths(p,f,lining,0.,0.,1.))
        with self.assertRaisesRegex(ValueError,"ray extent"):
            paths(p,f,lining,0.,0.,.0001)

    def test_no_grid_hits_are_empty(self):
        tri = np.array([[0,1,2]])
        tiny = np.array([[.11,.11,0.],[.19,.11,0.],[.19,.12,0.]])
        line = np.array([[0.,0.,0.],[1.,0.,0.],[2.,0.,0.]])
        for p,f in ((tiny,tri),(line,tri),(line,np.empty((0,3),int))):
            result = paths(p,f,np.ones(3),0.,0.,.1)
            self.assertEqual(result,dict(visible_mm2=0.,visible_samples=0,total_samples=0,step_mm=.1))

    def test_invalid_grid_spacing(self):
        p,f,lining = self.triangles()
        for step in (0,-1.,False,True,np.inf,np.nan):
            with self.subTest(step=step),self.assertRaises(ValueError):
                paths(p,f,lining,0.,0.,step)


class ParameterTests(unittest.TestCase):
    @staticmethod
    def fixture():
        obj = Nasal.__new__(Nasal)
        obj.mask = np.ones(20,bool)
        obj.mask[-1] = False
        obj.areas = np.linspace(.3,1.2,len(obj.mask))
        obj.axes = {k:np.broadcast_to(axis,(20,3)).copy() for k,axis in
                    zip(("ala","mean","pc1"),np.eye(3))}
        obj.bounds = {k:RANGES.get(k,(-2.,2.)) for k in obj.axes}
        return obj

    def test_control_bounds_types_and_keys(self):
        obj = self.fixture()
        obj.bounds = dict(RANGES,pc1=(-2.,2.))
        obj.axes = {k:np.zeros((1,3)) for k in obj.bounds}
        for k,(lo,hi) in obj.bounds.items():
            for val in (lo,hi):
                np.testing.assert_array_equal(obj.displacement(obj.parameters(**{k:val})),0.)
            for val in (lo-.001,hi+.001,np.nan,np.inf,-np.inf,True,None,"0.1"):
                with self.subTest(k=k,v=val),self.assertRaises(ValueError):
                    obj.displacement(obj.parameters(**{k:val}))
        with self.assertRaises(ValueError):
            obj.parameters(invented=0.)
        with self.assertRaises(ValueError):
            obj.displacement({"ala":0.})

    def test_compound_displacement_limit(self):
        obj = self.fixture()
        obj.axes["pc1"] *= 2.
        obj.axes["ala"] = obj.axes["pc1"].copy()
        with self.assertRaisesRegex(ValueError,"Excessive"):
            obj.displacement(obj.parameters(ala=1.,pc1=2.))

    def test_weighted_projection_and_held_out_vertices(self):
        obj = self.fixture()
        params = obj.parameters(ala=-.7,mean=.65,pc1=1.2)
        target = obj.displacement(params)
        fitted = obj.project(target)
        keep = obj.mask & (np.arange(len(target))%5!=0)
        area = obj.areas[keep].sum()
        for k,value in params.items():
            ridge = .12 if k=="pc1" else .21
            self.assertAlmostEqual(fitted[k],value*area/(area+ridge**2),places=6)
        self.assertLess(np.abs(obj.displacement(fitted)-target).max(),.004)
        target[~keep] += 1000.
        self.assertEqual(obj.project(target),fitted)
        direct = obj.project(target,population=False)
        self.assertAlmostEqual(direct["ala"],fitted["ala"])
        self.assertEqual((direct["mean"],direct["pc1"]),(0.,0.))
        clipped = obj.project(np.tile([4.,-2.,8.],(20,1)))
        self.assertEqual(clipped,dict(ala=RANGES["ala"][1],mean=0.,pc1=2.))


if __name__=="__main__":
    unittest.main()
