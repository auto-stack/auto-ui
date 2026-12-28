// Measurement binary only. Same operations on both backends. Do not time
// history writes as part of preview or bit expression evaluation.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::hint::black_box;
    if std::env::var_os("AUTO_VM_STORAGE_FILE").is_none() {
        return Err("pass an isolated state path".into());
    }
    install_generated_ui_host();
    NativeThemeCarrier::with_package(App::__new_uninit(), &__EMBEDDED_THEME_PKG)?;
    theme::set_theme_tree(theme::lookup_theme_tree("Auto").ok_or("missing embedded theme")?);
    let mut app = App::new();
    let arg = std::env::args().nth(1).unwrap();
    let n: usize = std::env::args().nth(2).unwrap().parse()?;
    // A fixed preview may be cached across identical events. Alternate both
    // input and expected output to force dependency invalidation on each pass.
    let mut flip = false;
    let (expr, expected) = match arg.as_str() {
        "subtract-vary" | "decimal-vary" | "sqrt-vary" => ("", ""),
        "subtract" => ("2-3", "= -1"),
        "decimal" => ("0.1+0.2", "= 0.3"),
        "sqrt" => ("sqrt(81)", "= 9"),
        "bitand" => {
            app.on(AppMsg::ModeProg);
            ("0xFF & 0b1111", "15")
        }
        "keypad" | "view" => ("", "23"),
        "history" => ("2-3", "-1"),
        _ => return Err("unknown workload".into()),
    };
    let mut exercise = || match arg.as_str() {
        "keypad" | "view" => {
            app.on(AppMsg::Clear);
            app.on(AppMsg::Key2);
            app.on(AppMsg::Key3);
            if arg == "view" {
                black_box(app.view());
            }
            assert_eq!(black_box(app.display.as_str()), expected);
        }
        "bitand" => {
            assert!(app.dispatch_named("PExprChanged", Some(black_box(expr))));
            app.on(AppMsg::PExprEval);
            assert_eq!(black_box(app.pdec()), expected);
        }
        "history" => {
            assert!(app.dispatch_named("PasteChanged", Some(black_box(expr))));
            app.on(AppMsg::PasteEval);
            assert_eq!(black_box(app.display.as_str()), expected);
        }
        _ => {
            flip = !flip;
            let (expr, expected) = match (arg.as_str(), flip) {
                ("subtract-vary", true) => ("2-3", "= -1"),
                ("subtract-vary", false) => ("4-2", "= 2"),
                ("decimal-vary", true) => ("0.1+0.2", "= 0.3"),
                ("decimal-vary", false) => ("0.2+0.3", "= 0.5"),
                ("sqrt-vary", true) => ("sqrt(81)", "= 9"),
                ("sqrt-vary", false) => ("sqrt(64)", "= 8"),
                _ => (expr, expected),
            };
            assert!(app.dispatch_named("PasteChanged", Some(black_box(expr))));
            app.on(AppMsg::PasteApply);
            assert_eq!(black_box(app.preview_raw()), expected);
        }
    };
    for _ in 0..2 {
        exercise();
    }
    let start = std::time::Instant::now();
    for _ in 0..n {
        exercise();
    }
    println!("{} {} {}", arg, n, start.elapsed().as_nanos());
    Ok(())
}
