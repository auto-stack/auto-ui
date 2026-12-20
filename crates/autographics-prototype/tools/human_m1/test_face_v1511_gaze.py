"""Protocol and coordinate tests; no research-only photos required."""
import unittest
import numpy as np

from face_v1511_gaze import targets,ray,angular,HELD,TRAIN,fit,ridge,apply,predict


class GazeTests(unittest.TestCase):
    def test_directions(self):
        self.assertEqual(len(set(targets())),21)
        self.assertEqual(targets()[0],(-15,10))
        self.assertEqual(targets()[10],(0,0))
        self.assertGreater(ray([10,5])[1],0)
        self.assertLess(ray([-10,5])[0],0)
        self.assertAlmostEqual(angular((-15,0),(15,0)),30.)
        self.assertAlmostEqual(angular((0,0),(0,-10)),10.)
        self.assertAlmostEqual(angular((10,5),(10,5)),0.)
        with self.assertRaises(ValueError):
            ray((90,0))

    def test_disjoint(self):
        self.assertEqual((len(TRAIN),len(HELD)),(45,11))
        self.assertFalse(set(TRAIN)&set(HELD))
        with self.assertRaises(ValueError):
            fit({},TRAIN[:5]+HELD[:1],True)

    def test_affine(self):
        x=np.array([[-.05,0],[.05,0],[0,.02],[0,-.02]])
        y=x*np.array([300,500])
        model=ridge(x,y,True,0.)
        np.testing.assert_allclose(apply(model,x),y)
        np.testing.assert_allclose(apply(model,np.zeros(2)),0.)
        np.testing.assert_allclose(apply(ridge(x+.1,y,False,0.),x+.1),y,atol=1.e-10)

    def test_anchor(self):
        eye=dict(iris=[.009,.004],top=.17,bottom=-.1,gap=.27,profile=[0.]*36,width=50.)
        obs=dict(eyes=[eye,eye],pose=[0.,-.25])
        model=dict(single=dict(method='iris',models=dict(iris=dict(w=[[300.,0],[0,300.]],intercept=[0.,0.]))))
        np.testing.assert_allclose(predict(obs,obs,calibration=model),[0.,0.])
