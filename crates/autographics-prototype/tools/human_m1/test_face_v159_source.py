"""Release metadata and continuity fixtures. No network or original images required."""
import unittest
from face_v159_source import subjects,entry,assets,check_frames,CAMS


class SourceTests(unittest.TestCase):
    def test_manifest(self):
        keys=subjects()
        self.assertEqual(len(set(keys)),3)
        for key in keys:
            rec=entry(key)
            self.assertEqual(len(list(assets(rec))),51)
            for frame,row in rec['records'].items():
                self.assertTrue(row['surface']['member'].endswith('/'+frame+'.obj'))
                self.assertEqual(tuple(row['photos']),CAMS)
                for cam,ref in row['photos'].items():
                    self.assertTrue(ref['member'].endswith('/'+cam+'/'+frame+'.png'))
            self.assertTrue(all(len(x['sha256'])==64 and x['start']%512==0 for x in assets(rec)))

    def test_time(self):
        tags=list(entry(subjects()[0])['records'])
        check_frames(tags,tags)
        with self.assertRaises(ValueError):check_frames(tags[:-1],tags)
        with self.assertRaises(ValueError):check_frames(tags,tags[:3]+['111111']+tags[3:])
        with self.assertRaises(ValueError):check_frames(tags[::-1],tags)

    def test_participant(self):
        with self.assertRaises(ValueError):entry('../E001')
