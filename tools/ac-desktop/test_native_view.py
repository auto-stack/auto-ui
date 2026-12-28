"""Independent AC frontend. No prior emit, generated source or SDK required."""
import hashlib
import json
from pathlib import Path
import tempfile
import unittest

from native_view import Layout, Schema, component, theme_package

SMALL = '''
style enabled = "w-full"
widget App {
    msg {
        Init, Click(int), Edit(str)
    }
    model {
        var flag bool = false
        var value str = ""
        var number int = -1
    }
    computed {
        label => pretty(.value)
        count => if .flag { 32 } else { 0 }
        banner => prettify(.label)
    }
    view {
        col {
            row {
                if .flag && (.number > 1 || .count == 0) {
                    button .banner { onclick: .Click(7), style: enabled }
                    text f"total ${.count + 2}" { style: "badge" }
                }
            }
            input .value { oninput: .Edit, placeholder: "test", style: enabled }
        }
    }
    bind {
        "Escape" -> .Init
    }
}
'''
FUNCTIONS = ['pub fn pretty(v str) str { return v }\npub fn prettify(x str) str { return x }']


def emit(src):
    schema = Schema.parse(src, FUNCTIONS)
    view = Layout(src, schema).emit()
    code = component(schema, view, dict(field='', init='', on='', getters=''))
    return schema, code


class NativeViewTests(unittest.TestCase):
    def test_declarations_and_actions_are_source_bound(self):
        schema, code = emit(SMALL)
        self.assertEqual(schema.fields, dict(flag='bool', value='String', number='i32'))
        self.assertEqual(schema.messages['Click'], ['i32'])
        self.assertEqual([g.ty for g in schema.getters], ['String', 'i32', 'String'])
        self.assertEqual(schema.getters[-1].expression, 'prettify((pretty(.value)))')
        for part in ['AppMsg::Click(7)', 'format!("total {}", self.count() + 2)',
                     'self.flag && ( self.number > 1 || self.count() == 0 )',
                     '.on_change(AppMsg::Edit(String::new()))', '"Escape" => Some(AppMsg::Init)']:
            self.assertIn(part, code)
        _, modified = emit(SMALL.replace('.Click(7)', '.Click(8)').replace('w-full', 'w-72'))
        self.assertNotIn('AppMsg::Click(7)', modified)
        self.assertIn('AppMsg::Click(8)', modified)
        self.assertIn('.style("w-72")', modified)

    def test_unknown_shapes_are_errors(self):
        for before, after in [('.banner {', '.other {'), ('.Click(7)', '.Click("7")'),
                              ('.Edit,', '.Click,'), ('Edit(str)', 'Edit(str), Init'),
                              ('"Escape" -> .Init', '"Escape" -> .Edit'), ('row {', 'unknown {'),
                              ('pretty(.value)', 'unknown(.value)'), ('.label)', '.banner)')]:
            with self.subTest(before=before):
                with self.assertRaises((ValueError, KeyError)):
                    emit(SMALL.replace(before, after))

    def test_theme_bytes_bound_to_manifest(self):
        with tempfile.TemporaryDirectory() as folder:
            base = Path(folder)
            api = base/'themes.at'
            api.write_bytes(b'pub theme One = {}')
            data = dict(schema=1, owner='test', package='themes', module='themes', version='1',
                        families=[dict(name='One', modes=['dark'], default='dark')],
                        files=[dict(path=api.name, sha256=hashlib.sha256(api.read_bytes()).hexdigest())])
            (base/'theme-package.json').write_text(json.dumps(data))
            self.assertIn('pub theme One', theme_package(base, 'One'))
            api.write_bytes(b'changed')
            with self.assertRaisesRegex(ValueError, 'hash mismatch'):
                theme_package(base, 'One')


if __name__ == '__main__':
    unittest.main()
