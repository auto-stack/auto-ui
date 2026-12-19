use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use ace_a2x_core::{RecordFacts, SemanticView, Ty};
use ace_a2x_ts::seed::{decode_coll_seed, encode_coll_seed, render_coll_seed_helpers, SeedCollTy};
use ace_a2x_ts::{
    emit_widget_function_body_fragment, script_widget_runtime_body, ts_fn_name,
    FragmentProgramContext,
};
use ace_core::source::age_component::ComponentViewItem;
use ace_core::source::age_package::{
    AgePackageCompilation, AgeWidgetProperty,
    AgeWidgetWatchSource, WIDGET_FOCUS_FIELD, WIDGET_NAVIGATION_FIELD, WIDGET_OUTBOUND_FIELD,
};
use ace_core::source::packages::PackageModuleInput;
use auto_ui_compiler::ui_gen::vue::{append_versioned_image_directive, VueScriptLanguage};

use super::PackageSfc;
use crate::ui::ace_package_bridge::file_directory::FileDirectoryBinding;
use crate::ui::ace_package_bridge::file_mutation::FileMutationBinding;
use crate::ui::ace_package_bridge::file_open::{FileOpenBinding, UNAVAILABLE};
use crate::ui::ace_route::RouteSource;
use crate::ui::ace_svg;
use crate::ui::ace_vue_script::channel_pascal;
use crate::ui::ace_widget_props::literal;
use ace_core::hir::ExprKind;

pub(super) fn generate(
    units: &[PackageModuleInput],
    entry: &str,
    caps: &[String],
    route: Option<&RouteSource>,
    shell: bool,
    web: Option<&ace_core::source::web_imports::AgeWebImports>,
) -> Result<PackageSfc, String> {
    let compiled = super::compile_route_runtime(
        units,
        entry,
        ace_av::age_component::LegacyWidgetAlias::Accept,
        caps,
        web,
    )
    .map_err(|errors| {
        errors
            .into_iter()
            .map(|err| format!("{}: {}", err.code, err.message))
            .collect::<Vec<_>>()
            .join("; ")
    })?;
    generate_compiled(units, entry, &compiled, route, shell)
}

