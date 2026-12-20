"""Portable V11 comparison, spectral, shading and geometry invariants."""
from unittest import TestCase,main

import numpy as np

from face_v11 import TARGETS,signed,swap_geometry
from face_v11_skin import relief,check
from face_v11_spectra import palette
from face_v11_compare import check_pair,reflection,texture
from face_v11_angles import select_angle,ANGLES
from nose_portrait import encode


def tiny(scale):
    values=[np.array([[0,0,0],[1,0,0],[0,1,0]],'<f4')*scale,
            np.tile(np.array([0,0,1],'<f4'),(3,1)),np.ones((3,3),'<f4'),
            np.zeros((3,2),'<f4'),np.zeros((3,4),'u1'),np.ones((3,4),'<f4')/4.,
            np.arange(3,dtype='<u4')[:,None]]
    attrs=dict(zip(['POSITION','NORMAL','COLOR_0','TEXCOORD_0','JOINTS_0','WEIGHTS_0'],range(6)))
    prim=dict(attributes=attrs,indices=6,targets=[])
    doc=dict(meshes=[dict(primitives=[prim])],accessors=[],bufferViews=[],images=[],buffers=[{}])
    buf=bytearray()
    for i,v in enumerate(values):
        doc['bufferViews'].append(dict(buffer=0,byteOffset=len(buf),byteLength=v.nbytes))
        doc['accessors'].append(dict(bufferView=i,count=3,componentType={4:5121,6:5125}.get(i,5126),
                                     type='SCALAR' if i==6 else 'VEC'+str(v.shape[1])))
        buf.extend(v.tobytes())
    return encode(doc,buf)


class Study(TestCase):
    def test_common_surface(self):
        a,b=tiny(1.),tiny(2.)
        result=swap_geometry(a,b)
        self.assertEqual(signed(result)['material'],signed(a)['material'])
        self.assertEqual(signed(result)['geometry'],signed(b)['geometry'])
        self.assertNotEqual(signed(a)['geometry'],signed(b)['geometry'])
        audit=dict(old=signed(a),geometry=signed(result),features=signed(b),bare=signed(b))
        check_pair(audit)
        audit['geometry']['material']='drift'
        with self.assertRaises(ValueError):
            check_pair(audit)

    def test_relief_is_reproducible(self):
        a,b=[relief(np.random.default_rng(121)) for _ in range(2)]
        np.testing.assert_array_equal(a,b)
        self.assertTrue(np.all(a[:,:,3]==255))
        length=np.linalg.norm(a[:,:,:3].astype(float)/127.5-1.,axis=2)
        self.assertLess(np.max(abs(length-1.)),.008)
        self.assertGreater(a[:,:,1].std(),4.)

    def test_physical_prior_and_control_limits(self):
        data=np.tile([.36,.35,.28],(100,4,1))
        self.assertEqual(palette(data,.35)['subjects'],12)
        cfg=dict(seed=17,reflectance_y=.35,flush=.5,stubble=0.,freckles=.15,relief=.42)
        check(cfg)
        for invalid in [dict(relief=float('nan')),dict(seed=True),dict(unknown=0.),dict(reflectance_y=.65)]:
            with self.assertRaises(ValueError):
                check(dict(cfg,**invalid))
        with self.assertRaises(ValueError):
            palette(data,float('inf'))

    def test_angle_selection_uses_only_yaw(self):
        angles={str(i):dict(ok=True,yaw=-i,mae_pp=0. if i==45 else 10.) for i in ANGLES}
        self.assertEqual(select_angle(angles,-32.),30)
        angles['30']['ok']=False
        self.assertEqual(select_angle(angles,-32.),35)

    def test_optical_windows(self):
        flat=np.full((1024,1024,3),[120,63,56],dtype='u1')
        self.assertEqual(reflection(flat,'f1')['bright'],0)
        flat[778,511]=[103,104,100]
        self.assertEqual(reflection(flat,'f1')['bright'],1)
        self.assertEqual(texture(flat)['cheek'],0.)
        self.assertEqual(len(TARGETS),13)


if __name__=='__main__':
    main()
