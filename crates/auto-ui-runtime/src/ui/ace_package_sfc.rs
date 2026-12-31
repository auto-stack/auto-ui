//! PLAN-980 ④-A #3：**AGE `view` 树 → Vue `<template>`** 的完整 SFC 生成。
//!
//! 输入=包闭包（单元集合 + 入口）。bin 面：
//! * 模板：入口 unit 的组件面候选（`ComponentViewItem`）逐项渲染为 Vue 模板
//!   （`col/row→div`、`button/text/input` 保拼写；`style:`→`class`；
//!   `onclick/oninput`→`@click/@input` 指向生成的事件函数；文本叶=字面量或 `{{ expr }}`）。
//! * 脚本：`PackageFragmentLane` 发射 handler 的赋值 RHS 与被调 helper 函数体
//!   （同一份 976 片段文本；lane 局部名改写为 Vue ref），model 字段= `ref(初值)`。
//!
//! 平铺空载荷处理器沿赋值车道复放。结构化处理器使用完整受检语句。
//! 鼠标绑定在浏览器换算为 f32 后按声明顺序传参。
use ace_core::source::age_package::AgePackageComponent;
use ace_core::source::age_component::{ComponentClassPart, ComponentNode, ComponentViewElement};
use ace_core::source::packages::PackageModuleInput;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use super::ace_route::{
    front_package_units, package_candidates, prepare_non_routed_page, prepare_page,
    route_candidates, RouteSource, RouteTable,
};
pub use super::ace_route::front_route_modules;
use super::ace_svg;
use ace_core::source::age_package::{FILE_LIST_BINDING, FILE_MUTATE_BINDING, FILE_OPEN_BINDING, WIDGET_CONTEXT_BINDING};
use super::ace_widget_packages::append_widget_packages;

use crate::ui::ace_package_lane::PackageFragmentLane;
use crate::ui::ace_widget_props::conditional_classes;

fn checked_host_members(members: &[ace_core::source::age_component::ComponentMemberRow]) -> bool {
    members.iter().any(|member| {
        member.role == "timer" || (member.role == "bind"
            && (matches!(member.name.as_str(), FILE_LIST_BINDING | FILE_MUTATE_BINDING | FILE_OPEN_BINDING | WIDGET_CONTEXT_BINDING)
                || auto_ui_dialect::preferences::is_preference_binding(&member.name)))
    })
}

fn package_caps() -> [String; 1] {
    [ace_core::source::packages::PACKAGES_CAPABILITY.to_string()]
}

mod builtin_widgets;
use super::ace_back_api as back_api;
mod checked_widgets;
mod widgets;

/// 生成一份可直接挂载的 Vue SFC（template + script setup）。
pub fn generate_package_sfc(units: &[PackageModuleInput], entry: &str) -> Result<String, String> {
    // PLAN-124/125：routes 声明优先走 routed lane；非路由包回落 PLAN-105
    // 的 prep/desugar 管线（leaf 兜底）。
    if let Some(product) = generate_routed_package_sfcs(units, entry)? {
        return Ok(product.app);
    }
    Ok(generate_package_sfc_leaf(units, entry, None, false, None)?.source)
}

/// Resolve the package closure of a standalone front/app.at.
pub fn generate_package_front_sfc(
    app_at: &Path,
    source: &str,
    modules: &[PathBuf],
) -> Result<(String, String), String> {
    let generate = || {
        let (units, _) = front_package_units(app_at, source, modules)?;
    // PLAN-119：与 AV `load_package` 同形——纯 store 单元在包编译前先归一
    // （model 形态 / 控制转移 / 元素所有权 / 自调用内联），否则包面看不到该
    // store 声明（"model has no field `store`" 实证）。
    let mut units = super::ace_source_prep::prepare_store_units(units);
        back_api::append_contract(app_at, &mut units, back_api::BackendTarget::Scoped)?;
        // PLAN-119：单单元 inspection 看不见**跨单元 store 导入**（`.store.*` 会报
    // `model has no field store`）。该类源改走**包面投影**（与 AV `load_app`
    // 同一条 `project_age_package_unit`：带 store 导入解析），不再对单源做
    // 组件面 prep 后重试——单源 prep 无法凭空造出跨单元 store。
    // PLAN-1134（T-03/V-05）：025 迁到 `List<T>`/显式类型后单源 prep 不再能
    // 内联 store，故此处直接用包面 candidates。
    let candidates = match package_candidates(source) {
        Ok(candidates) => candidates,
        Err(error) => {
            // master（PLAN-1146 系）：先按单源 prep + `List<T>` 拼写归一重试一次。
            let root = app_at
                .ancestors()
                .find(|path| path.join("pac.at").is_file())
                .unwrap_or_else(|| app_at.parent().unwrap_or(app_at));
            let prepared = super::ace_source_prep::prepare_component_source(root, source)
                .map_err(|prep| format!("{error}; prep: {prep}"))?;
            let package_ready = p119_package_list_spelling(&prepared.source);
            match package_candidates(&package_ready) {
                Ok(candidates) => candidates,
                // PLAN-1134（T-03/V-05）：单源 prep 无法凭空造出**跨单元 store**，
                // 025 这类 `use sys_store: …` + `.store.*` 的源要改走包面投影
                // （与 AV `load_app` 同一条 `project_age_package_unit`）。
                Err(retry) => {
                    let entry = units
                        .iter()
                        .find(|unit| format!("{}::{}", unit.package, unit.id) == "app::app")
                        .ok_or_else(|| {
                            format!("{error}; retry: {retry}; entry module `app::app` is not in the package")
                        })?;
                    crate::ui::ace_route::route_candidates(entry, &units)
                        .map_err(|package| format!("{error}; retry: {retry}; package: {package}"))?
                }
            }
        }
    };
        let root = candidates.first().ok_or("no AGE node candidate in the entry module")?;
        append_widget_packages(app_at, source, &candidates, &mut units)?;
        let sfc = generate_package_sfc_leaf(&units, "app::app", None, false, None)?;
        Ok::<_, String>((root.name.name.clone(), sfc.source))
    };
    generate().map_err(|error| format!("ace.package.app: {}: {error}", app_at.display()))
}

/// Publish the app and page SFCs together. The project supplies the Vue Router
/// instance with the same module aliases as the declared routes.
pub struct RoutedPackageSfc {
    pub app: String,
    pub app_name: String,
    pub pages: std::collections::BTreeMap<String, String>,
    pub paths: Vec<(String, String)>,
    pub runtime_mjs: Option<String>,
    /// Canonical files whose widgets were all emitted as part of a checked route.
    pub embedded_widget_sources: BTreeSet<PathBuf>,
    pub embedded_store_sources: BTreeSet<PathBuf>,
    /// PLAN-216: project-relative Web export modules the pages import; the
    /// Vue project copies each to `src/ext/<path>`.
    pub web_export_modules: BTreeSet<String>,
}

struct PackageSfc {
    source: String,
    uses_runtime: bool,
    uses_routed_store: bool,
    embedded_store_modules: Vec<String>,
    embedded_widget_modules: BTreeSet<String>,
    /// PLAN-216: host Web export modules the SFC imports (`@/ext/<path>`).
    web_exports: BTreeSet<String>,
}

/// Resolve a routed app from the standard front/app.at and front/pages layout.
pub fn generate_routed_front_sfc(
    app_at: &std::path::Path,
    source: &str,
    modules: &[std::path::PathBuf],
) -> Result<Option<RoutedPackageSfc>, String> {
    let (units, paths) = front_package_units(app_at, source, modules)?;
    let mut units = super::ace_source_prep::prepare_store_units(units);
    back_api::append_contract(app_at, &mut units, back_api::BackendTarget::App)?;
    generate_routed_package_sfcs_with_paths(&units, "app::app", &paths)
        .map_err(|error| format!("{}: {error}", app_at.display()))
}

