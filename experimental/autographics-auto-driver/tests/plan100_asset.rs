use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

use ace_av::age_gfx::AgeGfxSession;
use ace_av_core::contract::Value as AvValue;
use agp::host::surface_runtime::{Scene3dContent, SurfaceContent, SurfaceRuntime};
use agp::render3d::pipeline::GpuMesh;
use agp::renderer::device::GpuDevice;
use autographics_auto_driver::age_session::AgeSession;
use autographics_auto_driver::authoring::gfx_host_arms::NeutralGfxHost;
use autographics_auto_driver::authoring::scene_assets::{SceneAsset, SceneIdentity};
use autographics_auto_driver::scene_asset::SceneAssetSession;
use glam::Mat4;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const MAIN: &str = include_str!("fixtures_plan100/main.at");
const RESOURCES: &str = include_str!("fixtures_plan100/resources.at");
const DOCUMENT: &[u8] = include_bytes!("fixtures_plan100/assets/room.gltf");
const GEOMETRY: &[u8] = include_bytes!("fixtures_plan100/assets/geometry/vertices.bin");
const INDICES: &[u8] = include_bytes!("fixtures_plan100/assets/geometry/indices.bin");
const GREEN: &[u8] = include_bytes!("fixtures_plan100/assets/textures/green.png");
const GLB: &[u8] = include_bytes!("fixtures_plan100/assets/room.glb");
const GLTF_PATH: &str = "assets/room.gltf";
const GLB_PATH: &str = "assets/room.glb";

struct Project(PathBuf);

impl Project {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let dir = std::env::var_os("PLAN100_TEST_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let root = dir.join(format!(
            "scene-asset-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        fs::create_dir_all(root.join("assets/geometry")).unwrap();
        fs::create_dir_all(root.join("assets/textures")).unwrap();
        for (path, bytes) in [
            (GLTF_PATH, DOCUMENT),
            (GLB_PATH, GLB),
            ("assets/geometry/vertices.bin", GEOMETRY),
            ("assets/geometry/indices.bin", INDICES),
            ("assets/textures/green.png", GREEN),
        ] {
            fs::write(root.join(path), bytes).unwrap();
        }
        Self(root)
    }

    fn asset(&self) -> Result<SceneAsset, String> {
        SceneAsset::load(&self.0, GLTF_PATH)
    }

    fn write(&self, path: &str, bytes: &[u8]) {
        fs::write(self.0.join(path), bytes).unwrap();
    }

