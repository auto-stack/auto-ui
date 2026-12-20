"""Synthetic tests, deliberately no new identities or images."""
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import numpy as np

import face_v13_real_eval as ev


class NewPanel(unittest.TestCase):
    def test_balanced_remainder(self):
        cfg = ev.plan()
        prev = ev.old.plan()
        self.assertEqual(cfg['development'], prev['test'])
        self.assertEqual(len(set(cfg['test'])), 16)
        self.assertFalse(set(cfg['test']).intersection(cfg['development']))
        self.assertEqual(cfg['supports'], prev['supports'])
        self.assertEqual(cfg['regions_absx_y_inclusive'], prev['regions_absx_y_inclusive'])
        self.assertEqual(len(ev.KEYS), 6)

    def test_no_io_before_sealing(self):
        with patch.object(ev, 'seal', side_effect=ValueError('Missing actor')), \
                patch.object(ev, 'entries') as directory, patch.object(ev, 'acquire') as fetch:
            with self.assertRaisesRegex(ValueError, 'Missing actor'):
                ev.collection(True)
            with self.assertRaisesRegex(ValueError, 'Missing actor'):
                next(ev.meshes())
            directory.assert_not_called()
            fetch.assert_not_called()

    def test_no_late_seal(self):
        with TemporaryDirectory() as tmp, patch.object(ev, 'ROOT', Path(tmp)), \
                patch.object(ev, 'freeze', return_value=ev.plan()):
            (ev.ROOT / 'data').mkdir()
            with self.assertRaisesRegex(ValueError, 'Already acquired'):
                ev.seal(True)

    def synthetic(self):
        cfg = ev.plan()
        cfg['draws'] = 200
        names = dict(front_pos=2., front_neg=0., plus45=1., minus45=3., cheek=4.)
        report = dict(subjects=cfg['test'], measures={})
        for name, factor in names.items():
            items = {}
            for key in ev.KEYS:
                d = dict(v11=1., v12=2., v13=4.)[key.split('/')[0]]
                for pitch in ('', '/-3', '/3'):
                    items[key+pitch] = dict(per_subject=(np.arange(16) + d*factor).tolist())
            report['measures'][name] = dict(real_pair_mae=factor, items=items)
        return cfg, report

    def test_paired_not_pooled(self):
        cfg, rpt = self.synthetic()
        outcome = ev.paired(cfg, rpt)
        self.assertEqual(outcome, ev.paired(cfg, rpt))
        scores = outcome['metrics']
        self.assertEqual(scores['yaw']['real_pair_mae'], 2.)
        row = scores['yaw']['actors']['m1']['0']
        self.assertEqual(row['mae'], dict(v11=9.5, v12=11.5, v13=15.5))
        self.assertEqual(row['interval'], [4., 4.])
        self.assertEqual(row['worsened'], 16)
        self.assertEqual(row['improved'], 0)
        self.assertEqual(row['v13_minus_v11'], 6.)
        self.assertEqual(scores['front']['actors']['f1']['-3']['interval'], [2., 2.])
        self.assertEqual(set(scores['cheek']['actors']['m1']), {'0'})

    def test_bad_samples_are_not_discarded(self):
        cfg, rpt = self.synthetic()
        rpt['measures']['minus45']['items']['v13/m1']['per_subject'][8] = float('nan')
        with self.assertRaisesRegex(ValueError, 'Incomplete paired scores'):
            ev.paired(cfg, rpt)

    def test_development_changes_do_not_move_blind_metric(self):
        cfg, rpt = self.synthetic()
        old = ev.paired(cfg, rpt)
        cfg['development'].reverse()
        self.assertEqual(old, ev.paired(cfg, rpt))


if __name__ == '__main__':
    unittest.main()