/// PLAN-119：inspection 用**包面拼写**——`[]T` 列表字段改为 `List<T>`
/// （包面 view 无法观察方括号列表字段：`package view cannot observe bracket
/// list model field`）。
fn p119_package_list_spelling(src: &str) -> String {
    src.lines()
        .map(|line| {
            if let Some(pos) = line.find(" []") {
                let after = &line[pos + 3..];
                let name: String = after
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                if !name.is_empty() {
                    return format!("{} List<{}>{}", &line[..pos], name, &after[name.len()..]);
                }
            }
            line.to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}
/// PLAN-120：入口是否以 `use <模块>: <Store>` 导入同目录下的纯 store 单元；
/// 是则返回该单元的路径。
pub fn same_package_store_import(app_at: &Path) -> Option<PathBuf> {
    let raw = crate::ui::ace_package_bridge::cache::read_watched_string(app_at).ok()?;
    let front = app_at.parent()?;
    for line in raw.lines() {
        let Some((module, name)) = line.trim().strip_prefix("use ").and_then(|rest| rest.split_once(':')) else {
            continue;
        };
        let (module, name) = (module.trim(), name.trim());
        if module.is_empty() || name.is_empty() || module.starts_with('{') || !is_store_name(name) {
            continue;
        }
        let declared = format!("store {name}");
        let declares = |path: &Path| {
            crate::ui::ace_package_bridge::cache::read_watched_string(path).is_ok_and(|source| {
                source.lines().any(|line| line.trim_start().starts_with(&declared))
            })
        };
        // `use store: <Store>` 是旧式别名：在同目录的单元里找该声明；显式模块名
        // 只看 `<模块>.at`。
        let path = if module == "store" {
            std::fs::read_dir(front).ok()?.filter_map(|entry| entry.ok().map(|entry| entry.path()))
                .find(|path| path != app_at && path.extension().is_some_and(|ext| ext == "at") && declares(path))?
        } else {
            let path = front.join(format!("{module}.at"));
            declares(&path).then_some(path)?
        };
        return Some(path);
    }
    None
}

fn is_store_name(name: &str) -> bool {
    name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// PLAN-120：无路由、入口导入同包 Store 的应用按路由外壳同一条 live 路径生成：
/// 原始源装配包单元，`prepare_page` 后由受检视图持有应用级 Store。
fn non_routed_store_product(
    app_at: &Path,
    modules: &[PathBuf],
    store_path: PathBuf,
) -> Result<RoutedPackageSfc, String> {
    let raw = crate::ui::ace_package_bridge::cache::read_watched_string(app_at)
        .map_err(|error| format!("{}: {error}", app_at.display()))?;
    // 调用方给的模块表不一定含 store 单元（别名写法 `use store: <Store>` 推不出
    // 文件名）；缺了就带上同目录的全部单元。
    let owns_modules = modules.iter().any(|path| {
        path.canonicalize().ok().zip(store_path.canonicalize().ok()).is_some_and(|(a, b)| a == b)
    });
    let siblings: Vec<PathBuf> = std::fs::read_dir(app_at.parent().unwrap_or(app_at)).ok()
        .into_iter().flatten()
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path != app_at && path.extension().is_some_and(|ext| ext == "at"))
        .collect();
    let modules: &[PathBuf] = if owns_modules { modules } else { &siblings };
    let (mut scoped, _) = front_package_units(app_at, &raw, modules)?;
    scoped = super::ace_source_prep::prepare_store_units(scoped);
    for unit in &mut scoped {
        unit.source = super::ace_source_prep::rewrite_vm_natives(&unit.source);
    }
    // PLAN-984 B-EDIT: non-routed Store apps with `src/back/api.at` (such as
    // standalone auto-edit) need the same checked backend contract as routed apps.
    back_api::append_contract(app_at, &mut scoped, back_api::BackendTarget::App)?;
    let candidates = route_candidates(&scoped[0], &scoped)?;
    let app_name = candidates.first().ok_or("no AGE node candidate in the entry module")?.name.name.clone();
    let widget_paths = append_widget_packages(app_at, &raw, &candidates, &mut scoped)?;
    let candidates = route_candidates(&scoped[0], &scoped)?;
    let mut context = prepare_non_routed_page(&scoped[0].source, &candidates)?;
    // 没有路由器：外壳只持有应用级 Store，不装 Outlet。
    context.router = false;
    scoped[0].source = context.source.clone();
    let sfc = generate_package_sfc_leaf(&scoped, "app::app", Some(context), true, None)
        .map_err(|error| format!("{}: {error}", app_at.display()))?;
    if !sfc.uses_routed_store {
        return Err(format!(
            "{}: source.age.store-runtime: the imported Store did not become the application owner",
            app_at.display()
        ));
    }
    let embedded_widget_sources = widget_paths.into_iter()
        .filter_map(|(module, path)| sfc.embedded_widget_modules.contains(&module).then_some(path))
        .collect();
    let embedded_store_sources = store_path.canonicalize().ok().into_iter().collect();
    Ok(RoutedPackageSfc {
        app: sfc.source.replacen(
            "<script setup>\n",
            concat!("<script setup>\n", include_str!("ace_package_sfc/routed_store_owner.js"), "\n"),
            1,
        ),
        app_name,
        pages: BTreeMap::new(),
        paths: Vec::new(),
        runtime_mjs: sfc.uses_runtime.then(|| {
            ace_a2x_ts::script_runtime_body(ace_a2x_ts::ScriptLang::JavaScript, &[])
        }),
        embedded_widget_sources,
        embedded_store_sources,
        web_export_modules: BTreeSet::new(),
    })
}

pub fn generate_linked_front_sfc(
    app_at: &Path,
    source: &str,
    modules: &[PathBuf],
) -> Result<Option<RoutedPackageSfc>, String> {
    // PLAN-120：既有路径优先，已能生成的应用保持原样；`Ok(None)` 表示交给
    // 后面的普通 lane，同样不改道。只有它报错、而入口导入了同包 Store 时才落到
    // 应用级 Store 的 live 路径——调用方传入的 Vue 组件面 prep 源抹掉了 `use`
    // 行并可能丢弃 store 块，对它做单单元 inspection 只会得到 `model has no
    // field store`。
    let legacy = linked_front_legacy(app_at, source, modules);
    if legacy.is_err() {
        if let Some(store) = same_package_store_import(app_at) {
            return non_routed_store_product(app_at, modules, store).map(Some);
        }
    }
    legacy
}

/// PLAN-120：普通 lane 也派生不出 handler 时，由应用级 Store 的 live 路径接管。
/// 入口未导入同包 Store 时返回 `None`。
pub fn non_routed_store_front(app_at: &Path, modules: &[PathBuf]) -> Result<Option<RoutedPackageSfc>, String> {
    match same_package_store_import(app_at) {
        Some(store) => non_routed_store_product(app_at, modules, store).map(Some),
        None => Ok(None),
    }
}

fn linked_front_legacy(
    app_at: &Path,
    source: &str,
    modules: &[PathBuf],
) -> Result<Option<RoutedPackageSfc>, String> {
    // PLAN-119：单单元 inspection 看不见**跨单元 store 导入**（`.store.*` 会报
    // `model has no field store`）。该类源改用组件面 prep 后的同源形做
    // inspection（store 片断内联），units 仍按原始源 + store 模块装配。
    // PLAN-122：与 AV 入口 `NodeDesktopBridge::load_source` 同一前置归一（事件
    // 占位符 / 旧 `auto.json` 导入 / 包文本面 / canvas 场景绑定）——否则单单元
    // inspection 先于归一失败，回落成 `expected fn, found widget`。
    let normalized = super::ace_widget_packages::normalize_package_module_placeholders(source);
    let source = normalized.as_str();
    let candidates = match package_candidates(source) {
        Ok(candidates) => candidates,
        Err(error) => {
            let root = app_at
                .ancestors()
                .find(|path| path.join("pac.at").is_file())
                .unwrap_or_else(|| app_at.parent().unwrap_or(app_at));
            let prepared = super::ace_source_prep::prepare_component_source(root, source)
                .map_err(|prep| format!("{error}; prep: {prep}"))?;
            let package_ready = p119_package_list_spelling(&prepared.source);
            let probe = package_candidates(&package_ready);
            probe?
        }
    };
    let Some(root) = linked_front_root(&candidates) else { return Ok(None) };
    let (units, _) = front_package_units(app_at, source, modules)?;
    // PLAN-119：与 AV `load_package` 同形——纯 store 单元在包编译前先归一
    // （model 形态 / 控制转移 / 元素所有权 / 自调用内联），否则包面看不到该
    // store 声明（"model has no field `store`" 实证）。
    let mut units = super::ace_source_prep::prepare_store_units(units);
    back_api::append_contract(app_at, &mut units, back_api::BackendTarget::Scoped)?;
    let widget_paths = append_widget_packages(app_at, source, &candidates, &mut units)?;
    let checked_host = checked_host_members(&root.members);
    if widget_paths.is_empty() && !checked_host {
        return Ok(None);
    }
    // The projected host declarations already select the checked widget
    // runtime. Its compiler validates the full closure before emission.
    let sfc = if checked_host {
        checked_widgets::generate(&units, "app::app", &package_caps(), None, false, None)
    } else {
        generate_package_sfc_leaf(&units, "app::app", None, false, None)
    }
    .map_err(|error| format!("{}: {error}", app_at.display()))?;
    let embedded_widget_sources = widget_paths.into_iter()
        .filter_map(|(module, path)| sfc.embedded_widget_modules.contains(&module).then_some(path))
        .collect();
    Ok(Some(RoutedPackageSfc {
        app: sfc.source,
        app_name: root.name.name.clone(),
        pages: BTreeMap::new(),
        paths: Vec::new(),
        runtime_mjs: sfc.uses_runtime.then(|| {
            ace_a2x_ts::script_runtime_body(ace_a2x_ts::ScriptLang::JavaScript, &[])
        }),
        embedded_widget_sources,
        embedded_store_sources: BTreeSet::new(),
        web_export_modules: BTreeSet::new(),
    }))
}

/// PLAN-118（T-06）：入口是否带 **widget 级包导入**（`use { package: … }`）。
/// 与 `has_linked_front` 区分：后者含 checked host 成员（storage/file 绑定），
/// 仅前者需要走包面 SFC 生成器（组件 lane 派生不出包面 handler）。
pub fn linked_front_imports_packages(source: &str) -> bool {
    package_candidates(source)
        .is_ok_and(|candidates| match candidates.as_slice() {
            [root] => !root.package_imports.is_empty(),
            _ => false,
        })
}

/// Identify checked package fronts even when the legacy Vue parser cannot read the app.
pub fn has_linked_front(source: &str) -> bool {
    package_candidates(source).is_ok_and(|candidates| linked_front_root(&candidates).is_some())
}

fn linked_front_root(candidates: &[ComponentNode]) -> Option<&ComponentNode> {
    match candidates {
        [root] if !root.package_imports.is_empty() || checked_host_members(&root.members) => Some(root),
        _ => None,
    }
}

pub fn generate_routed_package_sfcs(
    units: &[PackageModuleInput],
    entry: &str,
) -> Result<Option<RoutedPackageSfc>, String> {
    generate_routed_package_sfcs_with_paths(units, entry, &BTreeMap::new())
}

pub const ROUTE_DIAGNOSTIC_SFC_PREFIX: &str = "<template><pre v-pre data-ace-route-error>";

fn generate_routed_package_sfcs_with_paths(
    units: &[PackageModuleInput],
    entry: &str,
    paths_by_module: &BTreeMap<String, PathBuf>,
) -> Result<Option<RoutedPackageSfc>, String> {
    let shell = units.iter().find(|unit| format!("{}::{}", unit.package, unit.id) == entry)
        .ok_or_else(|| format!("entry module `{entry}` is not in the package units"))?;
    let candidates = route_candidates(shell, units)?;
    let root = candidates.first().ok_or_else(|| "no AGE node candidate in the entry module".to_string())?;
    let Some(table) = RouteTable::from_root(root, units, shell, true)? else {
        return Ok(None);
    };

    let (app, mut embedded_widget_sources) = generate_route_file(
        &table, units, entry, true, &[], paths_by_module.get(entry).map(PathBuf::as_path),
    )?;
    let mut uses_runtime = app.uses_runtime;
    let mut uses_routed_store = app.uses_routed_store;
    let store_paths = |sfc: &PackageSfc| sfc.embedded_store_modules.iter()
        .filter_map(|module| paths_by_module.get(module)).filter_map(|path| path.canonicalize().ok()).collect::<Vec<_>>();
    let mut embedded_store_sources: BTreeSet<_> = store_paths(&app).into_iter().collect();
    let mut web_export_modules = app.web_exports.clone();
    let mut pages = std::collections::BTreeMap::new();
    let mut paths = Vec::new();
    for route in table.routes() {
        // A failed page component is per declaration so its diagnostic keeps
        // the originating pattern when multiple routes use the same alias.
        let result = route.page.as_ref().map_err(Clone::clone).and_then(|page| {
            generate_route_file(&table, units, page, false, &app.embedded_store_modules, paths_by_module.get(page).map(PathBuf::as_path)).map_err(|error| {
                format!("ace.route.page: pattern {:?} module {:?}: {error}", route.pattern, route.module)
            })
        });
        let name = match result {
            Ok((sfc, sources)) => {
                uses_runtime |= sfc.uses_runtime;
                uses_routed_store |= sfc.uses_routed_store;
                embedded_store_sources.extend(store_paths(&sfc));
                embedded_widget_sources.extend(sources);
                web_export_modules.extend(sfc.web_exports.iter().cloned());
                pages.insert(route.module.clone(), sfc.source);
                route.module.clone()
            }
            Err(diagnostic) => {
                let name = format!("ace-route-error-{}", paths.len());
                pages.insert(name.clone(), format!("{ROUTE_DIAGNOSTIC_SFC_PREFIX}{}</pre></template>\n", escape_html(&diagnostic)));
                name
            }
        };
        paths.push((route.pattern.clone(), name));
    }
    Ok(Some(RoutedPackageSfc {
        app: if uses_routed_store {
            app.source.replacen(
                "<script setup>\n",
                concat!("<script setup>\n", include_str!("ace_package_sfc/routed_store_owner.js"), "\n"),
                1,
            )
        } else {
            app.source
        },
        app_name: root.name.name.clone(),
        pages,
        paths,
        runtime_mjs: uses_runtime.then(|| {
            ace_a2x_ts::script_runtime_body(ace_a2x_ts::ScriptLang::JavaScript, &[])
        }),
        embedded_widget_sources,
        embedded_store_sources,
        web_export_modules,
    }))
}

fn generate_route_file(
    table: &RouteTable,
    units: &[PackageModuleInput],
    entry: &str,
    shell: bool,
    shell_stores: &[String],
    source_path: Option<&Path>,
) -> Result<(PackageSfc, BTreeSet<PathBuf>), String> {
    let mut scoped = table.entry_units(units, entry);
    // PLAN-216: a page's `use.web <fn>` ports resolve for the Web target
    // before projection. Local port functions join the closure as units; the
    // bindings travel with every compile of this page.
    let web = if scoped[0].source.contains("use.web") {
        let root = super::ace_source_prep::project_root_of(
            source_path.ok_or("ace.web-port: a page with Web ports needs its source file")?,
        );
        super::ace_web_ports::resolve_web_ports(&root, &mut scoped)?
    } else {
        None
    };
    let unit = scoped.first().ok_or_else(|| format!("route entry `{entry}` is missing"))?;
    let syntax = super::ace_route::route_syntax(unit, &scoped)?;
    let candidates: Vec<_> = syntax.age_components.into_iter().map(|(node, _, _)| node).collect();
    let context = prepare_page(&unit.source, &candidates, None)?;
    scoped[0].source = context.source.clone();
    let widget_paths = if let Some(path) = source_path {
        let candidates = route_candidates(&scoped[0], &scoped)?;
        append_widget_packages(path, &context.source, &candidates, &mut scoped)?
    } else {
        BTreeMap::new()
    };
    // The shell has already checked its own Store bindings. Its pure Store
    // modules must not be orphan declarations in an unrelated page. Project
    // imports first (including the legacy "use store:" alias), and keep the
    // full dependency set for consumers, including transitive Store uses.
    if !shell_stores.is_empty() {
        let package = &scoped[0].package;
        let owns = |module: &PackageModuleInput| {
            shell_stores.contains(&format!("{}::{}", module.package, module.id))
        };
        let imports_owner = |name: &str| {
            let id = name.strip_prefix(&format!("{package}.")).unwrap_or(name);
            id == "store" || shell_stores.contains(&format!("{package}::{id}"))
        };
        let directly_used = syntax.imports.iter().any(|import| {
            import.path.first().is_some_and(|id| imports_owner(id))
        });
        // Support modules can consume the Store or import helpers from
        // its module. Never remove a dependency needed by those modules.
        let indirectly_used = scoped.iter().skip(1).filter(|m| !owns(m)).any(|module| {
            auto_host_runtime::use_scanner::scan_use_statements(&module.source)
                .iter().any(|import| imports_owner(&import.module))
        });
        if !directly_used && !indirectly_used {
            scoped.retain(|module| !owns(module));
        }
    }
    let sfc = generate_package_sfc_leaf(
        &scoped, entry, Some(context), shell, web.as_ref().map(|plan| &plan.imports),
    )?;
    let sfc = PackageSfc {
        web_exports: web.map_or_else(BTreeSet::new, |plan| plan.export_modules),
        ..sfc
    };
    let sources = widget_paths.into_iter()
        .filter_map(|(module, path)| sfc.embedded_widget_modules.contains(&module).then_some(path))
        .collect();
    Ok((sfc, sources))
}

/// The widget-runtime compile of a route page, under its Web bindings when it
/// declares `use.web` ports (PLAN-216).
fn compile_route_runtime(
    units: &[PackageModuleInput],
    entry: &str,
    alias: ace_av::age_component::LegacyWidgetAlias,
    caps: &[String],
    web: Option<&ace_core::source::web_imports::AgeWebImports>,
) -> Result<
    ace_core::source::age_package::AgePackageCompilation,
    Vec<ace_core::atom_text::Diagnostic>,
> {
    match web {
        Some(web) => ace_core::source::age_package::compile_age_package_widget_runtime_web(
            units, entry, alias, caps, web,
        ),
        None => ace_core::source::age_package::compile_age_package_widget_runtime(
            units, entry, alias, caps,
        ),
    }
}

fn generate_package_sfc_leaf(
    units: &[PackageModuleInput],
    entry: &str,
    route: Option<RouteSource>,
    shell: bool,
    web: Option<&ace_core::source::web_imports::AgeWebImports>,
) -> Result<PackageSfc, String> {
    // 受检描述：字段/初值/处理器赋值（同名一次编译）。
    let caps = package_caps();
    let alias = ace_av::age_component::LegacyWidgetAlias::Accept;
    let diagnostics = |ds: Vec<ace_core::atom_text::Diagnostic>| {
        ds.iter().map(|d| format!("{}: {}", d.code, d.message)).collect::<Vec<_>>().join("; ")
    };
    // PLAN-1134（复审 R2）：widget-runtime 模式是带场景模式的**超集**（同一份描述与
    // 受检模块，外加 widget 运行时入口），所以先按它编译一次——下面走受检 widget 分支
    // 时直接复用，不必把整个包再编译第二遍（025 实测 14.8 s → 约一半）。它失败时回退
    // 到带场景模式，后续路径与此前逐字节一致。
    let runtime_result = compile_route_runtime(units, entry, alias, &caps, web);
    // A Web port is rejected without its host scope; keep the runtime's cause.
    let runtime_error = runtime_result.as_ref().err().cloned();
    let runtime_compiled = runtime_result.ok();
    let scenario_compiled;
    let compiled: &ace_core::source::age_package::AgePackageCompilation = match &runtime_compiled {
        Some(compiled) => compiled,
        None => {
            scenario_compiled = ace_core::source::age_package::compile_age_package_with_scenario(
                units,
                entry,
                alias,
                &caps,
                &ace_av::age_component::ComponentScenario {
                    instances: 1,
                    ops: Vec::new(),
                },
            )
            .map_err(&diagnostics)
            .or_else(|scenario_error| {
                runtime_error.map_or(Err(scenario_error), |errors| Err(diagnostics(errors)))
            })?;
            &scenario_compiled
        }
    };
    let node = compiled.entry_node()
        .ok_or_else(|| "no AGE node candidate in the entry module".to_string())?;
    let entry_component = compiled.description.components.iter()
        .find(|component| component.module == entry && component.name == node.name.name)
        .ok_or_else(|| "package declares no component".to_string())?;
    // The flat handler lane only copies primitive locals. Keep text payloads
    // on the checked widget path, even on a page without a Store.
    let routed_live = route.is_some()
        && (!entry_component.imported_stores.is_empty()
            || entry_component.requests_navigation
            || (!shell && node.messages.iter().any(|msg| {
                msg.payload.iter().any(|ty| matches!(ty.as_str(), "str" | "Str"))
            }))
            // A Web port call is emitted only by the checked JS target.
            || web.is_some());
    if routed_live || compiled.first_widget_ref().is_some() || checked_host_members(&node.members) {
        if route.as_ref().is_some_and(|page| page.legacy_only) {
            return Err("source.age.sfc-widget-route: route command requires legacy replay".into());
        }
        let live_units = route.as_ref().and_then(|page| page.live_source.as_ref()).map(|source| {
            let mut live_units = units.to_vec();
            live_units.iter_mut().find(|unit| format!("{}::{}", unit.package, unit.id) == entry)
                .expect("validated route entry").source = source.clone();
            live_units
        });
        // 单元没有替换、且 widget-runtime 编译可用：复用它；否则按原路重新编译。
        return match (&runtime_compiled, live_units.as_deref()) {
            (Some(compiled), None) => checked_widgets::generate_compiled(units, entry, compiled, route.as_ref(), shell),
            _ => checked_widgets::generate(
                live_units.as_deref().unwrap_or(units), entry, &caps, route.as_ref(), shell, web,
            ),
        };
    }
    if !shell && route.as_ref().is_some_and(|page| {
        page.commands.is_empty() && page.web_params.is_empty()
    }) {
        if let Some(sfc) = builtin_widgets::generate(node)? {
            return Ok(sfc);
        }
    }
    if node.members.iter().any(|member| member.role == "computed") {
        use ace_core::{
            hir::ExprKind,
            source::{age_component::ComponentViewItem, age_package::AGE_PACKAGE_HIDDEN_PREFIX},
        };
        let offset = compiled.description.modules.iter()
            .find(|module| module.key == entry)
            .ok_or_else(|| format!("compiled package has no entry module `{entry}`"))?
            .flat_start;
        let view_spans: Vec<_> = node.view.tree.iter().map(|item| {
            let span = match item {
                ComponentViewItem::Text(item) => item.span,
                ComponentViewItem::Element(item) => item.span,
                ComponentViewItem::Entry(item) => item.span,
                ComponentViewItem::Cond(item) => item.span,
                ComponentViewItem::For(item) => item.span,
            };
            offset + span.start..offset + span.end
        }).collect();
        let prefix = format!("{AGE_PACKAGE_HIDDEN_PREFIX}computed_");
        for module in &compiled.checked.bundle().modules {
            let computed_in_view = module.bodies.iter().flat_map(|body| &body.exprs).any(|expr| {
                if let ExprKind::Call { callee, .. } = expr.kind {
                    module.defs[callee.0 as usize].name_for_diagnostic().contains(&prefix)
                        && view_spans.iter().any(|span| span.contains(&expr.span.start))
                } else {
                    false
                }
            });
            if computed_in_view {
                return Err("source.age.sfc-computed: the view requires a reactive computed value".into());
            }
        }
    }
    let component = compiled
        .description
        .components
        .iter()
        .find(|component| component.module == entry && component.name == node.name.name)
        .ok_or_else(|| "package declares no component".to_string())?;

    // Flat replay is valid only for assignments. A structured handler needs
    // its declaration-check function before the consumer can run it.
    fn control_flow_kind(
        stmts: &[ace_core::source::age_component::ComponentStmt],
    ) -> Option<&'static str> {
        for st in stmts {
            match st {
                ace_core::source::age_component::ComponentStmt::Assign(assign) => {
                    if !assign.path.is_empty() {
                        return Some("record member assignment");
                    }
                }
                ace_core::source::age_component::ComponentStmt::Let { .. } => {
                    return Some("let");
                }
                // If 本身即控制流（then/els 内嵌套同拒）。
                ace_core::source::age_component::ComponentStmt::If { .. } => {
                    return Some("if");
                }
                ace_core::source::age_component::ComponentStmt::AssignLocal { .. } => {
                    return Some("local assignment");
                }
                ace_core::source::age_component::ComponentStmt::For { .. } => {
                    return Some("for");
                }
                ace_core::source::age_component::ComponentStmt::While { .. } => {
                    return Some("while");
                }
                ace_core::source::age_component::ComponentStmt::Break { .. } => {
                    return Some("break");
                }
                ace_core::source::age_component::ComponentStmt::Continue { .. } => {
                    return Some("continue");
                }
                ace_core::source::age_component::ComponentStmt::Effect { .. } => {
                    return Some("effect");
                }
                ace_core::source::age_component::ComponentStmt::Send { .. } => {
                    return Some("message call");
                }
                ace_core::source::age_component::ComponentStmt::Return { .. } => {
                    return Some("return");
                }
                ace_core::source::age_component::ComponentStmt::Call { .. } => {}
                ace_core::source::age_component::ComponentStmt::Navigate { .. } => {
                    return Some("navigation");
                }
                ace_core::source::age_component::ComponentStmt::Focus { .. } => {
                    return Some("focus request");
                }
                ace_core::source::age_component::ComponentStmt::Try { .. } => {
                    return Some("try");
                }
                // PLAN-116：裸 `return` 早退同属结构化语句——扁平重放承载不了
                // “跳过余下语句”，具名拒绝（fail-closed，不跑半截 handler）。
                ace_core::source::age_component::ComponentStmt::Return { .. } => {
                    return Some("return");
                }
            }
        }
        None
    }
    let has_payload = |msg: &str| {
        component
            .messages
            .iter()
            .any(|variant| variant.name == msg && !variant.payload.is_empty())
    };
    let use_checked_body = |msg: &str| {
        has_payload(msg) || component.checked_handler_symbols.contains_key(msg)
    };
    for (msg, stmts) in &component.handler_stmts {
        if use_checked_body(msg) {
            continue;
        }
        if let Some(kind) = control_flow_kind(stmts) {
            return Err(format!(
                "source.age.sfc-handler-stmt: handler `{msg}` contains a `{kind}` statement — \
                 this lane replays flat assigns only; partial replay is forbidden"
            ));
        }
    }

    // handler 消息（on-block 声明序）——lane 用它重放状态函数。
    let msgs: Vec<String> = component
        .handler_assigns
        .iter()
        .map(|(m, _)| m.clone())
        .collect();
    let msgs_ref: Vec<&str> = msgs
        .iter()
        .filter(|msg| !use_checked_body(msg))
        .map(|msg| msg.as_str())
        .collect();
    let lane = PackageFragmentLane::compile(units, entry, &msgs_ref)?;
    let list_fields: BTreeSet<_> = component
        .fields
        .iter()
        .filter(|(_, ty)| ty == "List")
        .map(|(name, _)| name.as_str())
        .collect();
    let has_lists = !list_fields.is_empty();

    // ---- script：helper 定义 + refs + handlers ----
    let mut helper_fns: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut runtime_imports = std::collections::BTreeSet::new();
    let mut inits: Vec<(String, String)> = Vec::new();
    for (name, _ty) in &component.fields {
        let (js, helpers) = field_init_js(component, name, &lane, list_fields.contains(name.as_str()))?;
        helper_fns.extend(helpers);
        inits.push((name.clone(), js));
    }
    let mut script = String::new();
    let handles_route_commands = route.as_ref().is_some_and(|route| !route.commands.is_empty());
    if has_lists || handles_route_commands {
        script.push_str("import { onBeforeUnmount, ref } from 'vue'\n");
    } else {
        script.push_str("import { ref } from 'vue'\n");
    }
    if let Some(route) = &route {
        script.push_str("import { RouterLink, RouterView, useRoute, useRouter } from 'vue-router'\n");
        script.push_str("const aceRoute = useRoute()\nconst aceRouter = useRouter()\n");
        if handles_route_commands {
            script.push_str("let aceRouteActive = true\nonBeforeUnmount(() => { aceRouteActive = false })\n");
        }
        if route.has_init {
            script.push_str("import { onMounted } from 'vue'\n");
        }
        if !route.web_params.is_empty() {
            script.push_str("function aceParam(key, kind) {\n  const value = aceRoute.params[key];\n  if (typeof value !== 'string') throw new Error('ace.route.param: missing ' + key);\n  if (kind === 'str') return value;\n  const number = Number(value);\n  if (!/^[+-]?\\d+$/.test(value) || !Number.isInteger(number) || number < -2147483648 || number > 2147483647) throw new Error('ace.route.param: invalid int for ' + key);\n  return number;\n}\n");
        }
    }
    for (name, js) in &inits {
        if let Some((key, kind)) = route.as_ref().and_then(|route| route.web_params.get(name)) {
            script.push_str(&format!("const {name} = ref(aceParam({key:?}, {kind:?}))\n"));
        } else {
            script.push_str(&format!("const {name} = ref({js})\n"));
        }
    }
    if has_lists {
        script.push_str(TEXT_LIST_MODEL_HELPERS);
        script.push_str("let __ageListModelActive = true;\nonBeforeUnmount(() => {\n  __ageListModelActive = false;\n");
        for field in &list_fields {
            script.push_str(&format!("  __ageReleaseTextList({field}.value);\n"));
        }
        script.push_str("})\n");
    }
    for (msg, assigns) in &component.handler_assigns {
        if route.as_ref().is_some_and(|route| route.commands.contains_key(msg)) {
            continue;
        }
        let fn_name = handler_fn_name(msg);
        if use_checked_body(msg) {
            let diagnostic = if has_payload(msg) { "source.age.sfc-payload" } else { "source.age.sfc-handler" };
            let symbol = component.checked_handler_symbols.get(msg)
                .ok_or_else(|| format!("{diagnostic}: no checked model body for `{msg}`"))?;
            let body = lane.emit_checked_handler_body(symbol, &component.fields)
                .map_err(|err| format!("{diagnostic}: `{msg}`: {err}"))?;
            for helper in body.helpers {
                if helper.starts_with("a2x_fn_") {
                    helper_fns.insert(helper);
                    continue;
                }
                if !ace_a2x_ts::runtime_export_names().contains(&helper.as_str()) {
                    return Err(format!("{diagnostic}: `{msg}` needs unsupported script helper `{helper}`"));
                }
                runtime_imports.insert(helper);
            }
            script.push_str(&format!("function {fn_name}({}) {{\n", body.params.join(", ")));
            for line in body.lines {
                script.push_str(&format!("  {line}\n"));
            }
            script.push_str("}\n");
            continue;
        }
        script.push_str(&format!("function {fn_name}() {{\n"));
        if has_lists {
            script.push_str("  if (!__ageListModelActive) return;\n");
        }
        for (field, rhs) in assigns {
            let is_list = list_fields.contains(field.as_str());
            if is_list {
                if let Some(value) = text_list_literal_js(rhs)? {
                    script.push_str(&format!("  __ageReplaceTextList({field}, {value});\n"));
                    continue;
                }
            }
            let state_fn = format!("__age_state_0_{field}");
            let span = rhs.span.start..rhs.span.end;
            let frag = lane.emit_expr_at_span(&state_fn, span).map_err(|e| {
                format!("source.age.sfc-expr: handler `{msg}` field `{field}`: {e}")
            })?;
            if frag.text.is_empty() && !is_list {
                // Keep the existing scalar representation for inline constants and fields.
                script.push_str(&format!("  {field}.value = {};\n", expr_to_js(rhs)?));
            } else {
                // A fragment may emit several temporaries. Use the value returned by
                // the lane, and give its temporaries their own assignment scope.
                script.push_str("  {\n");
                for line in &frag.text {
                    script.push_str("    ");
                    script.push_str(&rewrite_lane_locals(line));
                    script.push('\n');
                }
                helper_fns.extend(frag.helpers.iter().cloned());
                let value = rewrite_lane_locals(&frag.expr);
                if is_list {
                    script.push_str(&format!("    __ageReplaceTextList({field}, {value});\n  }}\n"));
                } else {
                    script.push_str(&format!("    {field}.value = {value};\n  }}\n"));
                }
            }
        }
        script.push_str("}\n");
    }
    if let Some(route) = &route {
        for (message, action) in &route.commands {
            let handler = handler_fn_name(message);
            let operation = action.vue();
            script.push_str(&format!("function {handler}() {{ if (aceRouteActive) {operation}; }}\n"));
        }
        if route.has_init {
            script.push_str("onMounted(onInit)\n");
        }
    }
    let mut emitted = std::collections::BTreeSet::new();
    while let Some(helper) = helper_fns.pop_first() {
        if helper.starts_with("a2x_fn_") {
            if emitted.insert(helper.clone()) {
                helper_fns.extend(emit_helper(&lane, &helper, &mut script)?);
            }
        } else if !matches!(helper.as_str(), "a2x_add" | "a2x_sub" | "a2x_mul")
            && ace_a2x_ts::runtime_export_names().contains(&helper.as_str())
        {
            runtime_imports.insert(helper);
        }
    }
    if !has_lists {
        if !runtime_imports.is_empty() {
            let names = runtime_imports.iter().map(String::as_str).collect::<Vec<_>>().join(", ");
            script.push_str(&format!("import {{ {names} }} from '@/a2x_rt.mjs'\n"));
        }
        script.push_str(&runtime_helpers(&runtime_imports));
    }
    // 组件公开状态（defineExpose：宿主/测试经组件实例可读；不是测试专用钩子）。
    let state_entries: Vec<String> = component
        .fields
        .iter()
        .filter(|(name, _)| !route.as_ref().is_some_and(|route| route.web_params.contains_key(name)))
        .map(|(name, _)| format!("{name}: {name}.value"))
        .collect();
    script.push_str(&format!(
        "defineExpose({{ __state: () => ({{ {} }}) }})\n",
        state_entries.join(", ")
    ));

    // ---- template ----
    let mut template = String::new();
    let mut ctx = TmplCtx::new(&mut template, route.is_some(), shell);
    ctx.component = Some(component);
    ctx.push_str("<div class=\"age-sfc\">");
    render_items(&node.view.tree, &mut ctx)?;
    ctx.push_str("</div>");
    script.push_str(&ctx.widget_state);
    if ctx.pointer_move_used {
        script.push_str(POINTER_SAMPLE);
        script.push_str(POINTER_MOVE);
    }
    if ctx.carousel_used {
        script.push_str(concat!(
            "import { Carousel as AceCarousel, CarouselContent as AceCarouselContent, ",
            "CarouselItem as AceCarouselItem, CarouselPrevious as AceCarouselPrevious, ",
            "CarouselNext as AceCarouselNext } from '@/components/ui/carousel'\n"
        ));
    }


    let runtime = if has_lists {
        format!("<script>\n{}</script>\n\n",
            ace_a2x_ts::script_runtime_body(ace_a2x_ts::ScriptLang::JavaScript, &[]))
    } else {
        String::new()
    };
    let mut source = format!("<template>\n{template}\n</template>\n\n{runtime}<script setup>\n{script}</script>\n");
    for css in component.members.iter().filter(|member| member.role == "scoped-style").filter_map(|member| member.text.as_deref()) {
        if css.to_ascii_lowercase().contains("</style") {
            return Err("source.age.sfc-style: style block contains a closing style tag".into());
        }
        source.push_str("\n<style scoped>");
        source.push_str(css);
        source.push_str("</style>\n");
    }
    Ok(PackageSfc {
        source,
        uses_runtime: !has_lists && !runtime_imports.is_empty(),
        uses_routed_store: false,
        embedded_store_modules: Vec::new(),
        embedded_widget_modules: BTreeSet::new(),
        web_exports: BTreeSet::new(),
    })
}
/// PLAN-105 T-02（U03 真语料）：带工程根的 SFC 生成——entry 源先过组件面源准备
/// （`use` 行空白化 + 依赖样式内联 + 类型化列表数据字段改写），再走组件投影；
/// 其余单元已由 `desugar_units` 统一 f-string 脱糖。
pub fn generate_package_sfc_with_root(
    units: &[PackageModuleInput],
    entry: &str,
    project_root: Option<&std::path::Path>,
    route: Option<RouteSource>,
    shell: bool,
) -> Result<String, String> {
    // PLAN-105 T-02：单元统一 f-string 脱糖（与组件面/包桥同一入口）。
    let units = &crate::ui::ace_package_units::desugar_units(units.to_vec())?[..];
    let entry_src = units
        .iter()
        .find(|u| format!("{}::{}", u.package, u.id) == entry)
        .map(|u| u.source.clone())
        .ok_or_else(|| format!("entry module `{entry}` is not in the package units"))?;
    // PLAN-119：entry 源**已含同源 `store` 片断**时不再 prep（二次 prep 会把
    // store 内联两遍 → `multiple store declarations per node`）。
    let already_prepared = entry_src
        .lines()
        .any(|line| line.trim_start().starts_with("store "));
    // PLAN-119：**跨单元 store**（另有纯 store 单元）时，entry 不做组件面 prep——
    // prep 会把 store 片断再内联一遍，导致同一 node 两条 store 声明。
    let has_store_unit = units.iter().any(|u| {
        let t = u.source.trim_start();
        t.contains("store ") && !t.contains("widget ")
    });
    let prepared_entry = if already_prepared || has_store_unit {
        entry_src.clone()
    } else {
        match project_root {
            Some(root) => crate::ui::ace_source_prep::prepare_component_source(root, &entry_src)
                .map(|p| p.source)
                .unwrap_or_else(|_| entry_src.clone()),
            None => entry_src.clone(),
        }
    };
    let node = package_candidates(&prepared_entry)?
        .into_iter()
        .next()
        .ok_or_else(|| "no AGE node candidate in the entry module".to_string())?;
    // entry 单元用**源准备后的源**参与包编译（`use` 已空白化、依赖样式已内联），
    // 否则包面仍会解析原始 `use`（导入样式 = 具名待接面）。
    let prepared_units: Vec<PackageModuleInput> = units
        .iter()
        .map(|u| {
            if format!("{}::{}", u.package, u.id) == entry {
                PackageModuleInput {
                    source: prepared_entry.clone(),
                    ..u.clone()
                }
            } else {
                u.clone()
            }
        })
        .collect();
    Ok(generate_package_sfc_leaf(&prepared_units, entry, route, shell, None)?.source)
}

struct TmplCtx<'a> {
    out: &'a mut String,
    routed: bool,
    shell: bool,
    widget_state: String,
    widget_count: usize,
    scroll_depth: usize,
    svg_depth: usize,
    in_button_depth: usize,
    in_unselectable_depth: usize,
    pointer_move_used: bool,
    component: Option<&'a AgePackageComponent>,
    carousel_used: bool,
}

