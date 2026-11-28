//! PLAN-105 T-02（U03 013）：**013-todo 浏览器腿（A2Vue lane）**的真实源回归。
//!
//! 两个层次：
//! 1. `lane_sfc_*`：`prepare_component_source` → `generate_sfc_with_lane`——app
//!    单元出模板与 `@click`，todo_list 单元出 `v-for`（列表渲染）。这是
//!    **不依赖 S1/MIR** 的浏览器腿证据。
//! 2. `package_lane_generates_the_whole_package`：包片段 lane（`generate_package_sfc`）
//!    在 S1 落地后已能生成整包（PLAN-131 翻转为结构断言）；缺 store 单元时具名拒绝。
use ace_core::source::packages::PackageModuleInput;
use auto_ui_runtime::ui::ace_package_sfc::generate_package_sfc;
use auto_ui_runtime::ui::ace_source_prep::prepare_component_source;
use auto_ui_runtime::ui::ace_vue_script::{generate_sfc_with_lane, generate_sfcs_with_lane_product};
use std::path::{Path, PathBuf};

fn project_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ui/013-todo")
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(project_root().join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"))
}

fn prepared(rel: &str) -> String {
    let root = project_root();
    prepare_component_source(&root, &read(rel))
        .unwrap_or_else(|e| panic!("prep {rel}: {e}"))
        .source
}

#[test]
fn p105_p013_lane_sfc_app_has_template_and_events() {
    std::env::set_var("P105_MEM_BACKEND", "1");
    let (sfc, _bodies, _absent) =
        generate_sfc_with_lane(&prepared("src/front/app.at"), "src/front/app.at")
            .expect("013 app 单元生成 SFC");
    assert!(sfc.contains("<template>"), "模板存在");
    assert!(sfc.contains("@click"), "事件绑定（add/filter/toggle）进模板");
}

#[test]
fn p105_p013_lane_sfc_list_has_v_for() {
    std::env::set_var("P105_MEM_BACKEND", "1");
    let (sfc, _bodies, _absent) =
        generate_sfc_with_lane(&prepared("src/front/todo_list.at"), "src/front/todo_list.at")
            .expect("013 todo_list 单元生成 SFC");
    assert!(sfc.contains("<template>"), "模板存在");
    assert!(sfc.contains("v-for"), "列表渲染进模板");
    assert!(sfc.contains("@click"), "行内事件进模板");
}

/// PLAN-131：本用例原是「包片段 lane 停在 S1」的现状钉点。S1 早已落地；2026-11-28
/// 按 1112 的 ASE 入口同一套单元（app＋store＋todo_list＋types，各过**包面 prep**）
/// 生成成功，翻转为结构断言。包面 SFC 是渲染函数形式（`h(`），不是模板指令，所以
/// 断言的是 handler 名与子组件引用，而不是 `@click`/`v-for` 字面量。
#[test]
fn p105_p013_package_lane_generates_the_whole_package() {
    std::env::set_var("P105_MEM_BACKEND", "1");
    let root = project_root();
    let units: Vec<PackageModuleInput> = ["app", "todo_store", "todo_list", "types"]
        .iter()
        .map(|id| {
            let src = read(&format!("src/front/{id}.at"));
            PackageModuleInput {
                package: "app".into(),
                version: "1.0.0".into(),
                id: (*id).into(),
                source: auto_ui_runtime::ui::ace_source_prep::prepare_package_source(&root, &src),
                provider: None,
            }
        })
        .collect();
    let sfc = generate_package_sfc(&units, "app::app").expect("013 whole package generates an SFC");
    assert!(sfc.contains("<template>"), "template block");
    assert!(sfc.contains("<script setup>"), "script block");
    assert!(sfc.contains("h("), "the package view is emitted as a render function");
    for handler in ["ToggleAll", "AddTodo", "SetInput"] {
        assert!(sfc.contains(handler), "handler {handler} reaches the SFC");
    }
    assert!(sfc.contains("TodoList"), "the child component is referenced");
}

/// 缺 store 单元时仍是具名拒绝（不是静默生成一个没有 store 的页面）。
#[test]
fn p105_p013_package_lane_without_the_store_unit_is_refused_by_name() {
    std::env::set_var("P105_MEM_BACKEND", "1");
    let units: Vec<PackageModuleInput> = [("app", "src/front/app.at"), ("todo_list", "src/front/todo_list.at")]
        .iter()
        .map(|(id, rel)| PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id: (*id).into(),
            source: prepared(rel),
            provider: None,
        })
        .collect();
    let error = generate_package_sfc(&units, "app::app")
        .expect_err("a unit set without the store cannot resolve `.store`");
    assert!(
        error.contains("model has no field `store`") || error.contains("source.import") || error.contains("source.undefined"),
        "named refusal, got: {error}"
    );
}

/// 013 浏览器腿的**单页装配**：app + todo_list 合源走多 widget lane，产出
/// 根 SFC（App）与子组件 SFC（TodoList），并带子组件 import/引用。
#[test]
fn p105_p013_multi_widget_page_assembles() {
    std::env::set_var("P105_MEM_BACKEND", "1");
    let merged = format!(
        "{}\n{}\n",
        prepared("src/front/app.at"),
        prepared("src/front/todo_list.at")
    );
    let multi = generate_sfcs_with_lane_product(&merged, "src/front/app.at", "./a2x_rt.mjs", "./a2x_rt.mjs")
        .expect("013 双 widget 源生成 SFC 产品");
    assert_eq!(multi.widgets.len(), 2, "App + TodoList 两件产物");
    let app = multi.widgets.iter().find(|w| w.name == "App").expect("App 产物");
    let list = multi.widgets.iter().find(|w| w.name == "TodoList").expect("TodoList 产物");
    assert!(app.sfc.contains("import TodoList from"), "根 SFC 注册子组件: {}", app.sfc.lines().take(6).collect::<Vec<_>>().join(" | "));
    assert!(app.sfc.contains("<TodoList"), "根 SFC 渲染子组件");
    assert!(app.sfc.contains("@click"), "根 SFC 承载事件");
    assert!(list.sfc.contains("v-for"), "子组件 SFC 承载列表渲染");
    assert!(list.sfc.contains("@click"), "子组件 SFC 承载行内事件");
}