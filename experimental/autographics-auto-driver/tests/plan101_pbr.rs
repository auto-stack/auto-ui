use std::path::Path;
use std::sync::Arc;

use agp::host::surface_runtime::{Scene3dContent, SurfaceContent, SurfaceRuntime};
use agp::renderer::{pipeline_creations, GpuDevice};
use autographics_auto_driver::scene_asset::SceneAssetSession;
use glam::Mat4;

const MAIN: &str = include_str!("fixtures_plan101/main.at");
const RESOURCES: &str = include_str!("fixtures_plan100/resources.at");
const LEGACY: &str = include_str!("fixtures_plan100/main.at");

fn project() -> &'static Path {
    Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures_plan100"
    ))
}

fn mount_with(runtime: &mut SurfaceRuntime, source: &str, root: &Path) -> SceneAssetSession {
    SceneAssetSession::mount_pbr(
        runtime,
        &[
            ("main".into(), source.into()),
            ("resources".into(), RESOURCES.into()),
        ],
        "main",
        root,
        [96.0, 64.0],
        Mat4::IDENTITY,
    )
    .unwrap()
}

fn mounted<'a>(runtime: &'a SurfaceRuntime, scene: &SceneAssetSession) -> &'a Scene3dContent {
    match runtime.content(scene.surface()).unwrap() {
        SurfaceContent::Scene3d(content) => content,
        _ => panic!("PBR must use the real 3D composition surface"),
    }
}

fn counters(counters: &agp::renderer::UploadCounters) -> (u64, u64) {
    let snapshot = counters.snapshot();
    (snapshot.buffer_rewrites, snapshot.bytes_rewritten)
}

const ROI: [[f32; 2]; 4] = [[17.0, 32.0], [31.0, 32.0], [65.0, 32.0], [79.0, 32.0]];

fn pixels(runtime: &mut SurfaceRuntime, scene: &SceneAssetSession) -> Vec<[u8; 4]> {
    runtime.frame(None, &Default::default()).unwrap();
    runtime.probe_pixels(scene.surface(), &ROI).unwrap()
}

fn srgb(linear: f64) -> i32 {
    let linear = linear.clamp(0.0, 1.0);
    let encoded = if linear <= 0.0031308 {
        12.92 * linear
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    };
    (encoded * 255.0).round() as i32
}