impl<'a> TmplCtx<'a> {
    fn new(out: &'a mut String, routed: bool, shell: bool) -> Self {
        Self {
            out,
            routed,
            shell,
            widget_state: String::new(),
            widget_count: 0,
            scroll_depth: 0,
            svg_depth: 0,
            in_button_depth: 0,
            in_unselectable_depth: 0,
            pointer_move_used: false,
            component: None,
            carousel_used: false,
        }
    }

    fn push_str(&mut self, s: &str) {
        self.out.push_str(s);
    }

    fn event_handler(
        &mut self,
        element: &ace_core::source::age_component::ComponentViewElement,
        event: &str,
        message: &str,
    ) -> Result<String, String> {
        let handler = handler_fn_name(message);
        let payload = self
            .component
            .and_then(|component| component.messages.iter().find(|variant| variant.name == message))
            .map_or(&[][..], |variant| variant.payload.as_slice());
        use crate::ui::ace_widget_props::{expression, literal};
        let mouse_area = element.tag == "mouse-area";
        if mouse_area && event == "mousemove" {
            if payload.len() != 2 || !payload.iter().all(|ty| matches!(ty.as_str(), "float" | "f32")) {
                return Err(format!("source.age.sfc-pointer: `{message}` needs two f32 coordinates"));
            }
            if !self.component.is_some_and(|component| component.checked_handler_symbols.contains_key(message)) {
                return Err(format!("source.age.sfc-pointer: `{message}` needs a checked handler"));
            }
            let extent = if expression(element, "coords").is_some() {
                let (width, height) = literal(element, "coords")
                    .and_then(crate::ui::aura_layout_helpers::parse_coords_extent)
                    .filter(|(width, height)| width.is_finite() && height.is_finite())
                    .ok_or_else(|| "source.age.sfc-pointer: coords must have a finite WxH extent".to_owned())?;
                format!(", {width}, {height}")
            } else {
                String::new()
            };
            let leave = expression(element, "onmouseleave")
                .and_then(event_message)
                .map(handler_fn_name)
                .unwrap_or_else(|| "null".into());
            self.pointer_move_used = true;
            return Ok(format!("acePointerMove($event, {handler}, {leave}{extent})"));
        }
        if !payload.is_empty() {
            return Err(format!("source.age.sfc-payload: `{event}` does not supply the payload for `{message}`"));
        }
        if mouse_area && event == "mouseleave" && expression(element, "onmousemove").is_some() {
            return Ok("acePointerLeave($event.currentTarget)".into());
        }
        Ok(handler)
    }
}

