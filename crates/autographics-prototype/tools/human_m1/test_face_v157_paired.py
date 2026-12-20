import unittest

import numpy as np

from face_v157_paired import CFG, DIRECTIONS, PROBES, TARGET, environment, fit, linear, split


class LightingControls(unittest.TestCase):
    def test_calibration_excludes_eval(self):
        pose=next(iter(CFG['training']))
        keys=CFG['training'][pose]
        rig=dict(fit_cameras=keys,test_cameras=['M'])
        audit=dict(qualified_holdout_cameras=['M'])
        self.assertEqual(split(pose,rig,audit),(tuple(keys),('M',)))
        with self.assertRaises(ValueError):
            split(pose,dict(rig,test_cameras=['M',keys[0]]),audit)
        with self.assertRaises(ValueError):
            split(pose,rig,dict(qualified_holdout_cameras=keys))

    def test_relight_keeps_exposure_and_rotates_sources(self):
        base=dict(exposure=.85,lights=[{'energy':1.}])
        params=dict(lights={k:1 for k in DIRECTIONS},gain=1.2)
        frame=environment(base,[0.,90.,0.],'relit',params)
        self.assertEqual(frame['exposure'],base['exposure'])
        self.assertEqual(len(frame['lights']),len(DIRECTIONS))
        for d,lamp in zip(DIRECTIONS.values(),frame['lights']):
            want=np.asarray(d)[[2,1,0]]*[1.,1.,-1.]
            self.assertTrue(np.allclose(np.array(lamp['position'])-TARGET,
                                        CFG['radius']*want/np.linalg.norm(want),atol=1.e-6))
        changed=environment(base,[0.,90.,0.],'gain',params)
        self.assertEqual(changed['lights'],base['lights'])
        self.assertAlmostEqual(changed['exposure'],1.02)
        with self.assertRaises(ValueError):
            environment(base,[0.,0.,0.],'relit',dict(lights={'unknown':2.}))

    def test_recover_known_single_source(self):
        samples=np.arange(256.)
        self.assertTrue((np.diff(linear(samples))>=0.).all())
        rng=np.random.default_rng(173)
        trial=rng.uniform(102.,180.,size=(210,len(PROBES)+1))
        trial[:,2]=80.
        trial[:,0]=trial[:,1]=trial[:,3]
        fit1=fit([trial]*12)
        self.assertAlmostEqual(fit1['gain'],1.,places=2)
        self.assertGreater(fit1['lights']['upperL'],.97)
        self.assertLess(sum(v for k,v in fit1['lights'].items() if k!='upperL'),.03)
        trial[0,0]=np.nan
        with self.assertRaises(ValueError):
            fit([trial]*12)
        with self.assertRaises(ValueError):
            fit([])
