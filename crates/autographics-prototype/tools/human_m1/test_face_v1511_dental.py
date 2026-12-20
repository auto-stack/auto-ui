"""V15.11 shell placement, shape calibration and independent rigid-audit regressions."""
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import numpy as np

from face_v1511_dental import SETUP,arch,calibrate,validate
from face_v1511_tissue_track import crowns,shell_rms


class DentalTests(unittest.TestCase):
    def test_invalid_recipe(self):
        cfg=SETUP['m1']['upper']
        validate(cfg)
        for name,value in (('bend',True),('gap_mm',[.01]*5),('width_mm',[7.2]*5),
                           ('edge_mm',[0.]*5+[np.nan]),('tilt_mm',[.38]*6),('roll_mm',-.1),
                           ('unused',.1)):
            with self.assertRaises(ValueError):
                validate(dict(cfg,**{name:value}))

    def test_disjoint_contacts(self):
        grid=np.mgrid[-.5:.51:.1,-.5:.51:.1].reshape(2,-1).T
        for k in ('f1','m1'):
            for label in ('upper','lower'):
                cfg=SETUP[k][label]
                p=np.concatenate([np.column_stack((grid*[6.,9.]+[(i-2.5)*6.1,0.],
                    -grid[:,0]**2)) for i in range(6)])
                ids=np.split(np.arange(len(p)),6)
                arch(p,ids,label=='upper',cfg)
                widths=[np.ptp(p[g,0]) for g in ids]
                spacing=[p[b,0].min()-p[a,0].max() for a,b in zip(ids,ids[1:])]
                np.testing.assert_allclose(widths,cfg['width_mm'])
                np.testing.assert_allclose(spacing,cfg['gap_mm'])
                self.assertTrue(np.isfinite(p).all())

    def test_rigid_transfer_preserves_non_dental_motion(self):
        rng=np.random.default_rng(52)
        p=rng.normal(size=(110,3))
        groups=np.split(np.arange(96),12)
        driver=SimpleNamespace(upper=np.arange(48),lower=np.arange(48,96),teeth=np.arange(96),
                               p=p,parts=groups)
        ref=p.copy()
        ref[driver.teeth]+=rng.normal(0.,.24,(96,3))
        rot=np.array([[0.,0.,-1.],[0.,1.,0.],[1.,0.,0.]])
        moved=p.copy()
        moved[driver.lower]=p[driver.lower]@rot+[.2,-4.,1.]
        moved[96:]+=3.
        original=np.stack([p,moved])
        with patch('face_v1511_dental.reference',return_value=ref):
            result,stats=calibrate(driver,original)
            with self.assertRaises(ValueError):calibrate(driver,original[:,:80])
        self.assertLess(max(stats['input_arch_rms_mm']),1.e-11)
        np.testing.assert_array_equal(result[0],ref)
        np.testing.assert_allclose(result[1,driver.lower],ref[driver.lower]@rot+[.2,-4.,1.])
        np.testing.assert_array_equal(result[:,96:],original[:,96:])
        np.testing.assert_array_equal(original[1],moved)

    def test_crown_gate_is_independent_of_arch_average(self):
        p=np.random.default_rng(223).normal(size=(120,3))
        driver=SimpleNamespace(parts=np.split(np.arange(120),12),p=p)
        q=p.copy()
        q[:10]+=.009*p[:10]
        self.assertLess(shell_rms(p[:60],q[None,:60])[0],.01)
        self.assertGreater(crowns(driver,np.stack((p,q)))[2,0],.01)
        np.testing.assert_allclose(crowns(driver,np.stack((p,p))),0.,atol=1.e-12)

    def test_rotation_endpoint_midpoint_and_reflection(self):
        p=np.random.default_rng(317).normal(size=(120,3))
        driver=SimpleNamespace(parts=np.split(np.arange(120),12),p=p)
        other=p@np.array([[0.,-1.,0.],[1.,0.,0.],[0.,0.,1.]])
        errors=crowns(driver,np.stack((p,other)))
        self.assertLess(errors[::2].max(),1.e-12)
        self.assertGreater(errors[1].min(),.2)
        self.assertGreater(shell_rms(p,(p*[-1.,1.,1.])[None])[0],.2)
        with self.assertRaises(ValueError):
            crowns(driver,np.stack((p,p*[-1.,-1.,1.])))
