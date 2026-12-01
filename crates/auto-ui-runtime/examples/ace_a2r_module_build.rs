//! PLAN-1074 T-02 (W3): explicit build lane for the A2R host fixtures.
//!
//! The daily host cases never invoke a compiler: this example builds the
//! counter's generated-Rust module once into `target/ace-a2r-mod/` (the
//! `<stem>.a2rmod.rs` source, the `<stem>.a2rmod.dll`, and the receipt) and
//! exits. `ace_node_desktop_a2r` then loads that published pair.
//!
//! Usage: `cargo run -p auto-ui-runtime --features ace-bridge --example
//! ace_a2r_module_build`

use std::path::PathBuf;

fn main() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let fixtures = [
        manifest.join("../../examples/ui/ace-node-counter/src/front/app.at"),
        manifest.join("tests/fixtures/plan1074/theme-counter.at"),
    ];
    let out = manifest.join("../../target/ace-a2r-mod");
    for at in fixtures {
        let src = std::fs::read_to_string(&at).expect("fixture readable");
        let path = at.to_string_lossy().to_string();
        let dll = auto_ui_runtime::ui::ace_a2r_guest::build_module(&src, &path, &out)
            .unwrap_or_else(|error| panic!("A2R module build for {}: {error}", at.display()));
        let stem = at.file_stem().unwrap().to_string_lossy();
        let receipt = out.join(format!("{stem}.a2rmod.json"));
        println!("module: {}", dll.display());
        println!("receipt: {}", receipt.display());
    }
}
