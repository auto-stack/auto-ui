//! PLAN-1074 T-02 (W3): explicit build lane for the A2R host fixtures.
//!
//! The daily host cases never invoke a compiler: this example builds the
//! counter fixtures and the original 001/002 pages once into
//! `target/ace-a2r-mod/` (`<stem>.a2rmod.rs`, `.dll`, and the receipt) and
//! exits. `ace_node_desktop_a2r` then loads those published pairs.
//!
//! Usage: `cargo run -p auto-ui-runtime --features ace-bridge --example
//! ace_a2r_module_build`

use std::path::{Path, PathBuf};

/// The same component preparation the product window applies before the
/// bridge sees the source (`use`/placeholder rewrites).
fn prepared(page: &Path) -> String {
    let src = std::fs::read_to_string(page).expect("fixture readable");
    let mut root = page.to_path_buf();
    while !root.join("pac.at").is_file() {
        if !root.pop() {
            break;
        }
    }
    auto_ui_runtime::ui::ace_source_prep::prepare_component_source(&root, &src)
        .expect("page prepares")
        .source
}

fn main() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let out = manifest.join("../../target/ace-a2r-mod");
    std::fs::create_dir_all(&out).expect("module root");

    // The minimal counter fixture (single-source shape).
    let at = manifest.join("../../examples/ui/ace-node-counter/src/front/app.at");
    let src = std::fs::read_to_string(&at).expect("counter fixture readable");
    let dll = auto_ui_runtime::ui::ace_a2r_guest::build_module(&src, &at.to_string_lossy(), &out)
        .expect("A2R counter module builds");
    println!("module: {}", dll.display());

    let at = manifest.join("tests/fixtures/plan1074/theme-counter.at");
    let src = std::fs::read_to_string(&at).expect("theme fixture readable");
    let dll = auto_ui_runtime::ui::ace_a2r_guest::build_module(&src, &at.to_string_lossy(), &out)
        .expect("A2R theme counter module builds");
    println!("module: {}", dll.display());

    // The original 001/002 pages keep their own module directories: both
    // files are named `app.at`, so one shared stem would collide.
    for (page, sub) in [
        ("../../examples/ui/001-helloworld/src/front/app.at", "001"),
        ("../../examples/ui/002-counter/src/front/app.at", "002"),
    ] {
        let at = manifest.join(page);
        let src = prepared(&at);
        let dir = out.join(sub);
        let dll =
            auto_ui_runtime::ui::ace_a2r_guest::build_module(&src, &at.to_string_lossy(), &dir)
                .unwrap_or_else(|error| panic!("A2R module build for {}: {error}", at.display()));
        println!("module: {}", dll.display());
    }
}