    fn document(&self, document: &Value) {
        self.write(GLTF_PATH, &serde_json::to_vec(document).unwrap());
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

#[test]
fn both_formats_keep_graph_labels_local_geometry_materials_and_actual_closure() {
    let project = Project::new();
    for (path, raw, dependencies) in [(GLTF_PATH, DOCUMENT, 3), (GLB_PATH, GLB, 0)] {
        let asset = SceneAsset::load(&project.0, path).unwrap();
        assert_eq!(asset.identity.root_sha256, sha(raw));
        assert_eq!(asset.identity.dependencies.len(), dependencies);
        assert_eq!(
            (
                asset.scene_label.as_deref(),
                asset.scene.subresource_path.as_str()
            ),
            (Some("Room"), "scenes/0")
        );
        assert_eq!(asset.nodes.len(), 3);
        assert_eq!(asset.nodes[0].label.as_deref(), Some("stage"));
        assert_eq!(asset.nodes[0].parent, None);
        assert_eq!(asset.nodes[1].label.as_deref(), Some("left"));
        assert_eq!(asset.nodes[2].label.as_deref(), Some("right"));
        assert_eq!(asset.nodes[1].parent, Some(0));
        assert_eq!(asset.nodes[2].parent, Some(0));
        assert_eq!(
            asset.nodes[1].local.w_axis.to_array(),
            [-0.5, 0.0, 0.0, 1.0]
        );
        assert_eq!(
            asset.nodes[1].world.w_axis.to_array(),
            [-0.5, 0.04, 0.0, 1.0]
        );
        assert_eq!(
            asset.nodes[2].world.w_axis.to_array(),
            [0.5, 0.04, 0.0, 1.0]
        );
        assert_eq!(
            asset.nodes[2].world.x_axis.to_array(),
            [-1.0, 0.0, 0.0, 0.0]
        );
        assert_eq!(asset.nodes[1].primitives, [0, 1]);
        assert_eq!(asset.nodes[2].primitives, [0, 1]);
        assert_eq!(asset.select("stage", [0.0; 3]).unwrap().count(), 4);
        assert_eq!(
            asset.primitives[0].mesh_label.as_deref(),
            Some("Shared mesh")
        );
        assert_eq!(
            asset.primitives[0].key.subresource_path,
            "meshes/0/primitives/0"
        );
        assert_eq!(
            asset.primitives[0].material.as_ref(),
            Some(&asset.materials[0].key)
        );
        assert_eq!(
            asset.primitives[1].material.as_ref(),
            Some(&asset.materials[1].key)
        );
        assert_eq!(asset.materials[0].label.as_deref(), Some("red"));
        assert_eq!(asset.materials[1].label.as_deref(), Some("green"));
        assert_eq!(asset.materials[0].values.base_color, [1.0, 0.1, 0.1, 1.0]);
        assert_eq!(
            (
                asset.materials[0].values.metallic,
                asset.materials[1].values.roughness
            ),
            (0.25, 0.4)
        );
        assert_eq!(asset.model.meshes[0].positions[0], [-0.30, -0.28, 0.45]);
        assert_eq!(asset.model.meshes[1].indices, [0, 1, 2]);
        let texture = asset.model.meshes[1]
            .visual
            .as_ref()
            .unwrap()
            .image
            .as_ref()
            .unwrap();
        assert_eq!(texture.rgba, [10, 220, 40, 255]);
        assert_eq!(texture.source_sha256, sha(GREEN));
        let observed: Vec<_> = asset
            .identity
            .dependencies
            .iter()
            .map(|dep| (dep.uri.as_str(), dep.sha256.clone(), dep.byte_length))
            .collect();
        if dependencies != 0 {
            assert_eq!(
                observed,
                [
                    ("geometry/indices.bin", sha(INDICES), INDICES.len()),
                    ("geometry/vertices.bin", sha(GEOMETRY), GEOMETRY.len()),
                    ("textures/green.png", sha(GREEN), GREEN.len()),
                ]
            );
        }
    }
}

#[test]
fn admission_rejects_structural_faults_and_paths_before_publication() {
    let project = Project::new();
    let original: Value = serde_json::from_slice(DOCUMENT).unwrap();
    let mut bad = original.clone();
    for (at, value, reason) in [
        (
            "/bufferViews/0/byteLength",
            json!(9000),
            "exceeds its original external buffer",
        ),
        ("/accessors/0/count", json!(u64::MAX), "accessor"),
        (
            "/buffers/0/uri",
            json!("../vertices.bin"),
            "inside root required",
        ),
        (
            "/buffers/0/uri",
            json!("C:/vertices.bin"),
            "inside root required",
        ),
        (
            "/buffers/0/uri",
            json!("https://example.invalid/vertices.bin"),
            "inside root required",
        ),
        (
            "/images/0/uri",
            json!("textures/missing.png"),
            "missing.png",
        ),
    ] {
        *bad.pointer_mut(at).unwrap() = value;
        project.document(&bad);
        let error = project.asset().unwrap_err();
        assert!(error.contains(reason), "{reason:?}: {error}");
        bad = original.clone();
    }
    bad["nodes"][2]["children"] = json!([0]);
    project.document(&bad);
    assert!(project.asset().unwrap_err().contains("cycle"));
    for (property, value) in [
        ("extensionsRequired", json!(["KHR_draco_mesh_compression"])),
        ("animations", json!([{"name": "clip"}])),
        ("skins", json!([{"joints": [0]}])),
    ] {
        let mut rejected = original.clone();
        rejected[property] = value;
        project.document(&rejected);
        let error = project.asset().unwrap_err();
        assert!(error.contains("unsupported"), "{property}: {error}");
    }
    let mut morph = original.clone();
    morph["meshes"][0]["weights"] = json!([0.0]);
    project.document(&morph);
    assert!(project.asset().unwrap_err().contains("morph"));
    let mut nine_buffers = original.clone();
    nine_buffers["buffers"] = Value::Array(vec![original["buffers"][0].clone(); 9]);
    project.document(&nine_buffers);
    assert!(project
        .asset()
        .unwrap_err()
        .contains("resource limit: glTF buffer count"));
    project.write(GLTF_PATH, DOCUMENT);
    project.write("assets/geometry/indices.bin", &INDICES[..INDICES.len() - 1]);
    assert!(project.asset().unwrap_err().contains("length"));
    let mut invalid_indices = INDICES.to_vec();
    invalid_indices[0] = 7;
    project.write("assets/geometry/indices.bin", &invalid_indices);
    assert!(project.asset().unwrap_err().contains("index range"));
    project.write("assets/geometry/indices.bin", INDICES);
    let huge = std::str::from_utf8(DOCUMENT)
        .unwrap()
        .replace("0.04", "3.5e38");
    project.write(GLTF_PATH, huge.as_bytes());
    let error = project.asset().unwrap_err();
    assert!(error.contains("invalid"), "{error}");
    project.write(GLTF_PATH, DOCUMENT);
    assert_eq!(project.asset().unwrap().model.meshes.len(), 2);
}

#[test]
fn cold_restore_verifies_dependencies_and_reopens_the_repaired_receipt() {
    let project = Project::new();
    let asset = project.asset().unwrap();
    let original = asset.identity.clone();
    let mut invalid = original.clone();
    invalid.closure_sha256 = "0".repeat(64);
    project.write("scene-receipt.json", &serde_json::to_vec(&invalid).unwrap());
    let read_receipt = || {
        serde_json::from_slice::<SceneIdentity>(
            &fs::read(project.0.join("scene-receipt.json")).unwrap(),
        )
        .unwrap()
    };
    assert!(SceneAsset::restore(&project.0, GLTF_PATH, &read_receipt())
        .unwrap_err()
        .contains("persisted"));
    let mut bytes = GEOMETRY.to_vec();
    bytes[..4].copy_from_slice(&(-0.29_f32).to_le_bytes());
    project.write("assets/geometry/vertices.bin", &bytes);
    assert!(SceneAsset::restore(&project.0, GLTF_PATH, &original).is_err());
    let candidate = project.asset().unwrap();
    assert_eq!(candidate.identity.root_sha256, original.root_sha256);
    assert_ne!(candidate.identity.closure_sha256, original.closure_sha256);
    assert_eq!(candidate.model.meshes[0].positions[0], [-0.29, -0.28, 0.45]);
    project.write(
        "scene-receipt.json",
        &serde_json::to_vec(&candidate.identity).unwrap(),
    );
    let repaired = SceneAsset::restore(&project.0, GLTF_PATH, &read_receipt()).unwrap();
    assert_eq!(repaired.identity, candidate.identity);
    assert_eq!(repaired.model.meshes[0].positions[0], [-0.29, -0.28, 0.45]);
}

#[test]
fn checked_av_constructor_returns_the_real_host_closure_length_and_digest() {
    let project = Project::new();
    let declaration = project.asset().unwrap().identity;
    let main = format!(
        r#"{MAIN}
fn verify_import() bool {{
    let loaded = scene3d.load("assets/room.gltf")
    return loaded.byte_length == {} && loaded.sha256 == "{}"
}}
"#,
        DOCUMENT.len(),
        declaration.closure_sha256
    );
    let session = AgeSession::open_scene_asset_modules(
        &[
            ("main".into(), main),
            ("resources".into(), RESOURCES.into()),
        ],
        "main",
    )
    .unwrap();
    let compiled = session.compiled();
    let definition = format!(
        "d_{}",
        compiled.symbol_of_in("app::main", "verify_import").unwrap()
    );
    let mut provider = AgeGfxSession::new(Box::new(NeutralGfxHost::new(Vec::new(), &project.0)));
    assert_eq!(
        provider.run_def(&compiled.checked, &definition).unwrap(),
        AvValue::Bool(true)
    );
    assert_eq!(provider.credits_used(), 1);
    fs::remove_file(project.0.join("assets/textures/green.png")).unwrap();
    assert!(provider
        .run_def(&compiled.checked, &definition)
        .unwrap_err()
        .contains("green.png"));
}

fn mounted<'a>(runtime: &'a SurfaceRuntime, scene: &SceneAssetSession) -> &'a Scene3dContent {
    match runtime.content(scene.surface()).unwrap() {
        SurfaceContent::Scene3d(content) => content,
        _ => panic!("scene assets must use the 3D composition surface"),
    }
}

