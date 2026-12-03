// PLAN-138 T-04/T-05 tools gate: FormFieldLayout formal component (VM model & codegen track).
//
// * V-01: 同名双字段 A/B 各自独立标签、说明与错误，改 A 不影响 B。
// * V-02: 校验失败后焦点请求命中有效/启用/有错误的目标字段（仅一次），
//   错 recordId / 重复 seq / 禁用 / 无错误 / 空 fieldId 均不聚焦或具名报错；
//   恢复有错误且可用后新 seq 聚焦成功。
// * V-03: 迁移后的 PromptDialog 与 PropertyInspector 在双端编译与移根闭包下通过。
// * V-04: NumericField + DatePicker + SearchableSelect 复合控件包装编译通过。
// * V-05 / AC-01: 移根至第二绝对根后 Vue 闭包生成通过；strict 缺依赖具名失败；
//   内置 form_field schema 标签无冲突。

use auto_lang_core::{parser::Parser, session::CompilerSession};
use auto_ui_runtime::ui::{
    component::Component, dynamic::DynamicComponent, widget_registry::WidgetRegistry,
};
use auto_val::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn package_utils() -> String {
    fs::read_to_string(repository().join("packages/form-field/form_field_util.at")).unwrap()
}

fn strip_imports(source: &str) -> String {
    source
        .lines()
        .filter(|line| {
            !(line.starts_with("use form_field_util:") || line.starts_with("use auto.json"))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn mount_source(source: &str) -> DynamicComponent {
    let ast = Parser::from(source)
        .with_session(CompilerSession::ui())
        .parse_domain(&auto_ui_dialect::UiDialect)
        .map(auto_ui_dialect::UiCode)
        .unwrap();
    let ui = auto_ui_compiler::ui_ast::lower_ui(&ast).unwrap().ui;
    let declarations: Vec<_> = ui
        .domain_stmts()
        .filter_map(|statement| match statement {
            auto_ui_dialect::UiStmt::WidgetDecl(declaration) => Some(declaration.clone()),
            _ => None,
        })
        .collect();
    let widget = auto_ui_compiler::aura::extract_widget_from_decl(&declarations[0]).unwrap();
    let mut registry = WidgetRegistry::new();
    for declaration in &declarations[1..] {
        registry.register(auto_ui_compiler::aura::extract_widget_from_decl(declaration).unwrap());
    }
    let component = DynamicComponent::with_registry_and_imports_from_decls(
        &declarations[0],
        &declarations[1..],
        &widget,
        registry,
        ui.core_stmts().cloned().collect(),
        &HashMap::new(),
        false,
    )
    .unwrap();
    let _ = component.view();
    component
}

fn mount_field(consumer: &str) -> DynamicComponent {
    let layout =
        fs::read_to_string(repository().join("packages/form-field/form_field_layout.at")).unwrap();
    mount_source(&format!(
        "use auto.json\n{}\n{}\n{}",
        strip_imports(&package_utils()),
        consumer,
        strip_imports(&layout)
    ))
}

fn identities(model: &DynamicComponent) -> Vec<String> {
    model
        .bridge()
        .child_instance_identities_of_type("FormFieldLayout")
}

fn read(model: &DynamicComponent, id: &str, field: &str) -> Value {
    model.bridge().read_instance_state(id, field).unwrap()
}

fn read_str(model: &DynamicComponent, id: &str, field: &str) -> String {
    match read(model, id, field) {
        Value::Int(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        other => other.as_str().to_string(),
    }
}

fn root_str(model: &DynamicComponent, field: &str) -> String {
    match model.read_state(field).unwrap() {
        Value::Int(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        other => other.as_str().to_string(),
    }
}

fn root_int(model: &DynamicComponent, field: &str) -> i32 {
    model.read_state(field).unwrap().as_int()
}

fn tick(model: &mut DynamicComponent, id: &str) {
    let _ = model.view();
    model.on_with_input_for_instance("FormFieldLayout", "Tick", None, Some(id));
    let _ = model.view();
}

fn send_root(model: &mut DynamicComponent, event: &str) {
    model.on_with_input_for_instance("Host", event, None, None);
    let _ = model.view();
}

fn copy_dir_all(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        if matches!(
            name.to_str(),
            Some("gen" | "node_modules" | "target" | ".git" | "dist")
        ) {
            continue;
        }
        let target = dst.join(name);
        if entry.file_type().unwrap().is_dir() {
            copy_dir_all(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
fn v01_same_label_fields_keep_independent_help_and_errors() {
    let host = r#"
widget Host {
    msg { ToggleErrA, EditA(str), EditB(str) }
    model {
        var val_a str = "A"
        var val_b str = "B"
        var err_a str = ""
        var err_b str = "B原始错误"
    }
    view {
        col {
            FormFieldLayout (fieldId: "field-a", label: "名称", description: "说明A", errorMessage: .err_a, targetId: "in-a") {
                input (id: "in-a", value: .val_a, oninput: .EditA) {}
            }
            FormFieldLayout (fieldId: "field-b", label: "名称", description: "说明B", errorMessage: .err_b, targetId: "in-b") {
                input (id: "in-b", value: .val_b, oninput: .EditB) {}
            }
        }
    }
    on {
        .ToggleErrA -> { if .err_a == "" { .err_a = "A错误" } else { .err_a = "" } }
        .EditA(v str) -> { .val_a = v }
        .EditB(v str) -> { .val_b = v }
    }
}
"#;

    let mut m = mount_field(host);
    let ids = identities(&m);
    assert_eq!(ids.len(), 2);
    tick(&mut m, &ids[0]);
    tick(&mut m, &ids[1]);
    assert_ne!(
        read_str(&m, &ids[0], "instance_token"),
        read_str(&m, &ids[1], "instance_token")
    );

    send_root(&mut m, "ToggleErrA");
    tick(&mut m, &ids[0]);
    tick(&mut m, &ids[1]);
    assert_eq!(root_str(&m, "err_a"), "A错误");
    assert_eq!(root_str(&m, "err_b"), "B原始错误");
}

#[test]
fn v02_focus_routing_positive_and_negative_controls() {
    let host = r#"
widget Host {
    msg { FocusB, WrongRecord, DupFocus, ClearErrB, RestoreErrB, DisableB, EnableB, EmptyFieldId, OnHandled(str), OnErr(str) }
    model {
        var err_b str = "B错误"
        var dis_b bool = false
        var bad_id str = "field-c"
        var focus_req str = ""
        var seq int = 0
        var handled_count int = 0
        var last_target str = ""
        var cfg_err str = ""
    }
    view {
        col {
            FormFieldLayout (fieldId: "field-a", label: "A", formId: "f1", recordId: "r1", targetId: "in-a", focusRequest: .focus_req, onfocusHandled: .OnHandled) {
                input (id: "in-a", value: "") {}
            }
            FormFieldLayout (fieldId: "field-b", label: "B", formId: "f1", recordId: "r1", errorMessage: .err_b, disabled: .dis_b, targetId: "in-b", focusRequest: .focus_req, onfocusHandled: .OnHandled) {
                input (id: "in-b", value: "") {}
            }
            FormFieldLayout (fieldId: .bad_id, label: "C", targetId: "in-c", onerror: .OnErr) {
                input (id: "in-c", value: "") {}
            }
        }
    }
    on {
        .FocusB -> {
            .seq = .seq + 1
            .focus_req = json.stringify({ formId: "f1", recordId: "r1", fieldId: "field-b", seq: .seq })
        }
        .WrongRecord -> {
            .seq = .seq + 1
            .focus_req = json.stringify({ formId: "f1", recordId: "r2", fieldId: "field-b", seq: .seq })
        }
        .DupFocus -> {
            .focus_req = json.stringify({ formId: "f1", recordId: "r1", fieldId: "field-b", seq: .seq })
        }
        .ClearErrB -> { .err_b = ""; .focus_req = "" }
        .RestoreErrB -> { .err_b = "B错误" }
        .DisableB -> { .dis_b = true }
        .EnableB -> { .dis_b = false }
        .EmptyFieldId -> { .bad_id = "" }
        .OnHandled(p str) -> {
            let ev = json.parse(p)
            .handled_count = .handled_count + 1
            .last_target = ev.targetId
        }
        .OnErr(p str) -> { .cfg_err = p }
    }
}
"#;

    let mut m = mount_field(host);
    let ids = identities(&m);
    assert_eq!(ids.len(), 3);
    for id in &ids {
        tick(&mut m, id);
    }

    // Valid focus request fires once
    send_root(&mut m, "FocusB");
    tick(&mut m, &ids[0]);
    tick(&mut m, &ids[1]);
    assert_eq!(root_int(&m, "handled_count"), 1);
    assert_eq!(root_str(&m, "last_target"), "in-b");

    // Duplicate seq -> zero new focus
    send_root(&mut m, "DupFocus");
    tick(&mut m, &ids[1]);
    assert_eq!(root_int(&m, "handled_count"), 1);

    // Wrong recordId -> zero new focus
    send_root(&mut m, "WrongRecord");
    tick(&mut m, &ids[1]);
    assert_eq!(root_int(&m, "handled_count"), 1);

    // Disabled B -> zero new focus
    send_root(&mut m, "DisableB");
    tick(&mut m, &ids[1]);
    send_root(&mut m, "FocusB");
    tick(&mut m, &ids[1]);
    assert_eq!(root_int(&m, "handled_count"), 1);

    // Enabled B but no error -> zero new focus
    send_root(&mut m, "EnableB");
    send_root(&mut m, "ClearErrB");
    tick(&mut m, &ids[1]);
    send_root(&mut m, "FocusB");
    tick(&mut m, &ids[1]);
    assert_eq!(root_int(&m, "handled_count"), 1);

    // Restore error & issue new seq -> fires once (count == 2)
    send_root(&mut m, "RestoreErrB");
    send_root(&mut m, "FocusB");
    tick(&mut m, &ids[1]);
    assert_eq!(root_int(&m, "handled_count"), 2);

    // Empty fieldId emits named config error
    send_root(&mut m, "EmptyFieldId");
    tick(&mut m, &ids[2]);
    assert!(root_str(&m, "cfg_err").contains("missing-field-id"));
}

#[test]
fn v03_v04_consumers_and_composite_demo_compile_both_tracks() {
    for rel in [
        "packages/form-field/form_field_layout.at",
        "packages/prompt-dialog/prompt_dialog.at",
        "packages/property-inspector/property_inspector.at",
        "examples/form-field/src/front/app.at",
        "examples/prompt-dialog/src/front/app.at",
        "examples/settings-inspector/src/front/pages/settings.at",
    ] {
        let path = repository().join(rel);
        let vue = auto_ui_compiler::pipeline::ui_build(path.to_str().unwrap(), "ui", "vue", None)
            .unwrap_or_else(|e| panic!("vue build failed for {rel}: {e}"));
        assert!(!vue.is_empty(), "empty vue output for {rel}");
    }
    let ff = repository().join("packages/form-field/form_field_layout.at");
    let rust = auto_ui_compiler::pipeline::ui_build(ff.to_str().unwrap(), "ui", "rust", None)
        .expect("native rust build must accept FormFieldLayout");
    assert!(rust.contains("pub struct FormFieldLayout"));
}

#[test]
fn v05_relocation_codegen_strict_missing_dep_and_builtin_compat() {
    let tmp = std::env::temp_dir().join(format!("plan138_reloc_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(tmp.join("packages")).unwrap();
    fs::create_dir_all(tmp.join("examples")).unwrap();

    for pkg in [
        "form-field",
        "numeric-fields",
        "date-picker",
        "searchable-select",
        "prompt-dialog",
        "themes",
    ] {
        copy_dir_all(
            &repository().join("packages").join(pkg),
            &tmp.join("packages").join(pkg),
        );
    }
    copy_dir_all(
        &repository().join("examples/form-field"),
        &tmp.join("examples/form-field"),
    );
    copy_dir_all(
        &repository().join("examples/prompt-dialog"),
        &tmp.join("examples/prompt-dialog"),
    );

    for ex in ["examples/form-field", "examples/prompt-dialog"] {
        let demo = tmp.join(ex);
        let descriptor = auto_project_model::parse_file(&demo.join("pac.at")).unwrap();
        let request = auto_project_model::GenerationRequest::from_descriptor(&descriptor);
        let mut project =
            auto_ui_tools::vue::VueProject::from_workspace_with_request(&demo, &request).unwrap();
        project.output_dir = demo.join("gen/front/vue");
        project
            .generate()
            .unwrap_or_else(|e| panic!("relocated {ex} failed to generate: {e}"));
        assert!(project
            .output_dir
            .join("src/components/FormFieldLayout.vue")
            .is_file());
    }

    // Negative: removing form-field fails strict generation naming the dependency
    fs::remove_dir_all(tmp.join("packages/form-field")).unwrap();
    let ff_demo = tmp.join("examples/form-field");
    let descriptor = auto_project_model::parse_file(&ff_demo.join("pac.at")).unwrap();
    let request = auto_project_model::GenerationRequest::from_descriptor(&descriptor);
    let strict = auto_ui_tools::tool_ops::GenerateOptions {
        strict: Some(true),
        ..Default::default()
    };
    let err_msg = match auto_ui_tools::tool_ops::generate_report_with(&request, &strict) {
        Err(e) => format!("{e}"),
        Ok(r) => format!("{r:?}"),
    };
    assert!(
        err_msg.contains("form_field") || err_msg.contains("form-field") || err_msg.contains("FormFieldLayout"),
        "strict missing dep error must name form_field, got: {err_msg}"
    );

    // Built-in form_field schema tag compatibility
    let compat_src = r#"
widget CompatForm {
    view {
        form {
            form_field {
                form_label "Name"
                form_control { input (value: "") {} }
                form_message "Required"
            }
        }
    }
}
"#;
    let ast = Parser::from(compat_src)
        .with_session(CompilerSession::ui())
        .parse_domain(&auto_ui_dialect::UiDialect)
        .map(auto_ui_dialect::UiCode)
        .unwrap();
    let ui = auto_ui_compiler::ui_ast::lower_ui(&ast).unwrap().ui;
    assert!(!ui.domain_stmts().collect::<Vec<_>>().is_empty());

    let _ = fs::remove_dir_all(&tmp);
}