const POINTER_MOVE: &str = r#"import { onMounted as acePointerMounted, onBeforeUnmount as acePointerUnmounted } from 'vue'
const acePointerSamples = new WeakMap()
const acePointerAreas = new Map()
function acePointerLeave(element) {
  const leave = acePointerAreas.get(element)
  acePointerAreas.delete(element)
  acePointerSamples.delete(element)
  if (element.isConnected && leave) leave()
}
// Replacing a hovered SVG child can discard its browser mouseleave path.
function aceCheckPointerAreas(event) {
  for (const element of acePointerAreas.keys()) {
    if (!element.contains(event.target)) acePointerLeave(element)
  }
}
acePointerMounted(() => document.addEventListener('mousemove', aceCheckPointerAreas, true))
acePointerUnmounted(() => {
  document.removeEventListener('mousemove', aceCheckPointerAreas, true)
  acePointerAreas.clear()
})
function acePointerMove(event, send, leave, width, height) {
  const element = event.currentTarget
  if (leave) acePointerAreas.set(element, leave)
  const sample = acePointerSample(event, acePointerSamples, width, height)
  if (sample !== undefined) send(...sample)
}
"#;

const POINTER_SAMPLE: &str = r#"function acePointerSample(event, samples, width, height) {
  const element = event.currentTarget
  const bounds = element.getBoundingClientRect()
  if (bounds.width <= 0 || bounds.height <= 0) return
  const x = Math.fround((event.clientX - bounds.left) * (width === undefined ? 1 : width / bounds.width))
  const y = Math.fround((event.clientY - bounds.top) * (height === undefined ? 1 : height / bounds.height))
  if (!Number.isFinite(x) || !Number.isFinite(y)) return
  const qx = Math.round(x * 2)
  const qy = Math.round(y * 2)
  const previous = samples.get(element)
  const now = performance.now()
  if (previous && (now - previous.now < 33 || (previous.qx === qx && previous.qy === qy))) return
  samples.set(element, { qx, qy, now })
  return [x, y]
}
"#;

fn event_message(expr: &ace_core::source::ast::Expr) -> Option<&str> {
    use ace_core::source::ast::ExprKind;
    match &expr.kind {
        ExprKind::Var(name) => Some(&name.name),
        _ => crate::ui::ace_widget_props::self_field(expr),
    }
}

fn handler_fn_name(msg: &str) -> String {
    let mut out = String::from("on");
    for part in msg.split(|c: char| !c.is_alphanumeric()) {
        if part.is_empty() {
            continue;
        }
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            out.extend(chars);
        }
    }
    out
}

fn field_init_js(
    component: &ace_core::source::age_package::AgePackageComponent,
    field: &str,
    lane: &PackageFragmentLane,
    is_list: bool,
) -> Result<(String, Vec<String>), String> {
    use ace_core::source::age_package::AgeSceneValue;
    if let Some((_, v)) = component.field_init_cpu.iter().find(|(n, _)| n == field) {
        if let AgeSceneValue::Int(i) = v {
            return Ok((i.to_string(), Vec::new()));
        }
        if let AgeSceneValue::Bool(b) = v {
            return Ok((b.to_string(), Vec::new()));
        }
    }
    let (_, expr) = component
        .field_inits
        .iter()
        .find(|(n, _)| n == field)
        .ok_or_else(|| format!("source.age.sfc-init: no initial for `{field}`"))?;
    if is_list {
        if let Some(value) = text_list_literal_js(expr)? {
            return Ok((value, Vec::new()));
        }
    }
    if let ace_core::source::ast::ExprKind::StrLit(value) = &expr.kind {
        return Ok((js_string(value), Vec::new()));
    }
    // 受检初值表达式（含 helper 调用）经同一片段 lane 发射；局部名=ref 名。
    let state_fn = format!("__age_state_0_{field}");
    let span = expr.span.start..expr.span.end;
    match lane.emit_expr_at_span(&state_fn, span) {
        Ok(frag) if is_list => {
            let lines = rewrite_lane_locals(&frag.text.join(" "));
            let value = rewrite_lane_locals(&frag.expr);
            Ok((format!("(() => {{ {lines} return {value}; }})()"), frag.helpers))
        }
        Ok(frag) if !frag.text.is_empty() => {
            let joined = frag.text.join(" ");
            if let Some(eq) = joined.find('=') {
                let rhs = joined[eq + 1..]
                    .trim()
                    .trim_end_matches(';')
                    .trim()
                    .to_string();
                Ok((rewrite_lane_locals(&rhs), frag.helpers))
            } else {
                Ok((rewrite_lane_locals(joined.trim()), frag.helpers))
            }
        }
        _ => Ok((expr_to_js(expr)?, Vec::new())),
    }
}

