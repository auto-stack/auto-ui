use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

use ace_av::age_gfx::AgeGfxSession;
use ace_av_core::contract::Value;
use agp::assets::encode_png_rgba;
use agp::host::surface_runtime::SurfaceRuntime;
use agp::renderer::{capture::sha256_hex, GpuDevice};
use autographics_auto_driver::age_session::AgeSession;
use autographics_auto_driver::authoring::gfx_host_arms::NeutralGfxHost;
use autographics_auto_driver::tilemap::TileMapScene;

#[path = "../../autographics-prototype/tests/support/plan099.rs"]
mod fixture;

const SOURCE: &str = r#"use resources: grid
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

fn modules() -> [(String, String); 2] {
    [
        ("main".into(), SOURCE.into()),
        (
            "resources".into(),
            "let grid = map2d.load(\"level.json\")\n".into(),
        ),
    ]
}

struct Assets(PathBuf);

impl Assets {
    fn create(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("agp099-{}-{name}", std::process::id()));
        fs::create_dir(&root).expect("new scratch directory");
        let assets = Self(root);
        let mut rgba = vec![0; 16 * 16 * 4];
        rgba[0..4].copy_from_slice(&[255, 0, 0, 255]);
        rgba[8..12].copy_from_slice(&[0, 0, 255, 255]);
        rgba[1020..1024].copy_from_slice(&[0, 255, 0, 255]);
        let png = encode_png_rgba(16, 16, &rgba).unwrap();
        fs::write(assets.0.join("atlas.png"), &png).unwrap();
        let map = fixture::document(&sha256_hex(&png));
        fs::write(
            assets.0.join("level.json"),
            serde_json::to_vec(&map).unwrap(),
        )
        .unwrap();
        for (id, source) in modules() {
            fs::write(assets.0.join(format!("{id}.at")), source).unwrap();
        }
        assets
    }

    fn root(&self) -> &Path {
        &self.0
    }
}

impl Drop for Assets {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.0.join("atlas.png"));
        let _ = fs::remove_file(self.0.join("level.json"));
        let _ = fs::remove_file(self.0.join("alt.json"));
        let _ = fs::remove_file(self.0.join("main.at"));
        let _ = fs::remove_file(self.0.join("resources.at"));
        let _ = fs::remove_dir(&self.0);
    }
}

#[test]
fn ordinary_node_av_drives_gpu_projection_and_rejected_edits_keep_current() {
    let assets = Assets::create("node");
    let bytes = fs::read(assets.root().join("level.json")).unwrap();
    let mut source = modules();
    let identity_checks = r#"
fn map_length() int {
    let map TileMapAsset = map2d.load("level.json")
    return map.byte_length
}
fn map_digest_matches() bool {
    let map TileMapAsset = map2d.load("level.json")
    return map.sha256 == "expected_digest"
}
fn outside_map_length() int {
    let map TileMapAsset = map2d.load("../level.json")
    return map.byte_length
}
"#;
    source[0]
        .1
        .push_str(&identity_checks.replace("expected_digest", &sha256_hex(&bytes)));
    let av = AgeSession::open_tilemap_modules(&source, "main", 1).unwrap();
    let compiled = av.compiled();
    let mut host = AgeGfxSession::new(Box::new(NeutralGfxHost::new(Vec::new(), assets.root())));
    host.begin_tick();
    let mut run = |name| {
        let symbol = compiled
            .symbol_of_in(&compiled.description.entry, name)
            .unwrap();
        host.run_def(&compiled.checked, &format!("d_{symbol}"))
    };
    assert!(matches!(run("map_length").unwrap(), Value::I32(len) if len as usize == bytes.len()));
    assert!(matches!(
        run("map_digest_matches").unwrap(),
        Value::Bool(true)
    ));
    let path_error = run("outside_map_length").unwrap_err();
    assert!(path_error.contains("tilemap.asset-path"), "{path_error}");
    host.stop();

    let mut runtime = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    let mut scene = TileMapScene::mount(
        &mut runtime,
        &modules(),
        "main",
        assets.root(),
        [64.0, 64.0],
        [16, 16],
        15,
    )
    .expect("source-bound map");
    let surface = scene.surface();
    runtime.frame(None, &Default::default()).unwrap();
    assert_eq!(
        runtime.probe_pixels(surface, &[[2.0, 2.0], [6.0, 2.0]]),
        Some(vec![[255, 0, 0, 255], [0, 255, 0, 255]])
    );

    let bad_view = scene.set_viewport(&mut runtime, [48, 32], 0).unwrap_err();
    assert_eq!(bad_view.code, "tilemap.resident-budget");
    let tick = scene
        .tick(&mut runtime)
        .expect("old generation remains live");
    assert_eq!(tick.tick(), 1);
    assert_eq!(tick.viewport().min, [16, 15]);
    assert_eq!(tick.solid_at([16, 15]), Some(true));
    runtime.frame(None, &Default::default()).unwrap();
    assert_eq!(
        runtime.probe_pixel(surface, [2.0, 2.0]),
        Some([0, 255, 0, 255])
    );

    let missing = SOURCE.replacen("            asset: grid\n", "", 1);
    let error = scene
        .update_module(&mut runtime, "main", &missing)
        .unwrap_err();
    assert!(error.detail.contains("source.age.tilemap-attr"), "{error}");
    runtime.frame(None, &Default::default()).unwrap();
    assert_eq!(
        runtime.probe_pixel(surface, [2.0, 2.0]),
        Some([0, 255, 0, 255])
    );

    let changed = SOURCE.replace("x + 1", "x + 0");
    let updated = scene.update_module(&mut runtime, "main", &changed).unwrap();
    assert_eq!(updated.tick(), tick.tick());
    assert_eq!(updated.viewport().min, [15, 15]);
    runtime.frame(None, &Default::default()).unwrap();
    assert_eq!(
        runtime.probe_pixel(surface, [2.0, 2.0]),
        Some([255, 0, 0, 255])
    );

    let mut changed_asset: serde_json::Value =
        serde_json::from_slice(&fs::read(assets.root().join("level.json")).unwrap()).unwrap();
    let tile = changed_asset["chunks"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|chunk| chunk["layer"] == 1 && chunk["x"] == 1 && chunk["y"] == 0)
        .unwrap();
    tile["cells"][240]["visual"]["tile"] = serde_json::json!(2);
    fs::write(
        assets.root().join("alt.json"),
        serde_json::to_vec(&changed_asset).unwrap(),
    )
    .unwrap();
    let rebound = scene
        .update_module(
            &mut runtime,
            "resources",
            "let grid = map2d.load(\"alt.json\")\n",
        )
        .unwrap();
    assert_ne!(updated.asset().sha256(), rebound.asset().sha256());
    assert_eq!(rebound.tick(), 1);
    runtime.frame(None, &Default::default()).unwrap();
    assert_eq!(
        runtime.probe_pixel(surface, [6.0, 2.0]),
        Some([0, 0, 255, 255])
    );

    scene.stop(&mut runtime).unwrap();
    assert!(runtime.content(surface).is_none());
}

