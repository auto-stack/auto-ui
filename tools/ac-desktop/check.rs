// Exercise only the public component, including the projection bridge.
fn check_native() -> Result<(), String> {
    let mut app = App::new();
    for key in ["2", "+", "3", "Enter"] {
        let msg = app
            .key_message(key)
            .ok_or_else(|| format!("missing key {key}"))?;
        app.on(msg);
    }
    if app.display != "5" || !format!("{:?}", app.view()).contains("SetMode") {
        return Err(format!("native keypad failed: {}", app.display));
    }
    for (expr, expected) in [("0.1+0.2", "0.3"), ("sqrt(81)", "9")] {
        assert!(app.dispatch_named("PasteChanged", Some(expr)));
        app.on(AppMsg::PasteEval);
        if app.display != expected || !app.error.is_empty() {
            return Err(format!("{expr}: {} {}", app.display, app.error));
        }
    }
    app.on(AppMsg::ModeProg);
    assert!(app.dispatch_named("PExprChanged", Some("0xFF & 0b1111")));
    app.on(AppMsg::PExprEval);
    if app.pdec() != "15" {
        return Err(format!("programmer mode: {}", app.pdec()));
    }
    std::hint::black_box(app.view());
    drop(app);
    let restored = App::new();
    if restored.mode != "programmer" || !restored.hist_data.contains("0.1+0.2") {
        return Err("could not restore mode and history".into());
    }
    Ok(())
}
