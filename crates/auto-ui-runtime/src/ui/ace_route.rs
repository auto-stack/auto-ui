//! Shared route admission for the ACE package consumers.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use ace_av::age_component::project_component_candidates;
use ace_core::source::age_component::ComponentNode;
use ace_core::source::age_component::ComponentScenario;
use ace_core::source::cst::FrontBudget;
use ace_core::source::packages::{
    parse_package_source_age, project_age_package_unit, PackageModuleInput, PackageSyntax,
    PACKAGES_CAPABILITY,
};
use auto_host_runtime::use_scanner::scan_use_statements;

/// PLAN-1097 T-03b P-01: the page's **reachable** sibling modules.
///
/// `front_route_modules` collects every `.at` under `front/` (and every page
/// under `front/pages/`), which is right for the AV product chain but wrong for
/// a single AC page: `derive_component_event_items_for_package` binds **all**
/// units, so one unrelated sibling page's unresolved symbol fails the whole
/// package (four chart pages reported `app::alertdialog: unknown function
/// toast`). The AC page entry therefore keeps only the entry module plus the
/// local modules reachable through its `use` lines. A multi-page app with an
/// explicit `routes {}` block keeps the whole set (the routes are the authored
/// page set); package imports (`components.*`, `themes.*`, …) are not local
/// modules and stay with `append_widget_packages` / `append_contract`.
fn ac_page_modules(app: &Path, source: &str) -> Result<Vec<PathBuf>, String> {
    let all = front_route_modules(app)?;
    if source.lines().any(|line| line.trim_start().starts_with("routes")) {
        return Ok(all);
    }
    let base = app.parent().unwrap_or_else(|| Path::new("."));
    let key_of = |path: &Path| -> String {
        match path.strip_prefix(base) {
            Ok(rel) => rel.with_extension("").to_string_lossy().replace(['/', '\\'], "."),
            Err(_) => path
                .file_stem()
                .and_then(|name| name.to_str())
                .unwrap_or("")
                .to_string(),
        }
    };
    let mut by_key: BTreeMap<String, PathBuf> = BTreeMap::new();
    let mut by_stem: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    for path in &all {
        by_key.insert(key_of(path), path.clone());
        if let Some(stem) = path.file_stem().and_then(|name| name.to_str()) {
            by_stem.entry(stem.to_string()).or_default().push(path.clone());
        }
    }
    let mut selected: BTreeSet<PathBuf> = BTreeSet::new();
    let mut queue: Vec<String> = vec![source.to_string()];
    while let Some(src) = queue.pop() {
        for statement in scan_use_statements(&src) {
            let module = statement.module.as_str();
            // `app.<path>` and bare `<module>` are local siblings; a dotted
            // first segment (`themes.themes`, `stylekit.styles`, `back.api`,
            // `components.tree_util`) is a package import, not a module here.
            let local = match module.strip_prefix("app.") {
                Some(rest) => rest,
                None if !module.contains('.') => module,
                None => continue,
            };
            let stem = local.rsplit('.').next().unwrap_or(local);
            let candidate = by_key
                .get(local)
                .or_else(|| by_stem.get(stem).and_then(|paths| paths.first()));
            let Some(path) = candidate else {
                continue;
            };
            if selected.insert(path.clone()) {
                let source = crate::ui::ace_package_bridge::cache::read_watched_string(path)
                    .map_err(|error| format!("ace.route.module: {}: {error}", path.display()))?;
                queue.push(source);
            }
        }
    }
    // Type-only and store-only supports (`types.at`, `*_store.at`, shared
    // helpers) are referenced by name without a `use` line; the full AV module
    // set always carries them (017's `NewMessage(Message)` lives in
    // `chat_store.at` while `type Message` is in `types.at`). Keep the
    // project's direct `front/*.at` supports; only unreferenced sibling
    // **pages** are excluded. The shell `app.at` is not a support unit.
    let front = front_dir_of(app);
    if let Ok(entries) = std::fs::read_dir(&front) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path == app || !path.is_file() {
                continue;
            }
            let is_at = path.extension().is_some_and(|ext| ext == "at");
            let is_shell = path.file_name().is_some_and(|name| name == "app.at");
            if is_at && !is_shell {
                selected.insert(path);
            }
        }
    }
    Ok(selected.into_iter().collect())
}