const TEXT_LIST_MODEL_HELPERS: &str = r#"
function __ageCreateTextList(strings) {
  const list = a2x_list_new("str");
  try {
    for (const value of strings) a2x_list_push(list, a2x_str_to_owned(a2x_str_lit(value)));
  } catch (error) {
    __ageReleaseTextList(list);
    throw error;
  }
  return list;
}

function __ageReleaseTextList(list) {
  for (let i = a2x_list_len(list); i > 0; i--) {
    a2x_str_free(a2x_list_remove(list, i - 1));
  }
}

function __ageReplaceTextList(field, next) {
  const previous = field.value;
  if (previous === next) return;
  field.value = next;
  __ageReleaseTextList(previous);
}
"#;

fn text_list_literal_js(expr: &ace_core::source::ast::Expr) -> Result<Option<String>, String> {
    use ace_core::source::ast::ExprKind;
    let ExprKind::ArrayLit(items) = &expr.kind else {
        return Ok(None);
    };
    let values = items
        .iter()
        .map(|item| match &item.kind {
            ExprKind::StrLit(value) => Ok(js_string(value)),
            _ => Err("source.age.sfc-expr: expected a checked text-list literal"),
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Some(format!("__ageCreateTextList([{}])", values.join(", "))))
}

/// 表达式 → JS（域内标量；调用/文本面不在本刀）。
fn expr_to_js(expr: &ace_core::source::ast::Expr) -> Result<String, String> {
    use ace_core::source::ast::{Arg, ExprKind, UnaryOp};
    match &expr.kind {
        ExprKind::IntLit(i) => Ok(i.to_string()),
        ExprKind::BoolLit(b) => Ok(b.to_string()),
        ExprKind::StrLit(s) => Ok(js_string(s)),
        ExprKind::CharLit(_) => Err("source.age.sfc-expr: char literal outside this slice".into()),
        ExprKind::Var(id) => Ok(format!("{}.value", id.name)),
        ExprKind::Field { base, name } => {
            if matches!(&base.kind, ExprKind::Var(v) if v.name == "self") {
                Ok(format!("{}.value", name.name))
            } else {
                Err("source.age.sfc-expr: nested field access outside this slice".into())
            }
        }
        ExprKind::Unary { op, operand } => {
            let inner = expr_to_js(operand)?;
            match op {
                UnaryOp::Neg => Ok(format!("(-{inner})")),
                UnaryOp::Not => Ok(format!("(!{inner})")),
                _ => Err("source.age.sfc-expr: unary op outside this slice".into()),
            }
        }
        ExprKind::Binary { op, lhs, rhs } => {
            let l = expr_to_js(lhs)?;
            let r = expr_to_js(rhs)?;
            let js_op = match op {
                ace_core::source::ast::BinOp::Add => "+",
                ace_core::source::ast::BinOp::Sub => "-",
                ace_core::source::ast::BinOp::Mul => "*",
                ace_core::source::ast::BinOp::Div => "/",
                ace_core::source::ast::BinOp::Rem => "%",
                ace_core::source::ast::BinOp::Eq => "===",
                ace_core::source::ast::BinOp::Ne => "!==",
                ace_core::source::ast::BinOp::Lt => "<",
                ace_core::source::ast::BinOp::Le => "<=",
                ace_core::source::ast::BinOp::Gt => ">",
                ace_core::source::ast::BinOp::Ge => ">=",
                _ => return Err("source.age.sfc-expr: binary op outside this slice".into()),
            };
            Ok(format!("({l} {js_op} {r})"))
        }
        ExprKind::Call { callee, .. } => Err(format!(
            "source.age.sfc-expr: helper call `{}` in a model initial is outside this slice",
            callee.name
        )),
        _ => Err("source.age.sfc-expr: expression shape outside this slice".into()),
    }
}

/// 模板侧表达式：Vue 模板对 setup 里的 ref **自动解包**，故字段/变量不加 `.value`。
fn expr_to_template_js(expr: &ace_core::source::ast::Expr) -> Result<String, String> {
    expr_to_template_js_with_strings(expr, |text| format!("{text:?}"))
}

fn expr_to_template_js_with_strings(
    expr: &ace_core::source::ast::Expr,
    string_literal: fn(&str) -> String,
) -> Result<String, String> {
    use ace_core::source::ast::{Arg, ExprKind, UnaryOp};
    match &expr.kind {
        ExprKind::IntLit(i) => Ok(i.to_string()),
        ExprKind::BoolLit(b) => Ok(b.to_string()),
        ExprKind::StrLit(s) => Ok(string_literal(s)),
        ExprKind::Var(id) => Ok(id.name.clone()),
        ExprKind::Field { base, name } => {
            if matches!(&base.kind, ExprKind::Var(v) if v.name == "self") {
                Ok(name.name.clone())
            } else {
                Err("source.age.sfc-expr: nested field access outside this slice".into())
            }
        }
        ExprKind::Unary { op, operand } => {
            let inner = expr_to_template_js_with_strings(operand, string_literal)?;
            match op {
                UnaryOp::Neg => Ok(format!("(-{inner})")),
                UnaryOp::Not => Ok(format!("(!{inner})")),
                _ => Err("source.age.sfc-expr: unary op outside this slice".into()),
            }
        }
        ExprKind::Binary { op, lhs, rhs } => {
            let l = expr_to_template_js_with_strings(lhs, string_literal)?;
            let r = expr_to_template_js_with_strings(rhs, string_literal)?;
            let js_op = match op {
                ace_core::source::ast::BinOp::Add => "+",
                ace_core::source::ast::BinOp::Sub => "-",
                ace_core::source::ast::BinOp::Mul => "*",
                ace_core::source::ast::BinOp::Div => "/",
                ace_core::source::ast::BinOp::Rem => "%",
                ace_core::source::ast::BinOp::Eq => "===",
                ace_core::source::ast::BinOp::Ne => "!==",
                ace_core::source::ast::BinOp::Lt => "<",
                ace_core::source::ast::BinOp::Le => "<=",
                ace_core::source::ast::BinOp::Gt => ">",
                ace_core::source::ast::BinOp::Ge => ">=",
                ace_core::source::ast::BinOp::And => "&&",
                ace_core::source::ast::BinOp::Or => "||",
                _ => return Err("source.age.sfc-expr: binary op outside this slice".into()),
            };
            Ok(format!("({l} {js_op} {r})"))
        }
        ExprKind::Call { args, .. } if is_format_call(expr) => {
            let mut parts = vec![string_literal("")];
            for arg in args {
                let Arg::Pos(part) = arg else {
                    return Err("source.age.sfc-expr: invalid format string argument".into());
                };
                parts.push(expr_to_template_js_with_strings(part, string_literal)?);
            }
            Ok(format!("({})", parts.join(" + ")))
        }
        _ => Err("source.age.sfc-expr: template expression outside this slice".into()),
    }
}

fn is_format_call(expr: &ace_core::source::ast::Expr) -> bool {
    matches!(&expr.kind, ace_core::source::ast::ExprKind::Call { callee, .. }
        if callee.name == "__fstr")
}

fn js_string(value: &str) -> String {
    serde_json::Value::String(value.to_string())
        .to_string()
        .replace('<', "\\u003c")
}

/// lane 发射文本的局部名改写：`l<i>___age_s_<inst>_<field>` → `<field>.value`。
/// 边界修正（静态核对暴露的预存缺陷）：原实现硬编码 `l0___age_s_0_` 前缀
/// ——**第二个及以后的状态字段（l1/l2/…）漏改**（#3 单字段计数器从未暴露；
/// 双字段源实测 `a2x_add(l1___age_s_0_n, 1)` 裸名进产物=运行时
/// ReferenceError）。泛化为任意局部索引与实例段（字段名=剥局部段与实例段
/// 后的尾段——`___age_s_` 后是 `<inst>_<field>`）。
fn rewrite_lane_locals(line: &str) -> String {
    const MARK: &str = "___age_s_";
    let mut out = String::new();
    let bytes = line.as_bytes();
    let mut rest_start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        // 局部名锚：`l<digits>` 后随 `___age_s_`。
        if bytes[i] == b'l' {
            let mut j = i + 1;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j > i + 1 && line[j..].starts_with(MARK) {
                let field_start = j + MARK.len();
                // 字段名=`___age_s_` 后剥掉实例数字段（`<inst>_`）。
                let mut k = field_start;
                while k < bytes.len() && bytes[k].is_ascii_digit() {
                    k += 1;
                }
                if k > field_start && k < bytes.len() && bytes[k] == b'_' {
                    let field = &line[k + 1..];
                    let end = field
                        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                        .unwrap_or(field.len());
                    if end > 0 {
                        out.push_str(&line[rest_start..i]);
                        out.push_str(&format!("{}.value", &field[..end]));
                        rest_start = k + 1 + end;
                        i = rest_start;
                        continue;
                    }
                }
            }
        }
        i += 1;
    }
    out.push_str(&line[rest_start..]);
    out
}

fn emit_helper(
    lane: &PackageFragmentLane,
    mapped: &str,
    script: &mut String,
) -> Result<Vec<String>, String> {
    // mapped 形如 `a2x_fn_<mangled>`；lane 的 source_name 是 `<mangled>`。
    let suffix = mapped.strip_prefix("a2x_fn_").unwrap_or(mapped);
    let body = lane
        .emit_function_body(suffix)
        .map_err(|e| format!("source.age.sfc-helper: `{mapped}`: {e}"))?;
    let params: Vec<String> = body
        .locals
        .iter()
        .filter(|l| l.role == "param")
        .map(|l| l.emitted_name.clone())
        .collect();
    script.push_str(&format!("function {mapped}({}) {{\n", params.join(", ")));
    for line in &body.text {
        script.push_str("  ");
        script.push_str(line);
        script.push('\n');
    }
    script.push_str("}\n");
    Ok(body.helpers)
}

/// Retain the flat-assignment lane's self-contained scalar helpers when a
/// typed handler in the same file has not already imported their definitions.
fn runtime_helpers(imports: &std::collections::BTreeSet<String>) -> String {
    let mut out = String::new();
    for (name, operator) in [("a2x_add", "+"), ("a2x_sub", "-"), ("a2x_mul", "*")] {
        if !imports.contains(name) {
            out.push_str(&format!(
                "function {name}(a, b) {{\n  if (!Number.isSafeInteger(a) || !Number.isSafeInteger(b) || !Number.isSafeInteger(a {operator} b)) throw new RangeError('{name} overflow');\n  return a {operator} b;\n}}\n"
            ));
        }
    }
    out
}

/// 数值参数：字面量直接内联，其余按绑定表达式发射。
fn numeric_argument(
    items: &[ace_core::source::age_component::ComponentViewItem],
    key: &str,
    default: &str,
) -> Result<(bool, String), String> {
    use ace_core::source::age_component::{ComponentEntryValue, ComponentViewItem};
    use ace_core::source::ast::ExprKind;
    let entry = items.iter().rev().find_map(|item| match item {
        ComponentViewItem::Entry(entry) if entry.key == key => Some(&entry.value),
        _ => None,
    });
    match entry {
        Some(ComponentEntryValue::Expr(expr)) => match &expr.kind {
            ExprKind::StrLit(value) => Ok((false, value.clone())),
            ExprKind::IntLit(value) => Ok((false, value.to_string())),
            _ => Ok((true, expr_to_template_js(expr)?)),
        },
        None => Ok((false, default.to_owned())),
        _ => Err(format!("source.age.sfc-number: unsupported `{key}` binding")),
    }
}

/// `progress`：轨道 + 填充两段 div，宽度按 value/max 计算（字面量在生成期算好，
/// 绑定值在运行时算）。
fn render_progress(
    el: &ace_core::source::age_component::ComponentViewElement,
    ctx: &mut TmplCtx<'_>,
) -> Result<(), String> {
    let mut classes = Vec::new();
    if let Some(default) = plan132_default_classes(el) {
        classes.push(default);
    }
    for sub in &el.items {
        if let ace_core::source::age_component::ComponentViewItem::Entry(entry) = sub {
            if matches!(entry.key.as_str(), "style" | "class") {
                if let ace_core::source::age_component::ComponentEntryValue::Expr(expr) = &entry.value {
                    if let ace_core::source::ast::ExprKind::StrLit(text) = &expr.kind {
                        classes.push(text.clone());
                    }
                }
            }
        }
    }
    let (value_bound, value) = numeric_argument(&el.items, "value", "0")?;
    let (max_bound, max) = numeric_argument(&el.items, "max", "100")?;
    let width = match (value.parse::<f64>(), max.parse::<f64>(), value_bound || max_bound) {
        (Ok(value), Ok(max), false) => format!(
            " style=\"width: {}%\"",
            ((value / max.max(f64::EPSILON) * 100.0).clamp(0.0, 100.0)).round() as i64
        ),
        _ => format!(
            " :style=\"'width: ' + Math.round(Math.min(100, Math.max(0, 100 * Number({value}) / Math.max(1, Number({max}))))) + '%'\""
        ),
    };
    ctx.push_str(&format!(
        "<div class=\"{}\"><div class=\"h-full rounded-full bg-primary\"{width}></div></div>",
        escape_attr(&classes.join(" ").trim())
    ));
    Ok(())
}

