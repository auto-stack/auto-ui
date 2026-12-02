//! PLAN-103 V-T7 (1105 F11): verify the driver `AcAssetModule` hooked build,
//! load, and graphics-hook invocation path (`AcTileMapModule::build_hooked` ->
//! `acmod::build_root_package_with_hook` with default `entry_node = None`):
//! - Single-component package builds as default root, loads (and cold-reloads),
//!   and runs the native AC graphics hook with distinguishing query/publish
//!   results.
//! - Ambiguous multi-component package without an explicit root name is refused
//!   by name (`source.age.component-shape`), emits zero `.acmod.*` / asset
//!   artifacts, and never loads or invokes the hook.

#![cfg(windows)]

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use agp::assets::encode_png_rgba;
use agp::host::surface_runtime::SurfaceRuntime;
use agp::renderer::{capture::sha256_hex, GpuDevice};
use autographics_auto_driver::tilemap::{AcTileMapModule, PreparedTileMap};

#[path = "../../autographics-prototype/tests/support/plan099.rs"]
mod fixture;

const RESOURCES_SRC: &str = "let grid = map2d.load(\"level.json\")\n";

const SINGLE_MAIN: &str = r#"use resources: grid
node MapDemo {
    model {
        var x int = 14
    }
    on Life.Tick {
        x = x + 1
    }
    view-2d {
        shape2d hero {
            kind: quad
            position: (15.5, 15.5)
            size: (0.4, 0.6)
        }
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

fn graphics_tick() int {
    let wall Sweep2D = query2d.sweep(0, true, 1.0, 0.0)
    let moved = row.shift(0, wall.t, 0.0)
    let x_now = row.world(0, 0)
    let token = render2d.spawn("hero", x_now, 15.5)
    let paint = render2d.frame(token, "atlas.png", 2, 0)
    let near Cast2D = query2d.segment(0, true, 15.5, 15.5, 18.5, 15.5)
    return near.node
}
"#;

const AMBIGUOUS_MAIN: &str = r#"use resources: grid
node ExtraStub {
    model {
        var v int = 0
    }
}

node MapDemo {
    model {
        var x int = 14
    }
    on Life.Tick {
        x = x + 1
    }
    view-2d {
        shape2d hero {
            kind: quad
            position: (15.5, 15.5)
            size: (0.4, 0.6)
        }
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

fn graphics_tick() int {
    let wall Sweep2D = query2d.sweep(0, true, 1.0, 0.0)
    let moved = row.shift(0, wall.t, 0.0)
    let x_now = row.world(0, 0)
    let token = render2d.spawn("hero", x_now, 15.5)
    let paint = render2d.frame(token, "atlas.png", 2, 0)
    let near Cast2D = query2d.segment(0, true, 15.5, 15.5, 18.5, 15.5)
    return near.node
}
"#;

struct Scratch(PathBuf);

impl Scratch {
    fn create(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "plan103-f11-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&root).expect("create scratch dir");
        let mut rgba = vec![0; 16 * 16 * 4];
        rgba[0..4].copy_from_slice(&[255, 0, 0, 255]);
        rgba[8..12].copy_from_slice(&[0, 0, 255, 255]);
        rgba[1020..1024].copy_from_slice(&[0, 255, 0, 255]);
        let png = encode_png_rgba(16, 16, &rgba).expect("encode png");
        fs::write(root.join("atlas.png"), &png).expect("write atlas");
        let map = fixture::document(&sha256_hex(&png));
        fs::write(
            root.join("level.json"),
            serde_json::to_vec(&map).expect("serialize map"),
        )
        .expect("write level.json");
        Self(root)
    }

    fn root(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn v_t7_f11_driver_ac_asset_hooked_default_root_and_ambiguous_refusal() {
    let t0 = Instant::now();
    assert!(
        std::env::var_os("ACE_TEXT_RUNTIME_LIB").is_some(),
        "ACE_TEXT_RUNTIME_LIB must point to the prepared text runtime staticlib"
    );
    let scratch = Scratch::create("vt7");
    let build_dir = scratch.root().join("single-out");
    let ambig_dir = scratch.root().join("ambig-out");

    let single_modules = vec![
        ("main".to_string(), SINGLE_MAIN.to_string()),
        ("resources".to_string(), RESOURCES_SRC.to_string()),
    ];

    // 1. Positive control: single-component hooked build -> mount -> native AC
    //    tick & graphics_tick hook execution -> cold load replay.
    let built = AcTileMapModule::build_hooked(
        single_modules.clone(),
        "main",
        &build_dir,
        "graphics_tick",
    )
    .unwrap_or_else(|e| panic!("single-component hooked AC build must succeed: {e}"));
    assert_eq!(built.graphics_hook(), Some("graphics_tick"));
    assert!(build_dir.join("main.acmod.dll").is_file());
    assert!(build_dir.join("main.acmod.json").is_file());

    let mut runtime = SurfaceRuntime::new(GpuDevice::new().expect("gpu device")).expect("runtime");
    let mut scene = PreparedTileMap::prepare_ac(built, scratch.root(), [16, 16], 15)
        .expect("prepare_ac")
        .mount(&mut runtime, [64.0, 64.0])
        .expect("mount");
    let frame = scene.tick(&mut runtime).expect("AC hooked tick");
    assert_eq!(frame.viewport().min, [15, 15], "machine Life.Tick updated camera x 14->15");
    {
        let host = scene.gfx_mut();
        assert!(
            (host.rows()[0].world[0] - 15.8).abs() < 1e-5,
            "graphics_tick shifted hero to 15.8, got {}",
            host.rows()[0].world[0]
        );
        assert!((host.last_sweep().expect("sweep").t - 0.3).abs() < 1e-5);
        assert_eq!(host.last_segment().expect("segment").node, 2144);
        assert_eq!(host.calls().last().expect("call").credits_used, 28);
        assert_eq!(host.publishes().len(), 1);
        assert!((host.publishes()[0].x - 15.8).abs() < 1e-5);
    }
    scene.stop(&mut runtime).expect("stop built scene");
    assert!(build_dir.join("main.ac-assets.json").is_file());

    // Cold reload from disk verifies `AcAssetModule::load` preserves the hook
    // and produces the same distinguishing machine-code results.
    let reloaded = AcTileMapModule::load(single_modules, "main", &build_dir)
        .unwrap_or_else(|e| panic!("cold reload of single-component hooked module failed: {e}"));
    assert_eq!(reloaded.graphics_hook(), Some("graphics_tick"));
    let mut scene2 = PreparedTileMap::prepare_ac(reloaded, scratch.root(), [16, 16], 15)
        .expect("prepare_ac reload")
        .mount(&mut runtime, [64.0, 64.0])
        .expect("mount reload");
    let frame2 = scene2.tick(&mut runtime).expect("reloaded AC hooked tick");
    assert_eq!(frame2.viewport().min, [15, 15]);
    {
        let host = scene2.gfx_mut();
        assert!((host.rows()[0].world[0] - 15.8).abs() < 1e-5);
        assert_eq!(host.last_segment().expect("segment").node, 2144);
        assert_eq!(host.calls().last().expect("call").credits_used, 28);
        assert_eq!(host.publishes().len(), 1);
    }
    scene2.stop(&mut runtime).expect("stop reloaded scene");

    // 2. Negative control: ambiguous multi-component package without explicit
    //    root name must be refused by name, emit zero artifacts, and never load
    //    or invoke the hook.
    let ambig_modules = vec![
        ("main".to_string(), AMBIGUOUS_MAIN.to_string()),
        ("resources".to_string(), RESOURCES_SRC.to_string()),
    ];
    let err = match AcTileMapModule::build_hooked(
        ambig_modules,
        "main",
        &ambig_dir,
        "graphics_tick",
    ) {
        Ok(_) => panic!("ambiguous multi-component package must be refused without root name"),
        Err(err) => err.to_string(),
    };
    assert!(
        err.contains("source.age.component-shape")
            && err.contains("declares 2 components")
            && err.contains("ExtraStub")
            && err.contains("MapDemo")
            && err.contains("name the root node"),
        "expected named 1105 ambiguity refusal, got: {err}"
    );
    let emitted: Vec<_> = if ambig_dir.exists() {
        fs::read_dir(&ambig_dir)
            .expect("read ambig dir")
            .filter_map(Result::ok)
            .map(|e| e.file_name())
            .collect()
    } else {
        Vec::new()
    };
    assert!(
        emitted.is_empty(),
        "ambiguous refusal must emit zero artifacts (no dll/receipt/assets), found {emitted:?}"
    );

    println!(
        "PLAN103_TIMING test=v_t7_f11_driver_ac_asset_hooked_default_root_and_ambiguous_refusal ms={} cam_x=15 hero_x=15.8 seg_node=2144 credits=28",
        t0.elapsed().as_millis()
    );
}
