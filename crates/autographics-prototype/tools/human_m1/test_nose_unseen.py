"""Synthetic checks of the locked reader. No fitting or validation data access."""
from hashlib import sha256
from io import BytesIO
import unittest
from zipfile import ZipFile, ZIP_DEFLATED
import zlib

from nose_unseen import _obj, SELECTION


def sample():
    data = b"v 1 2 3\nf 1 2 3\n"
    stream = BytesIO()
    with ZipFile(stream, "w", compression=ZIP_DEFLATED) as z:
        z.writestr("ASTFace_Public/ast001/Standardized Meshes/ast001_au0.obj",data)
    return stream.getvalue(),data


class LockedCohort(unittest.TestCase):
    def test_independent_ids_frozen_in_order(self):
        self.assertEqual(tuple(SELECTION),("ast001","ast002","ast003","ast004"))
        self.assertEqual(len({v[-1] for v in SELECTION.values()}),4)
        ranges=[(s,e) for s,e,_,_ in SELECTION.values()]
        self.assertTrue(all(a<b for a,b in ranges))
        self.assertTrue(all(i[1]<j[0] for i,j in zip(ranges,ranges[1:])))

    def test_original_obj_returned_without_modification(self):
        entry,data=sample()
        self.assertEqual(_obj(entry,"ast001",zlib.crc32(data),sha256(data).hexdigest()),data)

    def test_reject_wrong_subject_or_checksum(self):
        entry,data=sample()
        crc,pin=zlib.crc32(data),sha256(data).hexdigest()
        for args in [(entry,"ast002",crc,pin),(entry,"ast001",crc^1,pin),
                     (entry,"ast001",crc,"0"*64),(entry[:8],"ast001",crc,pin)]:
            with self.subTest(key=args[1],crc=args[2],hash=args[3]):
                with self.assertRaises(ValueError):
                    _obj(*args)


if __name__=="__main__":
    unittest.main()