fn render_numeric_attributes(
    ctx: &mut TmplCtx<'_>,
    items: &[ace_core::source::age_component::ComponentViewItem],
    defaults: &[(&str, &str)],
) -> Result<(), String> {
    use ace_core::source::age_component::{ComponentEntryValue, ComponentViewItem};
    use ace_core::source::ast::ExprKind;

    for &(key, default) in defaults {
        let entry = items.iter().rev().find_map(|item| match item {
            ComponentViewItem::Entry(entry) if entry.key == key => Some(&entry.value),
            _ => None,
        });
        let (prefix, value) = match entry {
            Some(ComponentEntryValue::Expr(expr)) => match &expr.kind {
                ExprKind::StrLit(value) => ("", value.clone()),
                ExprKind::IntLit(value) => ("", value.to_string()),
                _ => (":", expr_to_template_js(expr)?),
            },
            None => ("", default.to_owned()),
            _ => return Err(format!("source.age.sfc-number: unsupported `{key}` binding")),
        };
        ctx.push_str(&format!(" {prefix}{key}=\"{}\"", escape_attr(&value)));
    }
    Ok(())
}

// Vue's type checker also reads the directive as source text. Use JS escapes
// for characters significant to the surrounding double-quoted attribute.
fn class_binding_string(value: &str) -> String {
    let mut literal = String::from("'");
    for character in value.chars() {
        match character {
            '"' | '\'' | '\\' | '&' | '<' | '>' | '\u{2028}' | '\u{2029}' => {
                literal.extend(character.escape_unicode());
            }
            character if character.is_control() => literal.extend(character.escape_unicode()),
            character => literal.push(character),
        }
    }
    literal.push('\'');
    literal
}

fn class_binding_expr(expr: &ace_core::source::ast::Expr) -> Result<String, String> {
    expr_to_template_js_with_strings(expr, class_binding_string)
}

fn append_conditional_classes(
    element: &ComponentViewElement,
    literals: &mut Vec<String>,
    bindings: &mut Vec<String>,
) -> Result<(), String> {
    for part in conditional_classes(element) {
        match part {
            ComponentClassPart::Value(value) => {
                let ace_core::source::ast::ExprKind::StrLit(value) = &value.kind else {
                    return Err("source.age.sfc-style: class list item is not text".into());
                };
                literals.push(value.clone());
            }
            ComponentClassPart::If { cond, then_value, else_value } => {
                let cond = class_binding_expr(cond)?;
                let then_value = class_binding_expr(then_value)?;
                let else_value = class_binding_expr(else_value)?;
                bindings.push(format!("({cond} ? {then_value} : {else_value})"));
            }
        }
    }
    Ok(())
}

fn render_svg_element(
    element: &ace_core::source::age_component::ComponentViewElement,
    ctx: &mut TmplCtx<'_>,
) -> Result<(), String> {
    let tag = &element.tag;
    let mut attributes = ace_svg::attributes(element, "source.age.sfc-svg")?;
    let text = attributes.remove("text");
    ctx.push_str(&format!("<{tag}"));
    if tag == "svg" {
        ctx.push_str(&format!(" xmlns=\"{}\"", ace_svg::NAMESPACE));
    }
    let mut literal_classes = Vec::new();
    let mut bound_classes = Vec::new();
    for (key, expr) in attributes {
        let literal = ace_svg::scalar_literal(expr);
        if matches!(key, "style" | "class") {
            match literal {
                Some(class) => literal_classes.push(class),
                None => bound_classes.push(class_binding_expr(expr)?),
            }
            continue;
        }
        match literal {
            Some(value) => ctx.push_str(&format!(" {key}=\"{}\"", escape_attr(&value))),
            None => ctx.push_str(&format!(
                " :{key}=\"{}\"",
                escape_attr(&expr_to_template_js(expr)?)
            )),
        }
    }
    append_conditional_classes(element, &mut literal_classes, &mut bound_classes)?;
    if !literal_classes.is_empty() {
        ctx.push_str(&format!(" class=\"{}\"", escape_attr(&literal_classes.join(" "))));
    }
    if !bound_classes.is_empty() {
        ctx.push_str(&format!(" :class=\"[{}]\"", bound_classes.join(", ")));
    }
    ctx.push_str(">");
    if let Some(label) = element.label.as_ref().or(text) {
        match ace_svg::scalar_literal(label) {
            Some(value) => ctx.push_str(&escape_html(&value)),
            None => ctx.push_str(&format!("{{{{ {} }}}}", expr_to_template_js(label)?)),
        }
    }
    ctx.svg_depth += 1;
    let result = render_items(&element.items, ctx);
    ctx.svg_depth -= 1;
    result?;
    ctx.push_str(&format!("</{tag}>"));
    Ok(())
}