/// The `front/` directory of the page's project (`.../src/front`).
fn front_dir_of(app: &Path) -> PathBuf {
    app.ancestors()
        .find(|dir| dir.file_name().is_some_and(|name| name == "front"))
        .map(Path::to_path_buf)
        .or_else(|| app.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// PLAN-1097 T-03b P-02: the `use components.<mod>` modules the page (or its
/// reachable page modules) imports. They are a sibling **package** `components`
/// in the same project (`src/front/components/<mod>.at`), not plain `app`
/// modules: the package binder resolves `components.x` as `components::x`, and
/// a bare `use x` inside a component module resolves inside that package.
fn ac_page_component_modules(
    app: &Path,
    page_modules: &[PathBuf],
    source: &str,
) -> Result<Vec<PathBuf>, String> {
    let dir = front_dir_of(app).join("components");
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    // `false` = a page/app source (bare imports stay in the page closure);
    // `true` = already inside the components package.
    let mut queue: Vec<(bool, String)> = vec![(false, source.to_string())];
    for module in page_modules {
        if let Ok(src) = crate::ui::ace_package_bridge::cache::read_watched_string(module) {
            queue.push((false, src));
        }
    }
    let mut selected: BTreeSet<PathBuf> = BTreeSet::new();
    while let Some((in_components, src)) = queue.pop() {
        for statement in scan_use_statements(&src) {
            let module = statement.module.as_str();
            let local = if let Some(rest) = module.strip_prefix("components.") {
                rest.to_string()
            } else if in_components && !module.contains('.') {
                module.to_string()
            } else {
                continue;
            };
            let rel = local.replace('.', std::path::MAIN_SEPARATOR_STR);
            let path = dir.join(format!("{rel}.at"));
            if !path.is_file() || !selected.insert(path.clone()) {
                continue;
            }
            let source = crate::ui::ace_package_bridge::cache::read_watched_string(&path)
                .map_err(|error| format!("ace.route.module: {}: {error}", path.display()))?;
            queue.push((true, source));
        }
    }
    Ok(selected.into_iter().collect())
}

pub fn front_route_modules(app: &Path) -> Result<Vec<PathBuf>, String> {
    let front = app.parent().filter(|path| !path.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let pages = front.join("pages");
    let mut pending = vec![(front.to_path_buf(), false)];
    if pages.is_dir() {
        pending.push((pages, true));
    }
    let mut modules = Vec::new();
    while let Some((dir, recursive)) = pending.pop() {
        let error = |err| format!("ace.route.module: {}: {err}", dir.display());
        for entry in std::fs::read_dir(&dir).map_err(error)? {
            let entry = entry.map_err(error)?;
            let path = entry.path();
            if recursive && entry.file_type().map_err(error)?.is_dir() {
                pending.push((path, true));
            } else if path != app
                && path.extension().is_some_and(|ext| ext == "at")
                && path.file_name().is_some_and(|name| {
                    // pac.at/package.at 是包声明/元数据文件，不是模块源。
                    name != "pac.at" && name != "package.at" && (recursive || name != "app.at")
                })
            {
                modules.push(path);
            }
        }
    }
    modules.sort();
    Ok(modules)
}

pub(super) type RouteModulePaths = BTreeMap<String, PathBuf>;

pub(super) fn front_package_units(
    app: &Path,
    source: &str,
    modules: &[PathBuf],
) -> Result<(Vec<PackageModuleInput>, RouteModulePaths), String> {
    front_package_units_with(app, source, modules, &(str::to_string as fn(&str) -> String))
}

/// 同 [`front_package_units`]，但每个单元的**原始源**先经 `rewrite`（内存态，不落盘、
/// 不改语料），再过包面 prep。桌面宿主用它前缀化相对 HTTP 地址——与 VM 桌面在
/// `build_dynamic_component` 前对前端源做的变换是同一个函数。
pub(super) fn front_package_units_with(
    app: &Path,
    source: &str,
    modules: &[PathBuf],
    rewrite: &(dyn Fn(&str) -> String + Sync),
) -> Result<(Vec<PackageModuleInput>, RouteModulePaths), String> {
    // PLAN-116（R-13）：多单元包面编译前过**包面 prep**——pac `dep` 的样式导入
    // （`use stylekit.styles: caption_text`）落成本地 `style` 声明并空白化导入行；
    // **不**内联 store/helper（多单元编译不允许重复 store）。
    let root = super::ace_source_prep::project_root_of(app);
    let unit = |id: String, source: String| {
        // PLAN-115 r2：纯 store 单元（只有 `store` 声明、没有 widget）由
        // `prepare_store_units` 处理；包面 prep 在消费单元上运行，避免把
        // store 声明/合同符号重复内联到声明单元本身。
        let is_store_unit = !source.contains("widget ")
            && source.lines().any(|line| line.trim_start().starts_with("store "));
        PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id,
            source: super::ace_widget_packages::normalize_legacy_json_import(if is_store_unit {
                // PLAN-1154（020 首错）：纯 store 单元不走完整包面 prep，但同样按
                // 116 R-20 的 VM 旧拼写规则归一顶层 helper 的结果位 `str` →
                // `Str`（`fn fmt_clock(sec float) str`），否则 store 作为
                // `app::<unit>` 独立模块编译时 owned 拼接被
                // `expected str, found Str` 拒。
                super::ace_source_prep::normalize_package_text_surface(
                    &super::ace_source_prep::normalize_store_helper_results(&rewrite(&source)),
                )
            } else {
                super::ace_source_prep::prepare_package_source(&root, &rewrite(&source))
            }),
            provider: None,
        }
    };
    let mut paths = BTreeMap::from([("app::app".to_string(), app.to_path_buf())]);
    let mut units = vec![unit("app".into(), source.into())];
    for module in modules {
        if let Some(id) = module.file_stem().and_then(|name| name.to_str()) {
            let source = crate::ui::ace_package_bridge::cache::read_watched_string(module)
                .map_err(|error| format!("ace.route.module: {}: {error}", module.display()))?;
            units.push(unit(id.into(), source));
            paths.insert(format!("app::{id}"), module.clone());
        }
    }
    Ok((units, paths))
}

/// PLAN-1166 T-06：产品入口的包单元解析（`load`/`load_app` 采用的同一条链），
/// 供页级 census 与 AC 包车道复验把"页面源"解析成 units 而不经 AV 投影。
pub fn ac_page_units(
    app: &Path,
    rewrite: &(dyn Fn(&str) -> String + Sync),
) -> Result<(Vec<PackageModuleInput>, String), String> {
    let source = crate::ui::ace_package_bridge::cache::read_watched_string(app)
        .map_err(|error| format!("ace.route.source: {}: {error}", app.display()))?;
    // PLAN-1097 T-03b P-01: the AC page entry carries the page's reachable
    // module closure, not every sibling page (an unrelated sibling's binding
    // failure would fail this page; see `ac_page_modules`).
    let modules = ac_page_modules(app, &source)?;
    let component_modules = ac_page_component_modules(app, &modules, &source)?;
    let (mut units, mut paths) = front_package_units_with(app, &source, &modules, rewrite)?;
    if !component_modules.is_empty() {
        // P-02: the page's `use components.<mod>` modules travel as the
        // sibling `components` package, so the binder resolves the dotted
        // path and the component's own bare imports inside that package.
        let front = front_dir_of(app);
        let root = super::ace_source_prep::project_root_of(app);
        let components_dir = front.join("components");
        for path in &component_modules {
            let relative = path.strip_prefix(&components_dir).unwrap_or(path);
            let id = relative.with_extension("").to_string_lossy().replace(['/', '\\'], ".");
            let raw = crate::ui::ace_package_bridge::cache::read_watched_string(path)
                .map_err(|error| format!("ace.route.module: {}: {error}", path.display()))?;
            units.push(PackageModuleInput {
                package: "components".into(),
                version: "1.0.0".into(),
                id: id.clone(),
                source: super::ace_source_prep::prepare_package_source(&root, &rewrite(&raw)),
                provider: None,
            });
            paths.insert(format!("components::{id}"), path.clone());
        }
    }
    // PLAN-1097 T-03b: fold authored/imported `style` declarations (literal,
// alias, parameterised call) into quoted literals before the AGE package
// face sees them (007's `style stat_value = section_title(…)`). The
// component prep had this pass inline; the package entry did not.
    let root = super::ace_source_prep::project_root_of(app);
    let units: Vec<_> = units
        .into_iter()
        .map(|mut unit| {
            // P-03 continued: type a module-fn `var x = []` local from its
            // homogeneous object-literal pushes, so the AGE return inference
            // sees the list element record (016's build_month_grid).
            unit.source = super::ace_source_prep::normalize_owned_text_lists(&unit.source);
            unit.source = super::ace_source_prep::infer_fn_list_locals(&unit.source);
            unit.source =
                super::ace_source_prep::fold_local_style_declarations(&unit.source, &root);
            unit
        })
        .collect();
    // PLAN-1097 T-03b: the AV package lanes desugar widget f-strings (backtick
    // and `f"…"` forms) for every unit; the AC page entry did not, so 002's
    // `` `Counter: ${.count}` `` failed in the lexer. Same single helper.
    let units = super::ace_package_units::desugar_units(units)?;
    let mut units = super::ace_source_prep::prepare_store_units(units);
    for unit in &mut units {
        unit.source = super::ace_source_prep::rewrite_vm_natives(&unit.source);
    }
    // PLAN-1174: project bare `var xs = []` store fields whose assignments
    // uniquely match a checked `GET -> []Record` contract in `src/back/api.at`
    // before `append_contract` collects `use back.api` imports.
    super::ace_back_api::project_store_http_lists(app, &mut units);
    // The page's backend contract travels with its units in the product chain
    // (`load_front_package`); the census/probe entry adds it here too, else
    // `use back.api` pages report a missing module.
    let _ = super::ace_back_api::append_contract(
        app,
        &mut units,
        super::ace_back_api::BackendTarget::Scoped,
    )?;
    let importers: Vec<(PathBuf, String, Vec<ComponentNode>)> = units
        .iter()
        .filter(|unit| unit.package == "app")
        .filter_map(|unit| {
            let nodes = route_candidates(unit, &units).ok()?;
            let path = paths
                .get(&format!("app::{}", unit.id))
                .cloned()
                .unwrap_or_else(|| app.to_path_buf());
            Some((path, unit.source.clone(), nodes))
        })
        .collect();
    for (path, source, nodes) in &importers {
        let _ = super::ace_widget_packages::append_widget_packages(path, source, nodes, &mut units)?;
    }
    Ok((units, "app::app".to_string()))
}

pub(super) fn package_candidates(source: &str) -> Result<Vec<ComponentNode>, String> {
    package_syntax(source).map(|syntax| {
        syntax.age_components.into_iter().map(|(node, _, _)| node).collect()
    })
}

pub(super) fn may_have_package_use_block(source: &str) -> bool {
    if !source.contains("use") || !source.contains('{') {
        return false;
    }
    let bytes = source.as_bytes();
    let mut i = 0;
    while i + 3 <= bytes.len() {
        if &bytes[i..i + 3] == b"use" {
            let prev_ok = i == 0
                || !(bytes[i - 1].is_ascii_alphanumeric()
                    || bytes[i - 1] == b'_'
                    || bytes[i - 1] == b'.');
            if prev_ok {
                let mut j = i + 3;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j > i + 3 && j < bytes.len() && bytes[j] == b'{' {
                    return true;
                }
            }
        }
        i += 1;
    }
    false
}

/// Collect the transitive `use`-reachable subset of `units` for `root` (plus
/// `root` itself, non-`app` packages, and `types`), avoiding N×N re-parsing of
/// unrelated sibling pages and stores.
pub(super) fn relevant_units_for(
    root: &PackageModuleInput,
    units: &[PackageModuleInput],
) -> Vec<PackageModuleInput> {
    let mut selected: BTreeSet<(String, String)> = BTreeSet::new();
    selected.insert((root.package.clone(), root.id.clone()));
    let mut queue: Vec<String> = vec![root.source.clone()];
    while let Some(src) = queue.pop() {
        for stmt in scan_use_statements(&src) {
            let module = stmt.module.as_str();
            let (pkg, id) = match module.split_once('.') {
                Some((p, m)) => (p, m),
                None => (root.package.as_str(), module),
            };
            for u in units {
                if ((u.package == pkg && u.id == id)
                    || (u.package == root.package && u.id == module))
                    && selected.insert((u.package.clone(), u.id.clone()))
                {
                    queue.push(u.source.clone());
                }
            }
        }
    }
    units
        .iter()
        .filter(|u| {
            selected.contains(&(u.package.clone(), u.id.clone()))
                || u.package != root.package
                || u.id == "types"
        })
        .cloned()
        .collect()
}

pub(super) fn route_candidates(
    unit: &PackageModuleInput,
    units: &[PackageModuleInput],
) -> Result<Vec<ComponentNode>, String> {
    route_syntax(unit, units)
        .map(|syntax| syntax.age_components.into_iter().map(|(node, _, _)| node).collect())
}

/// Phase 2 (`SP2-C`): Stub all `on` handler bodies via Tier A `ModuleItemTree` before calling
/// `project_age_package_unit`, avoiding full-file CST parsing of huge untouched handler bodies
/// during package discovery and non-routed leaf detection.
pub(super) fn route_candidates_skeleton(
    unit: &PackageModuleInput,
    units: &[PackageModuleInput],
) -> Result<Vec<ComponentNode>, String> {
    let keep = std::collections::BTreeSet::new();
    let stub_one = |u: &PackageModuleInput| -> PackageModuleInput {
        let key = format!("{}::{}", u.package, u.id);
        let src = match ace_core::source::item_tree::scan_module_item_tree(&key, &u.source) {
            Ok(tree) => ace_core::source::item_tree::stub_untouched_handlers(&u.source, &tree, &keep),
            Err(_) => u.source.clone(),
        };
        PackageModuleInput {
            package: u.package.clone(),
            version: u.version.clone(),
            id: u.id.clone(),
            source: src,
            provider: u.provider.clone(),
        }
    };
    let stub_unit = stub_one(unit);
    let stub_units: Vec<PackageModuleInput> = units.iter().map(stub_one).collect();
    ace_core::source::packages::project_age_package_unit_skeleton(
        &stub_unit.source,
        &stub_unit.package,
        &stub_units,
        &[PACKAGES_CAPABILITY.to_string()],
        FrontBudget::WORK_OWNED_64MIB,
    )
    .map(|syntax| syntax.age_components.into_iter().map(|(node, _, _)| node).collect())
    .map_err(package_diagnostics)
}

pub(super) fn route_syntax(
    unit: &PackageModuleInput,
    units: &[PackageModuleInput],
) -> Result<PackageSyntax, String> {
    project_age_package_unit(
        &unit.source,
        &unit.package,
        units,
        &[PACKAGES_CAPABILITY.to_string()],
        FrontBudget::WORK_OWNED_64MIB,
    )
    .map_err(package_diagnostics)
}

pub(super) fn package_syntax(source: &str) -> Result<PackageSyntax, String> {
    parse_package_source_age(
        source,
        &[PACKAGES_CAPABILITY.to_string()],
        FrontBudget::WORK_OWNED_64MIB,
        &ComponentScenario {
            instances: 0,
            ops: Vec::new(),
        },
        0,
    )
    .map_err(package_diagnostics)
}

fn package_diagnostics(diagnostics: Vec<ace_core::atom_text::Diagnostic>) -> String {
    diagnostics.into_iter()
        .map(|d| format!("{}: {}", d.code, d.message))
        .collect::<Vec<_>>()
        .join(", ")
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct RouteTable {
    root: String,
    outlet_after: usize,
    routes: Vec<Route>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct Route {
    pub pattern: String,
    pub module: String,
    pub page: Result<String, String>,
    segments: Vec<Segment>,
}

#[derive(Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum Segment {
    Literal(String),
    Param(String),
}

impl RouteTable {
    pub fn from_root(
        root: &ComponentNode,
        units: &[PackageModuleInput],
        entry: &PackageModuleInput,
        validate_pages: bool,
    ) -> Result<Option<Self>, String> {
        let mut patterns = BTreeSet::new();
        let routes = root
            .members
            .iter()
            .filter(|row| row.role == "route")
            .map(|row| {
                let context = format!(
                    "{}::{} @{}..{}",
                    entry.package, entry.id, row.span.start, row.span.end
                );
                let pattern: String = serde_json::from_str(&row.name).map_err(|_| {
                    format!("ace.route.pattern: {context}: invalid path {}", row.name)
                })?;
                let segments = parse_pattern(&pattern).ok_or_else(|| {
                    format!("ace.route.pattern: {context}: invalid path {pattern:?}")
                })?;
                if !patterns.insert(pattern.clone()) {
                    return Err(format!(
                        "ace.route.pattern: {context}: duplicate path {pattern:?}"
                    ));
                }

                let module = row.text.clone().ok_or_else(|| {
                    format!("ace.route.module: {context}: path {pattern:?} has no module")
                })?;
                let page = resolve_page(units, entry, &module, validate_pages).map_err(|reason| {
                    format!("ace.route.page: path {pattern:?} module {module:?}: {reason}")
                });
                Ok(Route {
                    pattern,
                    module,
                    page,
                    segments,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        if routes.is_empty() {
            return Ok(None);
        }
        Ok(Some(Self {
            root: format!("{}::{}", entry.package, entry.id),
            outlet_after: outlet_position(root)?,
            routes,
        }))
    }

    pub fn outlet_after(&self) -> usize {
        self.outlet_after
    }

    pub fn routes(&self) -> &[Route] {
        &self.routes
    }

    pub fn entry_units(
        &self,
        units: &[PackageModuleInput],
        entry: &str,
    ) -> Vec<PackageModuleInput> {
        let package = entry.split_once("::").map(|(package, _)| package);
        let (selected, dependencies): (Vec<_>, Vec<_>) = units
            .iter()
            .filter(|unit| {
                let key = format!("{}::{}", unit.package, unit.id);
                key == entry
                    || (key != self.root
                        && (Some(unit.package.as_str()) != package
                            || !self.routes.iter().any(|route| route.module == unit.id)))
            })
            .partition(|unit| format!("{}::{}", unit.package, unit.id) == entry);
        selected.into_iter().chain(dependencies).cloned().collect()
    }

    pub fn resolve(&self, path: &str) -> Result<(&Route, BTreeMap<String, String>), String> {
        let parts = path_segments(path);
        if let Some(parts) = parts {
            for route in &self.routes {
                if route.segments.len() != parts.len() {
                    continue;
                }
                let mut params = BTreeMap::new();
                if route
                    .segments
                    .iter()
                    .zip(&parts)
                    .all(|(segment, value)| match segment {
                        Segment::Literal(expected) => expected == *value,
                        Segment::Param(name) => {
                            params.insert(name.clone(), (*value).to_string());
                            true
                        }
                    })
                {
                    return Ok((route, params));
                }
            }
        }
        Err(format!("ace.route.no-match: no route for {path:?}"))
    }
}

fn outlet_position(root: &ComponentNode) -> Result<usize, String> {
    use ace_core::source::age_component::ComponentViewItem;
    let mut items: Vec<_> = root.view.tree.iter().rev().collect();
    let mut seen = 0;
    let mut outlet = None;
    while let Some(item) = items.pop() {
        match item {
            ComponentViewItem::Text(_) => seen += 1,
            ComponentViewItem::Element(element) => {
                if element.tag == "text" {
                    seen += 1;
                }
                if element.tag == "outlet" && outlet.replace(seen).is_some() {
                    return Err(format!(
                        "ace.route.outlet: {} declares multiple outlets",
                        root.name.name
                    ));
                }
                items.extend(element.items.iter().rev());
            }
            ComponentViewItem::Cond(condition) => {
                items.extend(condition.else_items.iter().rev());
                items.extend(condition.then_items.iter().rev());
            }
            ComponentViewItem::For(_) | ComponentViewItem::Entry(_) => {}
        }
    }
    outlet.ok_or_else(|| format!("ace.route.outlet: {} requires an outlet", root.name.name))
}

fn path_segments(path: &str) -> Option<Vec<&str>> {
    let tail = path.strip_prefix('/')?;
    if tail.is_empty() {
        return Some(Vec::new());
    }
    let parts: Vec<_> = tail.split('/').collect();
    parts.iter().all(|part| !part.is_empty()).then_some(parts)
}

fn parse_pattern(pattern: &str) -> Option<Vec<Segment>> {
    let mut params = BTreeSet::new();
    path_segments(pattern)?
        .into_iter()
        .map(|part| {
            if let Some(name) = part.strip_prefix(':') {
                let mut chars = name.chars();
                if !chars
                    .next()
                    .is_some_and(|ch| ch.is_ascii_alphabetic() || ch == '_')
                    || !chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
                    || !params.insert(name)
                {
                    return None;
                }
                Some(Segment::Param(name.to_string()))
            } else {
                Some(Segment::Literal(part.to_string()))
            }
        })
        .collect()
}

fn resolve_page(
    units: &[PackageModuleInput],
    entry: &PackageModuleInput,
    alias: &str,
    validate_page: bool,
) -> Result<String, String> {
    let id = format!("{}::{alias}", entry.package);
    let mut targets = units
        .iter()
        .filter(|unit| unit.package == entry.package && unit.id == alias);
    let target = targets
        .next()
        .ok_or_else(|| format!("{id}: module is missing"))?;
    if targets.next().is_some() {
        return Err(format!("{id}: module is ambiguous"));
    }
    if target.id == entry.id {
        return Err(format!("{id}: page refers to the app entry"));
    }
    if validate_page {
        let components = route_candidates(target, units)
            .map_err(|reason| format!("{id}: projection failed: {reason}"))?;
        if page_widget(&components).is_none() {
            return Err(format!("{id}: module has no page widget with a view"));
        }
    }
    Ok(id)
}

fn page_widget(candidates: &[ComponentNode]) -> Option<&ComponentNode> {
    candidates.first().filter(|node| node.view.exits.iter().any(|exit| exit.kind == "view"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = include_str!("../../tests/fixtures/plan124/app.at");
    const KANBAN: &str = include_str!("../../tests/fixtures/plan124/kanban.at");
    const BOARD: &str = include_str!("../../tests/fixtures/plan124/board.at");

    #[test]
    fn authored_front_resolves_nested_pages_and_source_paths() {
        let project = tempfile::tempdir().unwrap();
        let front = project.path().join("src/front");
        let pages = front.join("pages/nested");
        std::fs::create_dir_all(&pages).unwrap();
        let app = front.join("app.at");
        std::fs::write(&app, KANBAN).unwrap();
        std::fs::write(front.join("pac.at"), "ignored").unwrap();
        std::fs::write(pages.join("board.at"), BOARD).unwrap();
        std::fs::write(pages.join("index.ts"), "ignored").unwrap();
        let modules = front_route_modules(&app).unwrap();
        assert_eq!(modules, [pages.join("board.at")]);
        let (units, paths) = front_package_units(&app, KANBAN, &modules).unwrap();
        assert_eq!(paths["app::app"], app);
        assert_eq!(paths["app::board"], modules[0]);
        let table = routes(&units);
        assert_eq!(table.routes()[0].page.as_deref(), Ok("app::board"));
    }

    #[test]
    fn the_ac_page_entry_keeps_only_the_reachable_module_closure() {
        let project = tempfile::tempdir().unwrap();
        let front = project.path().join("src/front");
        let pages = front.join("pages");
        std::fs::create_dir_all(&pages).unwrap();
        let page = pages.join("entry.at");
        std::fs::write(
            &page,
            "widget Entry {\n    use helper: add_one\n    model { x int = 0 }\n    view { text \"x\" {} }\n}\n",
        )
        .unwrap();
        std::fs::write(pages.join("helper.at"), "fn add_one(x int) int { return x + 1 }\n").unwrap();
        std::fs::write(
            pages.join("unrelated.at"),
            "widget Unrelated {\n    model { y int = 0 }\n    view { text \"y\" {} }\n}\n",
        )
        .unwrap();
        let source = std::fs::read_to_string(&page).unwrap();
        let modules = ac_page_modules(&page, &source).unwrap();
        assert_eq!(modules, [pages.join("helper.at")]);
    }

    #[test]
    fn a_routed_page_keeps_the_whole_authored_page_set() {
        let project = tempfile::tempdir().unwrap();
        let front = project.path().join("src/front");
        let pages = front.join("pages");
        std::fs::create_dir_all(&pages).unwrap();
        let app = front.join("app.at");
        let routed = "widget Shell {\n    routes {\n        \"/a\" -> use alpha\n        \"/b\" -> use beta\n    }\n    view { text \"shell\" {} }\n}\n";
        std::fs::write(&app, routed).unwrap();
        std::fs::write(pages.join("alpha.at"), "widget Alpha { view { text \"a\" {} } }\n").unwrap();
        std::fs::write(pages.join("beta.at"), "widget Beta { view { text \"b\" {} } }\n").unwrap();
        let modules = ac_page_modules(&app, routed).unwrap();
        assert!(modules.iter().any(|path| path.ends_with("alpha.at")));
        assert!(modules.iter().any(|path| path.ends_with("beta.at")));
    }

    #[test]
    fn component_imports_travel_as_the_components_package() {
        let project = tempfile::tempdir().unwrap();
        let front = project.path().join("src/front");
        let components = front.join("components");
        std::fs::create_dir_all(&components).unwrap();
        let page = front.join("app.at");
        std::fs::write(
            &page,
            "use components.fs_util: valid_name\nwidget App {\n    model { ok bool = false }\n    view { text \"ok\" {} }\n}\n",
        )
        .unwrap();
        std::fs::write(
            components.join("fs_util.at"),
            "pub fn valid_name(name str) bool {\n    return name.len() > 0\n}\n",
        )
        .unwrap();
        let (units, entry) = ac_page_units(&page, &|src| src.to_string()).unwrap();
        assert_eq!(entry, "app::app");
        assert!(
            units.iter().any(|unit| unit.package == "components" && unit.id == "fs_util"),
            "the `components.fs_util` import must travel as the components package"
        );
    }

    #[test]
    fn type_only_front_supports_stay_in_the_page_closure() {
        let project = tempfile::tempdir().unwrap();
        let front = project.path().join("src/front");
        let pages = front.join("pages");
        std::fs::create_dir_all(&pages).unwrap();
        let page = pages.join("entry.at");
        std::fs::write(
            &page,
            "widget Entry {\n    msg { Load }\n    model { x int = 0 }\n    on { .Load -> { .x = 1 } }\n    view { text \"x\" {} }\n}\n",
        )
        .unwrap();
        std::fs::write(front.join("types.at"), "type Row {\n    x int\n}\n").unwrap();
        let source = std::fs::read_to_string(&page).unwrap();
        let modules = ac_page_modules(&page, &source).unwrap();
        assert!(
            modules.iter().any(|path| path.ends_with("types.at")),
            "a type-only front support is visible to the page even without a use line"
        );
    }

    fn unit(id: &str, source: &str) -> PackageModuleInput {
        PackageModuleInput {
            package: "fixture".into(),
            version: "1.0.0".into(),
            id: id.into(),
            source: source.into(),
            provider: None,
        }
    }

    fn routes(units: &[PackageModuleInput]) -> RouteTable {
        let shell = &units[0];
        let candidates = package_candidates(&shell.source).unwrap();
        RouteTable::from_root(&candidates[0], units, shell, true)
            .unwrap()
            .expect("route rows")
    }

    #[test]
    fn project_reader_aliases_parameters_and_independent_errors() {
        let units = [
            unit("app", APP),
            unit(
                "bookshelf",
                include_str!("../../tests/fixtures/plan124/bookshelf.at"),
            ),
            unit(
                "book_detail",
                include_str!("../../tests/fixtures/plan124/book_detail.at"),
            ),
            unit(
                "settings",
                include_str!("../../tests/fixtures/plan124/settings.at"),
            ),
            unit(
                "reading",
                include_str!("../../tests/fixtures/plan124/reading.at"),
            ),
            unit(
                "chapter_math",
                include_str!("../../tests/fixtures/plan124/chapter_math.at"),
            ),
            unit(
                "broken",
                include_str!("../../tests/fixtures/plan124/broken.at"),
            ),
        ];
        let table = routes(&units);
        assert_eq!(table.routes().len(), 6);
        let (first, parameters) = table.resolve("/").unwrap();
        assert_eq!(first.page.as_deref(), Ok("fixture::bookshelf"));
        assert!(parameters.is_empty());

        let (detail, parameters) = table.resolve("/book/17").unwrap();
        assert_eq!(detail.page.as_deref(), Ok("fixture::book_detail"));
        assert_eq!(parameters.get("id").map(String::as_str), Some("17"));

        for (path, diagnostic) in [
            ("/missing", "module is missing"),
            ("/broken", "has no page widget"),
        ] {
            let (route, _) = table.resolve(path).unwrap();
            let error = route.page.as_ref().unwrap_err();
            assert!(
                error.contains(path) && error.contains(diagnostic),
                "{error}"
            );
        }
        assert!(table
            .resolve("/book")
            .unwrap_err()
            .contains("ace.route.no-match"));
        assert_eq!(
            table.resolve("/settings").unwrap().0.page.as_deref(),
            Ok("fixture::settings")
        );
    }

    #[test]
    fn project_kanban_shell_and_legacy_single_page() {
        let units = [unit("app", KANBAN), unit("board", BOARD)];
        assert_eq!(
            routes(&units).resolve("/").unwrap().0.page.as_deref(),
            Ok("fixture::board")
        );

        let page = &units[1];
        let candidates = package_candidates(&page.source).unwrap();
        assert!(RouteTable::from_root(&candidates[0], &units, page, true)
            .unwrap()
            .is_none());
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(super) enum RouteAction {
    Push(Vec<RoutePart>),
    Back,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(super) enum RoutePart {
    Literal(String),
    IntField(String),
}

pub(super) enum RouteNavigation {
    Push(String),
    Back,
}

impl RouteAction {
    pub fn literal(path: String) -> Self {
        Self::Push(vec![RoutePart::Literal(path)])
    }

    pub fn native(
        &self,
        state: &[(String, super::ace_state_bridge::AceStateValue)],
    ) -> Result<RouteNavigation, String> {
        use super::ace_state_bridge::AceStateValue;
        match self {
            Self::Back => Ok(RouteNavigation::Back),
            Self::Push(parts) => {
                let mut path = String::new();
                for part in parts {
                    match part {
                        RoutePart::Literal(text) => path.push_str(text),
                        RoutePart::IntField(field) => {
                            let Some((_, AceStateValue::Int(value))) =
                                state.iter().find(|(name, _)| name == field)
                            else {
                                return Err(format!(
                                    "ace.route.push: {field:?} has no live int state"
                                ));
                            };
                            path.push_str(&value.to_string());
                        }
                    }
                }
                Ok(RouteNavigation::Push(path))
            }
        }
    }

    pub fn vue(&self) -> String {
        match self {
            Self::Back => "aceRouter.back()".into(),
            Self::Push(parts) => {
                let path = parts
                    .iter()
                    .map(|part| match part {
                        RoutePart::Literal(text) => {
                            serde_json::to_string(text).expect("serialize path segment")
                        }
                        RoutePart::IntField(field) => format!("String({field}.value)"),
                    })
                    .collect::<Vec<_>>()
                    .join(" + ");
                format!("aceRouter.push({path})")
            }
        }
    }
}

pub(super) struct RouteSource {
    pub source: String,
    pub live_source: Option<String>,
    pub legacy_only: bool,
    pub commands: BTreeMap<String, RouteAction>,
    pub has_init: bool,
    /// PLAN-120：是否接入 Vue Router。导入同包 Store 的无路由应用持有应用级
    /// Store 但没有路由器，此时为假。
    pub router: bool,
    pub web_params: BTreeMap<String, (String, String)>,
}

pub(super) fn prepare_page(
    source: &str,
    candidates: &[ComponentNode],
    native_params: Option<&BTreeMap<String, String>>,
) -> Result<RouteSource, String> {
    prepare_page_with_mode(source, candidates, native_params, true)
}

pub(super) fn prepare_non_routed_page(
    source: &str,
    candidates: &[ComponentNode],
) -> Result<RouteSource, String> {
    prepare_page_with_mode(source, candidates, None, false)
}

fn find_handler_span(source: &str, msg: &str) -> Option<std::ops::Range<usize>> {
    let bare = format!(".{msg} ->");
    let pos = source.find(&bare).or_else(|| {
        let with_params = format!(".{msg}(");
        let start = source.find(&with_params)?;
        let bytes = source.as_bytes();
        let mut paren_depth = 0i32;
        let mut idx = start + with_params.len() - 1;
        while idx < bytes.len() {
            match bytes[idx] {
                b'(' => paren_depth += 1,
                b')' => {
                    paren_depth -= 1;
                    if paren_depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
            idx += 1;
        }
        source[idx..].find("->").map(|_| start)
    })?;
    let brace_rel = source[pos..].find('{')?;
    let open = pos + brace_rel;
    let bytes = source.as_bytes();
    let mut depth = 0i32;
    let mut k = open;
    while k < bytes.len() {
        match bytes[k] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            _ => {}
        }
        k += 1;
    }
    Some(pos..(k + 1).min(source.len()))
}

fn prepare_page_with_mode(
    source: &str,
    candidates: &[ComponentNode],
    native_params: Option<&BTreeMap<String, String>>,
    routed: bool,
) -> Result<RouteSource, String> {
    use ace_core::source::ast::{Arg, ExprKind};

    let widget = page_widget(candidates)
        .ok_or_else(|| "module has no page widget with a view".to_string())?;
    let mut replacements = Vec::new();
    let mut flat_navigation = Vec::new();
    let mut legacy_only = false;
    // PLAN-105 W111：文本定位游标——resolver 对重复 `router.param` 调用的
    // expr.span 可能重复（实测两处同 span），按“上次命中之后”递进定位。
    let mut param_search_from = 0usize;
    let mut commands = BTreeMap::new();
    let mut web_params = BTreeMap::new();
    let mut initialize = false;
    for handler in &widget.handlers {
        initialize |= handler.msg == "Init";
        // PLAN-105 W111（落地适配）：AGE 投影的 span 属解析期坐标（脱糖后与
        // 原源**必然可能偏移**）——handler 体一律按 `.msg ->` 文本定位
        // （花括号配平），不信任解析 span。
        let mut span = handler.span.start as usize..handler.span.end as usize;
        if let Some(found) = find_handler_span(source, &handler.msg) {
            span = found;
        }
        if native_params.is_none() && handler.params.is_empty() {
            use ace_core::source::age_component::ComponentStmt;
            if let [ComponentStmt::Navigate { destination, .. }] = handler.stmts.as_slice() {
                let command = match destination {
                    Some(path) => push_parts(path, widget).ok().map(RouteAction::Push),
                    None => Some(RouteAction::Back),
                };
                if let Some(command) = command {
                    commands.insert(handler.msg.clone(), command);
                    flat_navigation.push((span, format!(".{} -> {{}}", handler.msg)));
                    continue;
                }
            }
        }
        if handler.body_foreign {
            let body = source[span.clone()]
                .split_once("->")
                .map(|(_, tail)| tail.trim())
                .and_then(|tail| tail.strip_prefix('{')?.strip_suffix('}'))
                .map(str::trim)
                .unwrap_or("");
            if let Some(command) = route_command(body, widget)? {
                legacy_only = true;
                commands.insert(handler.msg.clone(), command);
                replacements.push((span, format!(".{} -> {{}}", handler.msg)));
            } else if routed {
                return Err(format!("ace.route.handler: handler {:?} contains a call outside the checked route commands (body: {body:?})", handler.msg));
            }
        }
        // PLAN-105 W111（落地适配）：router 交互调用在落地后的解析器里是
        // ComponentStmt::Call（不再是 body_foreign）——语句 span 属解析期
        // 坐标（脱糖后与原源可能有偏移），故按**结构渲染回原文**再定位替换，
        // 语义与 124/125 期的 body_foreign 剥离一致。
        for stmt in &handler.stmts {
            let ace_core::source::age_component::ComponentStmt::Call { call, .. } = stmt
            else {
                continue;
            };
            let ExprKind::MethodCall { recv, name, args, .. } = &call.kind else {
                continue;
            };
            let ExprKind::Var(owner) = &recv.kind else {
                continue;
            };
            if owner.name != "router" {
                continue;
            }
            let rendered_args = args
                .iter()
                .map(|a| match a {
                    Arg::Pos(e) | Arg::MovePos(e) => render_router_arg(e),
                    Arg::Named { value, .. } => render_router_arg(value),
                })
                .collect::<Vec<_>>()
                .join(", ");
            let text = format!("router.{}({})", name.name, rendered_args);
            if let Some(command) = route_command(&text, widget)? {
                legacy_only = true;
                commands.insert(handler.msg.clone(), command);
                if let Some(pos) = source.find(&text) {
                    replacements.push((pos..pos + text.len(), String::new()));
                }
            } else {
                return Err(format!(
                    "ace.route.handler: handler {:?} contains a call outside the checked route commands (call: {text:?})",
                    handler.msg
                ));
            }
        }
        for assign in &handler.assigns {
            let field_type = widget
                .fields
                .iter()
                .find(|field| field.name == assign.field)
                .map(|field| field.ty.as_str());
            let mut expressions = vec![(&assign.rhs, None)];
            while let Some((expr, int_conversion)) = expressions.pop() {
                match &expr.kind {
                    ExprKind::Method { recv, name, args }
                    | ExprKind::MethodCall { recv, name, args, .. }
                        if matches!(&recv.kind, ExprKind::Var(owner) if owner.name == "router")
                            && name.name == "param" =>
                    {
                        let [Arg::Pos(arg)] = args.as_slice() else {
                            return Err(
                                "ace.route.param: expected router.param with one literal key"
                                    .into(),
                            );
                        };
                        let ExprKind::StrLit(key) = &arg.kind else {
                            return Err("ace.route.param: expected a literal parameter key".into());
                        };
                        let kind = match field_type {
                            Some("int" | "i32") => "int",
                            Some("str") if int_conversion.is_none() => "str",
                            _ => {
                                return Err(format!(
                                    "ace.route.param: invalid destination field {:?}",
                                    assign.field
                                ))
                            }
                        };
                        let literal = if let Some(params) = native_params {
                            let value = params.get(key).ok_or_else(|| {
                                format!("ace.route.param: path does not bind {key:?}")
                            })?;
                            if kind == "int" {
                                value.parse::<i32>().map(|number| number.to_string()).map_err(|_| {
                                    format!("ace.route.param: value {value:?} for {key:?} is outside int range")
                                })?
                            } else {
                                serde_json::to_string(value).map_err(|e| e.to_string())?
                            }
                        } else {
                            let name = format!("ace_route_parameter_{}", web_params.len());
                            if widget.fields.iter().any(|field| field.name == name) {
                                return Err(format!(
                                    "ace.route.param: generated field {name:?} is reserved"
                                ));
                            }
                            web_params.insert(name.clone(), (key.clone(), kind.to_string()));
                            format!(".{name}")
                        };
                        // PLAN-105 W111：解析期坐标（脱糖后）与原源可能偏移——
                        // 按 `router.param(<key>)` 文本定位替换（找不到才回退 span）。
                        let param_text = format!("router.param({key:?})");
                        let range = match source[param_search_from..].find(&param_text) {
                            Some(rel) => {
                                let pos = param_search_from + rel;
                                let mut end = pos + param_text.len();
                                if int_conversion.is_some() {
                                    let tail = &source[end..];
                                    let trimmed = tail.trim_start();
                                    let conversion = trimmed.strip_prefix(".to_int")
                                        .and_then(|tail| tail.trim_start().strip_prefix('('))
                                        .and_then(|tail| tail.trim_start().strip_prefix(')'))
                                        .ok_or("ace.route.param: could not locate the integer conversion")?;
                                    end = source.len() - conversion.len();
                                }
                                param_search_from = end;
                                pos..end
                            }
                            None => {
                                let span = int_conversion.unwrap_or(expr.span);
                                let a = span.start as usize;
                                let b = span.end as usize;
                                if b <= source.len() { a..b } else { a..a }
                            }
                        };
                        replacements.push((range, literal));
                    }
                    ExprKind::Method { recv, name, args }
                    | ExprKind::MethodCall { recv, name, args, .. }
                        if name.name == "to_int" && args.is_empty() =>
                    {
                        // The route supplies an already checked integer.
                        // Consume the conversion together with a direct param read.
                        if matches!(&recv.kind,
                            ExprKind::Method { recv, name, .. }
                            | ExprKind::MethodCall { recv, name, .. }
                            if name.name == "param"
                                && matches!(&recv.kind, ExprKind::Var(owner) if owner.name == "router"))
                        {
                            expressions.push((recv.as_ref(), Some(expr.span)));
                        }
                    }
                    ExprKind::Binary { lhs, rhs, .. } => {
                        expressions.extend([(lhs.as_ref(), None), (rhs.as_ref(), None)])
                    }
                    ExprKind::Unary { operand, .. } => expressions.push((operand.as_ref(), None)),
                    ExprKind::Call { args, .. } => {
                        expressions.extend(args.iter().map(|arg| (match arg {
                            Arg::Pos(value) | Arg::MovePos(value) | Arg::Named { value, .. } => {
                                value
                            }
                        }, None)));
                    }
                    _ => {}
                }
            }
        }
    }
    if !web_params.is_empty() {
        let first_field = widget
            .fields
            .first()
            .ok_or_else(|| "ace.route.param: missing model".to_string())?;
        // PLAN-105 W111：解析期坐标可能越原源界——插到 model 块文本处（原源）。
        let mut start = first_field.span.start as usize;
        if start > source.len() {
            start = source.find("var ").unwrap_or(source.len());
        }
        let mut declarations = String::new();
        for (field, (_, kind)) in &web_params {
            let initial = if kind == "int" { "0" } else { "\"\"" };
            declarations.push_str(&format!("var {field} {kind} = {initial}\n"));
        }
        replacements.push((start..start, declarations));
    }
    let live_source = (!flat_navigation.is_empty()).then(|| apply_route_edits(source, replacements.clone()));
    replacements.extend(flat_navigation);
    Ok(RouteSource {
        source: apply_route_edits(source, replacements),
        live_source,
        legacy_only,
        commands,
        has_init: initialize,
        router: true,
        web_params,
    })
}

fn apply_route_edits(source: &str, mut replacements: Vec<(std::ops::Range<usize>, String)>) -> String {
    let mut rewritten = source.to_string();
    // PLAN-105 W111（落地适配）：解析期坐标与原源可能偏移（AGE 脱糖）——
    // 越界替换直接丢弃（文本定位路径已在产替换前锚定原源坐标）。
    replacements.retain(|(range, _)| range.end <= rewritten.len());
    replacements.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    // 重叠防护：按 start 降序应用，新 range 的 end 不得超过上一个已应用
    // range 的 start（Call-strip 与 body_foreign 剥离同指一个 handler 时，
    // 内层已替换、外层整段跳过）。
    let mut applied_floor = rewritten.len();
    for (range, replacement) in replacements {
        if range.end > applied_floor {
            continue;
        }
        rewritten.replace_range(range.clone(), &replacement);
        applied_floor = applied_floor.min(range.start);
    }
    rewritten
}


/// PLAN-105 W111：router 交互实参的结构渲染（喂回 `route_command` 的文本
/// 解析器：字符串字面量 / `+` 拼接 / `self.<int 字段>.to_string()`）。
fn render_router_arg(expr: &ace_core::source::ast::Expr) -> String {
    match &expr.kind {
        ace_core::source::ast::ExprKind::StrLit(v) => format!("{v:?}"),
        ace_core::source::ast::ExprKind::Binary {
            op: ace_core::source::ast::BinOp::Add,
            lhs,
            rhs,
        } => format!("{} + {}", render_router_arg(lhs), render_router_arg(rhs)),
        ace_core::source::ast::ExprKind::MethodCall {
            recv,
            name,
            args,
            ..
        } if name.name == "to_string" && args.is_empty() =>
        {
            if let ace_core::source::ast::ExprKind::Field { base, name } = &recv.kind {
                // AutoLang 源形态是 `.field`（点前缀字段引用）。
                let _ = base;
                return format!(".{}.to_string()", name.name);
            }
            format!("{}.to_string()", render_router_arg(recv))
        }
        _ => String::new(),
    }
}

fn route_command(body: &str, widget: &ComponentNode) -> Result<Option<RouteAction>, String> {
    let Some(call) = body.strip_prefix("router.") else {
        return Ok(None);
    };
    if call == "back()" {
        return Ok(Some(RouteAction::Back));
    }
    let Some(argument) = call
        .strip_prefix("push(")
        .and_then(|tail| tail.strip_suffix(')'))
    else {
        return Ok(None);
    };
    if let Ok(path) = serde_json::from_str::<String>(argument.trim()) {
        return Ok(Some(RouteAction::literal(path)));
    }
    let probe = format!(
        "widget RouteValue {{\nmsg {{ Check }}\nmodel {{ var path str = \"\" }}\nview {{ text \"route\" }}\non {{ .Check -> {{ .path = {argument} }} }}\n}}"
    );
    let nodes = project_component_candidates(&probe)
        .map_err(|_| "ace.route.push: could not project the destination expression".to_string())?;
    let [node] = nodes.as_slice() else {
        return Err("ace.route.push: expected one destination expression".into());
    };
    let [handler] = node.handlers.as_slice() else {
        return Err("ace.route.push: expected one destination expression".into());
    };
    let [assign] = handler.assigns.as_slice() else {
        return Err("ace.route.push: expected one destination expression".into());
    };
    if handler.body_foreign {
        return Err("ace.route.push: expected one destination expression".into());
    }
    Ok(Some(RouteAction::Push(push_parts(&assign.rhs, widget)?)))
}

fn push_parts(
    expr: &ace_core::source::ast::Expr,
    widget: &ComponentNode,
) -> Result<Vec<RoutePart>, String> {
    use ace_core::source::ast::{BinOp, ExprKind};
    let mut items = vec![expr];
    let mut output = Vec::new();
    while let Some(expr) = items.pop() {
        match &expr.kind {
            ExprKind::StrLit(value) => output.push(RoutePart::Literal(value.clone())),
            ExprKind::Binary {
                op: BinOp::Add,
                lhs,
                rhs,
            } => {
                items.extend([rhs.as_ref(), lhs.as_ref()]);
            }
            ExprKind::Method { recv, name, args } | ExprKind::MethodCall { recv, name, args, .. }
                if name.name == "to_string" && args.is_empty() =>
            {
                let ExprKind::Field { base, name } = &recv.kind else {
                    return Err(
                        "ace.route.push: expected an int model field before .to_string()".into(),
                    );
                };
                let is_model = matches!(&base.kind, ExprKind::Var(owner) if owner.name == "self");
                if !is_model
                    || !widget.fields.iter().any(|field| {
                        field.name == name.name && matches!(field.ty.as_str(), "int" | "i32")
                    })
                {
                    return Err(format!(
                        "ace.route.push: expected int model field {:?}",
                        name.name
                    ));
                }
                output.push(RoutePart::IntField(name.name.clone()));
            }
            _ => {
                return Err("ace.route.push: expected string segments or int model fields converted with .to_string()".into());
            }
        }
    }
    Ok(output)
}

#[cfg(test)]
mod store_text_surface_tests {
    use super::front_package_units_with;

    #[test]
    fn store_unit_normalizes_helper_results_and_text_locals_keeping_borrowed_params() {
        let dir = tempfile::tempdir().unwrap();
        let front = dir.path().join("src/front");
        std::fs::create_dir_all(&front).unwrap();
        let app_at = front.join("app.at");
        let store_at = front.join("downloads_store.at");
        let app_src = r#"use downloads_store: DownloadsStore

widget App {
    view {
        col {
            text "ok" {}
        }
    }
}
"#;
        let store_src = r#"fn helper(u str) str {
    var rest str = u
    return rest
}

store DownloadsStore {
    model {
        var name str = ""
    }
    msg { Init }
    on {
        .Init -> {
            .name = helper("abc")
        }
    }
}
"#;
        std::fs::write(&app_at, app_src).unwrap();
        std::fs::write(&store_at, store_src).unwrap();
        let (units, _) =
            front_package_units_with(&app_at, app_src, &[store_at], &|s| s.to_string()).unwrap();
        let store_unit = units
            .iter()
            .find(|u| u.id == "downloads_store")
            .expect("store unit");
        assert!(
            store_unit.source.contains("fn helper(u str) Str {"),
            "expected Str return type: {}",
            store_unit.source
        );
        assert!(
            store_unit.source.contains("var rest Str = u"),
            "expected Str local type: {}",
            store_unit.source
        );
    }
}
