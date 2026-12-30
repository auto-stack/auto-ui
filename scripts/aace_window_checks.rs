// Handler failure leaves the preceding model intact.
fn calculation_limit(_: &mut App) {
    eprintln!("{}: event aborted, model unchanged", app::TITLE);
}

fn check_window() -> Result<(), String> {
    let app = App::new();
    let tree = vnode_converter::view_to_vtree(app.view());
    tree.validate()?;
    if tree.node_count() == 0 {
        return Err("empty application view".into());
    }
    println!("{} OK, {} view nodes", app::TITLE, tree.node_count());
    Ok(())
}
