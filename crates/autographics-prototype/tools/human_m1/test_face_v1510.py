"""Synthetic, offline tests for projection, hold-outs, acceleration and aperture tracking."""
import unittest
import numpy as np

from face_v1510_compare import summary
from face_v1510_solve import CFG,train,system,jacobian,constrain,PROFILE
from face_v1510_vision import FRONT,SECOND,TEST,polygon


class VisualTests(unittest.TestCase):
    def test_camera(self):
        k=np.array([[800.,0,12],[0,820.,17],[0,0,1.]])
        rt=np.column_stack([np.eye(3),np.zeros(3)])
        j=jacobian((k,rt),np.array([0.,0.,400.]),np.eye(3))
        np.testing.assert_allclose(j,[[2.,0.,0.],[0.,2.05,0.]],atol=1.e-10)

    def test_polygon(self):
        xy=np.array([[3.,2.],[9.,2.],[9.,4.],[3.,4.]])
        p=polygon(xy,(10,10))
        self.assertEqual(len(p[0]),12)
        np.testing.assert_array_equal(p,polygon(xy[::-1],(10,10)))
        self.assertEqual(len(polygon(xy*0.,(10,10))[0]),0)

    def test_split(self):
        tags=list(range(16))
        views={cam:[dict(tag=i,value=i**2) for i in tags] for cam in [FRONT,SECOND,TEST]}
        obs=dict(tags=tags,views=views)
        cams=dict.fromkeys(views)
        fit,select=train(dict(tags=tags),obs,cams)
        self.assertFalse(TEST in fit)
        self.assertEqual(select.sum(),14)
        self.assertTrue(all(fit[c][1][j] is None for c in fit for j in [2,13]))
        with self.assertRaises(ValueError):
            train(dict(tags=tags),obs,cams,dict(CFG,cameras=[FRONT,TEST]))
        views[SECOND][5]['tag']=2
        with self.assertRaises(ValueError):train(dict(tags=tags),obs,cams)

    def test_response(self):
        n=16
        t=np.arange(n)*.1
        base=np.tile([3.,43.,0.,5.,5.,0.,0.],(n,1))
        lo=np.tile([.2,38.,-2.,0.,0.,-12.,-12.],(n,1))
        hi=np.tile([11.,49.,2.,9.,9.,12.,8.],(n,1))
        def item(i):
            return dict(profile=PROFILE*(0. if i==4 else (6.+(-1.)**i)),
                        lids=np.full(2,0. if i==8 else 5.),width=46.,area=160.,gaze=[6.,3.])
        mask=~np.isin(np.arange(n),CFG['held_frames'])
        rows=[[item(i),item(i)] if ok else [None,None] for i,ok in enumerate(mask)]
        run=lambda **kw:system(base,rows,mask,t,lo,hi,**kw)
        plain=run()
        self.assertLess(plain[4,0],.4)
        self.assertLess(max(plain[8,3:5]),.1)
        a=run(areas=[(0.,np.array([0.,0.,48.,0.,0.,0.,0.]))]*n)
        self.assertGreater(a[:,2].mean(),.5)
        smooth=run(cfg=dict(CFG,acceleration=1.))
        self.assertLess(np.linalg.norm(np.diff(smooth[:,0],n=2)),np.linalg.norm(np.diff(plain[:,0],n=2)))
        self.assertTrue(np.all((a>=lo)&(a<=hi)))

    def test_gaze(self):
        a=np.zeros((16,7));a[::2,5:]=[12.,-11.]
        b=constrain(a,-12.,12.,3.15)
        self.assertTrue(np.max(np.linalg.norm(np.diff(b[:,5:],axis=0),axis=1))<3.151)

    def test_masked_iris(self):
        row=dict(lip=1.,width=32.,eye=.1,contour=[1.]*9,teeth=2.,iris=[0.,0.])
        obs=[row]*16
        pred=list(obs);pred[2]=dict(row,lip=5.)
        scores=summary(obs,pred,~np.isin(np.arange(16),[2,13]))
        self.assertIsNone(scores['iris']['total'])
        self.assertEqual(scores['lip']['mae'],0.)
        self.assertEqual(scores['lip']['held'],2.)
        self.assertEqual(scores['lip']['total'],.25)
