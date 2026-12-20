"""V4 regression tests on two synthetic annular strips. No donors, photographs or GPU."""
from io import BytesIO
import json
import struct
import unittest

import numpy as np
from PIL import Image
from scipy.sparse import eye

from nose_anatomy import Anatomy, LIMITS, lining_weights, ribbon
from nose_lights4 import DIRECTIONS, scene_for
from nose_portrait import micro_normal, portrait
from nose_scan import laplacian
from nose_skin import SIDE, _material


def model():
    """Two mirrored openings with an outer ring, a free lip and a recessed lining."""
    chart = Anatomy.__new__(Anatomy)
    points, faces = [], []
    chart.indices = {k: [] for k in ("outer", "lip", "wall")}
    theta = np.arange(12)*np.pi/6.
    for sign in (-1., 1.):
        prior = None
        for name, radius, depth in (("outer",4.35,0.), ("lip",3.4,0.), ("wall",3.2,5.9)):
            ids = np.arange(len(points), len(points)+len(theta))
            chart.indices[name].append(ids)
            points.extend(np.c_[sign*(9.-radius*np.sin(theta)), -5.+.28*radius*np.cos(theta)+depth,
                                -10.+radius*np.cos(theta)])
            if prior is not None:
                a, b = prior, np.roll(prior, -1)
                c, d = ids, np.roll(ids, -1)
                triangles = np.r_[np.c_[a,b,c], np.c_[c,b,d]]
                faces.extend(triangles if sign > 0 else triangles[:,::-1])
            prior = ids
    chart.indices = {k:np.asarray(ids) for k,ids in chart.indices.items()}
    chart.p, chart.tri = np.asarray(points), np.asarray(faces)
    chart.tip = np.zeros(3)
    chart.locked = np.ones(len(chart.p))
    chart.locked[chart.indices["wall"][:,0]] = 0.
    chart.L = laplacian(chart.p, chart.tri)
    chart.average = eye(len(chart.p), format="csr")-chart.L
    chart.interior = lining_weights(chart.p, chart.tri, chart.indices["lip"], chart.indices["wall"])
    chart.axes = chart.build_rig()
    return chart


def optical_input(chart, metallic=0.):
    # A minimal V3 material envelope. Keep a sentinel after the UV plane to
    # detect unexpected edits anywhere in the non-material payload.
    x, y, _ = chart.p.T
    uv = np.c_[.87+x*.0015,.51+y*.003].astype("<f4")
    chart.rows = chart.inv = chart.unique = np.arange(len(x))
    chart.bin = uv.tobytes()+b"keep"
    doc = dict(bufferViews=[dict(buffer=0,byteOffset=0,byteLength=uv.nbytes)],
               buffers=[dict(byteLength=len(chart.bin))],
               accessors=[dict(bufferView=0,type="VEC2",count=len(x),componentType=5126)],
               meshes=[dict(primitives=[dict(attributes=dict(TEXCOORD_0=0))])],
               materials=[dict(pbrMetallicRoughness=dict(metallicFactor=metallic))])
    return _material(doc, chart.bin, b"old!")


def decode(blob):
    magic, version, length, size, code = struct.unpack_from("<4sIIII", blob)
    assert (magic, version, length, code) == (b"glTF", 2, len(blob), 0x4e4f534a)
    doc = json.loads(blob[20:20+size])
    data = blob[28+size:]
    assert struct.unpack_from("<II", blob, 20+size) == (len(data),0x004e4942)
    assert doc["buffers"][0]["byteLength"] == len(data)
    maps = []
    for item in doc["images"]:
        block = doc["bufferViews"][item["bufferView"]]
        start = block["byteOffset"]
        assert start % 4 == 0
        with Image.open(BytesIO(data[start:start+block["byteLength"]])) as im:
            assert im.format == "PNG" and im.mode == "RGBA"
            maps.append(np.asarray(im))
    return doc, data, maps


