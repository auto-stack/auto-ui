use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use agp::host::surface_runtime::{Scene3dContent, SurfaceContent, SurfaceRuntime};
use agp::renderer::GpuDevice;
use autographics_auto_driver::authoring::scene_assets::SceneAsset;
use autographics_auto_driver::scene_asset::SceneAssetSession;
use glam::{Mat4, Quat, Vec3};
use serde_json::{json, Value};

const MAIN: &str = include_str!("fixtures_plan102/main.at");
const RESOURCES: &str = include_str!("fixtures_plan102/resources.at");
const DOCUMENT: &str = include_str!("fixtures_plan102/actor.gltf");
const BUFFER: &[u8] = include_bytes!("fixtures_plan102/actor.bin");

fn fixture() -> &'static Path {
    Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures_plan102"
    ))
}

fn mount(runtime: &mut SurfaceRuntime, root: &Path, source: &str) -> SceneAssetSession {
    SceneAssetSession::mount_animated(
        runtime,
        &[
            ("main".into(), source.into()),
            ("resources".into(), RESOURCES.into()),
        ],
        "main",
        root,
        [240.0, 100.0],
        Mat4::from_scale_rotation_translation(
            Vec3::new(1.0 / 12.0, 1.0, 1.0),
            Quat::IDENTITY,
            Vec3::new(-10.0 / 12.0, 0.0, 0.0),
        ),
    )
    .unwrap()
}

fn mounted<'a>(runtime: &'a SurfaceRuntime, scene: &SceneAssetSession) -> &'a Scene3dContent {
    let SurfaceContent::Scene3d(content) = runtime.content(scene.surface()).unwrap() else {
        panic!("the checked scene must use the real 3D composition surface");
    };
    content
}

fn check_pose(runtime: &mut SurfaceRuntime, scene: &SceneAssetSession, top: f32, bottom: f32) {
    let current = mounted(runtime, scene);
    assert_eq!(current.store.uploaded_count(), 1);
    assert_eq!(current.instances.len(), 2);
    for (instance, expected) in current.instances.iter().zip([top, bottom]) {
        assert!(
            (instance.model.w_axis.x - expected).abs() < 1e-4,
            "world matrix {:?} does not translate by {expected}",
            instance.model
        );
    }
    // Raster oracle: the known red triangles occupy centers in the two rows.
    // Projection is independent from the attached model matrices above.
    let probes = [
        [(top + 2.0) * 10.0, 32.5],
        [(bottom + 2.0) * 10.0, 67.5],
        [235.0, 32.5],
        [235.0, 67.5],
    ];
    runtime.frame(None, &Default::default()).unwrap();
    let actual = runtime.probe_pixels(scene.surface(), &probes).unwrap();
    let is_red = |pixel: &[u8; 4]| i16::from(pixel[0]) - i16::from(pixel[1]) > 25;
    assert_eq!(
        actual.iter().map(is_red).collect::<Vec<_>>(),
        [true, true, false, false],
        "{probes:?}: {actual:?}"
    );
}

#[test]
fn av_drives_two_instances_on_one_world_clock_with_real_gpu_views() {
    let mut runtime = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    let mut scene = mount(&mut runtime, fixture(), MAIN);
    let uploads = mounted(&runtime, &scene).store.uploads.snapshot();
    check_pose(&mut runtime, &scene, 0.0, 0.0);
    scene.send(&mut runtime, "Move").unwrap();
    let other_view = runtime.add_view(scene.surface(), false).unwrap();
    scene.advance(&mut runtime, 0.25).unwrap();
    check_pose(&mut runtime, &scene, 7.5, 1.25);
    check_pose(&mut runtime, &scene, 7.5, 1.25);
    runtime.remove_view(other_view).unwrap();

    scene.send(&mut runtime, "Pause").unwrap();
    scene.advance(&mut runtime, 0.25).unwrap();
    check_pose(&mut runtime, &scene, 7.5, 2.5);
    scene.step(&mut runtime, 0.125).unwrap();
    check_pose(&mut runtime, &scene, 11.25, 3.125);
    scene.send(&mut runtime, "Seek").unwrap();
    check_pose(&mut runtime, &scene, 12.1875, 3.125);
    scene.send(&mut runtime, "Resume").unwrap();
    scene.advance(&mut runtime, 0.125).unwrap();
    check_pose(&mut runtime, &scene, 16.25, 3.75);
    scene.advance(&mut runtime, 0.375).unwrap();
    check_pose(&mut runtime, &scene, 10.0, 5.625);
    scene.advance(&mut runtime, 1.2).unwrap();
    check_pose(&mut runtime, &scene, 12.0, 10.0);

    let edited = MAIN.replace("rate: .speed", "rate: .speed * 2.0");
    scene.update_module(&mut runtime, "main", &edited).unwrap();
    scene.advance(&mut runtime, 0.125).unwrap();
    check_pose(&mut runtime, &scene, 14.5, 10.0);
    let final_uploads = mounted(&runtime, &scene).store.uploads.snapshot();
    assert_eq!(uploads.buffer_rewrites, final_uploads.buffer_rewrites);
    assert_eq!(uploads.bytes_rewritten, final_uploads.bytes_rewritten);
    scene.close(&mut runtime).unwrap();
    assert!(runtime.content(scene.surface()).is_none());
}

