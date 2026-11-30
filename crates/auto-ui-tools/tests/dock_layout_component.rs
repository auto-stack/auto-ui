use std::path::Path;

#[test]
fn dock_components_generate_for_both_backends() {
    let package = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/dock-layout");
    for (file, widget) in [("dock_layout.at", "DockLayout"), ("dock_panel.at", "DockPanel")] {
        let source = package.join(file);
        for backend in ["vue", "rust"] {
            let generated = auto_ui_compiler::pipeline::ui_build(
                source.to_str().expect("package source path"),
                "ui",
                backend,
                None,
            )
            .unwrap_or_else(|error| panic!("{widget} {backend} generation failed: {error}"));
            assert!(!generated.is_empty(), "{widget} {backend} output is empty");
            if backend == "vue" && widget == "DockLayout" {
                assert!(generated.contains(r#"<slot :name="panel.slotName""#), "{generated}");
                assert!(generated.contains("layoutRequested"), "{generated}");
            }
        }
    }
}
