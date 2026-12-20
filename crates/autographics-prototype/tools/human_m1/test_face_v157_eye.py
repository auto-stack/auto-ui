"""No assets or GPU needed."""
import unittest

import numpy as np

from face_v157_eye import CONFIG,check,goal,orbit,optics,read_json


class OcularTest(unittest.TestCase):
    def setUp(self):
        self.cfg=read_json(CONFIG)['f1']['fixation']
        self.mid=np.array([0.,36.,-27.])

    def test_targets_intersect(self):
        for name in ('rest','gaze','look_up','look_down','viseme_i','expression_01'):
            target=goal(self.mid,self.cfg,name)
            for side in (-1,1):
                center=self.mid+[side*31.,0.,0.]
                ray=orbit(center,target).apply([0.,0.,1.])
                hit=center+ray*(target[2]-center[2])/ray[2]
                np.testing.assert_allclose(hit,target,atol=1.e-9)

    def test_speech_decoupling(self):
        cfg={**self.cfg,'speech':0.}
        np.testing.assert_array_equal(goal(self.mid,cfg,'rest'),goal(self.mid,cfg,'viseme_m'))
        self.assertGreater(goal(self.mid,cfg,'gaze')[0],150.)
        self.assertIsNone(goal(self.mid,cfg,'blink'))

    def test_invalid_parameters(self):
        check(self.cfg)
        for extra in [{'distance_mm':0.},{'voluntary':1.9},{'speech':np.nan},
                      {'speech':True},{'yaw':3.}]:
            with self.assertRaises(ValueError):
                check({**self.cfg,**extra})
        with self.assertRaises(ValueError):
            optics(b'','f1',{'iris_gain':2.5})