#[test]
fn animated_instances_can_share_the_existing_pbr_shadow_surface() {
    let mut runtime = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    let source = MAIN
        .replace(
            "    view-3d {",
            r#"    view-3d {
        directionalSet lighting {
            ambient: (0.35, 0.35, 0.35)
            eye: (0.0, 0.0, 4.0)
            shadow_caster: 0
        }
        directionalLight sun {
            direction: (0.0, 0.0, 1.0)
            color: (1.0, 1.0, 1.0)
            energy: 1.0
        }"#,
        )
        .replace(
            "            asset: actor",
            "            asset: actor\n            pbr: imported",
        );
    let mut scene = mount(&mut runtime, fixture(), &source);
    check_pose(&mut runtime, &scene, 0.0, 0.0);
    scene.send(&mut runtime, "Move").unwrap();
    scene.advance(&mut runtime, 0.25).unwrap();
    check_pose(&mut runtime, &scene, 7.5, 1.25);
    scene.close(&mut runtime).unwrap();
}

#[test]
fn failed_edits_resources_and_old_candidates_preserve_then_recover_live_animation() {
    let project = TempProject::new();
    let mut runtime = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    let mut scene = mount(&mut runtime, &project.0, MAIN);
    scene.advance(&mut runtime, 0.25).unwrap();
    check_pose(&mut runtime, &scene, 2.5, 1.25);
    let generation = scene.generation();
    let old = scene.prepare_reload().unwrap();
    let identity = scene.identities().next().unwrap().clone();
    assert!(scene
        .send(&mut runtime, "Reject")
        .unwrap_err()
        .contains("does not exist"));
    let invalid = MAIN.replace("fade: 0.5", "fade: -0.5");
    assert!(scene
        .update_module(&mut runtime, "main", &invalid)
        .unwrap_err()
        .contains("transition duration"));
    assert!(scene
        .advance(&mut runtime, f32::NAN)
        .unwrap_err()
        .contains("world tick"));
    assert_eq!(scene.generation(), generation);

    let path = project.0.join("actor.bin");
    fs::remove_file(&path).unwrap();
    assert!(scene.prepare_reload().is_err());
    assert!(scene.send(&mut runtime, "Pause").is_err());
    assert_eq!(scene.identities().next().unwrap(), &identity);
    check_pose(&mut runtime, &scene, 2.5, 1.25);
    // A world tick keeps using the admitted bytes. The rejected Pause did
    // not change the AV history or the state of the animation clock.
    scene.advance(&mut runtime, 0.25).unwrap();
    check_pose(&mut runtime, &scene, 5.0, 2.5);
    assert!(scene
        .publish_reload(&mut runtime, old)
        .unwrap_err()
        .contains("stale-candidate"));

    let document: Value = serde_json::from_str(DOCUMENT).unwrap();
    let offset = accessor_offset(&document, 4) + 12;
    let mut fixed = BUFFER.to_vec();
    fixed[offset..offset + 4].copy_from_slice(&24.0f32.to_le_bytes());
    fs::write(&path, fixed).unwrap();
    assert!(SceneAsset::restore(&project.0, "actor.gltf", &identity).is_err());
    let repaired = scene.prepare_reload().unwrap();
    scene.publish_reload(&mut runtime, repaired).unwrap();
    let next_identity = scene.identities().next().unwrap();
    assert_ne!(next_identity, &identity);
    assert_eq!(
        SceneAsset::restore(&project.0, "actor.gltf", next_identity)
            .unwrap()
            .identity,
        *next_identity
    );
    scene.send(&mut runtime, "Move").unwrap();
    scene.advance(&mut runtime, 0.25).unwrap();
    check_pose(&mut runtime, &scene, 8.0, 1.25);
    let extra = runtime.add_view(scene.surface(), false).unwrap();
    assert!(scene.close(&mut runtime).is_err());
    check_pose(&mut runtime, &scene, 8.0, 1.25);
    runtime.remove_view(extra).unwrap();
    scene.close(&mut runtime).unwrap();
    assert!(scene
        .advance(&mut runtime, 0.25)
        .unwrap_err()
        .contains("stopped"));
    let mut reopened = mount(&mut runtime, &project.0, MAIN);
    check_pose(&mut runtime, &reopened, 0.0, 0.0);
    reopened.close(&mut runtime).unwrap();
}