/// PLAN-1134（复审 R2）：用调用方已经做好的 widget-runtime 编译结果生成——`units`
/// 必须就是产出 `compiled` 的那一份（生成中还要看单元内容）。
pub(super) fn generate_compiled(
    units: &[PackageModuleInput],
    entry: &str,
    compiled: &AgePackageCompilation,
    route: Option<&RouteSource>,
    shell: bool,
) -> Result<PackageSfc, String> {
    let compiled = compiled;
    let view = SemanticView::from_checked_age_package(&compiled.checked)
        .map_err(|err| format!("source.age.sfc-widget-view: {err:?}"))?;
    let root = compiled
        .widget_runtime
        .first()
        .ok_or("missing checked widget root")?;
    let root_index = compiled
        .widget_runtime
        .iter()
        .find(|runtime| compiled.description.components[runtime.node].module == entry)
        .map_or(root.node, |runtime| runtime.node);
    let routed_stores: Vec<_> = route
        .map(|_| {
            compiled.description.components[root_index]
                .imported_stores
                .clone()
        })
        .unwrap_or_default();
    let file_directory = directory_binding(&compiled, &view, root_index)?;
    let file_mutation =
        FileMutationBinding::from_component(&compiled.description.components[root_index])?;
    let file_open = FileOpenBinding::from_component(&compiled.description.components[root_index])?;
    let preferences = crate::ui::ace_package_bridge::preferences::checked_bindings(
        &compiled.description.components[root_index],
    )?;

    let scoped_backend = units.iter().any(|unit| {
        unit.package == super::back_api::PACKAGE
            && unit.id == super::back_api::MODULE
            && unit.source.contains(super::back_api::SCOPED_URL)
    });
    let (icons, dynamic_icons, uses_autodown) = view_imports(&compiled);
    let appearance = checked_appearance(&compiled.description.components[root_index]);
    let mut script = String::from("import { computed, Fragment, h, inject, nextTick, onBeforeUnmount, onMounted, shallowRef } from 'vue'\n");
    if uses_autodown {
        script.push_str("import { StreamingRenderer as AceStreamingRenderer } from '@autodown/engine/render'\n");
    } else {
        script.push_str("const AceStreamingRenderer = null;\n");
    }
    if file_directory.is_some() || file_mutation.is_some() || scoped_backend {
        let mut imports = Vec::new();
        if file_directory.is_some() {
            imports.push("readFileDirectory");
        }
        if file_mutation.is_some() {
            imports.push("applyFileMutation");
        }
        if file_directory.is_some() || file_mutation.is_some() {
            imports.push("fileBrowserSignal");
        }
        if scoped_backend {
            imports.push("fetchFileBackend");
        }
        writeln!(
            script,
            "import {{ {} }} from '@/lib/file-browser'",
            imports.join(", ")
        )
        .unwrap();
    }
    let routed = route.is_some_and(|route| route.router);
    if !routed {
        // 无路由应用：持有应用级 Store，不引入路由器。
    } else if shell {
        script
            .push_str("import { RouterLink, RouterView, useRoute, useRouter } from 'vue-router'\n");
    } else if route.is_some() {
        script.push_str("import { RouterLink, useRoute, useRouter } from 'vue-router'\n");
    }
    let mut icon_symbols: BTreeSet<_> = icons.values().cloned().collect();
    if dynamic_icons {
        icon_symbols.insert("icons as aceDynamicIcons".into());
    }
    if !icon_symbols.is_empty() {
        writeln!(
            script,
            "import {{ {} }} from 'lucide-vue-next'",
            icon_symbols.into_iter().collect::<Vec<_>>().join(", ")
        )
        .unwrap();
    }
    // PLAN-216: host-bound Web exports (`use.web <fn> from "<path>"`). The
    // project copies each module to `src/ext/<path>`, keeping its root layout.
    // One import per call symbol: a page and its port may import one export.
    let mut web_calls: Vec<&ace_core::source::web_imports::AgeWebCallFact> = Vec::new();
    for call in &compiled.web_calls {
        if !web_calls.iter().any(|kept| kept.symbol == call.symbol) {
            web_calls.push(call);
        }
    }
    for (index, call) in web_calls.iter().enumerate() {
        writeln!(
            script,
            "import {{ {} as ace_web_{index} }} from '@/ext/{}';",
            call.host.export_name, call.host.export_module
        )
        .unwrap();
    }
    // PLAN-132：共用默认表（与 Iced 投影同一来源）。标签默认值与"variant × size"
    // 的按钮预设都由 Rust 侧导出，渲染器只查表，不另写默认值。
    let mut button_presets = String::from("{");
    for variant in ["", "default", "primary", "submit", "secondary", "destructive", "outline", "ghost", "icon", "link"] {
        for size in ["", "sm", "lg", "icon", "default"] {
            if !button_presets.ends_with('{') {
                button_presets.push(',');
            }
            button_presets.push_str(&format!(
                "{:?}: {:?}",
                format!("{variant}|{size}"),
                auto_ui_compiler::style::base_defaults::button_default(variant, size)
            ));
        }
    }
    button_presets.push('}');
    writeln!(
        script,
        "const aceBaseDefaults = {};
const aceButtonPresets = {};
const aceFocusRing = {};",
        auto_ui_compiler::style::base_defaults::render_defaults_js(),
        button_presets,
        auto_ui_compiler::style::base_defaults::focus_ring_js()
    )
    .unwrap();
    script.push_str("const AcePackageView = (() => {\n");
    if let Some(appearance) = &appearance {
        let palettes = auto_ui_compiler::design_tokens::registry::render_theme_palettes_js();
        writeln!(
            script,
            "const aceAppearance = {appearance};\nconst aceAppearancePalettes = {palettes};"
        )
        .unwrap();
    } else {
        script.push_str("const aceAppearance = null, aceAppearancePalettes = null;\n");
    }
    let routing = route.filter(|route| route.router).map_or_else(|| "null".to_string(), |route| format!(
        "{{ link: RouterLink, outlet: {}, router: useRouter(), params: useRoute().params, fields: {} }}",
        if shell { "RouterView" } else { "null" },
        serde_json::to_string(&route.web_params).expect("route parameters"),
    ));
    writeln!(script, "const aceRouting = {routing};").unwrap();
    let stores = (!routed_stores.is_empty()).then(|| {
        routed_stores
            .iter()
            .map(|store| (&store.module, &store.name, &store.fields))
            .collect::<Vec<_>>()
    });
    writeln!(
        script,
        "const aceRoutedStoreBinding = {};",
        serde_json::to_string(&stores).unwrap()
    )
    .unwrap();
    let store_scope = match (route.is_some(), shell) {
        (true, true) => "aceUseRoutedStore",
        (true, false) => "inject(Symbol.for('auto.checked-routed-stores'), null)",
        (false, _) => "null",
    };
    writeln!(script, "const aceRoutedStoreScope = {store_scope};").unwrap();
    let svg_tags: Vec<_> = ace_svg::tags().collect();
    writeln!(
        script,
        "const aceSvgTags = new Set({});\nconst aceSvgProperties = new Set({});\nconst aceSvgNamespace = {};",
        serde_json::to_string(&svg_tags).unwrap(),
        serde_json::to_string(ace_svg::PROPERTIES).unwrap(),
        quoted(ace_svg::NAMESPACE),
    )
    .unwrap();
    script.push_str(&script_widget_runtime_body());
    script.push('\n');
    let seed = encode_coll_seed(&view)
        .and_then(|seed| decode_coll_seed(&seed))
        .map_err(|err| format!("source.age.sfc-widget-types: {err:?}"))?;
    for line in render_coll_seed_helpers(&seed, false).lines() {
        writeln!(script, "{}", line.strip_prefix("export ").unwrap_or(line)).unwrap();
    }
    let suspending: BTreeSet<_> = view
        .functions()
        .iter()
        .filter(|function| view.age_http_suspends(function.def_index))
        .map(|function| function.source_name)
        .collect();
    let root_sync_handlers: BTreeSet<&str> = preferences
        .iter()
        .map(|entry| entry.restore.as_str())
        .chain(file_directory.as_ref().map(|binding| binding.0.as_str()))
        .chain(file_mutation.as_ref().map(FileMutationBinding::reply_name))
        .chain(file_open.as_ref().map(FileOpenBinding::reply_name))
        .collect();
    let mut roots = write_components(
        &compiled,
        &mut script,
        &suspending,
        root_index,
        &root_sync_handlers,
    )?;
    for initializer in view.global_init_fns() {
        if suspending.contains(initializer) {
            return Err("source.age.sfc-widget-http: a module initializer cannot suspend".into());
        }
        roots.insert(initializer.to_owned());
    }
    let reachable = widget_functions(&view, &roots)?;
    let context = FragmentProgramContext::from_view(&view);
    for function in view
        .functions()
        .iter()
        .filter(|function| reachable.contains(&function.def_index))
    {
        let code =
            emit_widget_function_body_fragment(&view, function, &context).map_err(|err| {
                format!(
                    "source.age.sfc-widget-body: {}: {err:?}",
                    function.source_name
                )
            })?;
        let params = code
            .locals
            .iter()
            .filter(|local| local.role == "param")
            .map(|local| local.emitted_name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        writeln!(
            script,
            "function{} {}({params}) {{\n{}\n}}",
            if suspending.contains(function.source_name) {
                "*"
            } else {
                ""
            },
            ts_fn_name(&function.source_name),
            code.text.join("\n")
        )
        .unwrap();
    }
    for initializer in view.global_init_fns() {
        writeln!(script, "{}();", ts_fn_name(initializer)).unwrap();
    }
    script.push_str("const aceIcons = {\n");
    for (name, symbol) in icons {
        writeln!(script, "  {}: {symbol},", quoted(&name)).unwrap();
    }
    script.push_str("};\n");
    if !dynamic_icons {
        script.push_str("const aceDynamicIcons = null;\n");
    }
    script.push_str(super::POINTER_SAMPLE);
    append_versioned_image_directive(&mut script, VueScriptLanguage::JavaScript);
    script.push_str(include_str!("checked_widget_view.js"));
    let file_directory = file_directory.map_or_else(|| "null".into(), |(reply, entry_tag, include_extension)| format!(
        "{{ read: readFileDirectory, lease: fileBrowserSignal, reply: {}, entryTag: {}, includeExtension: {include_extension} }}",
        quoted(&reply), quoted(&entry_tag),
    ));
    let file_mutation = file_mutation.map_or_else(
        || "null".into(),
        |binding| {
            format!(
                "{{ apply: applyFileMutation, lease: fileBrowserSignal, reply: {} }}",
                quoted(binding.reply_name()),
            )
        },
    );
    let file_open = file_open.map_or_else(
        || "null".into(),
        |binding| {
            format!(
                "{{ reply: {}, unavailable: {UNAVAILABLE} }}",
                quoted(binding.reply_name()),
            )
        },
    );
    let preferences = preferences
        .iter()
        .map(|entry| (&entry.key, &entry.field, &entry.restore))
        .collect::<Vec<_>>();
    let preferences = serde_json::to_string(&preferences).map_err(|error| error.to_string())?;
    let file_backend = if scoped_backend {
        "fetchFileBackend"
    } else {
        "null"
    };
    let component = compiled.entry_node().ok_or("missing shortcut owner")?;
    let shortcuts =
        crate::ui::ace_shortcuts::widget_shortcuts(&component.members, &component.messages);
    let shortcuts = serde_json::to_string(&shortcuts).map_err(|error| error.to_string())?;
    // PLAN-120：`actions` 注册表；`enabled_if` 编译成结构树交给运行时求值。
    let actions = crate::ui::ace_actions::parse(
        &component
            .members
            .iter()
            .filter(|row| row.role == "actions")
            .filter_map(|row| row.text.as_deref())
            .collect::<Vec<_>>()
            .join("\n"),
    );
    let actions = serde_json::to_string(&serde_json::json!({
        "actions": actions.actions.iter().map(|action| serde_json::json!({
            "id": action.id,
            "handler": action.handler,
            "title": action.title,
            "icon": action.icon,
            "enabled": action.enabled_if.as_deref().and_then(crate::ui::ace_condition::compile),
        })).collect::<Vec<_>>(),
        "toolbar": actions.toolbar.iter().map(|item| match item {
            crate::ui::ace_actions::ToolbarItem::Action(id) => serde_json::json!({ "kind": "action", "id": id }),
            crate::ui::ace_actions::ToolbarItem::Separator => serde_json::json!({ "kind": "sep" }),
        }).collect::<Vec<_>>(),
    })).map_err(|error| error.to_string())?;
    // Inside the factory, which runs in the component's setup scope whether
    // the SFC keeps it inline or Vue moves it to its own module.
    script.push_str(&web_import_registry(&web_calls));
    writeln!(
        script,
        "\nreturn createCheckedWidgetView({root_index}, {file_directory}, {file_mutation}, {preferences}, {file_open}, {file_backend}, {shortcuts}, {actions});\n}})();"
    )
    .unwrap();
    if let Some(appearance) = appearance {
        for (selector, name) in [("family", "theme_name"), ("mode", "dark_mode")] {
            if appearance[selector]["field"].as_str() == Some(name) {
                writeln!(
                    script,
                    "const {name} = AcePackageView.appearance?.[{selector:?}];"
                )
                .unwrap();
            }
        }
    }
    let source = format!(
        "<template><AcePackageView /></template>\n<script setup>\n{}</script>\n",
        escape_script(&script)
    );
    let active: BTreeSet<_> = compiled
        .widget_runtime
        .iter()
        .map(|runtime| runtime.node)
        .collect();
    let other_modules: BTreeSet<_> = compiled
        .description
        .components
        .iter()
        .enumerate()
        .filter_map(|(node, component)| (!active.contains(&node)).then_some(&component.module))
        .collect();
    let embedded_widget_modules = compiled
        .widget_runtime
        .iter()
        .map(|runtime| &compiled.description.components[runtime.node].module)
        .filter(|module| !other_modules.contains(module))
        .cloned()
        .collect();
    let embedded_store_modules = routed_stores
        .iter()
        .filter(|store| {
            !compiled
                .description
                .components
                .iter()
                .any(|component| component.module == store.module)
        })
        .map(|store| store.module.clone())
        .collect::<Vec<_>>();
    Ok(PackageSfc {
        source,
        uses_runtime: false,
        uses_routed_store: !routed_stores.is_empty(),
        embedded_widget_modules,
        embedded_store_modules,
        web_exports: web_calls
            .iter()
            .map(|call| call.host.export_module.clone())
            .collect(),
    })
}

/// PLAN-216: bind each Web export under its call symbol for the life of this
/// component instance. Pages share one registry, so a symbol is released by
/// its last mounted user; a call after that is the runtime's named trap.
fn web_import_registry(web_calls: &[&ace_core::source::web_imports::AgeWebCallFact]) -> String {
    if web_calls.is_empty() {
        return String::new();
    }
    let rows = web_calls
        .iter()
        .enumerate()
        .map(|(index, call)| format!("  {}: ace_web_{index},", quoted(call.symbol.as_str())))
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "const aceWebImports = {{\n{rows}\n}};\n\
         const aceWebRefs = (globalThis.__a2xWebImportRefs ??= {{}});\n\
         const aceWebBound = (globalThis.__a2xWebImports ??= {{}});\n\
         for (const [symbol, fn] of Object.entries(aceWebImports)) {{\n\
         \x20 aceWebBound[symbol] = fn;\n\
         \x20 aceWebRefs[symbol] = (aceWebRefs[symbol] ?? 0) + 1;\n\
         }}\n\
         onBeforeUnmount(() => {{\n\
         \x20 for (const [symbol, fn] of Object.entries(aceWebImports)) {{\n\
         \x20   if (--aceWebRefs[symbol] <= 0) {{\n\
         \x20     delete aceWebRefs[symbol];\n\
         \x20     if (aceWebBound[symbol] === fn) delete aceWebBound[symbol];\n\
         \x20   }}\n\
         \x20 }}\n\
         }});\n"
    )
}

