//! PLAN-1134（T-03/V-05）：受检 A2Vue 前端包生成对 025 的实测。
//!
//! 025 是跨单元 shared store（`use sys_store: SysStore` + `.store.*`）的多单元
//! 工程：单源 inspection 会报 `model has no field store`，入口候选必须走包面
//! 投影（与 AV `load_app` 同一条 `project_age_package_unit`）。
use std::path::PathBuf;

#[test]
fn p1134_a2vue_front_generates_an_sfc_for_the_multi_unit_system_monitor() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/ui/025-sys-monitor/src/front/app.at");
    let source = std::fs::read_to_string(&path).expect("read app.at");
    let modules = auto_ui_runtime::ui::ace_package_sfc::front_route_modules(&path)
        .unwrap_or_else(|error| panic!("front_route_modules: {error}"));
    let (name, sfc) = auto_ui_runtime::ui::ace_package_sfc::generate_package_front_sfc(
        &path, &source, &modules,
    )
    .unwrap_or_else(|error| panic!("A2Vue front generation failed: {error}"));
    assert_eq!(name, "App", "the entry widget name is returned");
    assert!(sfc.starts_with("<template>"), "SFC opens with a template block");
    assert!(sfc.contains("AcePackageView"), "the checked package view is mounted");
    assert!(
        sfc.contains("SysStore") || sfc.contains("store"),
        "the shared store is projected into the SFC"
    );
    assert!(sfc.len() > 100_000, "the whole app is inlined (len={})", sfc.len());
}