class NasalGuides(unittest.TestCase):
    def test_disconnected_surfaces_with_close_opposite_seeds(self):
        # At x=0 the two surfaces are .001 mm apart in space, with opposite
        # labels. The third surface has no landmarks and stays unlabelled.
        x, y = np.meshgrid(np.arange(7), np.arange(2))
        strip = np.c_[x.ravel(),y.ravel(),np.zeros(x.size)]
        i = np.arange(6)
        faces = np.r_[np.c_[i,i+1,i+7], np.c_[i+7,i+1,i+8]]
        p = np.vstack([strip+[0.,0.,n*.001] for n in range(3)])
        f = np.vstack([faces+n*14 for n in range(3)])
        lip = np.array([[0,7],[20,27]])
        wall = np.array([[6,13],[14,21]])
        weights = lining_weights(p, f, lip, wall)
        np.testing.assert_array_equal(weights[lip], 0.)
        np.testing.assert_array_equal(weights[wall], 1.)
        np.testing.assert_array_equal(weights[28:], 0.)
        self.assertTrue(np.all(np.diff(weights[:7]) >= 0.))
        self.assertTrue(0. < weights[1] < 1.)
        np.testing.assert_array_equal(weights[:7], weights[14:21][::-1])
        np.testing.assert_array_equal(weights, lining_weights(p, f[::-1,::-1], lip, wall))

    def test_ribbon_width_and_reverse_parameterization(self):
        controls = np.array([[0.,0.,0.],[1.,.75,0.],[2.,0.,0.]])
        p = np.array([[0.,0.,0.],[0.,0.,1.],[2.,0.,2.],[2.,0.,0.]])
        w, curve = ribbon(p, controls, [1.,1.5,2.])
        self.assertEqual(curve.shape, (96,3))
        np.testing.assert_allclose(curve[[0,-1]], controls[[0,-1]], atol=1.e-10)
        np.testing.assert_allclose(w, [1.,np.exp(-1.),np.exp(-1.),1.])
        rev, reverse = ribbon(p, controls[::-1], [2.,1.5,1.])
        np.testing.assert_allclose(reverse, curve[::-1], atol=1.e-10)
        np.testing.assert_allclose(rev, w)
        self.assertGreater(curve[47,1], .74)

    def test_all_shape_axes_are_mirrored_and_pinned(self):
        chart = model()
        self.assertEqual(set(chart.axes), set(LIMITS))
        for name, field in chart.axes.items():
            with self.subTest(axis=name):
                self.assertTrue(np.isfinite(field).all())
                np.testing.assert_array_equal(field[chart.locked==0.], 0.)
                np.testing.assert_allclose(field[:36], field[36:]*[-1.,1.,1.], atol=1.e-9)
        np.testing.assert_array_equal(chart.offset({}), 0.)

    def test_separation_and_lip_thickness_respond_independently(self):
        chart = model()
        old = chart.stats({}, views=())
        spaced = chart.stats({"spacing":.5}, views=())
        thickened = chart.stats({"brace":.65}, views=())
        self.assertGreater(spaced["separation_mm"], old["separation_mm"])
        self.assertGreater(thickened["mean_edge_mm"], old["mean_edge_mm"])
        self.assertGreater(thickened["min_edge_mm"], old["min_edge_mm"])
        self.assertEqual(old["peak_mm"], 0.)
        self.assertEqual(old["projected"], {})

    def test_reject_collapsed_or_flipped_aperture_segment(self):
        chart = model()
        a, b = chart.indices["lip"][0,:2]
        axis = np.zeros_like(chart.p)
        axis[a] = chart.p[b]-chart.p[a]
        chart.axes["dome"] = axis
        for amount in (1.,1.2):
            with self.subTest(amount=amount), self.assertRaisesRegex(ValueError, "cage reversed"):
                chart.stats({"dome":amount}, views=())

    def test_parameter_domains_and_compound_motion_cap(self):
        chart = model()
        chart.axes = {k:np.zeros_like(chart.p) for k in LIMITS}
        for j in (0,1):
            chart.offset({k:b[j] for k,b in LIMITS.items()})
        for k,(lo,hi) in LIMITS.items():
            for v in (lo-.001,hi+.001,None,True,"0",np.inf,np.nan):
                with self.subTest(key=k,value=v), self.assertRaisesRegex(ValueError,"Out of bounds"):
                    chart.offset({k:v})
        with self.assertRaisesRegex(ValueError, "Unknown"):
            chart.offset({"undefined":0.})
        chart.axes["dome"][0,0] = 3.
        chart.axes["brace"][0,0] = 1.25
        self.assertAlmostEqual(chart.offset({"dome":1., "brace":.8})[0,0],4.)
        with self.assertRaisesRegex(ValueError, "compound motion"):
            chart.offset({"dome":1., "brace":1.})


