"""In-memory .af9 installation, sparse morphs, texture padding and invalid input."""
import struct
import unittest

import numpy as np

from face_v9_size import pack, unpack
from nose_portrait import encode


def fixture(actor="f1", offset=0, n=385, texture=b'abc'):
    # Deliberately make the mask length non-integral in bytes and retain -0.
    arr = np.zeros((n, 3), dtype='<f4')
    arr[[0, n-1], 1] = [-0., .3]
    arr[37] = offset
    a = arr.tobytes()
    views = [dict(buffer=0, byteOffset=0, byteLength=len(a)),
             dict(buffer=0, byteOffset=len(a), byteLength=len(texture))]
    doc = dict(asset=dict(version='2.0'), nodes=[dict(name=actor)], buffers=[{}],
               accessors=[dict(bufferView=0, count=n, componentType=5126, type='VEC3')],
               bufferViews=views, images=[dict(bufferView=1)])
    return encode(doc, a+texture+b'\0'*(-len(texture)%4))


class SharedFace(unittest.TestCase):
    def test_roundtrip(self):
        base = fixture()
        template = unpack(pack(base))
        self.assertEqual(base, template)
        for variant in [base, fixture(offset=.4), fixture(n=417, texture=b'abcd'),
                        fixture(n=171, texture=b'ab'), fixture(actor='m1')]:
            self.assertEqual(unpack(pack(variant)), variant)
            if variant == fixture(actor='m1'):
                with self.assertRaises(ValueError):
                    pack(variant, template)
            else:
                self.assertEqual(unpack(pack(variant, template), template), variant)

    def test_template_binding(self):
        template, variant = fixture(), fixture(offset=.1)
        packet = pack(variant, template)
        for wrong in [None, fixture(n=250), variant, fixture(texture=b'new')]:
            with self.assertRaises(ValueError):
                unpack(packet, wrong)

    def test_damage(self):
        packet = pack(fixture())
        changed = bytearray(packet)
        changed[42] ^= 1
        for bad in [b'', packet[:-3], packet+b'000', b'b'+packet[1:], bytes(changed)]:
            with self.assertRaises(ValueError):
                unpack(bad)

    def test_dense_and_sparse(self):
        rng = np.random.default_rng(9)
        n = 4096
        test = bytearray(fixture(n=n))
        start = struct.unpack_from('<I', test, 12)[0]+28
        test[start:start+n*12] = rng.bytes(n*12)
        variant = bytearray(test)
        variant[start+492] ^= 1
        self.assertEqual(unpack(pack(test)), test)
        packet = pack(variant, test)
        self.assertEqual(unpack(packet, test), variant)
        self.assertLess(len(packet), len(pack(variant))//10)

    def test_truncated_input(self):
        with self.assertRaises(ValueError):
            pack(fixture()[:-1])


if __name__ == '__main__':
    unittest.main()