fn mesh_uploads(content: &Scene3dContent) -> (u64, u64) {
    let uploads = content.store.uploads.snapshot();
    (uploads.buffer_rewrites, uploads.bytes_rewritten)
}

fn mount(runtime: &mut SurfaceRuntime, root: &Path) -> SceneAssetSession {
    SceneAssetSession::mount(
        runtime,
        &[
            ("main".into(), MAIN.into()),
            ("resources".into(), RESOURCES.into()),
        ],
        "main",
        root,
        [96.0, 64.0],
        Mat4::IDENTITY,
    )
    .unwrap()
}

#[test]
fn authored_offsets_move_only_one_gpu_instance_and_bad_edits_keep_previous_pixels() {
    let project = Project::new();
    let mut runtime = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    let mut scene = mount(&mut runtime, &project.0);
    let gpu_samples = |runtime: &mut SurfaceRuntime, scene: &SceneAssetSession| {
        runtime.frame(None, &Default::default()).unwrap();
        runtime
            .probe_pixels(
                scene.surface(),
                &[
                    [17.0, 32.0],
                    [31.0, 32.0],
                    [65.0, 32.0],
                    [79.0, 32.0],
                    [17.0, 12.0],
                ],
            )
            .unwrap()
    };
    let before = gpu_samples(&mut runtime, &scene);
    let [red_left, green_left, green_right, red_right, background]: [[u8; 4]; 5] =
        before.clone().try_into().unwrap();
    assert!(
        red_left[0] > red_left[1] * 2 && red_right[0] > red_right[1] * 2,
        "{before:?}"
    );
    assert!(
        green_left[1] > green_left[0] * 2 && green_right[1] > green_right[0] * 2,
        "{before:?}"
    );
    assert_ne!(background, red_left);
    let content = mounted(&runtime, &scene);
    assert_eq!(content.instances.len(), 4);
    assert_eq!(content.store.uploaded_count(), 2);
    assert_eq!(content.store.texture_uploads(), 1);
    let uploads = mesh_uploads(content);
    let identity = scene.identities().next().unwrap().clone();
    let moved = MAIN.replace("0.0, 0.0, 0.0", "0.0, 0.625, 0.0");
    scene.update_module(&mut runtime, "main", &moved).unwrap();
    let after = gpu_samples(&mut runtime, &scene);
    assert_eq!(
        after,
        [background, background, green_right, red_right, red_left]
    );
    assert_eq!(mesh_uploads(mounted(&runtime, &scene)), uploads);
    assert_eq!(scene.identities().next(), Some(&identity));
    let stale = scene.prepare_reload().unwrap();
    let cancelled = scene.prepare_reload().unwrap();
    std::mem::drop(cancelled);
    assert_eq!(scene.generation(), 1);
    let png = project.0.join("assets/textures/green.png");
    fs::remove_file(&png).unwrap();
    let denied = scene.update_module(&mut runtime, "main", MAIN).unwrap_err();
    assert!(
        denied.contains("app::resources @") && denied.contains("green.png"),
        "{denied}"
    );
    assert_eq!(gpu_samples(&mut runtime, &scene), after);
    assert_eq!(scene.generation(), 1);
    fs::write(png, GREEN).unwrap();
    scene.update_module(&mut runtime, "main", MAIN).unwrap();
    assert_eq!(gpu_samples(&mut runtime, &scene), before);
    assert!(scene
        .publish_reload(&mut runtime, stale)
        .unwrap_err()
        .contains("stale-candidate"));
    assert_eq!(mesh_uploads(mounted(&runtime, &scene)), uploads);
    let mut variant: Value = serde_json::from_slice(DOCUMENT).unwrap();
    variant["meshes"][0]["primitives"][0]["material"] = json!(1);
    project.write("assets/tinted.gltf", &serde_json::to_vec(&variant).unwrap());
    let tinted = RESOURCES.replace("room.gltf", "tinted.gltf");
    scene
        .update_module(&mut runtime, "resources", &tinted)
        .unwrap();
    let new_pixels = gpu_samples(&mut runtime, &scene);
    assert_eq!(new_pixels[0], green_left);
    assert_eq!(new_pixels[1], green_left);
    assert_eq!(new_pixels[2], green_right);
    assert_eq!(new_pixels[3], green_right);
    assert_ne!(scene.identities().next().unwrap(), &identity);
    assert_eq!(mounted(&runtime, &scene).store.uploaded_count(), 2);
    scene.close(&mut runtime).unwrap();
    assert!(runtime.live_target_slots() == 0);
}

