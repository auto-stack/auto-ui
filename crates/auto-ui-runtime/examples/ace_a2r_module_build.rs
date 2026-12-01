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
    let at = manifest.join("../../examples/ui/ace-node-counter/src/front/app.at");
    let src = std::fs::read_to_string(&at).expect("counter fixture readable");
    let path = at.to_string_lossy().to_string();
    let out = manifest.join("../../target/ace-a2r-mod");
    let dll = auto_ui_runtime::ui::ace_a2r_guest::build_module(&src, &path, &out)
        .expect("A2R counter module builds");
    let receipt = out.join("app.a2rmod.json");
    println!("module: {}", dll.display());
    println!("receipt: {}", receipt.display());
}
