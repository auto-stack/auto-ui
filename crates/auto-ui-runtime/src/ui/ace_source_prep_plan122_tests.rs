//! PLAN-122（028-launcher）永久回归：包面目标的 widget 模型/handler 等价改写。
//!
//! 最小用例覆盖各项改写的适用边界。028 集成用例使用最小视图，
//! 单独检查实际模型和 handler。

use super::*;

/// 带工程根的临时目录 + 给定 app 源；返回 (root, path)。
fn project(app: &str) -> (PathBuf, PathBuf) {
    let root = std::env::temp_dir().join(format!(
        "p122-prep-{}-{:?}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(root.join("src/front")).unwrap();
    std::fs::write(root.join("pac.at"), "name: \"app\"\nversion: \"0.1.0\"\n").unwrap();
    let path = root.join("src/front/app.at");
    std::fs::write(&path, app).unwrap();
    (root, path)
}

fn prep(app: &str) -> String {
    let (root, _) = project(app);
    let out = prepare_component_source(&root, app).expect("prepare").source;
    let _ = std::fs::remove_dir_all(root);
    out
}

/// widget 级包导入：`prepare_component_source` 以此判定包面目标。
const PKG_USE: &str = "    use { package: widgets from \"../../../packages/widgets\" }\n";

fn app(model: &str, handlers: &str) -> String {
    format!(
        "widget App {{\n{PKG_USE}    msg {{ Init, Go }}\n\n    model {{\n        var q str = \"\"\n        var last str = \"\"\n{model}    }}\n\n    view {{ text .q {{ }} }}\n\n    on {{\n        .Init -> {{ .q = \"\" }}\n        .Go -> {{\n{handlers}        }}\n    }}\n}}\n"
    )
}

#[test]
fn plan122_types_widget_model_lists_for_package_targets() {
    let out = prep(&app(
        "        var cats = [\"all\", \"tool\"]\n        var apps = [\n            \"a\",\n            \"b\"\n        ]\n        var ranked = []\n        var recent = []\n        var items List = []\n",
        "            var nm = .apps[0]\n            .ranked.push({ i: 1, name: nm })\n            .recent.push(.apps[1])\n            var local List = []\n            local.push({ id: .apps[0] })\n            .items = local\n",
    ));
    println!("{out}");
    assert!(out.contains("var cats List<str> = [\"all\", \"tool\"]"), "{out}");
    assert!(out.contains("var apps List<str> = ["), "多行字面量列表：{out}");
    assert!(out.contains("var recent List<str> = []"), "{out}");
    assert!(out.contains("type RankedRow {") && out.contains("var ranked List<RankedRow> = []"), "{out}");
    // 裸 `List` 模型字段按赋值来源的 push 点定型；整体赋值的局部列表带同一元素类型。
    assert!(out.contains("type ItemsRow {") && out.contains("var items List<ItemsRow> = []"), "{out}");
    assert!(out.contains("var local List<ItemsRow> = []"), "{out}");
}

#[test]
fn plan122_component_targets_keep_their_model_spelling() {
    let src = app(
        "        var cats = [\"all\", \"tool\"]\n        var ranked = []\n",
        "            .last = \"x\"\n",
    )
    .replace(PKG_USE, "");
    let out = prep(&src);
    assert!(out.contains("var cats = [\"all\", \"tool\"]"), "非包面目标不归一：{out}");
    assert!(!out.contains("type RankedRow"), "{out}");
}

#[test]
fn plan122_leaves_an_uninferrable_list_untouched() {
    let out = prep(&app("        var xs = []\n", "            .last = \"x\"\n"));
    assert!(out.contains("var xs = []"), "没有 push 点就不猜类型：{out}");
    assert!(!out.contains("List<"), "{out}");
}

#[test]
fn plan122_for_in_over_a_model_list_becomes_an_indexed_loop() {
    let out = prep(&app(
        "        var ranked = []\n",
        "            var row = { i: 1, name: \"a\", title: \"t\" }\n            .ranked.push(row)\n            for item in .ranked {\n                if item.i == 1 {\n                    .last = item.title\n                }\n            }\n",
    ));
    assert!(!out.contains("for item in .ranked"), "{out}");
    assert!(out.contains("var __p122_i0 int = 0") && out.contains("for __p122_i0 < .ranked.len() {"), "{out}");
    assert!(out.contains(".ranked[__p122_i0].i == 1") && out.contains(".ranked[__p122_i0].title"), "{out}");
    assert!(out.contains("__p122_i0 = __p122_i0 + 1"), "循环尾推进计数器：{out}");
}

#[test]
fn plan122_for_in_bare_item_reads_become_subscript_reads() {
    let out = prep(&app(
        "        var ids List<str> = []\n",
        "            for id in .ids {\n                if id == \"a\" {\n                    .last = id\n                }\n            }\n",
    ));
    assert!(out.contains("if .ids[__p122_i0] == \"a\" {") && out.contains(".last = .ids[__p122_i0]"), "{out}");
}

#[test]
fn plan122_record_element_reads_are_hoisted_as_typed_locals() {
    let out = prep(&app(
        "        var ranked = []\n        var apps_titles List<str> = []\n        var apps_names List<str> = []\n",
        "            var row = { i: .ranked.len(), name: .apps_names[0], title: .apps_titles[0].slice(0, 1) }\n            .ranked.push(row)\n            var scored = []\n            scored.push({ name: \"n\", title: \"t\" })\n            var best int = 0\n            var row3 = { name: scored[best].name, title: \"x\" }\n            .ranked.push(row3)\n",
    ));
    println!("{out}");
    // 记录局部内联进模型列表 push。
    assert!(!out.contains("var row = {") && !out.contains("var row3 = {"), "{out}");
    assert!(out.contains(".ranked.push({"), "{out}");
    // 字段值读列表元素 → 带类型的局部；元素读上调方法 → 先绑元素。
    assert!(out.contains("var __p122_v") && out.contains("Str = .apps_names[0]"), "{out}");
    let (elem, call) = (
        out.find("Str = .apps_titles[0]").expect("element read bound first"),
        out.find(".slice(0, 1)").expect("method call kept"),
    );
    assert!(elem < call, "{out}");
    // 局部记录列表取字段：`scored[best].name`。
    assert!(out.contains("Str = scored[best].name"), "{out}");
}

#[test]
fn plan122_does_not_inline_a_record_local_used_elsewhere() {
    let out = prep(&app(
        "        var ranked = []\n",
        "            var row = { i: 1, name: \"a\" }\n            .last = row.name\n            .ranked.push(row)\n",
    ));
    assert!(out.contains("var row = {"), "下一处使用不是 push 实参时保持原样：{out}");
    assert!(out.contains(".ranked.push(row)"), "{out}");
}

#[test]
fn plan122_model_list_move_is_delayed_past_the_last_local_read() {
    let out = prep(&app(
        "        var recent List<str> = []\n",
        "            var nr = []\n            nr.push(\"a\")\n            .recent = nr\n            if nr.len() > 0 {\n                .last = nr[0]\n            }\n            .q = \"x\"\n",
    ));
    let (assign, read) = (
        out.find(".recent = nr").expect("assignment kept"),
        out.find(".last = nr[0]").expect("read kept"),
    );
    assert!(assign > read, "赋值（移动）必须晚于最后一次读：{out}");
    // 其后只与 `nr` 无关的语句不被卷入：`.q = "x"` 仍在赋值之后。
    assert!(out.find(".q = \"x\"").unwrap() > assign, "{out}");
}

#[test]
fn plan122_keeps_a_model_assignment_in_place_when_the_field_is_read_after() {
    let out = prep(&app(
        "        var recent List<str> = []\n",
        "            var nr = []\n            nr.push(\"a\")\n            .recent = nr\n            .q = .recent\n            .last = nr[0]\n",
    ));
    let (assign, read) = (out.find(".recent = nr").unwrap(), out.find(".last = nr[0]").unwrap());
    assert!(assign < read, "其间读写同一模型字段时保持原序：{out}");
}

#[test]
fn plan122_guards_an_else_branch_that_moves_a_later_used_string_local() {
    let guarded = prep(&app(
        "",
        "            var group = .q\n            var label = if group == \"a\" {\n                \"x\"\n            } else {\n                group\n            }\n            .last = group\n",
    ));
    assert!(guarded.contains("else {\n                group + \"\"\n            }"), "{guarded}");
    let untouched = prep(&app(
        "",
        "            var group = .q\n            var label = if group == \"a\" {\n                \"x\"\n            } else {\n                group\n            }\n            .last = label\n",
    ));
    assert!(untouched.contains("else {\n                group\n            }"), "其后不再读 `group` 时不动：{untouched}");
}

#[test]
fn plan122_empty_list_record_fields_become_typed_locals() {
    let out = prep(&app(
        "        var items List = []\n",
        "            var local List = []\n            local.push({ id: \"a\", keywords: [] })\n            .items = local\n",
    ));
    assert!(out.contains("var __p122_v0 List<str> = []") && out.contains("keywords: __p122_v0"), "{out}");
    assert!(out.contains("keywords List<str>"), "{out}");
}

#[test]
fn plan122_handler_prep_preserves_authored_returns_and_multiline_conditions() {
    let out = prep(&app(
        "",
        "            if .q != \"\" ||\n                .last != \"\" { return }\n            .q = \"a\"\n            if .last == \"\" { return }\n            .q = \"b\"\n",
    ));
    assert!(out.contains(".q != \"\" ||\n                .last != \"\" { return }"), "{out}");
    assert!(out.contains(".q = \"a\"\n            if .last == \"\" { return }\n            .q = \"b\""), "{out}");
}

#[test]
fn plan122_a_handler_without_control_flow_keeps_its_text() {
    let src = app("", "            var n int = 0\n            while n < 2 {\n                n = n + 1\n            }\n            .last = .q\n");
    let out = prep(&src);
    assert!(out.contains("while n < 2 {\n                n = n + 1\n            }"), "{out}");
    assert!(!out.contains("__p119_"), "{out}");
}

#[test]
fn plan122_vue_storage_preserves_the_explicit_binding_for_a_key() {
    let source = r#"
widget App {
    use { package: widgets from "./widgets" }
    msg { Save, Restore(str) }
    model { var choice Str = "" }
    bind { "storage:example.choice:choice" -> .Restore }
    on {
        .Save -> {
            storage.set("example.choice", .choice)
            storage.set("example.recent", .choice)
        }
        .Restore(value) -> { .choice = value }
    }
    view { text .choice {} }
}
"#;
    let root = tempfile::tempdir().unwrap();
    let prepared = prepare_vue_component_source(root.path(), source).unwrap().source;
    assert_eq!(prepared.matches("\"storage:example.choice:").count(), 1);
    assert!(prepared.contains("\"storage:example.recent:__st_example_recent\" -> .__auto_restore___st_example_recent"));
    assert!(prepared.contains(".Restore(value) -> { .choice = value }"));
}

/// 028 真语料：全部 handler（含 `.ApplyFilter` 的排序/投影、`.Launch` 的
/// recent 维护、`.PaletteInvoke` 的早退）经 prep 后可在 AGE 包面装载。视图换成
/// 最小。本用例覆盖 Launcher 的模型和 handler。
#[test]
fn plan122_launcher_handlers_load_through_the_package_face() {
    let app_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ui/028-launcher");
    let path = app_root.join("src/front/app.at");
    let src = std::fs::read_to_string(&path).expect("028 app source");
    let view_open = src.find("\n    view {").expect("view section");
    let mut depth = 0i32;
    let mut view_close = view_open;
    for (i, c) in src[view_open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    view_close = view_open + i + 1;
                    break;
                }
            }
            _ => {}
        }
    }
    let minimal_view = format!("{}\n    view {{ text .q {{ }} }}{}", &src[..view_open], &src[view_close..]);
    let prepared = prepare_component_source(&app_root, &minimal_view).expect("prepare 028").source;
    assert!(prepared.contains("List<RankedRow>") && prepared.contains("List<GridrowsRow>"), "model typed");
    assert!(prepared.contains("{ return }"), "PaletteInvoke early returns reach the AGE compiler");
    assert!(prepared.contains(".palette_items = command_results"), "the ranking projection reaches the model");
    assert!(prepared.contains(".gridrows.push"), "the grid projection reaches the model");
    let units = vec![ace_core::source::packages::PackageModuleInput {
        package: "app".into(),
        version: "1.0.0".into(),
        id: "app".into(),
        source: prepared,
        provider: None,
    }];
    crate::ui::ace_node_desktop::NodeDesktopBridge::load_package(units, "app::app", 1)
        .map_err(|e| format!("028 handlers must load through the AGE package face: {e}"))
        .unwrap();
}