#[test]
fn clip_profile_uses_real_importer_for_glb_gltf_and_track_rejections() {
    let project = TempProject::new();
    let doc: Value = serde_json::from_str(DOCUMENT).unwrap();
    let valid = SceneAsset::load_animated(&project.0, "actor.gltf").unwrap();
    assert_eq!(valid.identity.version, 2);
    assert!(SceneAsset::load(&project.0, "actor.gltf")
        .unwrap_err()
        .contains("animations require"));
    write_glb(&project.0.join("actor.glb"), doc.clone(), BUFFER);
    let glb = SceneAsset::load_animated(&project.0, "actor.glb").unwrap();
    assert_eq!(glb.nodes.len(), 2);
    assert!(glb.identity.dependencies.is_empty());

    let import_error = |doc: &Value, buffer: &[u8], expected: &str| {
        fs::write(
            project.0.join("actor.gltf"),
            serde_json::to_vec(doc).unwrap(),
        )
        .unwrap();
        fs::write(project.0.join("actor.bin"), buffer).unwrap();
        let error = SceneAsset::load_animated(&project.0, "actor.gltf").unwrap_err();
        assert!(error.contains(expected), "{expected} not found in {error}");
    };
    for invalid in [1.0f32, f32::NAN] {
        let mut buffer = BUFFER.to_vec();
        let time = accessor_offset(&doc, 2);
        buffer[time..time + 4].copy_from_slice(&invalid.to_le_bytes());
        import_error(&doc, &buffer, "node animation");
    }
    let mut out_of_range = doc.clone();
    out_of_range["animations"][0]["channels"][0]["target"]["node"] = json!(128);
    import_error(&out_of_range, BUFFER, "target node");
    let mut cubic = doc.clone();
    cubic["animations"][0]["samplers"][0]["interpolation"] = json!("CUBICSPLINE");
    import_error(&cubic, BUFFER, "unsupported: node animation");
    let mut skinned = doc.clone();
    skinned["skins"] = json!([{"joints": [0]}]);
    import_error(&skinned, BUFFER, "skin");
    let mut morph = doc.clone();
    morph["nodes"][0]["weights"] = json!([0.0]);
    import_error(&morph, BUFFER, "morph/weights");
    let mut duplicate = doc.clone();
    duplicate["animations"][1]["name"] = json!("Idle");
    import_error(&duplicate, BUFFER, "unique clip names");
    let mut zero_quat = doc.clone();
    zero_quat["animations"][0]["channels"][0]["target"]["path"] = json!("rotation");
    zero_quat["accessors"][3]["type"] = json!("VEC4");
    zero_quat["bufferViews"][3]["byteLength"] = json!(32);
    let mut zero_bytes = BUFFER.to_vec();
    let offset = accessor_offset(&doc, 3);
    zero_bytes[offset..offset + 32].fill(0);
    import_error(&zero_quat, &zero_bytes, "quaternion");

    fs::write(project.0.join("actor.gltf"), DOCUMENT).unwrap();
    fs::write(project.0.join("actor.bin"), BUFFER).unwrap();
    assert_eq!(
        SceneAsset::load_animated(&project.0, "actor.gltf")
            .unwrap()
            .identity,
        valid.identity
    );
}

fn accessor_offset(document: &Value, accessor: usize) -> usize {
    let view = document["accessors"][accessor]["bufferView"]
        .as_u64()
        .unwrap() as usize;
    document["bufferViews"][view]["byteOffset"]
        .as_u64()
        .unwrap() as usize
}

fn write_glb(path: &Path, mut document: Value, buffer: &[u8]) {
    document["buffers"][0]
        .as_object_mut()
        .unwrap()
        .remove("uri");
    let mut json = serde_json::to_vec(&document).unwrap();
    json.resize(json.len().next_multiple_of(4), b' ');
    let length = 28 + json.len() + buffer.len();
    let mut out = b"glTF".to_vec();
    for value in [2, length as u32, json.len() as u32] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&json);
    out.extend_from_slice(&(buffer.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(buffer);
    fs::write(path, out).unwrap();
}

struct TempProject(PathBuf);

impl TempProject {
    fn new() -> Self {
        static INDEX: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "plan102-import-{}-{}",
            std::process::id(),
            INDEX.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let project = Self(root);
        fs::write(project.0.join("actor.gltf"), DOCUMENT).unwrap();
        fs::write(project.0.join("actor.bin"), BUFFER).unwrap();
        project
    }
}

impl Drop for TempProject {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
