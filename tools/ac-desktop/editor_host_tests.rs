//! Link with the same release SDK as editor_ops_tests.rs.
mod __native_editor_ops {
    include!("../../crates/auto-ui-compiler/src/ui_gen/editor_bridge.rs");
    include!("../../crates/auto-ui-compiler/src/ui_gen/editor_anchor.rs");
    include!("../../crates/auto-ui-compiler/src/ui_gen/editor_outline.rs");
}
mod editor_host;
use auto_ui_runtime::ui::code_editor as ce;
use editor_host::*;
fn text(s: &str) -> Arg {
    Arg {
        kind: 1,
        a: s.as_ptr() as u64,
        b: s.len() as u64,
    }
}
fn int(v: i32) -> Arg {
    Arg {
        kind: 2,
        a: v as u32 as u64,
        b: 0,
    }
}
fn invoke(id: u32, args: &[Arg]) -> Result<Arg, i32> {
    let mut f = EditorFrame::default();
    f.base.argc = args.len() as u32;
    for (x, y) in f.base.args.iter_mut().chain(&mut f.extra).zip(args) {
        *x = *y;
    }
    let status = unsafe { call(0, id, 0, std::ptr::addr_of_mut!(f).cast::<Frame>()) };
    assert_eq!(status, f.base.status);
    if status == 0 {
        Ok(f.base.out)
    } else {
        assert_eq!(f.base.out.kind, 0);
        Err(status)
    }
}
fn reply(id: u32, args: &[Arg]) -> String {
    let a = invoke(id, args).unwrap();
    assert_eq!(a.kind, 1);
    let p = unsafe { std::slice::from_raw_parts(a.a as *const u8, a.b as usize) };
    String::from_utf8(p.to_vec()).unwrap()
}

#[test]
fn document_round_trip() {
    ce::ensure_font_system_call();
    let key = "AC-frame";
    let _ = ce::code_editor(&ce::storage_key(key), &ce::CodeEditorConfig::default());
    let k = text(key);
    assert_eq!(invoke(12, &[k, text("春📘秋")]).unwrap().a, 1);
    let snap = reply(49, &[k]);
    assert!(serde_json::from_str::<serde_json::Value>(&snap).is_ok());
    assert_eq!(invoke(56, &[k, int(1), int(2), text("夏")]).unwrap().a, 1);
    assert_eq!(reply(11, &[k]), "春夏秋");
    assert_eq!(invoke(51, &[text("absent-key")]).unwrap().a, 0);
    let yes = Arg {
        kind: 4,
        a: 1,
        b: 0,
    };
    assert_eq!(invoke(62, &[k, int(0), int(1), yes]).unwrap().kind, 4);
    assert_eq!(invoke(62, &[k, int(0), int(1), int(1)]).err(), Some(-1108));
    assert_eq!(invoke(56, &[k, int(-1), int(0), text("No")]).unwrap().a, 0);
    assert_eq!(reply(11, &[k]), "春夏秋");
}
#[test]
fn late_arguments_and_failure_paths() {
    let mut args = [
        int(7),
        text("key"),
        text("source"),
        int(2),
        text(""),
        text("h-0-L2"),
        int(5),
        int(12),
        int(1),
        int(8),
        text("标题😀"),
    ];
    assert_eq!(invoke(60, &args).unwrap().a, 1);
    assert_eq!(invoke(61, &[]).unwrap().a, 1);
    assert_eq!(invoke(61, &[]).unwrap().a, 0);
    args[10] = int(0);
    assert_eq!(invoke(60, &args).err(), Some(-1108));
    assert_eq!(invoke(60, &args[..4]).err(), Some(-1108));
    assert_eq!(invoke(22, &[]).err(), Some(-1102));
    assert_eq!(invoke(61, &[int(1)]).err(), Some(-1108));
    let malformed = serde_json::from_str::<serde_json::Value>(&reply(63, &[text("{")])).unwrap();
    assert_eq!(malformed["ok"], false);
    assert_eq!(reply(63, &[text("[true,3]")]), "[true,3]");
}