#[test]
fn last_gpu_owner_releases_after_external_pin_and_twenty_rounds_leave_no_slots() {
    let project = Project::new();
    let mut runtime = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    let mut scene = mount(&mut runtime, &project.0);
    let content = mounted(&runtime, &scene);
    let (asset, mesh) = &content.instances[0].mesh;
    let pin = content.store.pin(asset, mesh).unwrap();
    let weak = Arc::downgrade(&pin);
    let one = MAIN.replace("        model3d right {\n            asset: room\n            instance: \"right\"\n        }\n", "");
    scene.update_module(&mut runtime, "main", &one).unwrap();
    assert_eq!(mounted(&runtime, &scene).instances.len(), 2);
    assert_eq!(mounted(&runtime, &scene).store.uploaded_count(), 2);
    let empty = "node AssetDemo { view-3d {} }\n";
    scene.update_module(&mut runtime, "main", empty).unwrap();
    assert!(mounted(&runtime, &scene).instances.is_empty());
    assert_eq!(mounted(&runtime, &scene).store.uploaded_count(), 0);
    assert_eq!(Weak::<GpuMesh>::strong_count(&weak), 1);
    let second_view = runtime.add_view(scene.surface(), true).unwrap();
    assert!(scene
        .close(&mut runtime)
        .unwrap_err()
        .contains("still mounted or viewed"));
    assert_eq!(runtime.live_target_slots(), 1);
    runtime.remove_view(second_view).unwrap();
    scene.close(&mut runtime).unwrap();
    assert_eq!(runtime.live_target_slots(), 0);
    assert_eq!(Weak::<GpuMesh>::strong_count(&weak), 1);
    drop(pin);
    assert!(weak.upgrade().is_none());
    for _ in 0..20 {
        let mut session = mount(&mut runtime, &project.0);
        runtime.frame(None, &Default::default()).unwrap();
        session.close(&mut runtime).unwrap();
        assert_eq!(runtime.live_target_slots(), 0);
        assert_eq!(runtime.owned_target_bytes(), 0);
    }
}
