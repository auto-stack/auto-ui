"""Offline integration checks on fitted samples and the M1 exporter."""
import json
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
import unittest

import numpy as np

from bake import ROOT, WORK, preflight
from transfer import transfer
from verify import mesh_check

sys.path.insert(0, str(ROOT/"docs/research/human_m1"))
import head


class Inputs(unittest.TestCase):
    def setUp(self):
        scratch = TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.folder = Path(scratch.name)
        for rel in ("body/fit.json","body/f1.npz","head/head-report.json","head/f1.npz",
                    "head/open-report.json","head/open-probes.npz"):
            path = self.folder/rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes((WORK/rel).read_bytes())
        preflight(self.folder,["f1"],"transfer")

    def test_changed_geometry_or_action(self):
        for rel in ("head/f1.npz","body/f1.npz","head/open-probes.npz"):
            with self.subTest(rel=rel):
                p = self.folder/rel
                before = p.read_bytes()
                p.write_bytes(before[:-1])
                with self.assertRaises(ValueError):
                    preflight(self.folder,["f1"],"transfer")
                p.write_bytes(before)

    def test_rejected_fit(self):
        path = self.folder/"body/fit.json"
        fit = json.loads(path.read_text(encoding="utf8"))
        fit["cases"]["f1"]["accepted"] = False
        path.write_text(json.dumps(fit),encoding="utf8")
        with self.assertRaises(ValueError):
            preflight(self.folder,["f1"],"transfer")

    def test_missing_original_never_falls_back(self):
        with self.assertRaises(FileNotFoundError):
            preflight(self.folder,["f1"],"transfer",full_open=True)

    def test_one_identity_dimension_at_fixed_body(self):
        source = head.read_source(head.WHEEL)
        roi = head.regions(source[0])
        data = json.loads((self.folder/"head/head-report.json").read_text(encoding="utf8"))
        goal = data["cases"]["f1"]["goal_mm"].copy()
        goal["ipd_mm"] += 1.
        with (np.load(self.folder/"body/f1.npz",allow_pickle=False) as body,
              np.load(self.folder/"head/f1.npz",allow_pickle=False) as ref,
              np.load(self.folder/"head/open-probes.npz",allow_pickle=False) as actions):
            posed, _ = head.fitted(body["v"].astype(float),goal,source)
            changed = head.outputs(posed,ref["faces"],source)
            diff = head.measure(posed,roi)["ipd_mm"]-head.measure(ref["v"],roi)["ipd_mm"]
            self.assertAlmostEqual(float(diff),1.,delta=.05)
            fixed = ref["neck_blend"]==0
            np.testing.assert_array_equal(ref["v"][fixed],posed[fixed])
            for action in ("mouth","smile"):
                np.testing.assert_allclose(changed[action]-posed,ref[action]-ref["v"],atol=1.e-12)
            # With a changed identity the same registered probes must still work.
            _, _, metrics, _ = transfer(body,changed,actions)
            self.assertEqual(metrics["coincident_max_delta"],0)
            self.assertTrue(all(v>0 for v in metrics["morph_delta_max_mm"].values()))

    def test_glb_digest(self):
        info = {"sha256":"00"*32}
        with self.assertRaisesRegex(ValueError,"GLB changed"):
            mesh_check(b"truncated",info)


if __name__=="__main__":
    unittest.main()