/// 模板渲染：逐 view 项。
fn render_items(
    items: &[ace_core::source::age_component::ComponentViewItem],
    ctx: &mut TmplCtx<'_>,
) -> Result<(), String> {
    use ace_core::source::age_component::{ComponentEntryValue, ComponentViewItem};
    for it in items {
        match it {
            ComponentViewItem::Text(leaf) => {
                let selectable_span = ctx.svg_depth == 0
                    && ctx.in_button_depth == 0
                    && ctx.in_unselectable_depth == 0;
                if ctx.svg_depth == 0 && is_format_call(&leaf.expr) {
                    let value = class_binding_expr(&leaf.expr)?;
                    if selectable_span {
                        ctx.push_str(&format!("<span style=\"user-select: text\" v-text=\"{value}\"></span>"));
                    } else {
                        ctx.push_str(&format!("<span v-text=\"{value}\"></span>"));
                    }
                    continue;
                }
                if ctx.svg_depth > 0 {
                    ctx.push_str("<text>");
                } else if selectable_span {
                    ctx.push_str("<span style=\"user-select: text\">");
                } else if ctx.scroll_depth > 0 {
                    ctx.push_str("<span>");
                }
                if let ace_core::source::ast::ExprKind::StrLit(s) = &leaf.expr.kind {
                    ctx.push_str(&escape_html(s));
                } else {
                    let js = expr_to_template_js(&leaf.expr)?;
                    ctx.push_str(&format!("{{{{ {js} }}}}"));
                }
                if ctx.svg_depth > 0 {
                    ctx.push_str("</text>");
                } else if selectable_span || ctx.scroll_depth > 0 {
                    ctx.push_str("</span>");
                }
            }
            // PLAN-1072 刀B：循环项（`for <i>, <v> in <view-data>`）——
            // **组件面形**（视图数据字段经旧管线方言 AST 承载 v-for；包面
            // 脚本无视图数据发射面）——包面模板腿具名拒，不静默丢项。
            ComponentViewItem::For(f) => {
                return Err(format!(
                    "source.age.sfc-view-for: view 循环项 @{}..{} 本面未承载（循环+视图数据是组件面形；包面保持标量模板边界）",
                    f.span.start, f.span.end
                ));
            }
            // PLAN-980 view-if 刀：条件项 → `<template v-if/v-else>`（WEB
            // 模板腿的真语义；else-if 链=嵌套 Cond→嵌套 template v-if）。
            ComponentViewItem::Cond(c) => {
                // 边界（静态核对补）：①条件经 escape_attr（含双引号的比较
                // 表达式不得裸插双引号属性）；②有 else 时保留前置 v-if 锚
                // （空 then 发空 v-if 模板作锚，避免孤立 v-else）；双空臂
                // （无 else 且 then 空）整体跳过。
                let cond_js = escape_attr(&expr_to_template_js(&c.cond)?);
                if !c.then_items.is_empty() || !c.else_items.is_empty() {
                    ctx.push_str(&format!("<template v-if=\"{cond_js}\">"));
                    render_items(&c.then_items, ctx)?;
                    ctx.push_str("</template>");
                }
                if !c.else_items.is_empty() {
                    ctx.push_str("<template v-else>");
                    render_items(&c.else_items, ctx)?;
                    ctx.push_str("</template>");
                }
            }
            ComponentViewItem::Element(el) => {
                if ctx.svg_depth > 0 || el.tag == "svg" {
                    render_svg_element(el, ctx)?;
                    continue;
                }
                if ctx.shell && el.tag == "outlet" {
                    ctx.push_str(r#"<RouterView v-slot="{ Component, route }"><component v-if="Component" :is="Component" :key="route.path" /><pre v-else>ace.route.no-match: no route for {{ route.path }}</pre></RouterView>"#);
                    continue;
                }
                if ctx.routed && matches!(el.tag.as_str(), "link" | "sidebar_menu_button") {
                    let target = el.items.iter().find_map(|item| match item {
                        ComponentViewItem::Entry(entry) if entry.key == "to" => match &entry.value {
                            ComponentEntryValue::Expr(expr) => Some(expr),
                            _ => None,
                        },
                        _ => None,
                    });
                    if let Some(target) = target {
                        match &target.kind {
                            ace_core::source::ast::ExprKind::StrLit(path) => {
                                ctx.push_str(&format!("<RouterLink to=\"{}\">", escape_attr(path)));
                            }
                            _ => {
                                ctx.push_str(&format!("<RouterLink :to=\"{}\">", escape_attr(&expr_to_template_js(target)?)));
                            }
                        }
                        if let Some(label) = &el.label {
                            ctx.push_str(&format!("{{{{ {} }}}}", expr_to_template_js(label)?));
                        }
                        render_items(&el.items, ctx)?;
                        ctx.push_str("</RouterLink>");
                        continue;
                    }
                }
                if widgets::render(el, ctx)? {
                    continue;
                }
                // PLAN-132：原生 <progress> 的填充色不接受主题变量（Chrome 里恒为系统
                // 绿），改发"轨道 + 填充"两段 div，与 Iced 的自绘进度条同构。
                if el.tag == "progress" {
                    render_progress(el, ctx)?;
                    continue;
                }
                // PLAN-136：缺项标签发成真实的 HTML 元素——此前 `switch`/`radio`/
                // `popover` 等按原标签名输出，浏览器当成未知的内联自定义元素。
                let tag = match el.tag.as_str() {
                    "col" | "row" | "scroll" | "mouse-area" | "card" => "div",
                    "text" => "span",
                    "slider" | "checkbox" | "radio" => "input",
                    "switch" => "button",
                    "select-item" | "selectitem" => "option",
                    "popover" | "popover-content" | "tabs" | "tabs-content" | "tooltip-content" => "div",
                    "tooltip" | "popover-trigger" | "tooltip-trigger" | "tabs-trigger" => "span",
                    other => other,
                };
                let mut classes: Vec<String> = Vec::new();
                // PLAN-132：未写 style/class 的标签取共用默认表（与 Iced 投影
                // 同一来源）；显式 class 追加在后，照常覆盖默认值。
                if let Some(default) = plan132_default_classes(el) {
                    classes.push(default);
                }
                // PLAN-132：row/col 的 flex 方向是结构性的，显式样式只替换默认值部分。
                if matches!(el.tag.as_str(), "col" | "row") && !classes.iter().any(|c| c.starts_with("flex ")) {
                    classes.insert(0, if el.tag == "col" { "flex flex-col" } else { "flex flex-row" }.into());
                }
                if el.tag == "scroll" {
                    classes.push("overflow-y-auto".into());
                }
                let mut events: Vec<(String, String)> = Vec::new();
                let mut bound_classes = Vec::new();
                let mut accessibility = std::collections::BTreeMap::new();
                for sub in &el.items {
                    if let ComponentViewItem::Entry(en) = sub {
                        match en.key.as_str() {
                            "style" | "class" => {
                                if let ComponentEntryValue::Expr(e) = &en.value {
                                    if let ace_core::source::ast::ExprKind::StrLit(s) = &e.kind {
                                        classes.push(s.clone());
                                    } else if en.key == "class" && is_format_call(e) {
                                        bound_classes.push(class_binding_expr(e)?);
                                    }
                                }
                            }
                            k if k == "role" || k.strip_prefix("aria-").is_some_and(|suffix| {
                                !suffix.is_empty() && suffix.bytes().all(|byte| {
                                    byte.is_ascii_alphanumeric() || byte == b'-'
                                })
                            }) => {
                                accessibility.insert(k, &en.value);
                            }
                            k if k.starts_with("on") => {
                                if let Some((message, args)) = en.message_call() {
                                    if !args.is_empty() {
                                        return Err(format!(
                                            "source.age.sfc-event-payload: typed view event `{}` requires an emitted handler signature",
                                            message.name,
                                        ));
                                    }
                                    events.push((
                                        k.trim_start_matches("on").to_string(),
                                        handler_fn_name(&message.name),
                                    ));
                                    continue;
                                }
                                if let ComponentEntryValue::Expr(e) = &en.value {
                                    if let Some(msg) = event_message(e) {
                                        let event = k.trim_start_matches("on");
                                        events.push((
                                            event.to_string(),
                                            ctx.event_handler(el, event, msg)?,
                                        ));
                                    } else if el.tag == "mouse-area" {
                                        return Err(format!("source.age.sfc-pointer: `{k}` needs a direct message binding"));
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
                append_conditional_classes(el, &mut classes, &mut bound_classes)?;
                // PLAN-132（AC-05）：可聚焦控件带共用焦点环（`focus-visible:` 时主题
                // ring 色）。此前没有任何焦点类，键盘焦点落到浏览器默认的近黑 1px
                // 轮廓上，深色主题下几乎不可见。
                if let Some(ring) = auto_ui_compiler::style::base_defaults::focus_ring(&el.tag) {
                    classes.push(ring.to_owned());
                }
                // 禁用控件不响应指针并压暗一半：预设里的 `hover:` 不看禁用态，
                // 不加这两条时"Disabled"按钮悬停照常变色，看起来与可用按钮一样。
                if crate::ui::ace_widget_props::flag(el, "disabled") {
                    classes.push("disabled:pointer-events-none disabled:opacity-50".to_owned());
                }
                ctx.push_str(&format!("<{tag}"));
                if let Some(id) = crate::ui::ace_widget_props::literal(el, "id") {
                    ctx.push_str(&format!(" id=\"{}\"", escape_attr(id)));
                }
                if el.tag == "label" {
                    if let Some(for_id) = crate::ui::ace_widget_props::literal(el, "for") {
                        ctx.push_str(&format!(" for=\"{}\"", escape_attr(for_id)));
                        if !events.iter().any(|(ev, _)| ev == "click") {
                            ctx.push_str(" @click=\"if (window.getSelection && !window.getSelection()?.isCollapsed) $event.preventDefault()\"");
                        }
                    }
                }
                let explicit_selectable = crate::ui::ace_widget_props::optional_flag(el, "selectable");
                let is_display_text = matches!(
                    el.tag.as_str(),
                    "text" | "span" | "p" | "label" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "th" | "td" | "badge"
                );
                // PLAN-132（AC-03）：`disabled`/`checked` 是真布尔属性（组件面要求
                // 写布尔字面量），此前模板通道整个丢掉——"Disabled" 按钮仍响应悬停、
                // 仍可 Tab 聚焦，`checked: true` 的复选框渲染成未选中。
                if crate::ui::ace_widget_props::flag(el, "disabled") {
                    ctx.push_str(" disabled");
                }
                if el.tag == "checkbox" {
                    ctx.push_str(" type=\"checkbox\"");
                    if crate::ui::ace_widget_props::flag(el, "checked") {
                        ctx.push_str(" checked");
                    }
                }
                if el.tag == "radio" {
                    ctx.push_str(" type=\"radio\"");
                    if crate::ui::ace_widget_props::flag(el, "checked") {
                        ctx.push_str(" checked");
                    }
                }
                if el.tag == "switch" {
                    ctx.push_str(" type=\"button\" role=\"switch\"");
                    let checked = crate::ui::ace_widget_props::flag(el, "checked");
                    ctx.push_str(&format!(" aria-checked=\"{checked}\""));
                }
                // 结构控件的根是块级容器，触发器与内容各占一行。
                if el.tag == "popover" {
                    classes.push("w-full max-w-md".to_owned());
                }
                if matches!(el.tag.as_str(), "popover" | "tooltip") {
                    classes.push("flex flex-col gap-1 items-start".to_owned());
                }
                if el.tag == "input" {
                    // 字面量属性照原样落到元素上（此前 placeholder/type/value 全丢）。
                    for name in ["type", "placeholder", "value"] {
                        if let Some(value) = crate::ui::ace_widget_props::literal(el, name) {
                            ctx.push_str(&format!(" {name}=\"{}\"", escape_attr(value)));
                        }
                    }
                }
                if el.tag == "textarea" {
                    if let Some(value) = crate::ui::ace_widget_props::literal(el, "placeholder") {
                        ctx.push_str(&format!(" placeholder=\"{}\"", escape_attr(value)));
                    }
                }
                let scroll = el.tag == "scroll"
                    || classes.iter().any(|class| {
                        class.split_whitespace().any(|name| {
                            matches!(name, "overflow-auto" | "overflow-x-auto" | "overflow-y-auto")
                        })
                    });
                if scroll {
                    ctx.push_str(" tabindex=\"0\"");
                }
                if !classes.is_empty() {
                    ctx.push_str(&format!(" class=\"{}\"", escape_attr(&classes.join(" "))));
                }
                if !bound_classes.is_empty() {
                    ctx.push_str(&format!(" :class=\"[{}]\"", bound_classes.join(", ")));
                }
                if explicit_selectable == Some(false) {
                    ctx.push_str(" style=\"user-select: none\"");
                } else if explicit_selectable == Some(true)
                    || (is_display_text && ctx.in_button_depth == 0 && ctx.in_unselectable_depth == 0 && events.is_empty())
                {
                    ctx.push_str(" style=\"user-select: text\"");
                }
                for (key, binding) in accessibility {
                    let ComponentEntryValue::Expr(expr) = binding else {
                        return Err(format!("source.age.sfc-accessibility: unsupported `{key}` binding"));
                    };
                    let (prefix, value) = match &expr.kind {
                        ace_core::source::ast::ExprKind::StrLit(value) => ("", value.clone()),
                        _ => (":", expr_to_template_js(expr)?),
                    };
                    ctx.push_str(&format!(" {prefix}{key}=\"{}\"", escape_attr(&value)));
                }
                for (ev, handler) in &events {
                    ctx.push_str(&format!(" @{ev}=\"{handler}\""));
                }
                match el.tag.as_str() {
                    "slider" => {
                        ctx.push_str(" type=\"range\"");
                        render_numeric_attributes(
                            ctx,
                            &el.items,
                            &[("min", "0"), ("max", "100"), ("step", "1"), ("value", "0")],
                        )?;
                        ctx.push_str(" />");
                        continue;
                    }
                    _ => {}
                }
                if el.tag == "radio" {
                    // 单选框不装子内容：标签走 aria-label（与复选框同一口径）。
                    // 子项是单个 `text "label"` 元素或单个文本叶时，它就是标签。
                    let literal_label = |expr: &ace_core::source::ast::Expr| match &expr.kind {
                        ace_core::source::ast::ExprKind::StrLit(value) => Some(value.clone()),
                        _ => None,
                    };
                    let content: Vec<&ComponentViewItem> = el.items.iter()
                        .filter(|item| !matches!(item, ComponentViewItem::Entry(_)))
                        .collect();
                    let leaf = match content.as_slice() {
                        [ComponentViewItem::Text(leaf)] => literal_label(&leaf.expr),
                        [ComponentViewItem::Element(child)] if child.tag == "text" => {
                            child.label.as_ref().and_then(literal_label)
                        }
                        _ => None,
                    };
                    let label = el.label.as_ref().and_then(|label| match &label.kind {
                        ace_core::source::ast::ExprKind::StrLit(value) => Some(value.clone()),
                        _ => None,
                    }).or(leaf)
                        .or_else(|| crate::ui::ace_widget_props::literal(el, "text").map(str::to_owned));
                    ctx.push_str(" />");
                    // 可见的标签文字跟在单选框后面（与复选框的 aria-label 不同：
                    // 单选的标签必须在控件之外）。
                    if let Some(label) = label {
                        ctx.push_str("<span>");
                        ctx.push_str(&escape_html(&label));
                        ctx.push_str("</span>");
                    }
                    continue;
                }
                ctx.push_str(">");
                if el.tag == "switch" {
                    // 指示点画出来，不依赖字体里的 ◉/○。
                    let thumb = if crate::ui::ace_widget_props::flag(el, "checked") { "bg-primary" } else { "bg-muted-foreground" };
                    ctx.push_str(&format!("<span aria-hidden=\"true\" class=\"inline-block h-3 w-3 shrink-0 rounded-full mr-2 {thumb}\"></span>"));
                }
                if let Some(label) = &el.label {
                    if let ace_core::source::ast::ExprKind::StrLit(s) = &label.kind {
                        ctx.push_str(&escape_html(s));
                    } else if is_format_call(label) {
                        let value = class_binding_expr(label)?;
                        ctx.push_str(&format!("<span v-text=\"{value}\"></span>"));
                    }
                } else if let Some(label) = crate::ui::ace_widget_props::literal(el, "text") {
                    // PLAN-132：`text:` 属性是任何元素的标签内容（此前只有
                    // span/td 消费它，h1/button/label 写 `(text: "…")` 得到空元素）。
                    ctx.push_str(&escape_html(label));
                }
                let enters_button = matches!(
                    el.tag.as_str(),
                    "button" | "switch" | "tabs-trigger" | "alert-dialog-action" | "alert-dialog-cancel"
                );
                let enters_unselectable = explicit_selectable == Some(false);
                ctx.scroll_depth += usize::from(scroll);
                ctx.in_button_depth += usize::from(enters_button);
                ctx.in_unselectable_depth += usize::from(enters_unselectable);
                // PLAN-136：`tabs` 只输出 `default` 命中的面板（否则第一个）——
                // 模板通道没有页签状态，其余面板不渲染。
                let mounted;
                let items: &[ComponentViewItem] = if el.tag == "tabs" {
                    mounted = mounted_tab_items(el);
                    &mounted
                } else {
                    &el.items
                };
                let children = if el.tag == "tabs" {
                    // 触发条横排，面板另起一行。
                    let mut row = Vec::new();
                    let mut rest = Vec::new();
                    for item in items {
                        if matches!(item, ComponentViewItem::Element(child) if child.tag == "tabs-trigger") {
                            row.push(item.clone());
                        } else {
                            rest.push(item.clone());
                        }
                    }
                    ctx.push_str("<div class=\"flex flex-row gap-2\">");
                    render_items(&row, ctx)?;
                    ctx.push_str("</div>");
                    render_items(&rest, ctx)
                } else {
                    render_items(items, ctx)
                };
                ctx.scroll_depth -= usize::from(scroll);
                ctx.in_button_depth -= usize::from(enters_button);
                ctx.in_unselectable_depth -= usize::from(enters_unselectable);
                children?;
                ctx.push_str(&format!("</{tag}>"));
            }
            ComponentViewItem::Entry(_) => {}
        }
    }
    Ok(())
}

/// PLAN-136：`tabs` 要输出的子项——`tabs-content` 只留 `default` 命中的那个。
fn mounted_tab_items(el: &ace_core::source::age_component::ComponentViewElement) -> Vec<ace_core::source::age_component::ComponentViewItem> {
    use ace_core::source::age_component::ComponentViewItem;
    let is_panel = |item: &ComponentViewItem| {
        matches!(item, ComponentViewItem::Element(panel) if panel.tag == "tabs-content")
    };
    let value_of = |item: &ComponentViewItem| match item {
        ComponentViewItem::Element(panel) => {
            crate::ui::ace_widget_props::literal(panel, "value").map(str::to_owned)
        }
        _ => None,
    };
    let panel_indexes: Vec<usize> = el.items.iter().enumerate()
        .filter(|(_, item)| is_panel(item))
        .map(|(index, _)| index)
        .collect();
    let wanted = crate::ui::ace_widget_props::literal(el, "default").map(str::to_owned);
    let active = wanted.as_ref().and_then(|wanted| {
        panel_indexes.iter().copied().find(|index| value_of(&el.items[*index]).as_deref() == Some(wanted.as_str()))
    })
        .or_else(|| panel_indexes.first().copied());
    el.items.iter().enumerate()
        .filter(|(index, item)| !is_panel(item) || Some(*index) == active)
        .map(|(_, item)| item.clone())
        .collect()
}

/// PLAN-132：标签在未写 `style`/`class` 时得到的共用默认类串。按钮按
/// variant/size 取预设表；其余标签取基础默认表；有显式样式的标签不取
/// 默认值（作者覆盖仍然逐类生效，无需再叠默认值）。
fn plan132_default_classes(el: &ace_core::source::age_component::ComponentViewElement) -> Option<String> {
    use crate::ui::ace_widget_props::literal;
    let explicit = literal(el, "style").is_some() || literal(el, "class").is_some();
    if explicit {
        return None;
    }
    if el.tag == "button" {
        let variant = literal(el, "variant").unwrap_or_default();
        let size = literal(el, "size").unwrap_or_default();
        let classes = auto_ui_compiler::style::base_defaults::button_default(variant, size);
        return (!classes.is_empty()).then_some(classes);
    }
    let scroll = if el.tag == "scroll" { " overflow-y-auto" } else { "" };
    auto_ui_compiler::style::base_defaults::tag_default(&el.tag)
        .map(|classes| format!("{classes}{scroll}"))
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn escape_attr(s: &str) -> String {
    escape_html(s).replace('"', "&quot;")
}

/// PLAN-132（AC-03）：受检包 SFC 内嵌共用默认表与"variant × size"按钮预设，渲染器
/// 只查表——与 Iced 投影同一来源，不再在 JS 里另写默认值。
#[cfg(test)]
mod plan132_checked_defaults_tests {
    use super::*;

    /// PLAN-132（AC-03/05，Vue 模板通道）：禁用/选中布尔属性、输入框字面量属性
    /// 与共用焦点环都要落到标记上。真实浏览器取证抓到此前 `disabled`/`checked`
    /// 整个丢失（"Disabled" 按钮仍可悬停、可 Tab 聚焦），键盘焦点是浏览器默认
    /// 的近黑 1px 轮廓。
    /// PLAN-136（R-02，模板通道）：缺项标签发成真实的 HTML 元素——单选框是不带
    /// 子内容的 `<input type="radio">`，开关是带圆点的按钮，`tabs` 只输出默认面板，
    /// `select-item` 是 `<option>`，结构控件的根是块级容器。
    #[test]
    fn template_emits_the_gap_tags_as_real_elements() {
        let source = r#"widget Main {
    view {
        col {
            select (id: "s") { select-item (text: "Apple", value: "apple") {} }
            switch (id: "w", checked: true, text: "Airplane mode") {}
            radio (id: "r", text: "Option") {}
            radio (id: "r2") { text "Child label" }
            tabs (id: "t", default: "b") {
                tabs-trigger (text: "A", value: "a") {}
                tabs-content (value: "a") { text "PANEL-A" }
                tabs-content (value: "b") { text "PANEL-B" }
            }
            popover (id: "p") { popover-trigger { text "Open" } popover-content { text "Body" } }
        }
    }
}"#;
        let unit = ace_core::source::packages::PackageModuleInput {
            package: "app".to_owned(),
            version: "1.0.0".to_owned(),
            id: "main".to_owned(),
            source: source.to_owned(),
            provider: None,
        };
        let sfc = generate_package_sfc(&[unit], "app::main").expect("package SFC");
        assert!(sfc.contains("<option>Apple</option>"), "{sfc}");
        let switch = sfc.split("<button id=\"w\"").nth(1).expect("switch is a button");
        assert!(switch.starts_with(" type=\"button\" role=\"switch\" aria-checked=\"true\" class=\""), "{switch}");
        assert!(switch.contains("rounded-full mr-2 bg-primary\"></span>Airplane mode"), "{switch}");
        assert!(sfc.contains("<input id=\"r\" type=\"radio\" class=\"") && sfc.contains("<span>Option</span>"), "{sfc}");
        assert!(sfc.contains("<span>Option</span>"), "the radio label stays visible beside it: {sfc}");
        assert!(sfc.contains("<span>Child label</span>"), "a child text leaf is a radio label too: {sfc}");
        assert!(sfc.contains("<div class=\"flex flex-row gap-2\"><span>A</span>"), "tab triggers sit in a row: {sfc}");
        assert!(sfc.contains("PANEL-B") && !sfc.contains("PANEL-A"), "only the default panel: {sfc}");
        assert!(sfc.contains("flex flex-col gap-1 items-start"), "structural roots stack their children: {sfc}");
        // 八个标签及其子件：一个都不能以原始标签名漏到标记里。
        for raw in [
            "<switch", "<radio", "<popover", "<popover-trigger", "<popover-content", "<tabs", "<tabs-trigger",
            "<tabs-content", "<tooltip", "<tooltip-trigger", "<tooltip-content", "<select-item", "<ul-",
        ] {
            assert!(!sfc.contains(raw), "raw custom element {raw} leaked: {sfc}");
        }
    }

    #[test]
    fn template_keeps_disabled_checked_input_attributes_and_the_focus_ring() {
        let source = r#"widget Main {
    view {
        col {
            button (text: "Off", variant: "primary", disabled: true, id: "b-off") {}
            button (text: "On", variant: "primary", id: "b-on") {}
            input (placeholder: "Email", type: "password", value: "secret", disabled: true, id: "f-off") {}
            checkbox (checked: true, disabled: true, id: "c-on") {}
            checkbox (id: "c-off") {}
            h1 (text: "Title", id: "t") {}
        }
    }
}
"#;
        let unit = ace_core::source::packages::PackageModuleInput {
            package: "app".to_owned(),
            version: "1.0.0".to_owned(),
            id: "main".to_owned(),
            source: source.to_owned(),
            provider: None,
        };
        let sfc = generate_package_sfc(&[unit], "app::main").expect("package SFC");
        let ring = auto_ui_compiler::style::base_defaults::FOCUS_RING;
        let off = sfc.split("<button id=\"b-off\" disabled class=\"").nth(1).expect("the disabled button");
        assert!(off.starts_with(&format!("{} {ring} disabled:pointer-events-none disabled:opacity-50", auto_ui_compiler::style::base_defaults::button_default("primary", ""))), "{off}");
        assert!(sfc.contains("<button id=\"b-on\" class=\""), "{sfc}");
        assert!(!sfc.contains("<button id=\"b-on\" disabled"), "{sfc}");
        assert!(
            sfc.contains("<input id=\"f-off\" disabled type=\"password\" placeholder=\"Email\" value=\"secret\" class=\""),
            "{sfc}"
        );
        assert!(sfc.contains("<input id=\"c-on\" disabled type=\"checkbox\" checked class=\""), "{sfc}");
        assert!(sfc.contains("<input id=\"c-off\" type=\"checkbox\" class=\""), "{sfc}");
        assert!(!sfc.contains("id=\"c-off\" type=\"checkbox\" checked"), "{sfc}");
        let on = sfc.split("<button id=\"b-on\" class=\"").nth(1).expect("the enabled button");
        assert!(on.starts_with(&format!("{} {ring}", auto_ui_compiler::style::base_defaults::button_default("primary", ""))), "{on}");
        let title = sfc.split("<h1 id=\"t\" class=\"").nth(1).expect("the heading");
        assert!(!title.starts_with(&format!("{} {ring}", auto_ui_compiler::style::base_defaults::tag_default("h1").unwrap_or_default())), "a heading owns no focus ring: {title}");
    }

    #[test]
    fn checked_sfc_embeds_shared_defaults_and_button_presets() {
        let source = "widget Main {
    view {
        col { button (text: \"Go\", variant: \"primary\") {} }
    }
}
";
        let unit = ace_core::source::packages::PackageModuleInput {
            package: "app".to_owned(),
            version: "1.0.0".to_owned(),
            id: "main".to_owned(),
            source: source.to_owned(),
            provider: None,
        };
        let sfc = super::checked_widgets::generate(&[unit], "app::main", &["ac.source.modules.packages/v1".to_owned()], None, false, None)
            .expect("checked package SFC")
            .source;
        assert!(sfc.contains("const aceBaseDefaults = {"), "defaults table is embedded");
        assert!(sfc.contains("\"codeblock\": \"rounded-md border bg-muted p-4 font-mono text-sm text-foreground\""), "{sfc}");
        assert!(sfc.contains("const aceButtonPresets = {"), "button presets are embedded");
        assert!(sfc.contains("const aceFocusRing = {"), "the focus ring table is embedded");
        assert!(sfc.contains("\"button\": \"focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"), "buttons own the shared focus ring");
        assert!(sfc.contains("\"primary|\": \"bg-primary text-primary-foreground font-medium rounded-md hover:bg-primary/90 h-10 px-4\""), "a variant button without a size takes the default size");
        assert!(sfc.contains("\"|\": \"\""), "a bare button has no preset");
        assert!(sfc.contains("sharedDefault ?? layout[tag]"), "the shared table outranks the renderer's own table");
        assert!(sfc.contains("aceButtonPresets[`${properties.get('variant') ?? ''}|${properties.get('size') ?? ''}`]"), "buttons look up their preset");
    }
}

#[cfg(test)]
mod p980_cond_render_tests {
    //! PLAN-980 view-if 边界（静态核对两缺陷）的单元级判据：转义（含双引号
    //! 比较条件→&quot;）与空 then 的 v-if 锚（非孤立 v-else）。集成档（真
    //! Vue 编译+分支切换）见 tests/plan980_package_sfc.rs——包面 checker 的
    //! 条件值域（str 字面量比较/props 读）是另一具名边界，此处手造 Expr
    //! 直测渲染机械。
    use super::*;
    use ace_core::atom_text::Span;
    use ace_core::source::age_component::{
        ComponentViewCond, ComponentViewElement, ComponentViewItem,
    };
    use ace_core::source::ast::{BinOp, Expr, ExprKind, Ident};

    fn self_field(name: &str) -> Expr {
        let sp = Span { start: 0, end: 0 };
        Expr {
            span: sp,
            kind: ExprKind::Field {
                base: Box::new(Expr {
                    span: sp,
                    kind: ExprKind::Var(Ident {
                        name: "self".to_string(),
                        span: sp,
                    }),
                }),
                name: Ident {
                    name: name.to_string(),
                    span: sp,
                },
            },
        }
    }

    fn str_lit(v: &str) -> Expr {
        Expr {
            span: self_field("x").span,
            kind: ExprKind::StrLit(v.to_string()),
        }
    }

    fn cond_item(
        cond: Expr,
        then_items: Vec<ComponentViewItem>,
        else_items: Vec<ComponentViewItem>,
    ) -> ComponentViewItem {
        ComponentViewItem::Cond(ComponentViewCond {
            cond,
            then_items,
            else_items,
            span: self_field("x").span,
        })
    }

    fn render(items: &[ComponentViewItem]) -> String {
        let mut out = String::new();
        let mut ctx = TmplCtx::new(&mut out, false, false);
        render_items(items, &mut ctx).expect("render ok");
        out
    }

    /// 含双引号的比较条件 → 属性转义（非裸插）。
    #[test]
    fn p980_cond_attr_escapes_double_quotes() {
        let sp = self_field("x").span;
        let cmp = Expr {
            span: sp,
            kind: ExprKind::Binary {
                op: BinOp::Eq,
                lhs: Box::new(self_field("mode")),
                rhs: Box::new(str_lit("dark")),
            },
        };
        let out = render(&[cond_item(
            cmp,
            vec![ComponentViewItem::Text(leaf("d"))],
            vec![],
        )]);
        assert!(
            out.contains("v-if=\"(mode === &quot;dark&quot;)\">"),
            "quoted cond is attr-escaped: {out}"
        );
        assert!(
            !out.contains("\"dark\""),
            "no raw double quotes inside the attr: {out}"
        );
    }

    /// 空 then + else → 空 v-if 锚紧邻 v-else（非孤立 v-else）。
    #[test]
    fn p980_cond_empty_then_keeps_vif_anchor() {
        let out = render(&[cond_item(
            self_field("flag"),
            vec![],
            vec![ComponentViewItem::Text(leaf("f"))],
        )]);
        assert_eq!(
            out,
            "<template v-if=\"flag\"></template><template v-else><span style=\"user-select: text\">f</span></template>"
        );
    }

    /// 双空臂（无 else 且 then 空）整体跳过。
    #[test]
    fn p980_cond_both_empty_skips() {
        let out = render(&[cond_item(self_field("flag"), vec![], vec![])]);
        assert_eq!(out, "", "no output for a fully empty conditional");
    }

    /// 局部名改写泛化（静态核对暴露的预存缺陷）：`l1/l2…___age_s_<i>_` 与
    /// `l0` 同改（原硬编码 l0——第二字段起漏改=运行时 ReferenceError）。
    #[test]
    fn p980_rewrite_lane_locals_maps_every_local_index() {
        assert_eq!(
            rewrite_lane_locals("const t0 = a2x_add(l1___age_s_0_n, 1);"),
            "const t0 = a2x_add(n.value, 1);"
        );
        assert_eq!(
            rewrite_lane_locals("l0___age_s_0_count = l2___age_s_1_other;"),
            "count.value = other.value;"
        );
        assert_eq!(rewrite_lane_locals("plain_ident"), "plain_ident");
    }

    fn leaf(label: &str) -> ace_core::source::age_h0::AgeTextLeaf {
        let sp = self_field("x").span;
        ace_core::source::age_h0::AgeTextLeaf {
            role: "view".to_string(),
            spelling: "text".to_string(),
            component_span: sp,
            expr: str_lit(label),
            span: sp,
        }
    }

    /// PLAN-118（T-06 回归）：031-paint 的 linked front（widget 级 package 导入 +
    /// 惰性 view-data 模型）经包面 SFC 生成器出件——子 widget 通道/站点内联、
    /// 入口组件位齐全；生产 `str` 面已归一（storage → 状态字段）。
    #[test]
    fn plan118_paint_linked_front_sfc_produces_checked_app() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ui/031-paint");
        let app_at = root.join("src/front/app.at");
        let source = std::fs::read_to_string(&app_at).expect("paint app source");
        let prepared = crate::ui::ace_source_prep::prepare_component_source(&root, &source)
            .expect("paint entry prep")
            .source;
        let sfc = generate_linked_front_sfc(&app_at, &prepared, &[])
            .expect("linked front generation")
            .expect("paint is a linked front");
        assert_eq!(sfc.app_name, "App");
        assert!(sfc.app.len() > 500_000, "checked app SFC is embedded, len={}", sfc.app.len());
        assert!(sfc.app.contains("AcePackageView"));
        assert!(sfc.app.contains("ColorPicker"), "child widget site is wired");
        assert!(sfc.app.contains("\"PickCommitted\""), "outbound channel maps to the parent handler");
        assert!(
            sfc.app.contains("[\"cancelled\"]: \"PickCancelled\""),
            "unit cancel maps to the parent handler"
        );
        // Paint's save and load must share a model field. The embedded widget
        // runtime also has its own Map.get/set fallback for other packages.
        assert!(prepared.contains(".__st_paint_canvas_v1 ="));
        assert!(prepared.contains("= .__st_paint_canvas_v1"));
        let runtime = ace_a2x_ts::script_widget_runtime_body();
        let (before, after) = sfc.app
            .split_once(runtime.as_str())
            .expect("embedded widget runtime");
        for app in [before, after] {
            assert!(!app.contains("storage.set"), "save must use model state");
            assert!(!app.contains("storage.get"), "load must use model state");
        }
    }
}
