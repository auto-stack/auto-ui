// The transaction keeps the previous model on a numeric or allocation fault.
// Reuse the package's existing localized error message.
fn calculation_limit(app: &mut App) {
    let message = app::eval_err_msg_lang("ERR:OVERFLOW".into(), app.lang.clone());
    if app.mode == "programmer" {
        app.perr = message;
    } else {
        app.error = message;
    }
}

// Drive the same controls as Iced, including the text callback with its own payload.
fn control(view: &View<AppMsg>, expected: &AppMsg, text: Option<&str>) -> Option<AppMsg> {
    match view {
        View::Button { onclick, .. } if onclick == expected => Some(onclick.clone()),
        View::Input {
            on_text: Some(cb), ..
        } => {
            let msg = cb.call(text?.to_owned());
            (&msg == expected).then_some(msg)
        }
        View::Column { children, .. }
        | View::Row { children, .. }
        | View::Grid {
            cells: children, ..
        } => children.iter().find_map(|v| control(v, expected, text)),
        View::Container { child, .. } | View::Scrollable { child, .. } => {
            control(child, expected, text)
        }
        _ => None,
    }
}

fn check_window() -> Result<(), String> {
    // The same shared lowering can be wrong on all three targets. Keep
    // independent oracles for both sides of nested short-circuit conditions.
    for (expr, expected) in [
        ("8/2", "OK:0:0:0:4"),
        ("8/0", "ERR:DIV0"),
        ("8%3", "OK:0:0:0:2"),
        ("8%0", "ERR:DIV0"),
    ] {
        let actual = app::p64_eval_expr(expr.into(), "DEC".into(), 64, false);
        if actual != expected {
            return Err(format!("programmer {expr}: {actual} != {expected}"));
        }
    }
    for (op, expected) in [("+", "8+"), ("-", "8/-")] {
        if app::append_op("8/".into(), op.into(), false, String::new()) != expected {
            return Err(format!("operator replacement failed for {op}"));
        }
    }
    let mut app = App::new();
    let click = |app: &mut App, expected: AppMsg, text: Option<&str>| -> Result<(), String> {
        let view = app.view();
        let msg = control(&view, &expected, text)
            .ok_or_else(|| format!("missing control for {expected:?}"))?;
        app.on(msg);
        Ok(())
    };
    click(&mut app, AppMsg::Digit(2), None)?;
    for key in ["+", "3", "Enter"] {
        app.on(app
            .key_message(key)
            .ok_or_else(|| format!("missing key {key}"))?);
    }
    if app.display != "5" {
        return Err(format!("keypad result {}", app.display));
    }
    for (expr, expected) in [("0.1+0.2", "0.3"), ("sqrt(81)", "9")] {
        click(&mut app, AppMsg::TogglePaste, None)?;
        click(&mut app, AppMsg::PasteChanged(expr.into()), Some(expr))?;
        click(&mut app, AppMsg::PasteEval, None)?;
        if app.display != expected || !app.error.is_empty() {
            return Err(format!("{expr}: {} {}", app.display, app.error));
        }
    }
    click(&mut app, AppMsg::SetMode("programmer".into()), None)?;
    click(&mut app, AppMsg::PToggleExpr, None)?;
    let expr = "0xFF & 0b1111";
    click(&mut app, AppMsg::PExprChanged(expr.into()), Some(expr))?;
    click(&mut app, AppMsg::PExprEval, None)?;
    if app.pdec() != "15" || !app.perr.is_empty() {
        return Err(format!("{expr}: {} {}", app.pdec(), app.perr));
    }
    let tree = vnode_converter::view_to_vtree(app.view());
    tree.validate()?;
    let reopened = App::new();
    if reopened.mode != "programmer" || reopened.hist_data.is_empty() {
        return Err("failed to restore profile".into());
    }
    println!("AutoCalc OK, {} view nodes", tree.node_count());
    Ok(())
}
