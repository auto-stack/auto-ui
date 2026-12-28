"""Pure adapter checks. No SDK, compiler, Windows, or application checkout required."""
import unittest

from bindings import adapt, overlay, projections, storage_keys

SRC = '''
    computed {
        display => .raw + " .raw"
        current => .display
    }
    oninput: .Changed
    storage.set("app/data", .raw)
'''
VIEW = '''pub enum AppMsg {
    Changed(String),
}
pub struct App {
    pub raw: String,
}
    fn on(&mut self, msg: Self::Msg) {
        wrong_event_implementation()
    }
    fn dispatch_named( ) {
        self.on(AppMsg::Changed(String::new()))
    }
impl App {
    pub fn display(&self) -> String { wrong_computed_implementation() }
    pub fn current(&self) -> String { wrong_computed_implementation() }
}
fn wrong_free_function() {}
'''


def receipt():
    return {
        'cells': [{'name': n, 'type': 'Str'} for n in ['raw', 'ac_result_str']],
        'entries': [
            {'kind': 'handler', 'msg': n, 'payload': ['str'] if n == 'Changed' else []}
            for n in ['Changed', 'AcRead_display', 'AcRead_current']
        ],
    }


class Bindings(unittest.TestCase):
    def test_only_static_view_survives(self):
        items = projections(SRC, VIEW)
        program = adapt(VIEW, items, SRC, receipt())
        self.assertNotIn('wrong_', program)
        self.assertIn('last_input_text()', program)
        self.assertIn('guest.event("Changed"', program)
        self.assertIn('host.property("AcRead_current"', program)
        self.assertIn('guest.module.read("raw")', program)
        self.assertIn('"app/data"', program)
        self.assertIn('.ac_result_str = (.raw + " .raw")', overlay(items)['on'])

    def test_reject_mismatched_abi(self):
        items = projections(SRC, VIEW)
        for key in ['cells', 'entries']:
            data = receipt()
            data[key].pop()
            with self.assertRaises(ValueError):
                adapt(VIEW, items, SRC, data)
        for field, value in [('payload', ['int']), ('msg', 'Other')]:
            data = receipt()
            data['entries'][0][field] = value
            with self.assertRaises(ValueError):
                adapt(VIEW, items, SRC, data)

    def test_reject_cycles_and_unknown_inputs(self):
        with self.assertRaisesRegex(ValueError, 'recursive'):
            projections(SRC.replace('.raw +', '.current +'), VIEW)
        with self.assertRaisesRegex(ValueError, 'unbound'):
            adapt(VIEW, projections(SRC, VIEW), SRC.replace('.Changed', '.Typo'), receipt())
        with self.assertRaisesRegex(ValueError, 'dynamic'):
            storage_keys('storage.get(key)')


if __name__ == '__main__':
    unittest.main()
