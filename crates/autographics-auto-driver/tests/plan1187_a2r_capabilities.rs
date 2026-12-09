//! PLAN-1187: A2R graphics host lane & four capability oracles (MAP/ASSET/PBR/CLIP)
//! plus named negatives.
//!
//! Daily tests consume prebuilt A2R modules from `PLAN1187_A2R_MODULES` (prepared
//! in the explicit pre-test build stage via `age-map-player --a2r-modules` and
//! `age-scene-player --a2r-modules`); they NEVER spawn `rustc` inside daily test
//! bodies (2026-11-14 test-discipline ruling). The explicit `#[ignore]` integration
//! case exercises `update_module` live rebuild/rollback semantics.

#![cfg(windows)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Weak};

use agp::assets::encode_png_rgba;
use agp::host::surface_runtime::{Scene3dContent, SurfaceContent, SurfaceRuntime};
use agp::render3d::pipeline::GpuMesh;
use agp::renderer::{capture::sha256_hex, pipeline_creations, GpuDevice};
use autographics_auto_driver::a2r_asset::A2rAssetModule;
use autographics_auto_driver::authoring::scene_assets::SceneAsset;
use autographics_auto_driver::scene_asset::{
    PreparedSceneAsset, SceneAssetProfile, SceneAssetSession,
};
use autographics_auto_driver::tilemap::{A2rTileMapModule, PreparedTileMap};
use autographics_auto_driver::AssetProfile;
use glam::{Mat4, Quat, Vec3};
use serde_json::Value;

#[path = "../../autographics-prototype/tests/support/plan099.rs"]
mod fixture099;

const MAP_MAIN: &str = r#"use resources: grid
node MapDemo {
    model {
        var x int = 15
    }
    on Life.Tick {
        x = x + 1
    }
    view-2d {
        tilemap ground {
            asset: grid
            layer: 0
            camera_x: .x
        }
        tilemap foreground {
            asset: grid
            layer: 1
            order: 4
            camera_x: .x
        }
    }
}
"#;

const MAP_RESOURCES: &str = "let grid = map2d.load(\"level.json\")\n";

fn map_hook_main() -> String {
    let actors = r#"    view-2d {
        shape2d hero {
            kind: quad
            position: (15.5, 15.5)
            size: (0.4, 0.6)
        }"#;
    let mut source = MAP_MAIN
        .replace("var x int = 15", "var x int = 14")
        .replace("    view-2d {", actors);
    source.push_str(
        r#"
fn actor_tile() int {
    let choices List<int> = [2, 253]
    return choices.get(0)
}
fn graphics_tick() int {
    let wall Sweep2D = query2d.sweep(0, true, 1.0, 0.0)
    let moved = row.shift(0, wall.t, 0.0)
    let x_now = row.world(0, 0)
    let token = render2d.spawn("hero", x_now, 15.5)
    let paint = render2d.frame(token, "atlas.png", actor_tile(), 0)
    let near Cast2D = query2d.segment(0, true, 15.5, 15.5, 18.5, 15.5)
    return near.node + moved + paint
}
"#,
    );
    source
}

fn map_budget_main() -> String {
    let actors = r#"    view-2d {
        shape2d hero {
            kind: quad
            position: (15.5, 15.5)
            size: (0.4, 0.6)
        }"#;
    let mut source = MAP_MAIN
        .replace("var x int = 15", "var x int = 14")
        .replace("    view-2d {", actors);
    // Loop 33 calls to row.world (1 credit each) -> hits the runtime 32-credit
    // callback budget on the 33rd call through the real AgeGfxSession.
    source.push_str(
        r#"
fn budget_tick() int {
    var i int = 0
    var acc int = 0
    while i < 33 {
        let x_now = row.world(0, 0)
        if x_now > 0.0 {
            acc = acc + 1
        }
        i = i + 1
    }
    return acc
}
"#,
    );
    source
}

const ASSET_MAIN: &str = include_str!("fixtures_plan100/main.at");
const ASSET_RESOURCES: &str = include_str!("fixtures_plan100/resources.at");
const ASSET_DOC: &[u8] = include_bytes!("fixtures_plan100/assets/room.gltf");
const ASSET_VERT: &[u8] = include_bytes!("fixtures_plan100/assets/geometry/vertices.bin");
const ASSET_IDX: &[u8] = include_bytes!("fixtures_plan100/assets/geometry/indices.bin");
const ASSET_GREEN: &[u8] = include_bytes!("fixtures_plan100/assets/textures/green.png");
const ASSET_GLB: &[u8] = include_bytes!("fixtures_plan100/assets/room.glb");

const PBR_MAIN: &str = include_str!("fixtures_plan101/main.at");

const CLIP_MAIN: &str = include_str!("fixtures_plan102/main.at");
const CLIP_RESOURCES: &str = include_str!("fixtures_plan102/resources.at");
const CLIP_DOC: &str = include_str!("fixtures_plan102/actor.gltf");
const CLIP_BIN: &[u8] = include_bytes!("fixtures_plan102/actor.bin");

fn prebuilt_root() -> PathBuf {
    let dir = std::env::var_os("PLAN1187_A2R_MODULES")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("D:/autostack/plan-artifacts/plan-1187/modules"));
    assert!(
        dir.is_dir(),
        "preparation failure: prebuilt A2R module directory `{}` is missing; run the pre-test build stage first",
        dir.display()
    );
    dir
}

