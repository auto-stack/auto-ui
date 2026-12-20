"""No scans or network needed for these tests."""
from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import numpy as np

from face_v6_scan import (
    FISHER_ID, HUTUBS, SCANS, THUNK_ID, _check_winding, _density, _frame, _read_hutubs,
    _read_thunk, _weld_exact,
)


PLY = b"""ply
format ascii 1.0
element vertex 4
property float x
property float y
property float z
element face 2
property list uchar uint vertex_indices
end_header
0.100 0 0
0.099 0.003 0
0.099 0 0.004
0.099 0.003 0.004
3 0 1 2
3 2 1 3
"""


class TestProcessedScans(unittest.TestCase):
    def test_distinct_humans(self):
        self.assertEqual(tuple(HUTUBS), (2, 3, 4, 5))
        self.assertEqual(len({m[-1] for m in HUTUBS.values()}), 4)

    def test_transformation_and_integrity(self):
        with TemporaryDirectory() as work, patch.dict(HUTUBS, {99: (4, 2, sha256(PLY).hexdigest())}):
            source = Path(work)/"synthetic.ply"
            source.write_bytes(PLY)
            p, f, meta = _read_hutubs(source, 99)
            np.testing.assert_allclose(p, [[0, 0, 0], [3, 0, -1], [0, 4, -1], [3, 4, -1]])
            np.testing.assert_array_equal(f, [[0, 1, 2], [2, 1, 3]])
            self.assertEqual(meta["nose_density"]["edges"], 5)
            self.assertEqual(meta["origin_mm"], [0., 0., 100.])
            self.assertFalse(meta["raw_sensor_data"])
            json.dumps(meta, allow_nan=False)
            source.write_bytes(PLY[:-2])
            with self.assertRaisesRegex(ValueError, "digest"):
                _read_hutubs(source, 99)

    def test_box_does_not_include_partial_triangles(self):
        p = np.array([[0, 0, 0], [3, 0, 0], [0, 4, 0], [35, 0, 0]])
        f = np.array([[0, 1, 2], [2, 1, 3]])
        density = _density(p, f)
        self.assertEqual(density["median_edge_mm"], 4.)
        self.assertEqual(density["edges"], 3)
        with self.assertRaisesRegex(ValueError, "Missing"):
            _density(p, f[1:])


class TestDenseSurface(unittest.TestCase):
    def test_seam_cleanup_never_changes_geometry_or_topology_of_faces(self):
        p = np.array([[0, 0, 0], [1, 0, 0], [0, 1, 0], [1, 0, 0],
                      [0, 1, 0], [1, 1, 0], [1, 1, 1e-10]], np.float32)
        f = np.array([[0, 1, 2], [4, 3, 5], [4, 5, 6]], np.int32)
        v, tri = _weld_exact(p, f)
        self.assertEqual(len(v), 5)
        np.testing.assert_array_equal(v, p[[0, 1, 2, 5, 6]])
        np.testing.assert_array_equal(v[tri], p[f])
        np.testing.assert_array_equal(tri[:2], [[0, 1, 2], [2, 1, 3]])

    def test_winding_is_local_not_forced_toward_camera(self):
        p = np.array([[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]])
        f = np.array([[0, 1, 2]])
        n = np.tile([0., 0., 1.], (3, 1))
        _check_winding(p, f, n)
        _check_winding(p, f[:, ::-1], -n)
        with self.assertRaisesRegex(ValueError, "Reversed"):
            _check_winding(p, f, -n)
        with self.assertRaisesRegex(ValueError, "degenerate"):
            _check_winding(p, np.array([[0, 1, 0]]), n)

    def test_rigid_frame_and_pinned_file(self):
        self.assertEqual((THUNK_ID, FISHER_ID), ("thunk3d_3de736fe", "thunk3d_b55743f9"))
        self.assertEqual(set(SCANS), {THUNK_ID, FISHER_ID})
        self.assertEqual(len({s["digest"] for s in SCANS.values()}), 2)
        for key in SCANS:
            with self.subTest(key=key):
                frame = _frame(key)
                np.testing.assert_allclose(frame @ frame.T, np.eye(3), atol=1e-12)
                self.assertAlmostEqual(np.linalg.det(frame), 1.)
                with self.assertRaisesRegex(ValueError, "digest"):
                    _read_thunk(PLY, key)

    def test_preview_crop_retains_triangle_positions(self):
        from face_v6_scan_preview import crop_geometry
        p = np.array([[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [150., 0., 0.]])
        f = np.array([[0, 1, 2], [2, 1, 3]])
        v, n, indices = crop_geometry(p, f)
        np.testing.assert_allclose(v[indices]*1000., p[f[:1]])
        np.testing.assert_allclose(n, np.tile([0., 0., 1.], (3, 1)))


if __name__ == "__main__":
    unittest.main()
