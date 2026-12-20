"""Structural checks independent of local CC BY-NC captures."""
import unittest

from face_v1510_source import CAMS,assets,check_frames,entry,subjects


class SourceTests(unittest.TestCase):
    def test_assignment(self):
        people=set()
        frames=set()
        photos=set()
        for k in subjects():
            row=entry(k)
            people.add(row['subject'])
            self.assertEqual(len(list(assets(row))),67)
            for tag,rec in row['records'].items():
                self.assertTrue(rec['surface']['member'].endswith('/'+tag+'.obj'))
                self.assertEqual(tuple(rec['photos']),CAMS)
                frames.add(rec['surface']['sha256'])
                for cam,item in rec['photos'].items():
                    self.assertTrue(item['member'].endswith('/'+cam+'/'+tag+'.png'))
                    self.assertEqual(item['start']%512,0)
                    photos.add(item['sha256'])
        self.assertEqual((len(people),len(frames),len(photos)),(3,80,240))

    def test_contiguous_release(self):
        for key in subjects():
            tags=list(entry(key)['records'])
            check_frames(tags,tags)
            for bad in (tags[::-1],tags[:-1],tags[:4]+tags[5:]+[tags[0]]):
                with self.assertRaises(ValueError):
                    check_frames(bad,tags)
            with self.assertRaises(ValueError):
                check_frames(tags,tags[:3]+['123456']+tags[3:])

    def test_unknown_take(self):
        with self.assertRaises(ValueError):
            entry('../speech_a')
