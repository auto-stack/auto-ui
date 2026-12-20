"""Unit tests for the paired micro-pan protocol, without external study assets."""
import copy
import unittest

import numpy as np

from face_v14_hair_review import sweep_shots, jitter
from face_v153_stability import COUNT, STEP, VIEWS, WINDOWS, STAGES, SCENE, aggregate, fine_detail, tile_changes


def sample(actor, name):
    frames = {m: {f'{view}_{i:02}': f'{m}-{view}-{i}' for view in VIEWS for i in range(COUNT)}
              for m in ('native', 'aa')}
    windows = {k: dict(box=list(bounds)) for k, bounds in WINDOWS[actor].items()}
    return dict(name=name, actor=actor, scene=SCENE[actor], model=name, stage='studio',
                renderer='AGE', adapter='test', backend='mock', frames=frames, windows=windows)


class MicroPan(unittest.TestCase):
    def test_phase_origin_and_displacement(self):
        rig = dict(width=1024, shots=[dict(name=n, eye=[0., 0., 1.5], target=[0., 0., 0.],
                                          time=0., fov=14.) for n in VIEWS])
        before = copy.deepcopy(rig)
        cfg = sweep_shots(rig)
        self.assertEqual(rig, before)
        self.assertEqual(len(cfg['shots']), COUNT*len(VIEWS))
        for i, src in enumerate(rig['shots']):
            shots = cfg['shots'][i*COUNT:(i+1)*COUNT]
            mid = shots[COUNT//2]
            self.assertEqual(mid['target'], src['target'])
            self.assertEqual(mid['eye'], src['eye'])
            positions = np.array([s['eye'] for s in shots])
            scale = 3.*np.tan(np.radians(7.))/1024.
            np.testing.assert_allclose(np.diff(positions, axis=0)/scale,
                                       np.tile([STEP*.8, STEP*.6, 0.], (COUNT-1, 1)))
            self.assertAlmostEqual((COUNT-1)*STEP, 3.)

    def test_constant_residual_is_not_flicker(self):
        y = np.arange(COUNT*3*4, dtype=float).reshape(COUNT, 3, 4)
        self.assertEqual(jitter(y+6., y)['rmse'], 0.)
        self.assertEqual(jitter(y+6., y)['mae'], 6.)
        shifts = np.arange(COUNT)[:, None, None] % 2
        self.assertEqual(jitter(y+shifts*15., y)['rmse'], 15.)
        self.assertEqual(jitter(y+shifts*15., y)['over12'], 1.)

    def test_flat_window_has_no_detail(self):
        plane = np.full((80, 96, 3), 122, dtype=np.uint8)
        self.assertAlmostEqual(fine_detail(plane), 0.)
        plane[:, ::4] += 15
        self.assertGreater(fine_detail(plane), 1.)

    def test_only_reserved_hair_patch_can_change(self):
        old = np.zeros((1024, 1024, 4), dtype='u1')
        new = old.copy()
        new[490, 16] = 77
        self.assertEqual(tile_changes(old, new, 0), 1)
        new[489, 16] = 1
        with self.assertRaises(ValueError):
            tile_changes(old, new, 0)
        normal = np.zeros((256, 256, 4), dtype='u1')
        with self.assertRaises(ValueError):
            tile_changes(normal, normal+1, 1)

    def test_matrix_guards(self):
        rows = {k: {s: sample(k, s) for s in STAGES} for k in SCENE}
        self.assertEqual(aggregate(rows)['total'], 312)
        for mutate in (lambda group: group.pop('control'),
                       lambda group: group['control'].update(model='styled'),
                       lambda group: group['styled'].update(scene='other'),
                       lambda group: group['styled'].update(renderer='other'),
                       lambda group: group['styled'].update(adapter='other'),
                       lambda group: group['styled']['windows']['ear']['box'].__setitem__(0, 0),
                       lambda group: group['baseline']['frames']['aa'].pop('side_00'),
                       lambda group: group['baseline']['frames']['native'].update(front_00='native-front-1')):
            altered = copy.deepcopy(rows)
            mutate(altered['f1'])
            with self.assertRaises(ValueError):
                aggregate(altered)


if __name__ == '__main__':
    unittest.main()