fn checked_appearance(
    component: &ace_core::source::age_package::AgePackageComponent,
) -> Option<serde_json::Value> {
    use ace_core::source::ast::{Expr, ExprKind};

    fn text(expr: &Expr) -> Option<&str> {
        match &expr.kind {
            ExprKind::StrLit(value) => Some(value),
            _ => None,
        }
    }

    fn model_field(expr: &Expr) -> Option<&str> {
        match &expr.kind {
            ExprKind::Field { base, name } if matches!(&base.kind, ExprKind::Var(receiver) if receiver.name == "self") => {
                Some(&name.name)
            }
            _ => None,
        }
    }

    let theme = component
        .design
        .iter()
        .find(|entry| entry.key == "theme")?
        .value
        .as_ref()?;
    let family = if let Some(name) = text(theme) {
        serde_json::json!({ "value": name })
    } else {
        let name = model_field(theme)?;
        if !component
            .fields
            .iter()
            .any(|(field, ty)| field == name && matches!(ty.as_str(), "str" | "Str"))
        {
            return None;
        }
        serde_json::json!({ "field": name })
    };
    let mode = match component.design.iter().find(|entry| entry.key == "mode") {
        Some(entry) if entry.cond.is_some() => {
            let name = model_field(entry.cond.as_ref()?)?;
            if !component
                .fields
                .iter()
                .any(|(field, ty)| field == name && ty == "bool")
            {
                return None;
            }
            serde_json::json!({
                "field": name,
                "whenTrue": text(entry.then_value.as_ref()?)?,
                "whenFalse": text(entry.else_value.as_ref()?)?,
            })
        }
        Some(entry) => serde_json::json!({ "value": text(entry.value.as_ref()?)? }),
        None => serde_json::json!({ "value": "light" }),
    };
    Some(serde_json::json!({ "family": family, "mode": mode }))
}

