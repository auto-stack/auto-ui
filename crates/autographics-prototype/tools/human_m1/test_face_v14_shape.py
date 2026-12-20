"""Analytic invariants independent of the production faces or scan cache."""
import unittest
import numpy as np
from face_v14_shape import fields,move,check,NAMES,PLAN,LIMIT


class DepthControls(unittest.TestCase):
    def setUp(self):
        samples=np.array([[0,0,0],[0,25,-11],[31,44,-14],[31,44,-55],
                          [43,44,-29],[31,30,-30],[31,58.6,-30],[0,-30,-15],
                          [0,-59,-18],[44,-16,-26],[54,-36,-57],[55,15,-56],
                          [0,100,-32],[31,42,-128]],float)
        self.p=samples
        self.modes=fields(samples)

    def test_globes_are_rigid(self):
        for i,c in enumerate(np.diag(LIMIT)):
            q=move(self.modes,c)
            expected=np.zeros((5,3))
            if NAMES[i]=='socket':
                expected[:,2]=LIMIT[i]
            np.testing.assert_allclose(q[2:7],expected,atol=1.e-10)
            if NAMES[i]!='tip':
                np.testing.assert_allclose(q[0],0.,atol=1.e-10)
            np.testing.assert_array_equal(q[12:],np.zeros((2,3)))

    def test_reflected_direction_and_addition(self):
        c=LIMIT*.7
        left=move(self.modes,c)
        right=move(fields(self.p*[-1.,1.,1.]),c)
        np.testing.assert_allclose(left,right*[-1.,1.,1.])
        np.testing.assert_allclose(left,sum(move(self.modes,row) for row in np.diag(c)))
        self.assertFalse(left[:,1].any())

    def test_separate_sagittal_anchors(self):
        for name,row in [('bridge',1),('socket',2),('mouth',7),('chin',8)]:
            i=NAMES.index(name)
            d=move(self.modes,np.diag(LIMIT)[i])
            self.assertAlmostEqual(d[row,2],LIMIT[i])
            self.assertFalse(d[0].any())
            if name!='mouth':
                self.assertEqual(d[7,2],0.)

    def test_ranges(self):
        for val in [LIMIT*1.1,LIMIT*np.nan,LIMIT[:-1]]:
            with self.assertRaises(ValueError):
                move(self.modes,val)
        for key,bad in [('base','unknown'),('block_mm',3.),('fraction',0.),('ridge',-1.),('width_mm',[0,2])]:
            with self.assertRaises(ValueError):
                check({**PLAN['m1'],key:bad})


if __name__=='__main__':
    unittest.main()