struct ScratchDir(PathBuf);

impl ScratchDir {
    fn new(tag: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "plan1187-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn write_map_project(dir: &Path, main_src: &str) {
    let mut rgba = vec![0; 16 * 16 * 4];
    rgba[0..4].copy_from_slice(&[255, 0, 0, 255]);
    rgba[8..12].copy_from_slice(&[0, 0, 255, 255]);
    rgba[1020..1024].copy_from_slice(&[0, 255, 0, 255]);
    let png = encode_png_rgba(16, 16, &rgba).unwrap();
    fs::write(dir.join("atlas.png"), &png).unwrap();
    let map = fixture099::document(&sha256_hex(&png));
    fs::write(dir.join("level.json"), serde_json::to_vec(&map).unwrap()).unwrap();
    fs::write(dir.join("main.at"), main_src).unwrap();
    fs::write(dir.join("resources.at"), MAP_RESOURCES).unwrap();
}

fn write_asset_project(dir: &Path, main_src: &str) {
    fs::create_dir_all(dir.join("assets/geometry")).unwrap();
    fs::create_dir_all(dir.join("assets/textures")).unwrap();
    fs::write(dir.join("assets/room.gltf"), ASSET_DOC).unwrap();
    fs::write(dir.join("assets/room.glb"), ASSET_GLB).unwrap();
    fs::write(dir.join("assets/geometry/vertices.bin"), ASSET_VERT).unwrap();
    fs::write(dir.join("assets/geometry/indices.bin"), ASSET_IDX).unwrap();
    fs::write(dir.join("assets/textures/green.png"), ASSET_GREEN).unwrap();
    fs::write(dir.join("main.at"), main_src).unwrap();
    fs::write(dir.join("resources.at"), ASSET_RESOURCES).unwrap();
}

fn write_clip_project(dir: &Path, main_src: &str) {
    fs::write(dir.join("actor.gltf"), CLIP_DOC).unwrap();
    fs::write(dir.join("actor.bin"), CLIP_BIN).unwrap();
    fs::write(dir.join("main.at"), main_src).unwrap();
    fs::write(dir.join("resources.at"), CLIP_RESOURCES).unwrap();
}

fn mounted_scene<'a>(runtime: &'a SurfaceRuntime, scene: &SceneAssetSession) -> &'a Scene3dContent {
    match runtime.content(scene.surface()).unwrap() {
        SurfaceContent::Scene3d(content) => content,
        _ => panic!("expected 3D composition surface"),
    }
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