fn directory_binding(
    compiled: &AgePackageCompilation,
    view: &SemanticView<'_>,
    root: usize,
) -> Result<Option<(String, String, bool)>, String> {
    let component = &compiled.description.components[root];
    let Some(binding) = FileDirectoryBinding::from_package(compiled, component)? else {
        return Ok(None);
    };
    let reply = binding.reply_name();
    let bad_shape = || "source.age.sfc-file-binding: invalid DirListing reply record".to_string();
    let handler = compiled
        .widget_runtime
        .iter()
        .find(|runtime| runtime.node == root)
        .and_then(|runtime| {
            runtime
                .handlers
                .iter()
                .find(|handler| handler.message == reply)
        })
        .and_then(|handler| compiled.symbol_of_in(&component.module, &handler.function))
        .and_then(|symbol| {
            view.functions()
                .iter()
                .find(|function| function.source_name == symbol)
        })
        .ok_or_else(bad_shape)?;
    let Some(Ty::Record(listing)) = handler.params.last().map(|param| param.ty) else {
        return Err(bad_shape());
    };
    let listing = view.record(listing).ok_or_else(bad_shape)?;
    let field_type = |record: &RecordFacts, name: &str| {
        record
            .fields
            .iter()
            .find(|field| field.name == name)
            .map(|field| field.ty)
    };
    let Some(Ty::List(entries)) = field_type(listing, "entries") else {
        return Err(bad_shape());
    };
    let Ok(Ty::Record(entry)) = view.list_elem(entries) else {
        return Err(bad_shape());
    };
    let entry = view.record(entry).ok_or_else(bad_shape)?;
    if listing.fields.len() != 3
        || field_type(listing, "ok") != Some(Ty::Bool)
        || field_type(listing, "path") != Some(Ty::StrOwned)
        || entry.fields.len() != 5 + usize::from(binding.include_extension)
        || (binding.include_extension && field_type(entry, "extension") != Some(Ty::StrOwned))
        || [
            ("name", Ty::StrOwned),
            ("path", Ty::StrOwned),
            ("is_dir", Ty::Bool),
            ("size", Ty::U64),
            ("mtime", Ty::I64),
        ]
        .into_iter()
        .any(|(name, ty)| field_type(entry, name) != Some(ty))
    {
        return Err(bad_shape());
    }
    Ok(Some((
        reply.to_owned(),
        SeedCollTy::Record(entry.name.clone()).elem_tag(),
        binding.include_extension,
    )))
}

