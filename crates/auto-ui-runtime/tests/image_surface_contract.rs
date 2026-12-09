//! Cross-generator contract coverage for Plan 547 ImageSurface.
//!
//! The fixture is parsed once through the regular file driver, then the same
//! extracted AuraWidget is consumed by the Rust and Vue generators, keeping both
//! checks tied to one source contract.

use auto_ui_compiler::ui_gen::{generate_component_from_file, BackendGenerator, ComponentGenOptions, RustGenerator};

fn fixture_path() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("image_surface_contract.at")
}

#[test]
fn image_surface_contract_is_preserved_across_generators() {
    let generated = generate_component_from_file(
        &fixture_path(),
        ComponentGenOptions::default(),
    )
    .expect("fixture must parse and generate");
    let widget = generated
        .widgets
        .iter()
        .find(|widget| widget.name == "ImageViewer")
        .expect("ImageViewer widget");

    // Rust generator: the same fixture emits the backend-neutral constructor,
    // live state bindings, transform props and all event hooks.
    let mut rust_generator = RustGenerator::new();
    let rust = rust_generator.generate(widget).expect("Rust generation");
    for marker in [
        "View::image_surface(",
        "self.asset_src.clone()",
        "image_surface_props",
        "image_surface_events(Some(ImageViewerMsg::ImageFailed)",
        "Some(ImageViewerMsg::ImageLoaded)",
        "Some(ImageViewerMsg::ZoomAt)",
        "Some(ImageViewerMsg::PanBy)",
        "Some(ImageViewerMsg::ToggleFit)",
    ] {
        assert!(rust.contains(marker), "Rust contract marker missing: {marker}\n{rust}");
    }

    // Vue generator: the same media URI and interactive props/events are
    // emitted without introducing a browser-side decode/cache implementation.
    // PLAN-095 T-01: markers re-anchored to the receipted generator form —
    // 61394be07 moved the :style binding from object form (vue-tsc TS2345)
    // to a CSS declaration string, and replaced the never-fired bare `@pan`
    // DOM alias with an explicit pointer three-phase wrapper (buttons&1
    // gated) that calls the same PanBy handler.
    let vue = generated
        .all_widget_codes
        .iter()
        .find(|(name, _)| name == "ImageViewer")
        .map(|(_, code)| code)
        .expect("ImageViewer Vue output");
    for marker in [
        "class=\"relative overflow-hidden\"",
        ":src=\"asset_src\"",
        ";object-fit:' + ('width')",
        "'translate(' + (",
        "@load=\"ImageLoaded\"",
        "@error=\"ImageFailed\"",
        "@wheel=\"ZoomAt\"",
        "@pointerdown=\"__surfPanD_0\"",
        "@pointermove=\"__surfPanM_0\"",
        "@pointerup=\"__surfPanU_0\"",
        "@dblclick=\"ToggleFit\"",
    ] {
        assert!(vue.contains(marker), "Vue contract marker missing: {marker}\n{vue}");
    }
    for forbidden in ["FileReader", "decodeImage", "imageCache", "cache.put"] {
        assert!(
            !vue.to_ascii_lowercase().contains(&forbidden.to_ascii_lowercase()),
            "browser-side media implementation leaked into Vue: {forbidden}"
        );
    }
}
