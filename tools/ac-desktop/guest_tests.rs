//! Standalone integration tests against a real AutoCalc ac.mod/1 artifact.
//! Compile with rustc --test and AUTO_AC_RECEIPT set to its pinned receipt.
//! Put app.acmod.dll beside the test executable in a fresh build directory.
//! Set AC_TEST_WANT_STORAGE=1 for a release with the storage exports.
mod guest;

use guest::{Guest, Value, RECEIPT};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

fn module() -> PathBuf {
    std::env::current_exe()
        .unwrap()
        .with_file_name("app.acmod.dll")
}

#[test]
fn reject_foreign_receipts_and_bytes_before_loading() {
    assert!(Guest::load_path("{}", &module())
        .unwrap_err()
        .contains("receipt"));
    assert!(Guest::load_path(RECEIPT, Path::new("app.acmod.dll")).is_err());
    let invalid = module().with_file_name(format!("invalid-{}.dll", std::process::id()));
    std::fs::write(&invalid, b"invalid native image").unwrap();
    let error = Guest::load_path(RECEIPT, &invalid).unwrap_err();
    std::fs::remove_file(invalid).unwrap();
    assert!(error.contains("SHA-256"), "{error}");
}

#[test]
fn calc_native_calls_and_lifetime() -> Result<(), String> {
    fn assert_gui<T: Send + Sync + std::fmt::Debug>() {}
    assert_gui::<Arc<Mutex<Guest>>>();
    let mut g = Guest::load_embedded()?;
    assert!(Guest::load_embedded()
        .unwrap_err()
        .contains("already active"));
    let storage = std::env::var("AC_TEST_WANT_STORAGE").as_deref() == Ok("1");
    if storage {
        assert_eq!(g.storage_get("absent")?, "");
        g.storage_set("calc_mode", "scientific")?;
        g.storage_set("备注", "算式\0示例 🔍")?;
        assert_eq!(g.storage_get("备注")?, "算式\0示例 🔍");
        g.storage_set("备注", "")?;
        assert_eq!(g.storage_get("备注")?, "");
    } else {
        assert!(g.storage_get("calc_mode").is_err());
        assert!(g.storage_set("calc_mode", "scientific").is_err());
    }
    g.dispatch("Init", &[])?;
    if storage {
        assert_eq!(g.read("mode")?, Value::Str("scientific".into()));
    }
    g.dispatch("ModeBasic", &[])?;
    if storage {
        assert_eq!(g.storage_get("calc_mode")?, "basic");
    }
    let snapshot = g.read_all()?;
    assert!(snapshot.len() >= 53);
    assert!(matches!(snapshot["dark_mode"], Value::Bool(_)));
    assert!(matches!(snapshot["prec"], Value::Int(_)));
    assert!(matches!(snapshot["hist_data"], Value::Str(_)));
    if snapshot.contains_key("ac_result_str") {
        g.dispatch("AcRead_display_core", &[])?;
        assert_eq!(g.read("ac_result_str")?, g.read("display")?);
    }
    let snapshot = g.read_all()?;
    assert!(g.read("not_a_field").is_err());
    assert!(g.dispatch("not_a_message", &[]).is_err());
    assert!(g.dispatch("Digit", &[]).is_err());
    assert!(g.dispatch("Digit", &[Value::Float(1.0)]).is_err());
    assert!(g.dispatch("Digit", &[Value::Bool(true)]).is_err());
    assert!(g.dispatch("Equals", &[Value::Int(1)]).is_err());
    assert_eq!(g.read_all()?, snapshot);

    // Move across the host thread boundary with a live native root.
    let worker = std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(move || {
            for (op, expected) in [("-", "-1"), ("+", "5")] {
                g.dispatch("Clear", &[])?;
                g.dispatch("Digit", &[Value::Int(2)])?;
                g.dispatch("Operator", &[Value::Str(op.into())])?;
                g.dispatch("Digit", &[Value::Int(3)])?;
                g.dispatch("Equals", &[])?;
                let fields = g.read_all()?;
                assert_eq!(fields["display"], Value::Str(expected.into()));
                assert_eq!(fields["last_ans"], fields["display"]);
                assert_eq!(fields["error"], Value::Str(String::new()));
                if storage {
                    assert_eq!(fields["hist_data"], Value::Str(g.storage_get("calc_hist")?));
                }
            }
            g.release()
        })
        .map_err(|e| e.to_string())?;
    worker.join().unwrap()?;
    for _ in 0..3 {
        let mut reopened = Guest::load_path(RECEIPT, &module())?;
        reopened.dispatch("Init", &[])?;
        assert!(matches!(reopened.read("display")?, Value::Str(_)));
    }
    // An independent image must not share the first instance's storage.
    // Removing the staged file also checks for leaked Windows loader/file handles.
    let second_file = module().with_file_name(format!("second-{}.dll", std::process::id()));
    std::fs::copy(module(), &second_file).unwrap();
    {
        let mut one = Guest::load_embedded()?;
        let two = Guest::load_path(RECEIPT, &second_file)?;
        if storage {
            one.storage_set("calc_mode", "programmer")?;
            assert_eq!(two.storage_get("calc_mode")?, "");
        }
    }
    std::fs::remove_file(second_file).unwrap();
    Ok(())
}
