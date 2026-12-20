"""AGE M1 nasal material tests, using only synthetic geometry and buffers."""
from io import BytesIO
import json
import struct
import unittest

import numpy as np
from PIL import Image

from nose_skin import SIDE, CENTRES, _surfel_ao, _orm, _encode_orm, apply
from nose_lights import DIRECTIONS, scene_for, metrics
from surface import normals


def sample():
    """Small gridded bump spanning the protected boundary."""
    width = 52
    a, b = np.meshgrid(np.linspace(-27.,27.,width), np.linspace(-18.,18.,width))
    x,y = a.ravel(),b.ravel()
    p = np.c_[x,y,12.*np.exp(-.005*(x*x+y*y))]
    i = np.arange(width*width).reshape(width,width)[:-1,:-1].ravel()
    tri = np.vstack((np.c_[i,i+1,i+width],np.c_[i+width,i+1,i+1+width]))
    data = bytearray()
    views, attrs = [], []
    def add(array):
        index = len(views)
        views.append(dict(byteOffset=len(data),byteLength=array.nbytes,buffer=0))
        attrs.append(dict(bufferView=index,count=len(array),componentType=5126 if array.dtype.kind=='f' else 5125,
                          type="SCALAR" if array.ndim==1 else "VEC"+str(array.shape[1])))
        data.extend(array.tobytes())
        return index
    attr = dict(POSITION=add((p*.001+CENTRES["f1"]).astype("<f4")),
                TEXCOORD_0=add(np.c_[.87+.001*x,.51+.001*y].astype("<f4")),
                NORMAL=add(normals(p,tri).astype("<f4")),
                COLOR_0=add(np.tile([[.41,.4,.39]],(len(x),1)).astype("<f4")))
    targets = [dict(POSITION=add(np.zeros_like(p,"<f4")),NORMAL=add(np.zeros_like(p,"<f4")))
               for _ in range(3)]
    prim = dict(attributes=attr,targets=targets,indices=add(tri.astype("<u4").ravel()))
    doc = dict(accessors=attrs,bufferViews=views,buffers=[dict(byteLength=len(data))],
               meshes=[dict(primitives=[prim])],materials=[dict(pbrMetallicRoughness=dict(roughnessFactor=.78))])
    encoded = json.dumps(doc).encode("utf8")
    encoded += b" "*(-len(encoded)%4)
    return (struct.pack("<4sIIII",b"glTF",2,28+len(encoded)+len(data),len(encoded),0x4e4f534a)
            +encoded+struct.pack("<II",len(data),0x004e4942)+data)


def unpack(blob):
    length = struct.unpack_from("<I",blob,12)[0]
    return json.loads(blob[20:20+length]),blob[28+length:]


class SkinTests(unittest.TestCase):
    def test_light_cameras_and_unchanged_source(self):
        camera = dict(name="low",eye=[0.,1.2,.4],target=[0.,1.45,.13],fov=10.,time=0.)
        source = dict(shots=[dict(name="other"),camera],
                      environment=dict(lights=[dict(energy=10.)],sun_energy=.1,exposure=.98))
        variants = [scene_for(source,d) for d in DIRECTIONS]
        self.assertEqual(source["environment"]["lights"][0]["energy"],10.)
        self.assertEqual(source["shots"][1]["name"],"low")
        for name,scene in zip(DIRECTIONS,variants):
            self.assertEqual(scene["shots"],[dict(camera,name=name)])
            self.assertEqual(scene["environment"]["sun"],DIRECTIONS[name])
            self.assertEqual(scene["environment"]["lights"][0]["energy"],3.5)
            self.assertEqual(scene["environment"]["exposure"],.98)

    def test_constant_frame_has_zero_gradient(self):
        windows = dict.fromkeys(["field","tip","wing_l","wing_r","core","edge"],np.ones((24,24),bool))
        result = metrics(np.full((24,24,3),100.,dtype=np.uint8),windows)
        self.assertAlmostEqual(result["孔周梯度 P99"],0.)
        self.assertAlmostEqual(result["鼻区平均亮度"],100.)

    def test_sided_occlusion_and_cutoff(self):
        verts = np.array([[0.,0.,0.],[1.,0.,0.],[0.,1.,0.]])
        points = np.vstack([verts,verts+[0.,0.,1.]])
        front = np.array([[0,1,2],[3,5,4]])
        back = np.array([[0,1,2],[3,4,5]])
        enabled = np.ones(len(points),bool)
        n = normals(points,front)
        self.assertTrue(np.all(_surfel_ao(points,front,n,enabled)>0.))
        np.testing.assert_array_equal(_surfel_ao(points,back,n,enabled)[:3],0.)
        points[3:,2] = 15.
        np.testing.assert_array_equal(_surfel_ao(points,front,n,enabled),0.)

    def test_neutral_texels_and_channel_layout(self):
        uv=np.full((6,2),.5)
        values=np.tile([[.6,.8,0.,.7]],(6,1))
        tex=_orm(uv,values)
        im=Image.open(BytesIO(_encode_orm(tex)))
        self.assertEqual(im.mode,"RGBA")
        self.assertEqual(im.size,(SIDE,SIDE))
        self.assertEqual(im.getpixel((0,0)),(255,255,0,0))
        self.assertGreater(im.getpixel((SIDE//2,SIDE//2))[3],100)
        np.testing.assert_array_equal(tex,np.asarray(im))

    def test_reject_unknown_case_and_nonfinite_weight(self):
        for actor,value in (("f1",True),("f1",np.nan),("f1",-0.1),("f1",2.),("wrong",0.)):
            with self.assertRaises(ValueError):
                apply(b"",actor,value)

    def test_zero_identity_and_no_geometry_edits(self):
        old = sample()
        self.assertEqual(apply(old,"f1",0.),old)
        result = apply(old,"f1")
        self.assertEqual(apply(old,"f1"),result)
        with self.assertRaisesRegex(ValueError,"untextured"):
            apply(result,"f1")
        a,p = unpack(old)
        b,q = unpack(result)
        self.assertEqual(a["accessors"],b["accessors"])
        self.assertEqual(a["meshes"],b["meshes"])
        self.assertEqual(len(q),b["buffers"][0]["byteLength"])
        self.assertTrue(b["materials"][0]["extras"]["age_skin_scatter"])
        prim=a["meshes"][0]["primitives"][0]
        editable={prim["attributes"]["NORMAL"],prim["attributes"]["COLOR_0"]}
        editable.update(target["NORMAL"] for target in prim["targets"])
        for index,view in enumerate(a["bufferViews"]):
            start=view["byteOffset"]
            region=slice(start,start+view["byteLength"])
            if index not in editable:
                self.assertEqual(p[region],q[region])
        colors = a["bufferViews"][prim["attributes"]["COLOR_0"]]
        y = colors["byteOffset"]
        self.assertEqual(p[y:y+12],q[y:y+12])
        self.assertNotEqual(p[y:y+colors["byteLength"]],q[y:y+colors["byteLength"]])


if __name__=="__main__":
    unittest.main()
