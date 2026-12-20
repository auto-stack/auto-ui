"""In-memory adapter tests only. No original FLAME Open identities or model files.

Run after head_fetch.py. Uses the public expression/pose data already cached
by H1.5, and deliberately artificial single-coordinate vectors for indexing
and independence checks. Never writes a PKL, ZIP, NPZ or verification report.
"""
import json
import unittest

import numpy as np

from head_demo import BrowserOpen
from head_open import OpenHead


class FullInterfaceTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.demo = BrowserOpen()

    def fixture(self):
        # Exercise every identity channel with a different, known displacement.
        # This is an interface fixture and cannot represent anatomical variation.
        model = OpenHead.__new__(OpenHead)
        model.identity_count = 300
        model.base = self.demo.base
        model.faces = self.demo.faces
        model.pose = self.demo.pose
        model.reg = self.demo.reg
        model.weights = self.demo.weights
        model.shape = np.zeros((*model.base.shape,400))
        ix = np.arange(300)
        model.shape[ix,ix % 3,ix] = np.geomspace(.002,.000001,len(ix))
        model.shape[:,:,300:] = self.demo.shape
        return model

    def test_public_data_alone_is_not_a_full_identity_test(self):
        with self.assertRaisesRegex(ValueError,"300 identity"):
            self.demo.verify()

    def test_all_axes_and_actual_public_poses_in_memory(self):
        model = self.fixture()
        mesh, controls, result = model.verify()
        json.dumps([controls,result], allow_nan=False)
        self.assertEqual(result["tested_axes"],300)
        self.assertEqual(result["rank"],300)
        self.assertEqual(result["joint_rank"],400)
        self.assertEqual(result["reset_max_mm"],0.)
        self.assertGreater(min(result["axis_rms_mm"]),0.)
        self.assertLess(result["mixed_error_max_mm"],1.e-8)
        self.assertLess(result["response_error_max_mm"],1.e-8)
        self.assertEqual(set(mesh),{"v","eyes","faces","weights","joints","mouth",
                                    "emotion","gaze","turn","identity"})
        np.testing.assert_array_equal(mesh["faces"],self.demo.faces)
        np.testing.assert_array_equal(mesh["weights"],self.demo.weights)
        np.testing.assert_array_equal(mesh["v"],self.demo.forward())
        np.testing.assert_array_equal(mesh["joints"],self.demo.reg @ mesh["v"])
        np.testing.assert_array_equal(mesh["eyes"],mesh["joints"][[4,3]])
        for key, inputs in {"mouth":{"jaw":.12}, "emotion":{"expression":[1.4]},
                            "gaze":{"gaze":.24}, "turn":{"turn":.23}}.items():
            with self.subTest(pose=key):
                np.testing.assert_allclose(mesh[key], self.demo.forward(**inputs), atol=1.e-12, rtol=0.)
                self.assertEqual(controls[key]["inputs"],inputs)
                self.assertEqual(controls[key]["reset_max_mm"],0.)
        self.assertEqual(np.count_nonzero(mesh["identity"]-mesh["v"]),1)

    def test_inactive_last_identity_axis(self):
        model = self.fixture()
        model.shape[:,:,299] = 0.
        with self.assertRaisesRegex(ValueError,"inactive"):
            model.verify()

    def test_last_axis_is_a_combination_of_two_others(self):
        model = self.fixture()
        model.shape[:,:,299] = model.shape[:,:,1] - .2*model.shape[:,:,230]
        with self.assertRaisesRegex(ValueError,"dependent identity axes"):
            model.verify()

    def test_identity_shadowing_expression_is_rejected(self):
        model = self.fixture()
        model.shape[:,:,299] = model.shape[:,:,300]
        with self.assertRaisesRegex(ValueError,"joint rank"):
            model.verify()

    def test_wrong_mapping_or_leaked_identity_is_rejected(self):
        for mode in ("mapping","state"):
            with self.subTest(mode=mode):
                model = self.fixture()
                evaluate = model.forward
                active = False

                def corrupt(**args):
                    nonlocal active
                    value = evaluate(**args)
                    if args.get("identity",np.zeros(300))[5]:
                        active = True
                    if active and ((mode=="mapping" and args) or (mode=="state" and not args)):
                        value[0,1] += .001
                    return value

                model.forward = corrupt
                with self.assertRaisesRegex(ValueError,"identity 5"):
                    model.verify()


if __name__=="__main__":
    unittest.main()