fn decode(value: u8) -> f64 {
    let value = f64::from(value) / 255.0;
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn expect(actual: [u8; 4], linear: [f64; 3]) {
    for (value, expected) in actual[..3].iter().zip(linear.map(srgb)) {
        assert!(
            (i32::from(*value) - expected).abs() <= 3,
            "actual {actual:?}, expected {linear:?} linear ({:?} sRGB)",
            linear.map(srgb)
        );
    }
    assert_eq!(actual[3], 255);
}

// Front-lit closed form, independently evaluated for the known fixture.
// Eye z=10000 and these ROIs bound the view-angle difference below 0.01°.
fn roi_color(base: [f64; 3], metal: f64, rough: f64, power: f64, blue: f64) -> [f64; 3] {
    std::array::from_fn(|i| {
        let b = base[i];
        let energy = [power, 0.6, 0.0][i];
        let f0 = 0.04 * (1.0 - metal) + b * metal;
        let front_brdf =
            ((1.0 - f0) * (1.0 - metal) * b + f0 / (4.0 * rough.powi(4))) / std::f64::consts::PI;
        0.04 * b * (1.0 - metal) + energy * front_brdf + if i == 2 { blue } else { 0.0 }
    })
}

#[test]
fn authored_av_events_change_two_material_instances_and_real_srgb_pixels() {
    let mut runtime = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    let mut scene = mount_with(&mut runtime, MAIN, project());
    let tex = [10, 220, 40].map(decode);
    let expect_frame = |data: Vec<[u8; 4]>, power, blue| {
        expect(data[0], roi_color([0.8, 0.2, 0.3], 0.0, 1.0, power, blue));
        expect(
            data[1],
            roi_color(
                [0.8 * tex[0], 0.2 * tex[1], 0.3 * tex[2]],
                0.0,
                1.0,
                power,
                blue,
            ),
        );
        expect(
            data[2],
            roi_color([0.2 * tex[0], tex[1], 0.3 * tex[2]], 0.7, 0.4, power, 0.0),
        );
        expect(data[3], roi_color([1.0, 0.1, 0.1], 0.25, 0.75, power, 0.0));
        data
    };
    let initial = expect_frame(pixels(&mut runtime, &scene), 0.4, 0.02);
    let pipelines = pipeline_creations();
    let content = mounted(&runtime, &scene);
    assert_eq!(content.instances.len(), 4);
    assert_eq!(content.store.uploaded_count(), 2);
    assert_eq!(content.store.texture_uploads(), 1);
    let uploads = counters(&content.store.uploads);
    scene.send(&mut runtime, "Boost").unwrap();
    let boosted = expect_frame(pixels(&mut runtime, &scene), 0.8, 0.02);
    assert!(boosted[0][0] > initial[0][0] && boosted[3][0] > initial[3][0]);
    assert_eq!(boosted[0][2], initial[0][2]);
    scene.send(&mut runtime, "Glow").unwrap();
    let glowing = expect_frame(pixels(&mut runtime, &scene), 0.8, 0.12);
    assert!(glowing[0][2] > boosted[0][2] && glowing[1][2] > boosted[1][2]);
    assert_eq!(&glowing[2..], &boosted[2..]);
    assert_eq!(counters(&mounted(&runtime, &scene).store.uploads), uploads);
    assert_eq!(mounted(&runtime, &scene).store.texture_uploads(), 1);
    assert_eq!(pipeline_creations(), pipelines);
    assert_eq!(scene.generation(), 2);

    let candidate = scene.prepare_reload().unwrap();
    let error = scene.send(&mut runtime, "Reject").unwrap_err();
    assert!(
        error.contains("app::main @") && error.contains("roughness"),
        "{error}"
    );
    assert_eq!(pixels(&mut runtime, &scene), glowing);
    assert_eq!(scene.generation(), 2);
    // If the rejected event were committed, this valid event would still
    // see the invalid roughness and fail its own admission.
    scene.send(&mut runtime, "Glow").unwrap();
    expect_frame(pixels(&mut runtime, &scene), 0.8, 0.22);
    assert!(scene
        .publish_reload(&mut runtime, candidate)
        .unwrap_err()
        .contains("stale-candidate"));
    scene.close(&mut runtime).unwrap();
}

#[test]
fn rejected_source_edits_keep_last_good_and_recovery_reuses_the_resources() {
    let mut runtime = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    let mut scene = mount_with(&mut runtime, MAIN, project());
    let before = pixels(&mut runtime, &scene);
    let pipelines = pipeline_creations();
    let original = mounted(&runtime, &scene);
    let uploads = counters(&original.store.uploads);
    let uniforms = counters(&original.mesh.uploads);
    let generate_lights = |number| {
        (0..number).map(|i| format!(
        "        directionalLight extra{i} {{\n            direction: (0.0, 0.0, 1.0)\n            color: (0.0, 0.0, 1.0)\n            energy: 0.0\n        }}\n"
    )).collect::<String>()
    };
    let with_lights = |extra| {
        MAIN.replace(
            "        model3d left",
            &format!("{}        model3d left", generate_lights(extra)),
        )
    };
    let caster = |indexes: &str| {
        MAIN.replace(
            "            eye: (0.0, 0.0, 10000.0)",
            &format!("            eye: (0.0, 0.0, 10000.0)\n{indexes}"),
        )
    };
    for (bad, reason) in [
        (with_lights(3), "fifth directional light"),
        (
            caster("            shadow_caster: 0\n            shadow_caster: 1"),
            "source.age.pbr-unsupported",
        ),
        (
            caster("            shadow_caster: 2"),
            "shadow caster index",
        ),
        (
            MAIN.replace("roughness: .grit", "roughness: 0.0 / 0.0"),
            "DivByZero",
        ),
        (
            MAIN.replace("roughness: .grit", "roughness: 0.0 % 0.0"),
            "non-finite",
        ),
        (
            MAIN.replace(
                "roughness: .grit",
                "roughness: 100000000000000000000.0 * 100000000000000000000.0",
            ),
            "non-finite",
        ),
        (
            MAIN.replace("roughness: .grit", "roughness: 0.039"),
            "roughness must",
        ),
        (
            MAIN.replace(
                "roughness: .grit",
                "roughness: .grit\n            alpha: 0.5",
            ),
            "alpha 1",
        ),
        (
            MAIN.replace(
                "roughness: .grit",
                "roughness: .grit\n            normalMap: room",
            ),
            "pbr-unsupported",
        ),
        (MAIN.replace("pbr: painted", ""), "pbr-material"),
    ] {
        let error = scene.update_module(&mut runtime, "main", &bad).unwrap_err();
        assert!(error.contains(reason), "{reason}: {error}");
        assert_eq!(scene.generation(), 0);
        let content = mounted(&runtime, &scene);
        assert_eq!(counters(&content.store.uploads), uploads);
        assert_eq!(counters(&content.mesh.uploads), uniforms);
        assert_eq!(pipeline_creations(), pipelines);
    }
    assert_eq!(pixels(&mut runtime, &scene), before);
    let valid = with_lights(2);
    scene.update_module(&mut runtime, "main", &valid).unwrap();
    assert_eq!(scene.generation(), 1);
    assert_eq!(pixels(&mut runtime, &scene), before);
    assert_eq!(counters(&mounted(&runtime, &scene).store.uploads), uploads);
    assert_eq!(pipeline_creations(), pipelines);
    scene.close(&mut runtime).unwrap();
}

#[test]
fn pbr_owners_survive_resize_and_twenty_live_updates_then_release() {
    let mut runtime = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    let mut scene = mount_with(&mut runtime, MAIN, project());
    let first = pixels(&mut runtime, &scene);
    let content = mounted(&runtime, &scene);
    let pbr_bytes = content.mesh.owned_buffer_bytes();
    let shadow_bytes = content.mesh.owned_depth_texture_bytes();
    let (asset, mesh) = &content.instances[0].mesh;
    let pin = content.store.pin(asset, mesh).unwrap();
    let weak = Arc::downgrade(&pin);
    let stable = scene.prepare_reload().unwrap();
    drop(scene.prepare_reload().unwrap());
    let mut foreign = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    assert!(scene
        .send(&mut foreign, "Glow")
        .unwrap_err()
        .contains("device epoch"));
    assert_eq!(pixels(&mut runtime, &scene), first);
    assert_eq!(scene.generation(), 0);
    let pipelines = pipeline_creations();
    for round in 0..20 {
        let changed = if round % 2 == 0 {
            MAIN.replace("var blue float = 0.02", "var blue float = 0.12")
        } else {
            MAIN.into()
        };
        scene.update_module(&mut runtime, "main", &changed).unwrap();
        let data = pixels(&mut runtime, &scene);
        if round % 2 == 0 {
            assert!(data[0][2] > first[0][2]);
            assert_eq!(&data[2..], &first[2..]);
        } else {
            assert_eq!(data, first);
        }
        let content = mounted(&runtime, &scene);
        assert_eq!(content.store.uploaded_count(), 2);
        assert_eq!(content.store.texture_uploads(), 1);
        assert_eq!(content.mesh.owned_buffer_bytes(), pbr_bytes);
        assert_eq!(content.mesh.owned_depth_texture_bytes(), shadow_bytes);
    }
    assert_eq!(pipeline_creations(), pipelines);
    assert!(scene
        .publish_reload(&mut runtime, stable)
        .unwrap_err()
        .contains("stale-candidate"));

    runtime
        .resize_surface(scene.surface(), [144.0, 96.0])
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let (_, _, width, height) = runtime.capture(scene.surface(), "resized").unwrap();
    assert_eq!([width, height], [144, 96]);
    assert_eq!(
        mounted(&runtime, &scene).mesh.owned_buffer_bytes(),
        pbr_bytes
    );
    assert_eq!(
        mounted(&runtime, &scene).mesh.owned_depth_texture_bytes(),
        shadow_bytes + (144 * 96 - 96 * 64) * 4
    );

    scene.update_module(&mut runtime, "main", LEGACY).unwrap();
    assert_eq!(
        pbr_bytes - mounted(&runtime, &scene).mesh.owned_buffer_bytes(),
        16 * 11 + 32 * 512
    );
    scene
        .update_module(&mut runtime, "main", "node Empty { view-3d {} }")
        .unwrap();
    assert_eq!(mounted(&runtime, &scene).store.uploaded_count(), 0);
    assert_eq!(mounted(&runtime, &scene).store.owned_texture_bytes(), 0);
    let other_view = runtime.add_view(scene.surface(), true).unwrap();
    assert!(scene
        .close(&mut runtime)
        .unwrap_err()
        .contains("still mounted or viewed"));
    runtime.remove_view(other_view).unwrap();
    scene.close(&mut runtime).unwrap();
    assert_eq!(runtime.owned_target_bytes(), 0);
    assert_eq!(runtime.live_target_slots(), 0);
    assert_eq!(weak.strong_count(), 1);
    drop(pin);
    assert!(weak.upgrade().is_none());
}