fn widget_functions(
    view: &SemanticView<'_>,
    roots: &BTreeSet<String>,
) -> Result<BTreeSet<usize>, String> {
    let by_name: BTreeMap<_, _> = view
        .functions()
        .iter()
        .map(|f| (f.source_name, f.def_index))
        .collect();
    let by_index: BTreeMap<_, _> = view.functions().iter().map(|f| (f.def_index, f)).collect();
    let mut pending = roots
        .iter()
        .map(|name| {
            by_name.get(name.as_str()).copied().ok_or_else(|| {
                format!("source.age.sfc-widget-symbol: no checked body for `{name}`")
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut reachable = BTreeSet::new();
    while let Some(index) = pending.pop() {
        let Some(function) = by_index.get(&index) else {
            continue;
        };
        if !reachable.insert(index) {
            continue;
        }
        pending.extend(
            function
                .body
                .exprs
                .iter()
                .filter_map(|expr| match expr.kind {
                    ExprKind::Call { callee, .. } | ExprKind::CreateClosure { callee, .. } => {
                        Some(callee.0 as usize)
                    }
                    ExprKind::CallbackRef { def } => Some(def.0 as usize),
                    _ => None,
                }),
        );
    }
    Ok(reachable)
}

fn write_components(
    compiled: &AgePackageCompilation,
    script: &mut String,
    suspending: &BTreeSet<&str>,
    root: usize,
    root_sync_handlers: &BTreeSet<&str>,
) -> Result<BTreeSet<String>, String> {
    let mut roots = BTreeSet::new();
    let mut symbol =
        |module: &str, name: &str, can_suspend: bool| -> Result<(String, bool), String> {
            let symbol = compiled
                .symbol_of_in(module, name)
                .ok_or_else(|| format!("source.age.sfc-widget-symbol: {module}::{name}"))?;
            let effect = suspending.contains(symbol.as_str());
            if effect && !can_suspend {
                return Err(format!(
                    "source.age.sfc-widget-http: `{module}::{name}` must be synchronous"
                ));
            }
            roots.insert(symbol.clone());
            Ok((ts_fn_name(&symbol), effect))
        };
    writeln!(
        script,
        "const checkedOutboundField = {};",
        quoted(WIDGET_OUTBOUND_FIELD)
    )
    .unwrap();
    writeln!(
        script,
        "const checkedFocusField = {};",
        quoted(WIDGET_FOCUS_FIELD)
    )
    .unwrap();
    writeln!(
        script,
        "const checkedNavigationField = {};",
        quoted(WIDGET_NAVIGATION_FIELD)
    )
    .unwrap();
    script.push_str("const aceComponents = {\n");
    for runtime in &compiled.widget_runtime {
        let owner = &compiled.description.components[runtime.node];
        let key = (owner.module.clone(), owner.name.clone());
        let init = runtime
            .initialize
            .as_deref()
            .map(|init| symbol(&owner.module, init, false).map(|(symbol, _)| symbol))
            .transpose()?;
        let stores = owner
            .imported_stores
            .iter()
            .map(|store| (&store.module, &store.name, &store.fields))
            .collect::<Vec<_>>();
        writeln!(
            script,
            "{}: {{ name: {}, init: {}, view: {}, focus: {}, contextHandler: {}, viewportHandler: {}, stores: {}, handlers: {{",
            runtime.node,
            quoted(&owner.name),
            init.as_deref().unwrap_or("null"),
            symbol(&owner.module, &runtime.view, false)?.0,
            runtime.focus,
            runtime.context_handler.as_deref().map_or_else(|| "null".into(), quoted),
            runtime
                .viewport_handler
                .as_deref()
                .map_or_else(|| "null".into(), quoted),
            serde_json::to_string(&stores).unwrap(),
        )
        .unwrap();
        for handler in &runtime.handlers {
            let payload = owner
                .messages
                .iter()
                .find(|item| item.name == handler.message)
                .map_or(&[][..], |item| item.payload.as_slice());
            // PLAN-1135: the viewport handler, like the context one, is a plain transition.
            let can_suspend = runtime.context_handler.as_deref() != Some(handler.message.as_str())
                && runtime.viewport_handler.as_deref() != Some(handler.message.as_str())
                && (runtime.node != root || !root_sync_handlers.contains(handler.message.as_str()));
            let (name, effect) = symbol(&owner.module, &handler.function, can_suspend)?;
            let suspension = if effect { ", suspends: true" } else { "" };
            writeln!(
                script,
                "[{}]: {{ run: {name}, types: {}{suspension} }},",
                quoted(&handler.message),
                serde_json::to_string(payload).unwrap()
            )
            .unwrap();
        }
        script.push_str("}, outbound: {\n");
        if runtime.outbound {
            for message in &owner.messages {
                if !owner.handler_msgs.contains(&message.name) {
                    writeln!(
                        script,
                        "[{}]: {},",
                        quoted(&message.name),
                        serde_json::to_string(&message.payload).unwrap()
                    )
                    .unwrap();
                }
            }
        }
        script.push_str("}, watches: [\n");
        for watch in &runtime.watches {
            let sources = watch
                .sources
                .iter()
                .map(|source| match source {
                    AgeWidgetWatchSource::Property(index) => serde_json::json!(index),
                    AgeWidgetWatchSource::Model(index) => serde_json::json!(owner.fields[*index].0),
                })
                .collect::<Vec<_>>();
            writeln!(
                script,
                "{{ sources: {}, immediate: {}, run: {} }},",
                serde_json::to_string(&sources).unwrap(),
                watch.immediate,
                symbol(&owner.module, &watch.function, false)?.0,
            )
            .unwrap();
        }
        script.push_str("], timers: [\n");
        for timer in &runtime.timers {
            let condition = timer
                .condition
                .as_deref()
                .map(|name| symbol(&owner.module, name, false).map(|(symbol, _)| symbol))
                .transpose()?;
            writeln!(
                script,
                "{{ message: {}, interval: {}, condition: {} }},",
                quoted(&timer.message),
                timer.interval_ms,
                condition.as_deref().unwrap_or("null"),
            )
            .unwrap();
        }
        script.push_str("], sites: {\n");
        for site in compiled.widget_refs.get(&key).into_iter().flatten() {
            let child = compiled
                .widget_runtime
                .iter()
                .find(|candidate| {
                    let node = &compiled.description.components[candidate.node];
                    node.module == site.module && node.name == site.node
                })
                .ok_or("checked widget site has no runtime component")?;
            writeln!(
                script,
                "{}: {{ node: {}, tag: {}, props: [",
                site.span.start,
                child.node,
                quoted(&site.authored_node)
            )
            .unwrap();
            let declaration = &compiled.description.components[child.node];
            for prop in &site.properties {
                match prop {
                    AgeWidgetProperty::Value {
                        module,
                        evaluators,
                        authored_default,
                        runtime_evaluator,
                        ..
                    } => {
                        let getter = runtime_evaluator
                            .as_ref()
                            .or_else(|| evaluators.first())
                            .ok_or("checked widget property has no evaluator")?;
                        writeln!(
                            script,
                            "{{ get: {}, defaulted: {authored_default} }},",
                            symbol(module, getter, false)?.0
                        )
                        .unwrap();
                    }
                    AgeWidgetProperty::ScopedValue { name, .. } => {
                        let ty = declaration
                            .params
                            .iter()
                            .find(|(param, _)| param == name)
                            .map(|(_, ty)| ty)
                            .ok_or("checked widget property has no type")?;
                        writeln!(
                            script,
                            "{{ name: {}, type: {} }},",
                            quoted(name),
                            quoted(ty)
                        )
                        .unwrap();
                    }
                    AgeWidgetProperty::Message { .. } => {}
                }
            }
            script.push_str("], channels: {\n");
            let mut channels = BTreeMap::new();
            for prop in &site.properties {
                if let AgeWidgetProperty::Message { name, target, .. } = prop {
                    channels.insert(channel_pascal(name), target);
                }
            }
            for (message, channel) in &declaration.handler_forwards {
                if let Some(target) = site.properties.iter().find_map(|prop| match prop {
                    AgeWidgetProperty::Message { name, target, .. } if name == &channel.0 => {
                        Some(target)
                    }
                    _ => None,
                }) {
                    channels.insert(message.clone(), target);
                }
            }
            for event in &site.events {
                channels.insert(event.name.clone(), &event.target);
            }
            for (message, target) in channels {
                writeln!(script, "[{}]: {},", quoted(&message), quoted(target)).unwrap();
            }
            script.push_str("} },\n");
        }
        script.push_str("} },\n");
    }
    script.push_str("};\n");
    Ok(roots)
}

fn view_imports(compiled: &AgePackageCompilation) -> (BTreeMap<String, String>, bool, bool) {
    fn collect(
        items: &[ComponentViewItem],
        names: &mut BTreeSet<String>,
        dynamic: &mut bool,
        autodown: &mut bool,
    ) {
        for item in items {
            match item {
                ComponentViewItem::Element(element) => {
                    *autodown |= element.tag == "autodown";
                    let property = match element.tag.as_str() {
                        "icon" => Some("name"),
                        "button" => Some("icon"),
                        _ => None,
                    };
                    if let Some(property) = property {
                        if let Some(name) = literal(element, property) {
                            if name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
                                && name.bytes().all(|byte| {
                                    byte.is_ascii_lowercase()
                                        || byte.is_ascii_digit()
                                        || byte == b'-'
                                })
                            {
                                names.insert(name.into());
                            }
                        } else if element.items.iter().any(|item| {
                            matches!(item, ComponentViewItem::Entry(entry) if entry.key == property)
                        }) {
                            *dynamic = true;
                        }
                    }
                    collect(&element.items, names, dynamic, autodown);
                }
                ComponentViewItem::Cond(branch) => {
                    collect(&branch.then_items, names, dynamic, autodown);
                    collect(&branch.else_items, names, dynamic, autodown);
                }
                ComponentViewItem::For(iteration) => collect(&iteration.items, names, dynamic, autodown),
                _ => {}
            }
        }
    }
    let mut names = BTreeSet::new();
    let mut dynamic = false;
    let mut autodown = false;
    for runtime in &compiled.widget_runtime {
        let component = &compiled.description.components[runtime.node];
        if let Some(unit) = compiled.bound.units.get(&component.module) {
            if let Some((node, _, _)) = unit
                .age_components
                .iter()
                .find(|(node, _, _)| node.name.name == component.name)
            {
                collect(&node.view.tree, &mut names, &mut dynamic, &mut autodown);
            }
        }
    }
    let imports = names
        .into_iter()
        .map(|name| {
            let symbol = match name.as_str() {
                // The checked generator pins lucide-vue-next 0.312, where
                // the same icon is exported under its former name.
                "loader-circle" => "Loader2".to_owned(),
                _ if auto_ui_compiler::lucide_generated::is_known(&name) => {
                    channel_pascal(&name.replace('-', "_"))
                }
                // Match ordinary Vue's fallback for authored names outside the pinned catalog.
                _ => "Circle".to_owned(),
            };
            (name, symbol)
        })
        .collect();
    (imports, dynamic, autodown)
}

fn quoted(text: &str) -> String {
    serde_json::to_string(text).expect("serialize a JavaScript string")
}

fn escape_script(script: &str) -> String {
    let mut out = String::with_capacity(script.len());
    let mut start = 0;
    for (index, _) in script.to_ascii_lowercase().match_indices("</script") {
        out.push_str(&script[start..index + 1]);
        out.push('\\');
        start = index + 1;
    }
    out.push_str(&script[start..]);
    out
}