#[test]
fn repeated_mount_stop_and_empty_view_release_real_owner_pins() {
    let assets = Assets::create("life");
    let mut runtime = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    for _ in 0..20 {
        let mut scene = TileMapScene::mount(
            &mut runtime,
            &modules(),
            "main",
            assets.root(),
            [64.0, 64.0],
            [16, 16],
            15,
        )
        .unwrap();
        let surface = scene.surface();
        let pin = runtime
            .update_tilemap(surface, |_gpu, map| {
                let hash = map.current().unwrap().asset().atlases()[0].sha256.clone();
                Ok(map.pin_texture(&hash).unwrap())
            })
            .unwrap();
        let weak = Arc::downgrade(&pin);
        let empty = scene.set_viewport(&mut runtime, [0, 16], 15).unwrap();
        assert_eq!(empty.chunk_keys().count(), 0);
        assert!(empty.tiles().is_empty());
        runtime.frame(None, &Default::default()).unwrap();
        assert_eq!(
            runtime.probe_pixel(surface, [2.0, 2.0]),
            Some([0, 0, 0, 255])
        );
        scene.stop(&mut runtime).unwrap();
        assert!(runtime.content(surface).is_none());
        assert_still_pinned(&weak);
        drop(pin);
        assert!(weak.upgrade().is_none());
    }
}

fn assert_still_pinned<T>(pin: &Weak<T>) {
    assert!(pin.upgrade().is_some());
}

#[test]
fn ordinary_graphics_tick_moves_and_paints_against_the_same_wall_snapshot() {
    let actors = r#"    view-2d {
        shape2d hero {
            kind: quad
            position: (15.5, 15.5)
            size: (0.4, 0.6)
        }"#;
    let mut source = SOURCE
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
    return near.node
}
"#,
    );
    let mut modules = modules();
    modules[0].1 = source;
    let assets = Assets::create("query");
    let mut runtime = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    let mut scene = TileMapScene::mount(
        &mut runtime,
        &modules,
        "main",
        assets.root(),
        [64.0, 64.0],
        [16, 16],
        15,
    )
    .unwrap();
    scene.set_graphics_tick("graphics_tick").unwrap();
    let frame = scene.tick(&mut runtime).unwrap();
    assert_eq!(frame.viewport().min, [15, 15]);
    assert_eq!(frame.solid_at([15, 15]), Some(false));
    assert_eq!(frame.solid_at([16, 15]), Some(true));
    let host = scene.gfx_mut();
    assert!((host.rows()[0].world[0] - 15.8).abs() < 1e-5);
    assert!((host.last_sweep().unwrap().t - 0.3).abs() < 1e-5);
    assert!((host.last_segment().unwrap().t - 1.0 / 6.0).abs() < 1e-5);
    assert_eq!(host.last_segment().unwrap().node, 2144);
    assert!(host
        .calls()
        .iter()
        .all(|record| record.tick == frame.tick()));
    assert_eq!(host.calls().last().unwrap().credits_used, 28);
    assert_eq!(host.publishes().len(), 1);
    assert!((host.publishes()[0].x - 15.8).abs() < 1e-5);
    runtime.frame(None, &Default::default()).unwrap();
    assert_eq!(
        runtime.probe_pixels(scene.surface(), &[[3.0, 2.0], [6.0, 2.0]]),
        Some(vec![[0, 0, 255, 255], [0, 255, 0, 255]])
    );
    scene.stop(&mut runtime).unwrap();
}

#[cfg(windows)]
#[test]
fn twenty_runs_resize_and_close_on_one_native_gpu_window() {
    let assets = Assets::create("window");
    let launched = std::process::Command::new(env!("CARGO_BIN_EXE_age-map-player"))
        .arg(assets.root())
        .arg("--verify-lifecycle")
        .output()
        .unwrap();
    assert!(
        launched.status.success(),
        "native window failed: {}",
        String::from_utf8_lossy(&launched.stderr)
    );
    let report = String::from_utf8_lossy(&launched.stdout);
    assert!(
        report.contains("20 map runs completed") && report.contains("40 presentations"),
        "{report}"
    );
    println!("{report}");
}
