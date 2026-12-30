"""Emit Store projections as native AutoUI trees. No .at parsing at runtime."""
from collections import Counter
import json
import re
from pathlib import Path

from aace_app_view import quote, resolve_styles, TYPES
from aace_store_package import check, lex, Reader
from aace_store_ir import expression, BINARY


class Layout:
    def __init__(self, p):
        self.p = p
        self.module = p.entry
        self.controls = Counter()
        self.inputs = set()
        self.scope = {}
        self.depth = 0
        self.used = set()
        self.styles = {}
        for (mod, name), tokens in p.recipes.items():
            check(len(tokens) == 1 and tokens[0].text.startswith('"'), f"invalid style {name}")
            self.styles[mod, name] = tokens[0].text
        for mod, item in p.package["modules"].items():
            imports = item["imports"].get("stylekit.styles", [])
            if imports:
                styles = resolve_styles({k:k for k in imports}, dict(p.package, entry_module=mod))
                self.styles.update({(mod, key): value for key, value in styles.items()})

    def field(self, node):
        if node[0] == 'model':
            key = self.p.name(self.module, node[1])
        else:
            check(node[:2] == ("member", ("model", "store")), f"expected a model binding {node}")
            key = self.p.name(self.p.store, node[2])
        check(key in self.p.fields, f"unknown field {key}")
        return key

    def expr(self, node):
        kind = node[0]
        if kind == "lit":
            return 'json!(' + quote(node[1]) + ')'
        if kind == 'id':
            return self.scope[node[1]]
        if kind == "model" and (self.module,node[1]) in self.p.computed:
            r = Reader(self.p.computed[self.module,node[1]])
            result = self.expr(self.read(r))
            check(not r.peek(), f"unparsed computed property {node}")
            return result
        if kind == "model" or node[:2] == ("member", ("model", "store")):
            return f'self.model["{self.field(node)}"].clone()'
        if kind == "member":
            return f'({self.expr(node[1])})["{node[2]}"].clone()'
        if kind == "index":
            source = self.expr(node[1]).removesuffix(".clone()")
            return f'({source})[integer(&({self.expr(node[2])})).unwrap() as usize].clone()'
        if kind == "binary":
            op, lhs, rhs = node[1:]
            if op in ('&&','||'):
                return f'V::Bool({self.test(lhs)} {op} {self.test(rhs)})'
            return f'binary({BINARY[op]},&({self.expr(lhs)}),&({self.expr(rhs)})).unwrap()'
        if kind == "unary" and node[1] == "!":
            return f'V::Bool(!{self.test(node[2])})'
        if kind == "call" and node[1][0] == "member" and node[1][2] == "len" and not node[2]:
            sequence = self.expr(node[1][1]).removesuffix(".clone()")
            return f'V::from(size(&({sequence})).unwrap())'
        if kind == "format":
            fragments = re.split(r'\$\{([^}]+)\}',node[1])
            parts = []
            for i, chunk in enumerate(fragments):
                if i % 2 == 0:
                    parts.append(quote(chunk) + '.to_owned()')
                else:
                    sub = Reader(lex(chunk.encode()))
                    parts.append(self.string(self.read(sub)))
                    check(not sub.peek(), "trailing interpolation tokens")
            return 'V::String([' + ','.join(parts) + '].concat())'
        if kind == "choice":
            return f'(if {self.test(node[1])} {{ {self.expr(node[2])} }} else {{ {self.expr(node[3])} }})'
        raise ValueError(f"unsupported view expression {node}")

    def string(self, node):
        if node[0] == 'lit' and type(node[1]) is str:
            return quote(node[1]) + '.to_owned()'
        return f'text(&({self.expr(node)}))'

    def test(self, node):
        return f'({self.expr(node)}).as_bool().unwrap()'

    def action(self, node, input_callback=False):
        ref, args = (node[1], node[2]) if node[0] == 'call' else (node, [])
        check(ref[0] == "model", f"expected a message {node}")
        name = self.p.name(self.module, ref[1])
        types = self.p.messages[name]
        if input_callback:
            check(types == ["str"] and not args, f"incorrect input payload {name}")
            return f"AppMsg::{name}"
        check(len(args) == len(types), f"incorrect event payload {name}")
        values = [f'serde_json::from_value({self.expr(x)}).unwrap()' for x in args]
        return f"AppMsg::{name}" + ("(" + ",".join(values) + ")" if args else "")

    def read(self, r):
        if r.peek().startswith('f"'):
            return ("format", json.loads(r.take()[1:]))
        if r.accept("if"):
            test = self.read(r)
            r.take('{')
            yes = self.read(r)
            r.take('}')
            r.take('else')
            r.take('{')
            no = self.read(r)
            r.take('}')
            return ("choice", test, yes, no)
        return expression(r, self.p.types)

    def style(self, value):
        if value[0] == "id":
            return self.styles[self.module, value[1]]
        if value[0] == "lit":
            return quote(value[1])
        if value[0] == "choice":
            return f'if {self.test(value[1])} {{ {self.style(value[2])} }} else {{ {self.style(value[3])} }}'
        raise ValueError(f"unsupported style {value}")

    def props(self, r, props):
        while r.peek() and (r.peek(1) == ':' or r.peek() == 'onkeydown'):
            name = r.name()
            while r.accept("."):
                name += "." + r.name()
            r.take(":")
            check(name not in props, f"duplicate attribute {name}")
            props[name] = self.read(r)
            r.accept(",")

    def group(self, tokens, kind, style):
        self.depth += 1
        name = f"row{self.depth}"
        children = self.children(Reader(tokens), name)
        self.depth -= 1
        return (f'{{let mut {name} = View::{kind}().style({style});\n'
                f'{children}\n{name}.build()}}')

    def conditional(self, r, parent):
        test = self.test(self.read(r))
        yes = self.children(Reader(r.block()), parent)
        no = ''
        if r.accept('else'):
            no = self.conditional(r, parent) if r.accept("if") else self.children(Reader(r.block()), parent)
        return f'if {test} {{\n{yes}\n}} else {{\n{no}\n}}'

    def children(self, r, parent):
        lines = []
        while r.peek():
            if r.accept('for'):
                key = r.name()
                r.take("in")
                rows = self.expr(self.read(r)).removesuffix(".clone()")
                if r.accept("key"):
                    r.take(":")
                    check(r.take() == key, "expected row key")
                previous = dict(self.scope)
                self.scope[key] = f'{key}.clone()'
                body = self.children(Reader(r.block()), parent)
                self.scope = previous
                lines.append(f'for {key} in ({rows}).as_array().unwrap() {{\n{body}\n}}')
            elif r.accept("if"):
                lines.append(self.conditional(r, parent))
            else:
                lines.append(f'{parent} = {parent}.child({self.node(r)});')
        return "\n".join(lines)

    def inline(self, module, tokens, scope):
        saved = self.module, self.scope
        self.module, self.scope = module, scope
        self.used.add(module)
        r = Reader(tokens)
        result = self.node(r)
        check(not r.peek(), f"multiple view roots in {module}")
        self.module, self.scope = saved
        return result

    def node(self, r):
        kind = r.name()
        self.controls[kind] += 1
        props = {}
        if r.peek() == "(":
            args = Reader(r.block("("))
            self.props(args, props)
            check(not args.peek(), f"unparsed properties {kind}: {args.peek()}")
        if kind in self.p.widgets:
            mod = self.p.widgets[kind]
            if mod not in self.p.props:
                check(props.keys() == self.p.callbacks[mod].keys(), f"unexpected widget arguments {kind}")
            if r.peek() == "{":
                check(not r.block(), f"unexpected children of {kind}")
            return self.inline(mod, self.p.views[mod,""], {})
        if kind in self.p.fragments:
            mod, params, tokens = self.p.fragments[kind]
            check({name for name,ty in params} == set(props), f"wrong view arguments {kind}")
            scope = dict(self.scope)
            scope.update({name:self.expr(v) for name,v in props.items()})
            return self.inline(mod, tokens, scope)

        label = None
        if kind in ('text','h1') or (kind == 'button' and r.peek() != '{'):
            label = self.read(r)
        children = Reader(r.block() if r.peek() == '{' else [])
        self.props(children, props)
        nodes = children.tokens[children.at:]
        style = self.style(props.pop('style', props.pop('class', ('lit', ''))))
        if kind in ('row','col','sidebar_provider','sidebar_content','sidebar_group',
                    'sidebar_group_label','sidebar_group_content','sidebar_menu','sidebar_menu_item'):
            cls = dict(sidebar_group_label="px-2 py-1 text-xs text-muted-foreground",
                       sidebar_content="w-full flex-1 overflow-y-auto",
                       sidebar_group_content="w-full", sidebar_menu_item="w-full",
                       sidebar_group="w-full gap-1", sidebar_menu="w-full gap-1")
            if kind in cls:
                style = f'&format!("{{}} {cls[kind]}",{style})'
            out = self.group(nodes, 'row' if kind == 'row' else 'col', style)
        elif kind in ("input", "textarea"):
            field = self.field(props.pop("value"))
            self.inputs.add(field)
            placeholder = self.string(props.pop("placeholder", ("lit", "")))
            callback = self.action(props.pop("oninput"), True)
            out = f'View::{kind}({placeholder}).value(text(&self.model["{field}"])).on_text({callback})'
            if kind == 'textarea':
                out += f'.controlled("{field}".into())'
            if 'label' in props or 'validationMessage' in props:
                label = self.string(props.pop("label", ("lit", "")))
                validation = self.string(props.pop("validationMessage", ("lit", "")))
                out += f'.accessibility({label}, {validation})'
            keys = []
            for binding in list(props):
                if binding.startswith("onkeydown.") and binding.endswith(".prevent"):
                    key = binding.split('.')[1]
                    keys.append(f'("{key}".into(), {self.action(props.pop(binding))})')
            if keys:
                out += '.navigation(vec![' + ', '.join(keys) + '])'
            if 'onenter' in props:
                out += f'.on_submit({self.action(props.pop("onenter"))})'
            if 'disabled' in props:
                out += f'.disabled({self.test(props.pop("disabled"))})'
            out += f'.style({style}).build()'
            check(not nodes, f"unexpected children of {kind}")
        elif kind == "checkbox":
            action = self.action(props.pop('onclick'))
            checked = self.test(props.pop('checked'))
            out = ('View::Checkbox {' + f'is_checked:{checked}, label:String::new(), '
                   + f'on_toggle:Some({action}), style:Style::parse({style}).ok()' + '}')
            check(not nodes, "unexpected checkbox children")
        elif kind == 'icon':
            icon = self.string(props.pop("name"))
            size = self.string(props.pop("size", ("lit",16)))
            out = f'store_icon({icon}, {size}, {style})'
            check(not nodes, "unexpected icon children")
        elif kind in ("text","h1") and "onclick" not in props:
            out = f'crate::display_text({self.string(label)}, {style})'
            check(not nodes, "unexpected text children")
        elif kind in ("text","button","sidebar_menu_button"):
            action = self.action(props.pop('onclick'))
            if 'active' in props:
                active = self.test(props.pop('active'))
                if kind == "sidebar_menu_button":
                    style = f'&format!("w-full px-2 {{}}",{style})'
                style = f'&format!("{{}} {{}}",{style}, if {active} {{"bg-accent"}} else {{"bg-transparent"}})'
            disabled = self.test(props.pop("disabled")) if 'disabled' in props else 'false'
            label = label or props.pop("text",props.pop("title",("lit","")))
            if "icon" in props:
                content = f'Some(Box::new(store_icon({self.string(props.pop("icon"))}, "14".into(), "")))'
            elif nodes:
                # A shrink-to-content row collapses a flex child to zero width.
                width = "w-full" if kind == "sidebar_menu_button" else "w-auto"
                content = f'Some(Box::new({self.group(nodes,"row",quote(width + " items-center gap-1"))}))'
            else:
                content = 'None'
            out = ('View::Button {' + f'label:{self.string(label)}, onclick:{action}, disabled:{disabled}, '
                   + f'content:{content}, style:Style::parse({style}).ok(), on_right_click:None, keyboard:None' + '}')
            if content != 'None':
                out = 'label_button(' + out + ')'
        else:
            raise ValueError(f"unknown control {kind}")
        check(not props, f"unhandled properties on {kind}: {list(props)}")
        return out

    def emit(self):
        p = self.p
        main = self.inline(p.entry, p.views[p.entry,""], {})
        projections = {}
        for (module, name), tokens in p.views.items():
            if name:
                projections[name] = self.inline(module, tokens, {})
        check(self.used == set(p.widgets.values()), "unresolved Store widget ownership")
        design = Reader(p.design[p.entry])
        for token in ("theme",":","."):
            design.take(token)
        dynamic = design.name()
        family = json.loads(p.defaults[dynamic][1][0].text)
        imports = p.package["modules"][p.entry]["imports"]
        check(family in imports["themes.themes"], f"unknown theme {family}")
        for token in ("mode",":","if","."):
            design.take(token)
        dark = design.name()
        for token in ('{','"dark"','}','else','{','"light"','}'):
            design.take(token)
        check(not design.peek() and p.fields[dark][0] == "bool", "invalid design")
        variants, routes = [], []
        for name, types in p.messages.items():
            check(len(types) <= 1, f"expected one or zero arguments for {name}")
            if not types:
                variants.append(name)
                route = f"self.on(AppMsg::{name});"
            else:
                ty = TYPES.get(types[0],"V")
                variants.append(f"{name}({ty})")
                arg = "Some(s.to_string())" if ty == "String" else f"serde_json::from_str::<{ty}>(s).ok()"
                route = (f'let Some(v) = arg.and_then(|s| {arg}) else {{ return false; }}; '
                         f'self.on(AppMsg::{name}(v));')
            routes.append(f'"{name}" => {{ {route} true }},')
        named = "\n".join(f"pub fn view_{k}(&self) -> View<AppMsg> {{ {v} }}" for k,v in projections.items())
        fields = {k:t for k,(t,i) in p.fields.items() if not p.defaults[k][0].startswith("back.")}
        inventory = dict(controls=self.controls, inputs=sorted(self.inputs), messages=p.messages,
                         types=p.types, fields=fields, projections=list(projections),
                         widgets=p.widgets, fragments=list(p.fragments), services=p.services,
                         theme=family, theme_field=dynamic, dark_field=dark, sensitive_fields=[])
        tick = ''
        timers = [f for f in p.functions if f.handler and f.local_name == "Tick"]
        if timers:
            timer, = timers
            interval = p.name(timer.module, "interval")
            tick = f'''fn tick_msg(&self) -> Option<Self::Msg> {{ Some(AppMsg::{timer.name}) }}
                fn tick_interval_ms(&self) -> Option<u32> {{
                    u32::try_from(integer(&self.model["{interval}"])?).ok().filter(|v| *v != 0)
                }}'''
        app = f'''
use auto_ui_runtime::ui::{{Component, View, style::Style}};
pub const SENSITIVE_FIELDS: &[&str] = &[];
pub const SENSITIVE_MESSAGES: &[&str] = &[];
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[allow(non_camel_case_types)]
pub enum AppMsg {{ {",".join(variants)} }}

#[derive(Clone, Debug, serde::Serialize)]
pub struct App {{
    #[serde(flatten)]
    model: V,
    #[serde(skip)]
    db: V,
    #[serde(skip)]
    temporary: bool,
}}

fn store_icon(name: String, size:String, style:&str) -> View<AppMsg> {{
    View::image_styled(format!("lucide:{{name}}"), &format!("{{style}} w-[{{size}}px] h-[{{size}}px]"))
}}

// A content button paints its own child tree, but the native accessibility
// and automation layers use the button label. Reflect visible text into both.
fn label_button(mut button: View<AppMsg>) -> View<AppMsg> {{
    fn collect(view: &View<AppMsg>, out: &mut Vec<String>) {{
        match view {{
            View::Text {{ content, .. }} => out.push(content.clone()),
            View::Row {{ children, .. }} | View::Column {{ children, .. }} => {{
                for child in children {{ collect(child, out); }}
            }}
            _ => {{}}
        }}
    }}
    if let View::Button {{ label, content:Some(tree), .. }} = &mut button {{
        if label.is_empty() {{
            let mut parts = vec![];
            collect(tree, &mut parts);
            *label = parts.join(" ");
        }}
    }}
    button
}}

impl App {{
    pub const THEME:&'static str = {quote(family)};
    pub fn new() -> Self {{
        let mut app = Self{{ model: json!({{}}), db: json!({{}}), temporary: false }};
        assert!(app.initialize(), "Store initialization failed, local database left unchanged");
        app.on(AppMsg::Init);
        app
    }}
    {named}
}}

impl Default for App {{
    fn default() -> Self {{ Self::new() }}
}}

impl Component for App {{
    type Msg = AppMsg;
    {tick}
    fn on(&mut self, msg: Self::Msg) {{
        use auto_ui_runtime::ui::style::theme;
        let event = crate::tracing().then(|| msg.clone());
        if !self.handle(msg) {{
            crate::calculation_limit(self);
            return;
        }}
        let family = self.model["{dynamic}"].as_str().unwrap();
        let dark = self.model["{dark}"].as_bool().unwrap();
        if theme::theme_name() != family || theme::dark_mode() != dark {{
            if let Some(tree) = theme::lookup_theme_tree(family) {{
                let _ = theme::publish_design_candidate(Some(theme::ThemeCandidate::Tree(tree)), Some(dark));
            }}
        }}
        if let Some(accent) = self.model["accent_color"].as_str() {{theme::set_accent_name(accent);}}
        if let Some(event) = event {{crate::record_event(&event,self);}}
    }}
    fn dispatch_named(&mut self, name:&str, arg:Option<&str>) -> bool {{
        match name {{
            {chr(10).join(routes)}
            _ => false,
        }}
    }}
    fn state_snapshot(&self) -> std::collections::HashMap<String,auto_ui_runtime::ui::auto_val::Value> {{
        use auto_ui_runtime::ui::auto_val::Value;
        self.model.as_object().unwrap().iter().map(|(key, value)| (key.clone(), match value {{
            V::Bool(b) => Value::Bool(*b),
            V::Number(_) => Value::Int(integer(value).unwrap()),
            _ => Value::str(&text(value)),
        }})).collect()
    }}
    fn view(&self) -> View<Self::Msg> {{ {main} }}
}}
'''
        return app, inventory
