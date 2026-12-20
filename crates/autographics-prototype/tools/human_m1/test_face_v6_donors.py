"""V6 AST-Face split and loader regressions. Synthetic arrays, no local scans needed."""
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import numpy as np

import face_v6_donors as v6


class DonorSplit(unittest.TestCase):
    def test_selection_frozen_before_data_access(self):
        order=sorted((f"ast{i:03d}" for i in range(5,99)),
                     key=lambda s:sha256(("AGE-V6-AU0-1/"+s).encode()).hexdigest())
        self.assertEqual(set(v6.GROUPS["train"]),set(order[:40]))
        self.assertEqual(set(v6.GROUPS["test"]),set(order[40:48]))
        self.assertEqual(set(v6.GROUPS["test"]),
                         {"ast020","ast022","ast034","ast043","ast052","ast073","ast074","ast078"})
        self.assertTrue(set(v6.GROUPS["train"]).isdisjoint(v6.GROUPS["test"]))
        spec=v6.inventory()
        self.assertEqual(len(spec["members"]),96)
        self.assertEqual(len({entry[3] for entry in spec["members"].values()}),96)
        for key in ("ast001","ast002","ast003","ast004"):
            self.assertNotIn(key,spec["members"])
            self.assertNotIn(key+"_au12",spec["members"])

    def test_locked_pair_topology_and_origin(self):
        calls=[]
        def synthetic(path,spec,key,action):
            calls.append((key,action))
            geometry=np.zeros((8192,3))
            geometry[-1]=[1.,2.,3.]
            if action=="au12":
                geometry+=np.array([.7,-.8,.6])
            return geometry,np.array([[0,1,2]])
        with patch.object(v6,"_mesh",synthetic):
            result=v6.load_pairs(Path("."),"train")
            self.assertEqual(set(result),set(v6.GROUPS["train"]))
            self.assertEqual(len(calls),80)
            for k,(p,q,f,m) in result.items():
                self.assertEqual(m["id"],k)
                self.assertFalse(f.flags.writeable)
                np.testing.assert_allclose(p[v6.CENTRAL_TIP],0.)
                np.testing.assert_allclose(q[v6.CENTRAL_TIP],[.7,-.8,.6])
            calls.clear()
            v6.load_group(Path("."),"test")
            self.assertEqual(calls,[(k,"au0") for k in v6.GROUPS["test"]])
            with self.assertRaises(ValueError):
                v6.load_group(Path("."),"all")

    def test_corrupt_member_or_manifest_is_fatal(self):
        with TemporaryDirectory() as temp:
            path=Path(temp)
            first=v6.GROUPS["train"][0]
            (path/(first+".entry")).write_bytes(b"changed")
            with self.assertRaisesRegex(ValueError,"range"):
                v6.load_pairs(path,"train")
            file=path/"changed.at"
            file.write_bytes(v6.INVENTORY.read_bytes().replace(b"ast005",b"ast001"))
            with patch.object(v6,"INVENTORY",file):
                with self.assertRaisesRegex(ValueError,"manifest"):
                    v6.inventory()

    def test_landmark_consistency(self):
        self.assertEqual(v6.LANDMARKS["tip"],v6.CENTRAL_TIP)
        self.assertEqual(len(set(v6.LANDMARKS.values())),len(v6.LANDMARKS))
        self.assertTrue(all(0<=i<33390 for i in v6.LANDMARKS.values()))
        for name in ("mouth_corner","cupid","inner_eye","outer_eye","cheek","fold","alar_base","alar_outer"):
            self.assertIn(name+"_neg",v6.LANDMARKS)
            self.assertIn(name+"_pos",v6.LANDMARKS)


if __name__=="__main__":
    unittest.main()