fn decode_srgb(value: u8) -> f64 {
    let value = f64::from(value) / 255.0;
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn expect_pbr_rgb(actual: [u8; 4], linear: [f64; 3]) {
    for (value, expected) in actual[..3].iter().zip(linear.map(srgb)) {
        assert!(
            (i32::from(*value) - expected).abs() <= 3,
            "actual {actual:?}, expected {linear:?} linear ({:?} sRGB)",
            linear.map(srgb)
        );
    }
    assert_eq!(actual[3], 255);
}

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

fn check_clip_pose(runtime: &mut SurfaceRuntime, scene: &SceneAssetSession, top: f32, bottom: f32) {
    let current = mounted_scene(runtime, scene);
    assert_eq!(current.store.uploaded_count(), 1);
    assert_eq!(current.instances.len(), 2);
    for (instance, expected) in current.instances.iter().zip([top, bottom]) {
        assert!(
            (instance.model.w_axis.x - expected).abs() < 1e-4,
            "world matrix {:?} does not translate by {expected}",
            instance.model
        );
    }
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
fn p1187_map_a2r_precompiled_camera_tick_hook_and_negatives() {
    let modules_root = prebuilt_root();
    let assets = ScratchDir::new("map");
    write_map_project(assets.path(), MAP_MAIN);

    let sources = vec![
        ("main".to_string(), MAP_MAIN.to_string()),
        ("resources".to_string(), MAP_RESOURCES.to_string()),
    ];
    let module = A2rTileMapModule::load(
        sources.clone(),
        "main",
        &modules_root.join("map-plain"),
        AssetProfile::Map,
    )
    .expect("precompiled A2R map module loads");
    assert_eq!(module.cameras().len(), 1);
    assert_eq!(module.cameras()[0].symbol, "a2r.camera.x.v1");

    let mut runtime = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    let mut scene = PreparedTileMap::prepare_a2r(module, assets.path(), [16, 16], 15)
        .expect("A2R map prepares")
        .mount(&mut runtime, [64.0, 64.0])
        .expect("A2R map mounts");
    assert_eq!(scene.backend(), "a2r");
    assert!(scene.module_sha256().is_some());
    let surface = scene.surface();
    runtime.frame(None, &Default::default()).unwrap();
    assert_eq!(
        runtime.probe_pixels(surface, &[[2.0, 2.0], [6.0, 2.0]]),
        Some(vec![[255, 0, 0, 255], [0, 255, 0, 255]])
    );

    // Negative: resident budget exceeded preserves current generation.
    let bad_view = scene.set_viewport(&mut runtime, [48, 32], 0).unwrap_err();
    assert_eq!(bad_view.code, "tilemap.resident-budget");
    let tick = scene.tick(&mut runtime).expect("A2R tick advances camera");
    assert_eq!(tick.tick(), 1);
    assert_eq!(tick.viewport().min, [16, 15]);
    assert_eq!(tick.solid_at([16, 15]), Some(true));
    runtime.frame(None, &Default::default()).unwrap();
    assert_eq!(
        runtime.probe_pixel(surface, [2.0, 2.0]),
        Some([0, 255, 0, 255])
    );

    // Negative: prebuilt A2R module refuses live source edits by name.
    let prebuilt_err = scene
        .update_module(&mut runtime, "main", MAP_MAIN)
        .unwrap_err();
    assert!(
        prebuilt_err
            .detail
            .contains("prebuilt A2R module cannot compile source edits"),
        "{prebuilt_err}"
    );

    // Empty viewport & owner pin release.
    let pin = runtime
        .update_tilemap(surface, |_gpu, map| {
            let hash = map.current().unwrap().asset().atlases()[0].sha256.clone();
            Ok(map.pin_texture(&hash).unwrap())
        })
        .unwrap();
    let weak = Arc::downgrade(&pin);
    let empty = scene.set_viewport(&mut runtime, [0, 16], 15).unwrap();
    assert_eq!(empty.chunk_keys().count(), 0);
    scene.stop(&mut runtime).unwrap();
    assert!(runtime.content(surface).is_none());
    assert!(weak.upgrade().is_some());
    drop(pin);
    assert!(weak.upgrade().is_none());

    // Hooked MAP oracle (Plan 099 graphics_tick with List<int>, sweep, shift, world, spawn, frame, segment).
    let hook_src = map_hook_main();
    let hook_sources = vec![
        ("main".to_string(), hook_src.clone()),
        ("resources".to_string(), MAP_RESOURCES.to_string()),
    ];
    let hook_module = A2rTileMapModule::load(
        hook_sources,
        "main",
        &modules_root.join("map-hook"),
        AssetProfile::Map,
    )
    .expect("precompiled hooked A2R map module loads");
    assert_eq!(hook_module.graphics_hook(), Some("graphics_tick"));

    let mut hooked = PreparedTileMap::prepare_a2r(hook_module, assets.path(), [16, 16], 15)
        .unwrap()
        .mount(&mut runtime, [64.0, 64.0])
        .unwrap();
    // Negative: wrong hook name is rejected by name.
    let wrong_hook = hooked.set_graphics_tick("nonexistent").unwrap_err();
    assert_eq!(wrong_hook.code, "tilemap.a2r.gfx-hook");

    hooked.set_graphics_tick("graphics_tick").unwrap();
    let frame = hooked.tick(&mut runtime).expect("A2R graphics_tick runs");
    assert_eq!(frame.viewport().min, [15, 15]);
    assert_eq!(frame.solid_at([15, 15]), Some(false));
    assert_eq!(frame.solid_at([16, 15]), Some(true));
    let host = hooked.gfx_mut();
    assert!((host.rows()[0].world[0] - 15.8).abs() < 1e-5);
    assert!((host.last_sweep().unwrap().t - 0.3).abs() < 1e-5);
    assert!((host.last_segment().unwrap().t - 1.0 / 6.0).abs() < 1e-5);
    assert_eq!(host.last_segment().unwrap().node, 2144);
    assert!(host.calls().iter().all(|rec| rec.tick == frame.tick()));
    assert_eq!(host.calls().last().unwrap().credits_used, 28);
    assert_eq!(host.publishes().len(), 1);
    assert!((host.publishes()[0].x - 15.8).abs() < 1e-5);
    runtime.frame(None, &Default::default()).unwrap();
    assert_eq!(
        runtime.probe_pixels(hooked.surface(), &[[3.0, 2.0], [6.0, 2.0]]),
        Some(vec![[0, 0, 255, 255], [0, 255, 0, 255]])
    );
    hooked.stop(&mut runtime).unwrap();

    // Negative: tick budget overflow (33 > 32 credits) fails by name and does not advance tick.
    let budget_src = map_budget_main();
    let budget_module = A2rTileMapModule::load(
        vec![
            ("main".to_string(), budget_src),
            ("resources".to_string(), MAP_RESOURCES.to_string()),
        ],
        "main",
        &modules_root.join("map-budget"),
        AssetProfile::Map,
    )
    .expect("precompiled budget-negative module loads");
    let mut budget_scene = PreparedTileMap::prepare_a2r(budget_module, assets.path(), [16, 16], 15)
        .unwrap()
        .mount(&mut runtime, [64.0, 64.0])
        .unwrap();
    let budget_err = budget_scene.tick(&mut runtime).unwrap_err();
    assert!(
        budget_err.detail.contains("credit") || budget_err.detail.contains("budget"),
        "expected credit budget fault, got: {budget_err}"
    );
    budget_scene.stop(&mut runtime).unwrap();

    // Negative: bad asset (missing atlas.png) refused at open.
    let broken_assets = ScratchDir::new("map-broken");
    write_map_project(broken_assets.path(), MAP_MAIN);
    fs::remove_file(broken_assets.path().join("atlas.png")).unwrap();
    let module2 = A2rTileMapModule::load(
        sources,
        "main",
        &modules_root.join("map-plain"),
        AssetProfile::Map,
    )
    .unwrap();
    let bad_asset = PreparedTileMap::prepare_a2r(module2, broken_assets.path(), [16, 16], 15)
        .err()
        .expect("missing atlas.png must fail");
    assert!(bad_asset.detail.contains("atlas.png"), "{bad_asset}");
}

#[test]
fn p1187_asset_a2r_precompiled_gpu_pixels_stale_and_bad_resource() {
    let modules_root = prebuilt_root();
    let project = ScratchDir::new("asset");
    write_asset_project(project.path(), ASSET_MAIN);
    let modules = [
        ("main".to_string(), ASSET_MAIN.to_string()),
        ("resources".to_string(), ASSET_RESOURCES.to_string()),
    ];
    let mut runtime = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    let mut scene = PreparedSceneAsset::load_a2r(
        &modules,
        "main",
        project.path(),
        &modules_root.join("asset"),
        SceneAssetProfile::Static,
    )
    .expect("A2R asset loads")
    .mount(&mut runtime, [96.0, 64.0], Mat4::IDENTITY)
    .expect("A2R asset mounts");
    assert_eq!(scene.backend(), "a2r");
    assert!(scene.module_sha256().is_some());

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
    assert!(red_left[0] > red_left[1] * 2 && red_right[0] > red_right[1] * 2);
    assert!(green_left[1] > green_left[0] * 2 && green_right[1] > green_right[0] * 2);
    assert_ne!(background, red_left);
    let content = mounted_scene(&runtime, &scene);
    assert_eq!(content.instances.len(), 4);
    assert_eq!(content.store.uploaded_count(), 2);
    assert_eq!(content.store.texture_uploads(), 1);

    let (asset_key, mesh_key) = content.instances[0].mesh.clone();
    let pin = content.store.pin(&asset_key, &mesh_key).unwrap();
    let weak = Arc::downgrade(&pin);

    let stale = scene.prepare_reload().unwrap();
    // Negative: missing dependency texture rejected before publication.
    let png = project.path().join("assets/textures/green.png");
    fs::remove_file(&png).unwrap();
    let bad = scene.prepare_reload().err().expect("missing green.png fails");
    assert!(bad.contains("green.png"), "{bad}");
    assert_eq!(gpu_samples(&mut runtime, &scene), before);
    assert_eq!(scene.generation(), 0);

    // Restore texture, publish valid reload, then reject stale generation candidate.
    fs::write(&png, ASSET_GREEN).unwrap();
    let fresh = scene.prepare_reload().unwrap();
    scene.publish_reload(&mut runtime, fresh).unwrap();
    assert_eq!(scene.generation(), 1);
    assert!(scene
        .publish_reload(&mut runtime, stale)
        .unwrap_err()
        .contains("stale-candidate"));

    scene.close(&mut runtime).unwrap();
    assert_eq!(runtime.live_target_slots(), 0);
    assert_eq!(Weak::<GpuMesh>::strong_count(&weak), 1);
    drop(pin);
    assert!(weak.upgrade().is_none());
}

#[test]
fn p1187_pbr_a2r_precompiled_srgb_oracle_reject_rollback_and_stale() {
    let modules_root = prebuilt_root();
    let project = ScratchDir::new("pbr");
    write_asset_project(project.path(), PBR_MAIN);
    let modules = [
        ("main".to_string(), PBR_MAIN.to_string()),
        ("resources".to_string(), ASSET_RESOURCES.to_string()),
    ];
    let mut runtime = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    let mut scene = PreparedSceneAsset::load_a2r(
        &modules,
        "main",
        project.path(),
        &modules_root.join("pbr"),
        SceneAssetProfile::Pbr,
    )
    .expect("A2R PBR loads")
    .mount(&mut runtime, [96.0, 64.0], Mat4::IDENTITY)
    .expect("A2R PBR mounts");
    assert_eq!(scene.backend(), "a2r");
    assert!(scene.module_sha256().is_some());

    const ROI: [[f32; 2]; 4] = [[17.0, 32.0], [31.0, 32.0], [65.0, 32.0], [79.0, 32.0]];
    let pixels = |runtime: &mut SurfaceRuntime, scene: &SceneAssetSession| {
        runtime.frame(None, &Default::default()).unwrap();
        runtime.probe_pixels(scene.surface(), &ROI).unwrap()
    };
    let tex = [10, 220, 40].map(decode_srgb);
    let expect_frame = |data: Vec<[u8; 4]>, power, blue| {
        expect_pbr_rgb(data[0], roi_color([0.8, 0.2, 0.3], 0.0, 1.0, power, blue));
        expect_pbr_rgb(
            data[1],
            roi_color(
                [0.8 * tex[0], 0.2 * tex[1], 0.3 * tex[2]],
                0.0,
                1.0,
                power,
                blue,
            ),
        );
        expect_pbr_rgb(
            data[2],
            roi_color([0.2 * tex[0], tex[1], 0.3 * tex[2]], 0.7, 0.4, power, 0.0),
        );
        expect_pbr_rgb(data[3], roi_color([1.0, 0.1, 0.1], 0.25, 0.75, power, 0.0));
        data
    };

    let initial = expect_frame(pixels(&mut runtime, &scene), 0.4, 0.02);
    let pipelines = pipeline_creations();
    scene.send(&mut runtime, "Boost").unwrap();
    let boosted = expect_frame(pixels(&mut runtime, &scene), 0.8, 0.02);
    assert!(boosted[0][0] > initial[0][0] && boosted[3][0] > initial[3][0]);
    scene.send(&mut runtime, "Glow").unwrap();
    let glowing = expect_frame(pixels(&mut runtime, &scene), 0.8, 0.12);
    assert!(glowing[0][2] > boosted[0][2] && glowing[1][2] > boosted[1][2]);
    assert_eq!(pipeline_creations(), pipelines);
    assert_eq!(scene.generation(), 2);

    // Negative: Reject event must fail admission and roll back per-DLL state so
    // a subsequent Glow still sees roughness=1.0.
    let stale = scene.prepare_reload().unwrap();
    let err = scene.send(&mut runtime, "Reject").unwrap_err();
    assert!(err.contains("roughness"), "{err}");
    assert_eq!(pixels(&mut runtime, &scene), glowing);
    assert_eq!(scene.generation(), 2);

    scene.send(&mut runtime, "Glow").unwrap();
    expect_frame(pixels(&mut runtime, &scene), 0.8, 0.22);
    assert!(scene
        .publish_reload(&mut runtime, stale)
        .unwrap_err()
        .contains("stale-candidate"));

    // Negative: foreign device epoch rejected.
    let mut foreign = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    assert!(scene
        .send(&mut foreign, "Glow")
        .unwrap_err()
        .contains("device epoch"));
    scene.close(&mut runtime).unwrap();
    assert_eq!(runtime.live_target_slots(), 0);
}

#[test]
fn p1187_clip_a2r_precompiled_pose_clock_reject_and_bad_asset() {
    let modules_root = prebuilt_root();
    let project = ScratchDir::new("clip");
    write_clip_project(project.path(), CLIP_MAIN);
    let modules = [
        ("main".to_string(), CLIP_MAIN.to_string()),
        ("resources".to_string(), CLIP_RESOURCES.to_string()),
    ];
    let mut runtime = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    let view_proj = Mat4::from_scale_rotation_translation(
        Vec3::new(1.0 / 12.0, 1.0, 1.0),
        Quat::IDENTITY,
        Vec3::new(-10.0 / 12.0, 0.0, 0.0),
    );
    let mut scene = PreparedSceneAsset::load_a2r(
        &modules,
        "main",
        project.path(),
        &modules_root.join("clip"),
        SceneAssetProfile::Clips,
    )
    .expect("A2R CLIP loads")
    .mount(&mut runtime, [240.0, 100.0], view_proj)
    .expect("A2R CLIP mounts");
    assert_eq!(scene.backend(), "a2r");
    assert!(scene.module_sha256().is_some());

    let uploads = mounted_scene(&runtime, &scene).store.uploads.snapshot();
    check_clip_pose(&mut runtime, &scene, 0.0, 0.0);
    scene.send(&mut runtime, "Move").unwrap();
    scene.advance(&mut runtime, 0.25).unwrap();
    check_clip_pose(&mut runtime, &scene, 7.5, 1.25);

    scene.send(&mut runtime, "Pause").unwrap();
    scene.advance(&mut runtime, 0.25).unwrap();
    check_clip_pose(&mut runtime, &scene, 7.5, 2.5);
    scene.step(&mut runtime, 0.125).unwrap();
    check_clip_pose(&mut runtime, &scene, 11.25, 3.125);
    scene.send(&mut runtime, "Seek").unwrap();
    check_clip_pose(&mut runtime, &scene, 12.1875, 3.125);
    scene.send(&mut runtime, "Resume").unwrap();
    scene.advance(&mut runtime, 0.125).unwrap();
    check_clip_pose(&mut runtime, &scene, 16.25, 3.75);
    scene.advance(&mut runtime, 0.375).unwrap();
    check_clip_pose(&mut runtime, &scene, 10.0, 5.625);
    scene.advance(&mut runtime, 1.2).unwrap();
    check_clip_pose(&mut runtime, &scene, 12.0, 10.0);

    // Negative: Reject event & NaN tick & missing actor.bin preserve live clock/pose.
    let generation = scene.generation();
    let stale = scene.prepare_reload().unwrap();
    assert!(scene
        .send(&mut runtime, "Reject")
        .unwrap_err()
        .contains("does not exist"));
    assert!(scene
        .advance(&mut runtime, f32::NAN)
        .unwrap_err()
        .contains("world tick"));
    assert_eq!(scene.generation(), generation);

    let bin_path = project.path().join("actor.bin");
    let old_identity = scene.identities().next().unwrap().clone();
    fs::remove_file(&bin_path).unwrap();
    assert!(scene.prepare_reload().is_err());
    assert!(scene.send(&mut runtime, "Pause").is_err());
    assert_eq!(scene.identities().next().unwrap(), &old_identity);

    // Mutating actor.bin against a frozen prebuilt A2R manifest must be rejected!
    let document: Value = serde_json::from_str(CLIP_DOC).unwrap();
    let view_idx = document["accessors"][4]["bufferView"].as_u64().unwrap() as usize;
    let offset = document["bufferViews"][view_idx]["byteOffset"]
        .as_u64()
        .unwrap() as usize
        + 12;
    let mut tampered = CLIP_BIN.to_vec();
    tampered[offset..offset + 4].copy_from_slice(&24.0f32.to_le_bytes());
    fs::write(&bin_path, &tampered).unwrap();
    assert!(SceneAsset::restore(project.path(), "actor.gltf", &old_identity).is_err());
    let tampered_err = scene
        .prepare_reload()
        .err()
        .expect("frozen prebuilt manifest must reject tampered actor.bin");
    assert!(
        tampered_err.contains("prebuilt A2R asset closure differs from the manifest"),
        "{tampered_err}"
    );

    // Restoring original actor.bin allows reload; stale candidate is still refused.
    fs::write(&bin_path, CLIP_BIN).unwrap();
    let fresh = scene.prepare_reload().unwrap();
    scene.publish_reload(&mut runtime, fresh).unwrap();
    assert!(scene
        .publish_reload(&mut runtime, stale)
        .unwrap_err()
        .contains("stale-candidate"));

    let final_uploads = mounted_scene(&runtime, &scene).store.uploads.snapshot();
    assert_eq!(uploads.buffer_rewrites, final_uploads.buffer_rewrites);
    scene.close(&mut runtime).unwrap();
    assert!(scene
        .advance(&mut runtime, 0.25)
        .unwrap_err()
        .contains("stopped"));
}

#[test]
fn p1187_map_player_a2r_load_native_window_and_negative() {
    let modules_root = prebuilt_root();

    // 1. age-map-player --a2r-load --verify-lifecycle (real wgpu window, 20 runs, 60 presentations)
    let map_dir = ScratchDir::new("player-map");
    write_map_project(map_dir.path(), MAP_MAIN);
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_age-map-player"))
        .arg(map_dir.path())
        .arg("--a2r-load")
        .arg(modules_root.join("map-plain"))
        .arg("--verify-lifecycle")
        .output()
        .expect("spawn age-map-player");
    assert!(
        out.status.success(),
        "age-map-player --a2r-load failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("20 map runs completed")
            && stdout.contains("60 presentations")
            && stdout.contains("backend=a2r")
            && stdout.contains("module_sha256="),
        "unexpected map player report: {stdout}"
    );
    println!("MAP plain player: {}", stdout.trim());

    // 2. age-map-player --a2r-load with --gfx-tick graphics_tick
    let map_hook_dir = ScratchDir::new("player-map-hook");
    write_map_project(map_hook_dir.path(), &map_hook_main());
    let out_hook = std::process::Command::new(env!("CARGO_BIN_EXE_age-map-player"))
        .arg(map_hook_dir.path())
        .arg("--gfx-tick")
        .arg("graphics_tick")
        .arg("--a2r-load")
        .arg(modules_root.join("map-hook"))
        .arg("--verify-lifecycle")
        .output()
        .expect("spawn hooked age-map-player");
    assert!(
        out_hook.status.success(),
        "hooked age-map-player --a2r-load failed: {}",
        String::from_utf8_lossy(&out_hook.stderr)
    );
    let hook_stdout = String::from_utf8_lossy(&out_hook.stdout);
    assert!(
        hook_stdout.contains("backend=a2r") && hook_stdout.contains("module_sha256="),
        "{hook_stdout}"
    );
    println!("MAP hooked player: {}", hook_stdout.trim());

    // Negative: wrong module directory rejected by age-map-player.
    let bad_map = std::process::Command::new(env!("CARGO_BIN_EXE_age-map-player"))
        .arg(map_dir.path())
        .arg("--a2r-load")
        .arg(modules_root.join("asset"))
        .arg("--verify-lifecycle")
        .output()
        .expect("spawn bad map player");
    assert!(!bad_map.status.success(), "wrong module must fail");
    assert!(
        String::from_utf8_lossy(&bad_map.stderr).contains("a2r.module.mismatch"),
        "{}",
        String::from_utf8_lossy(&bad_map.stderr)
    );
}

#[test]
fn p1187_scene_player_a2r_load_asset_pbr_clip_and_negative() {
    let modules_root = prebuilt_root();

    // age-scene-player --a2r-load for ASSET, PBR, CLIP vs AV PNG digest parity.
    let out_dir = ScratchDir::new("player-scene-out");
    let asset_dir = ScratchDir::new("player-asset");
    write_asset_project(asset_dir.path(), ASSET_MAIN);
    let pbr_dir = ScratchDir::new("player-pbr");
    write_asset_project(pbr_dir.path(), PBR_MAIN);
    let clip_dir = ScratchDir::new("player-clip");
    write_clip_project(clip_dir.path(), CLIP_MAIN);

    let cases: [(&str, &Path, &[&str], PathBuf, &[&str]); 3] = [
        (
            "asset",
            asset_dir.path(),
            &[],
            modules_root.join("asset"),
            &[],
        ),
        (
            "pbr",
            pbr_dir.path(),
            &["--pbr"],
            modules_root.join("pbr"),
            &["--send", "Boost", "--send", "Glow"],
        ),
        (
            "clip",
            clip_dir.path(),
            &["--clips"],
            modules_root.join("clip"),
            &[
                "--send", "Move", "--tick", "0.25", "--send", "Pause", "--step", "0.125",
                "--send", "Seek", "--send", "Resume", "--tick", "0.125",
            ],
        ),
    ];
    for (name, proj, mode_flags, mod_dir, actions) in cases {
        let av_png = out_dir.path().join(format!("{name}-av.png"));
        let a2r_png = out_dir.path().join(format!("{name}-a2r.png"));

        let av = std::process::Command::new(env!("CARGO_BIN_EXE_age-scene-player"))
            .arg(proj)
            .arg(&av_png)
            .args(mode_flags)
            .args(actions)
            .output()
            .expect("spawn AV scene player");
        assert!(
            av.status.success(),
            "AV scene player {name} failed: {}",
            String::from_utf8_lossy(&av.stderr)
        );
        let a2r = std::process::Command::new(env!("CARGO_BIN_EXE_age-scene-player"))
            .arg(proj)
            .arg(&a2r_png)
            .args(mode_flags)
            .arg("--a2r-load")
            .arg(&mod_dir)
            .args(actions)
            .output()
            .expect("spawn A2R scene player");
        assert!(
            a2r.status.success(),
            "A2R scene player {name} failed: {}",
            String::from_utf8_lossy(&a2r.stderr)
        );
        let a2r_out = String::from_utf8_lossy(&a2r.stdout);
        assert!(
            a2r_out.contains("backend=a2r") && a2r_out.contains("module_sha256="),
            "{name} missing backend=a2r: {a2r_out}"
        );
        println!("SCENE {name} player: {}", a2r_out.trim());
        let av_bytes = fs::read(&av_png).unwrap();
        let a2r_bytes = fs::read(&a2r_png).unwrap();
        assert_eq!(
            sha256_hex(&a2r_bytes),
            sha256_hex(&av_bytes),
            "{name} A2R PNG must match AV reference pixel-for-pixel"
        );
    }

    // Negative: PBR --send Reject via CLI fails with roughness diagnostic.
    let reject_pbr = std::process::Command::new(env!("CARGO_BIN_EXE_age-scene-player"))
        .arg(pbr_dir.path())
        .arg(out_dir.path().join("reject-pbr.png"))
        .args(["--pbr", "--a2r-load"])
        .arg(modules_root.join("pbr"))
        .args(["--send", "Reject"])
        .output()
        .expect("spawn reject PBR");
    assert!(!reject_pbr.status.success(), "PBR Reject must fail");
    assert!(
        String::from_utf8_lossy(&reject_pbr.stderr).contains("roughness"),
        "{}",
        String::from_utf8_lossy(&reject_pbr.stderr)
    );
}

#[test]
#[ignore = "explicit pre-test build stage: compile A2R modules into PLAN1187_A2R_MODULES (Plan 1187)"]
fn p1187_prepare_prebuilt_modules() {
    let dir = std::env::var_os("PLAN1187_A2R_MODULES")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("D:/autostack/plan-artifacts/plan-1187/modules"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let map_assets = ScratchDir::new("prep-map");
    write_map_project(map_assets.path(), MAP_MAIN);
    let m_plain = A2rAssetModule::build(
        vec![
            ("main".into(), MAP_MAIN.into()),
            ("resources".into(), MAP_RESOURCES.into()),
        ],
        "main",
        &dir.join("map-plain"),
        AssetProfile::Map,
    )
    .expect("build map-plain");
    let _ = PreparedTileMap::prepare_a2r(m_plain, map_assets.path(), [16, 16], 15).unwrap();

    let m_hook = A2rAssetModule::build_with_hook(
        vec![
            ("main".into(), map_hook_main()),
            ("resources".into(), MAP_RESOURCES.into()),
        ],
        "main",
        &dir.join("map-hook"),
        AssetProfile::Map,
        Some("graphics_tick"),
    )
    .expect("build map-hook");
    let _ = PreparedTileMap::prepare_a2r(m_hook, map_assets.path(), [16, 16], 15).unwrap();

    let m_budget = A2rAssetModule::build_with_hook(
        vec![
            ("main".into(), map_budget_main()),
            ("resources".into(), MAP_RESOURCES.into()),
        ],
        "main",
        &dir.join("map-budget"),
        AssetProfile::Map,
        Some("budget_tick"),
    )
    .expect("build map-budget");
    let _ = PreparedTileMap::prepare_a2r(m_budget, map_assets.path(), [16, 16], 15).unwrap();

    let asset_proj = ScratchDir::new("prep-asset");
    write_asset_project(asset_proj.path(), ASSET_MAIN);
    let _ = PreparedSceneAsset::prepare_a2r(
        &[
            ("main".into(), ASSET_MAIN.into()),
            ("resources".into(), ASSET_RESOURCES.into()),
        ],
        "main",
        asset_proj.path(),
        &dir.join("asset"),
    )
    .expect("build asset");

    let pbr_proj = ScratchDir::new("prep-pbr");
    write_asset_project(pbr_proj.path(), PBR_MAIN);
    let _ = PreparedSceneAsset::prepare_a2r_pbr(
        &[
            ("main".into(), PBR_MAIN.into()),
            ("resources".into(), ASSET_RESOURCES.into()),
        ],
        "main",
        pbr_proj.path(),
        &dir.join("pbr"),
    )
    .expect("build pbr");

    let clip_proj = ScratchDir::new("prep-clip");
    write_clip_project(clip_proj.path(), CLIP_MAIN);
    let _ = PreparedSceneAsset::prepare_a2r_animated(
        &[
            ("main".into(), CLIP_MAIN.into()),
            ("resources".into(), CLIP_RESOURCES.into()),
        ],
        "main",
        clip_proj.path(),
        &dir.join("clip"),
    )
    .expect("build clip");
    println!("Prepared 6 prebuilt A2R modules in {}", dir.display());
}

#[test]
#[ignore = "explicit A2R build/update_module integration lane (Plan 1187 T-03/T-06)"]
fn p1187_a2r_update_module_rebuild_and_rollback() {
    let build_dir = ScratchDir::new("live-rebuild");
    let assets = ScratchDir::new("live-map");
    write_map_project(assets.path(), MAP_MAIN);
    let module = A2rAssetModule::build(
        vec![
            ("main".to_string(), MAP_MAIN.to_string()),
            ("resources".to_string(), MAP_RESOURCES.to_string()),
        ],
        "main",
        &build_dir.path().join("map"),
        AssetProfile::Map,
    )
    .expect("live A2R map builds");
    let mut runtime = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    let mut scene = PreparedTileMap::prepare_a2r(module, assets.path(), [16, 16], 15)
        .unwrap()
        .mount(&mut runtime, [64.0, 64.0])
        .unwrap();
    let tick = scene.tick(&mut runtime).unwrap();
    assert_eq!(tick.viewport().min, [16, 15]);

    // Bad edit keeps current module & GPU pixels.
    let bad = MAP_MAIN.replacen("            asset: grid\n", "", 1);
    assert!(scene.update_module(&mut runtime, "main", &bad).is_err());
    runtime.frame(None, &Default::default()).unwrap();
    assert_eq!(
        runtime.probe_pixel(scene.surface(), [2.0, 2.0]),
        Some([0, 255, 0, 255])
    );

    // Valid edit rebuilds A2R module, replays 1 tick with `x + 0`, moves camera back to 15.
    let changed = MAP_MAIN.replace("x + 1", "x + 0");
    let updated = scene.update_module(&mut runtime, "main", &changed).unwrap();
    assert_eq!(updated.tick(), 1);
    assert_eq!(updated.viewport().min, [15, 15]);
    runtime.frame(None, &Default::default()).unwrap();
    assert_eq!(
        runtime.probe_pixel(scene.surface(), [2.0, 2.0]),
        Some([255, 0, 0, 255])
    );
    scene.stop(&mut runtime).unwrap();

    // PBR live update_module: bad edit keeps previous frame, valid edit publishes.
    let pbr_proj = ScratchDir::new("live-pbr");
    write_asset_project(pbr_proj.path(), PBR_MAIN);
    let mut pbr = PreparedSceneAsset::prepare_a2r_pbr(
        &[
            ("main".to_string(), PBR_MAIN.to_string()),
            ("resources".to_string(), ASSET_RESOURCES.to_string()),
        ],
        "main",
        pbr_proj.path(),
        &build_dir.path().join("pbr"),
    )
    .unwrap()
    .mount(&mut runtime, [96.0, 64.0], Mat4::IDENTITY)
    .unwrap();
    let bad_pbr = PBR_MAIN.replace("roughness: .grit", "roughness: 0.039");
    assert!(pbr.update_module(&mut runtime, "main", &bad_pbr).is_err());
    let good_pbr = PBR_MAIN.replace("var blue float = 0.02", "var blue float = 0.12");
    pbr.update_module(&mut runtime, "main", &good_pbr).unwrap();
    assert_eq!(pbr.generation(), 1);
    pbr.close(&mut runtime).unwrap();

    // CLIP live update_module: bad fade keeps last good, edited rate doubles speed.
    let clip_proj = ScratchDir::new("live-clip");
    write_clip_project(clip_proj.path(), CLIP_MAIN);
    let view_proj = Mat4::from_scale_rotation_translation(
        Vec3::new(1.0 / 12.0, 1.0, 1.0),
        Quat::IDENTITY,
        Vec3::new(-10.0 / 12.0, 0.0, 0.0),
    );
    let mut clip = PreparedSceneAsset::prepare_a2r_animated(
        &[
            ("main".to_string(), CLIP_MAIN.to_string()),
            ("resources".to_string(), CLIP_RESOURCES.to_string()),
        ],
        "main",
        clip_proj.path(),
        &build_dir.path().join("clip"),
    )
    .unwrap()
    .mount(&mut runtime, [240.0, 100.0], view_proj)
    .unwrap();
    let bad_clip = CLIP_MAIN.replace("fade: 0.5", "fade: -0.5");
    assert!(clip.update_module(&mut runtime, "main", &bad_clip).is_err());
    let edited_clip = CLIP_MAIN.replace("rate: .speed", "rate: .speed * 2.0");
    clip.update_module(&mut runtime, "main", &edited_clip).unwrap();
    clip.advance(&mut runtime, 0.25).unwrap();
    check_clip_pose(&mut runtime, &clip, 5.0, 1.25);
    clip.close(&mut runtime).unwrap();
}
