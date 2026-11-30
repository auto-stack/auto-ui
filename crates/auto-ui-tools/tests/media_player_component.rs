use std::{fs, path::Path, time::Instant};

#[test]
fn relocated_media_preview_compiles_with_official_components() {
    let start = Instant::now();
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let work = tempfile::tempdir().unwrap();
    let app = work.path().join("examples/media-preview");
    fs::create_dir_all(app.join("src/front")).unwrap();
    for file in ["pac.at", "src/front/app.at", "src/front/media_preview_pane.at"] {
        fs::copy(repo.join("examples/media-preview").join(file), app.join(file)).unwrap();
    }
    let package = work.path().join("packages/media-player");
    fs::create_dir_all(&package).unwrap();
    for file in ["pac.at", "package.at", "media_player.at", "transport_controls.at"] {
        fs::copy(repo.join("packages/media-player").join(file), package.join(file)).unwrap();
    }

    let descriptor = auto_project_model::parse_file(&app.join("pac.at")).unwrap();
    let request = auto_project_model::GenerationRequest::from_descriptor(&descriptor);
    let mut project =
        auto_ui_tools::vue::VueProject::from_workspace_with_request(&app, &request).unwrap();
    project.output_dir = work.path().join("generated");
    project.generate().unwrap();

    let components = project.output_dir.join("src/components");
    let pane = fs::read_to_string(components.join("PreviewPane.vue")).unwrap();
    let player = fs::read_to_string(components.join("MediaPlayer.vue")).unwrap();
    let controls = fs::read_to_string(components.join("TransportControls.vue")).unwrap();
    assert!(pane.contains("<MediaPlayer ") && pane.contains("@requested="));
    assert!(player.contains("makeVideoPlayback_0") && player.contains("binding.seekRevision"));
    assert!(player.contains("<TransportControls ") && player.contains("resourceRevision:"));
    assert!(controls.contains("baseRevision:") && controls.contains("invalid_control"));
    assert!(controls.contains("@keyup.enter") && controls.contains("@pointerdown"));
    eprintln!("generation and cleanup: {:.3}s", {
        work.close().unwrap();
        start.elapsed().as_secs_f64()
    });
}