class PortraitMaps(unittest.TestCase):
    def setUp(self):
        self.chart = model()
        self.c = dict(seed=826, detail=.57, strength=.92, transmission=.8)

    def bake(self, **changes):
        chart = self.chart
        return portrait(chart, chart.offset({}), optical_input(chart), dict(self.c, **changes))

    def test_seeded_unit_normals_and_seed_limits(self):
        tile = micro_normal(826)
        self.assertEqual(tile.shape, (256,256,4))
        self.assertEqual(tile.dtype, np.uint8)
        np.testing.assert_array_equal(tile[...,3], 255)
        micro_normal.cache_clear()
        np.testing.assert_array_equal(micro_normal(826), tile)
        self.assertFalse(np.array_equal(micro_normal(827), tile))
        vectors = tile[...,:3]/127.5-1.
        np.testing.assert_allclose(np.linalg.norm(vectors, axis=2), 1., atol=.007)
        self.assertGreater(vectors[...,2].min(), 0.)
        for seed in (-1,2**32,True,.5,"2",None):
            with self.subTest(seed=seed), self.assertRaisesRegex(ValueError,"seed"):
                micro_normal(seed)

    def test_optical_fields_orm_and_uv_payload(self):
        result = self.bake()
        self.assertEqual(self.bake(), result)
        doc, data, (orm, normal) = decode(result)
        self.assertEqual(data[:len(self.chart.bin)], self.chart.bin)
        self.assertEqual(orm.shape,(SIDE,SIDE,4))
        np.testing.assert_array_equal(normal, micro_normal(self.c["seed"]))
        self.assertEqual([k["name"] for k in doc["images"]],
                         ["nose_visibility_roughness_thin_scatter","nose_detail_32x"])
        mat, = doc["materials"]
        self.assertTrue(mat["extras"]["age_skin_closeup_v1"])
        self.assertEqual(mat["normalTexture"],dict(index=1,scale=.57))
        self.assertEqual(mat["occlusionTexture"]["index"],0)
        self.assertEqual(mat["pbrMetallicRoughness"]["metallicRoughnessTexture"]["index"],0)
        self.assertEqual(doc["textures"],[{"source":0},{"source":1,"sampler":0}])
        self.assertEqual(doc["samplers"],[{"wrapS":10497,"wrapT":10497}])
        np.testing.assert_array_equal(orm[0,0], [255,255,0,0])
        self.assertLess(orm[...,1].min(),255)
        self.assertGreater(orm[...,2].max(),0)
        self.assertGreater(orm[...,3].max(),0)

    def test_optical_switches_leave_other_channels_intact(self):
        _, _, (on, normal) = decode(self.bake())
        _, _, (off, other) = decode(self.bake(transmission=0., strength=0.))
        np.testing.assert_array_equal(off[...,2:],0)
        np.testing.assert_array_equal(on[...,:2],off[...,:2])
        np.testing.assert_array_equal(normal,other)

    def test_invalid_optics_and_repeated_material_rejected(self):
        for name in ("strength","transmission","detail"):
            for value in (np.nan,True,"0",-.01,1.01):
                with self.subTest(key=name,value=value), self.assertRaisesRegex(ValueError, "optical"):
                    self.bake(**{name:value})
        current = self.bake()
        with self.assertRaisesRegex(ValueError, "V3"):
            portrait(self.chart,self.chart.offset({}),current,self.c)
        with self.assertRaisesRegex(ValueError, "nonmetallic"):
            portrait(self.chart,self.chart.offset({}),optical_input(self.chart,metallic=.2),self.c)


class FixedCamera(unittest.TestCase):
    def test_four_lights_share_one_camera_and_shadow_box(self):
        camera = dict(name="low",eye=[0.,1.2,.45],target=[0.,1.45,.13],fov=10.,time=0.)
        original = dict(shots=[camera], environment=dict(lights=[dict(energy=10.)]))
        self.assertEqual(set(DIRECTIONS), {"left","right","top","back"})
        for name, direction in DIRECTIONS.items():
            scene = scene_for(original,name)
            self.assertEqual(scene["shots"],[dict(camera,name=name)])
            env = scene["environment"]
            self.assertEqual(env["shadow_center"], camera["target"])
            self.assertEqual((env["shadow_size"],env["shadow_radius"]),(4096,.5))
            self.assertEqual(env["sun"], direction)
        self.assertLess(DIRECTIONS["back"][2], 0.)
        self.assertEqual(original["environment"],dict(lights=[dict(energy=10.)]))


if __name__=="__main__":
    unittest.main()
