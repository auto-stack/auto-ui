//! Compile with the actual Edit backend and the fixtures/editor-api receipt.
mod __native_editor_ops {
    include!("../../crates/auto-ui-compiler/src/ui_gen/editor_bridge.rs");
    include!("../../crates/auto-ui-compiler/src/ui_gen/editor_anchor.rs");
    include!("../../crates/auto-ui-compiler/src/ui_gen/editor_outline.rs");
}
include!(concat!(env!("AC_EDITOR_OUT"), "/backend.rs"));
mod desktop_api {
    include!(concat!(env!("AC_EDITOR_OUT"), "/desktop_api.rs"));
}
mod editor_host {
    include!(concat!(env!("AC_EDITOR_OUT"), "/editor_host.rs"));
}
mod ac_root {
    include!(concat!(env!("AC_EDITOR_OUT"), "/ac_root.rs"));
}
use auto_ui_runtime::ui::code_editor as ce;

fn main() -> Result<(), String> {
    let dir = std::env::current_dir()
        .unwrap()
        .join(format!("test-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let file = dir.join("新 文件 & 2 + 3.txt");
    assert!(desktop_api::dispatch(1, "https://example.invalid/api/read_text", "").is_err());
    assert!(desktop_api::dispatch(1, "auto:app:/api/write_text", "").is_err());
    ce::ensure_font_system_call();
    let k = "editor-test";
    let _ = ce::code_editor(&ce::storage_key(k), &ce::CodeEditorConfig::default());
    let mut root = ac_root::Root::new()?;
    let second = ac_root::Root::new()?;
    let baseline = second.state()?;
    for (before, content) in [(false, "文档🙂 \n \"abc\" & +"), (true, "覆盖保存")] {
        root.on("Save", &[file.to_str().unwrap().into(), content.into()])?;
        let state = root.state()?;
        assert_eq!(state["before"], before);
        assert_eq!(state["saved"], true);
        assert_eq!(state["after"], true);
        assert_eq!(state["actual"], content);
        assert_eq!(state["loaded"], true);
        assert_eq!(ce::code_editor_text(k).unwrap(), content);
        assert_eq!(std::fs::read(&file).unwrap(), content.as_bytes());
        assert_eq!(second.state()?, baseline);
    }
    println!("PASS linked AC, Edit backend, Unicode save/reopen, editor and second root");
    Ok(())
}
