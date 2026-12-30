"""No compiler invocation in these generator tests."""
import unittest

import async_ui


class AsyncReadTest(unittest.TestCase):
    def setUp(self):
        self.pkg = dict(entries=[dict(kind='handler', msg=name) for name in
                                ['Init', 'Reload', 'Save', 'Tick', 'St_Reload', 'CloseRequest']],
                        host_services=[dict(symbol='auto.http.get-json.v1', suspend=True)])
        self.routes = [('GET', '/items', 'items', ''), ('POST', '/save', 'save', '')]

    def bind(self, *items):
        return async_ui.bindings(items, self.pkg, self.routes)

    def test_local_get(self):
        self.assertEqual(self.bind('Reload=/items'), {'Reload': 'auto:app:/items'})

    def test_invalid_requests(self):
        for request in ['Save=/save', 'Reload=https://example.org', 'NoSuchEvent=/items',
                        'Init=/items', 'Tick=/items', 'St_Reload=/items', 'CloseRequest=/items',
                        'Reload', 'Reload=/items?query=1']:
            with self.subTest(request), self.assertRaises(ValueError):
                self.bind(request)
        with self.assertRaises(ValueError):
            self.bind('Reload=/items', 'Reload=/items')

    def test_refuse_nonsuspending_abi(self):
        self.pkg['host_services'][0]['suspend'] = False
        with self.assertRaisesRegex(ValueError, 'suspendable'):
            self.bind('Reload=/items')

    def test_preserve_existing_timers(self):
        with self.assertRaisesRegex(ValueError, 'tick channel'):
            async_ui.wire('fn tick_interval_ms(&self)', None, self.bind('Reload=/items'))

    def test_ambiguous_adapter(self):
        with self.assertRaisesRegex(ValueError, 'ambiguous'):
            async_ui.once('dup dup', 'dup', '')
