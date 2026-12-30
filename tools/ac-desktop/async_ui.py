"""AC desktop adapters for explicitly read-only, single-GET handlers."""
import json
import re
from pathlib import Path

HERE = Path(__file__).resolve().parent


def bindings(items, package, routes):
    reads = {}
    gets = {path for method, path, _, _ in routes if method == 'GET'}
    handlers = {e['msg'] for e in package['entries'] if e['kind'] == 'handler'}
    for item in items:
        name, sep, path = item.partition('=')
        if not sep or not re.fullmatch(r'[A-Za-z]\w*', name, re.ASCII) or name in reads:
            raise ValueError('expected a unique Event=/path binding')
        if (name in {'Init', 'CloseRequest', 'Tick'} or name.startswith('St_')
                or name not in handlers or path not in gets):
            raise ValueError(f'expected a public read event and declared GET route: {item}')
        reads[name] = 'auto:app:' + path
    if not any(s['symbol'] == 'auto.http.get-json.v1' and s.get('suspend')
               for s in package.get('host_services', ())):
        raise ValueError('async reads require a suspendable GET import')
    return reads


def once(source, old, new):
    if source.count(old) != 1:
        raise ValueError('missing or ambiguous AC event adapter anchor: ' + old)
    return source.replace(old, new)


def wire(source, out, reads):
    if ('fn tick_msg(' in source or 'fn tick_interval_ms(' in source
            or '__AcPoll' in source or 'fn async_route(' in source):
        raise ValueError('async reads need a free tick channel on the active root')
    for name in reads:
        if f'self.__ac_dispatch("{name}",' not in source:
            raise ValueError('not a direct active root event: ' + name)
    src = once(source, 'pub enum AppMsg {', 'pub enum AppMsg {\n    __AcPoll,')
    src = once(src, '    __ac: AcInstance,', '    __ac: AcInstance,\n    __reads: async_events::Events,')
    src = once(src, '__ac: AcInstance::new(),', '__ac: AcInstance::new(),\n            __reads: Default::default(),')
    src = once(src, 'impl Component for App {', '''impl Component for App {
    fn tick_interval_ms(&self) -> Option<u32> { self.__reads.busy().then_some(8) }
    fn tick_msg(&self) -> Option<AppMsg> { self.__reads.busy().then_some(AppMsg::__AcPoll) }''')
    opener = '    fn on(&mut self, msg: Self::Msg) {\n        match msg {'
    start = src.index(opener, src.index('impl Component for App {'))
    src = src[:start] + src[start:].replace(opener, opener + '''
            AppMsg::__AcPoll => {
                let result = self.__reads.poll(&mut self.__ac.0.borrow_mut());
                self.__ac_finish(result);
            }''', 1)
    start = src.index('    fn __ac_dispatch(&mut self, event: &str, args: &[serde_json::Value]) {')
    end = src.index('\n    }', start)
    if 'self.__ac.0.borrow_mut().on(event, args)' not in src[start:end]:
        raise ValueError('unexpected AC dispatch adapter')
    src = src[:start] + '''    fn __ac_dispatch(&mut self, event: &'static str, args: &[serde_json::Value]) {
        let result = self.__reads.send(&mut self.__ac.0.borrow_mut(), event, args);
        self.__ac_finish(result);
    }
    fn __ac_finish(&mut self, result: Result<bool, String>) {
        match result {
            Ok(true) => self.__ac_sync(),
            Ok(false) => (),
            Err(message) => eprintln!("AC UI event failed: {message}"),
        }''' + src[end:]
    src += '\nmod async_events;\nfn async_route(event:&str)->Option<&\'static str> {\n    match event {\n'
    for name, path in reads.items():
        src += f'        {json.dumps(name)} => Some({json.dumps(path)}),\n'
    src += '        _ => None,\n    }\n}\n'
    (out / 'async_events.rs').write_bytes((HERE / 'async_events.rs').read_bytes())
    return src
