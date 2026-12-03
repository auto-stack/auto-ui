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

const TOPDOWN_SOURCE: &str = include_str!("../fixtures/plan058/topdown-node/main.at");
const TOPDOWN_ATLAS: &[u8] = include_bytes!(
    "../../autographics-node2d-pilot/fixtures/sprites2d/assets/95a08525ebe48c2423f04ecb8105965109c5a1c6b55fb6d15c154f3338a5bbb1.png"
);
const TOPDOWN_SOURCE_SHA: &str =
    "d39b786ee9850114029e7d0f6938dd5d3bc4f11857968d7c6f8d5ee4dfe357e6";
const TOPDOWN_ATLAS_SHA: &str =
    "95a08525ebe48c2423f04ecb8105965109c5a1c6b55fb6d15c154f3338a5bbb1";

struct StagedGfx(std::rc::Rc<std::cell::RefCell<autographics_auto_driver::authoring::gfx_host_arms::NeutralGfxHost>>);

impl ace_av::age_gfx::AgeGfxHost for StagedGfx {
    fn dispatch(
        &mut self,
        symbol: &str,
        args: &[ace_av_core::contract::Value],
    ) -> Result<ace_av::age_gfx::AgeGfxReturn, ace_av::age_gfx::AgeGfxFault> {
        self.0.borrow_mut().dispatch(symbol, args)
    }

    fn dispatch_with_ctx(
        &mut self,
        symbol: &str,
        args: &[ace_av_core::contract::Value],
        ctx: &ace_av::age_gfx::AgeGfxCall,
    ) -> Result<ace_av::age_gfx::AgeGfxReturn, ace_av::age_gfx::AgeGfxFault> {
        self.0.borrow_mut().dispatch_with_ctx(symbol, args, ctx)
    }
}

fn topdown_checked_rows(
    description: &ace_core::source::age_package::AgePackageDescription,
) -> Vec<autographics_auto_driver::authoring::gfx_host_arms::HostRow> {
    use ace_core::source::age_package::{AgeRowLayer, AgeSceneValue};
    use autographics_auto_driver::authoring::{document::Layer, gfx_host_arms::HostRow};

    let player = description
        .components
        .iter()
        .find(|c| c.name == "Player")
        .expect("Player component in checked description");
    player
        .scene
        .iter()
        .enumerate()
        .map(|(ordinal, row)| {
            let floats = |key: &str| -> Vec<f32> {
                row.cpu
                    .iter()
                    .find(|(k, _)| k == key)
                    .and_then(|(_, v)| match v {
                        AgeSceneValue::Floats(f) => Some(f.clone()),
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("{row:?} missing {key}"))
            };
            let pos = floats("position");
            let size = floats("size");
            let visible = row
                .cpu
                .iter()
                .find(|(k, _)| k == "visible")
                .map(|(_, v)| matches!(v, AgeSceneValue::Bool(true)))
                .unwrap_or(true);
            HostRow {
                ordinal,
                world: [pos[0], pos[1]],
                half: [size[0] * 0.5, size[1] * 0.5],
                layer: match row.layer {
                    Some(AgeRowLayer::RenderOnly) => Layer::RenderOnly,
                    None => Layer::Collision,
                },
                visible,
            }
        })
        .collect()
}

/// PLAN-103 V-T8 (1105 explicit root + 1189 PNG admission):
/// Byte-identical UI058 `main.at` (keeping both `Target` and `Player`) +
/// original `atlas.png`, built and executed through AutoUI's real
/// `AcAssetModule::build_topdown` / `AcAssetGuest::open_topdown` /
/// `tick_with_graphics` path with explicit `entry_node = Some("Player")`.
/// Verifies `Player`-specific cells and 40-Tick native AC execution (zero AV
/// guest calls), cold reload, missing-asset refusal & recovery, and named
/// refusals when `entry_node` is omitted (`None`) or nonexistent.
#[test]
fn v_t8_topdown_explicit_root_player_and_refusals() {
    use ace_av::age_gfx::AgeGfxSession;
    use ace_core::source::age_h0::LegacyWidgetAlias;
    use ace_core::source::age_package::compile_age_package;
    use ace_core::source::packages::{PackageModuleInput, PACKAGES_CAPABILITY};
    use autographics_auto_driver::ac_asset::{AcAssetGuest, AcAssetModule};
    use autographics_auto_driver::authoring::gfx_host_arms::NeutralGfxHost;
    use std::cell::RefCell;
    use std::rc::Rc;

    let t0 = Instant::now();
    assert!(
        std::env::var_os("ACE_TEXT_RUNTIME_LIB").is_some(),
        "ACE_TEXT_RUNTIME_LIB must point to the prepared text runtime staticlib"
    );
    assert_eq!(
        sha256_hex(TOPDOWN_SOURCE.as_bytes()),
        TOPDOWN_SOURCE_SHA,
        "V-T8 must consume the byte-identical UI058 source"
    );
    assert_eq!(
        sha256_hex(TOPDOWN_ATLAS),
        TOPDOWN_ATLAS_SHA,
        "V-T8 must consume the byte-identical UI058 atlas"
    );

    let root = std::env::temp_dir().join(format!(
        "plan103-vt8-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let assets_dir = root.join("assets");
    let build_dir = root.join("player-out");
    let none_dir = root.join("none-out");
    let missing_root_dir = root.join("missing-root-out");
    fs::create_dir_all(&assets_dir).expect("create assets dir");
    let atlas_path = assets_dir.join("atlas.png");
    fs::write(&atlas_path, TOPDOWN_ATLAS).expect("write atlas.png");

    // Compile only the checked description (no AV guest execution) to obtain
    // the checked scene rows declared by `Player`.
    let compiled_desc = compile_age_package(
        &[PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id: "main".into(),
            source: TOPDOWN_SOURCE.into(),
            provider: None,
        }],
        "app::main",
        LegacyWidgetAlias::Reject,
        &[PACKAGES_CAPABILITY.to_string()],
    )
    .expect("checked UI058 description");
    let base_rows = topdown_checked_rows(&compiled_desc.description);
    assert_eq!(base_rows.len(), 6);

    let modules = vec![("main".to_string(), TOPDOWN_SOURCE.to_string())];

    // 1. Explicit root `Player`: builds with ac.host.table/5 and Player cells.
    let module = AcAssetModule::build_topdown(
        modules.clone(),
        "main",
        Some("Player"),
        &build_dir,
        Some("load_atlas"),
    )
    .unwrap_or_else(|e| panic!("V-T8 explicit Player build failed: {e}"));
    assert_eq!(module.table_abi(), Some("ac.host.table/5"));
    let cells = module.cell_names();
    assert_eq!(
        cells,
        vec!["last_node", "vx", "vy", "speed"],
        "must select Player cells, not Target (`hits`) or an empty module"
    );

    let mut guest = AcAssetGuest::open_topdown(Rc::clone(&module), &root, &compiled_desc.description)
        .unwrap_or_else(|e| panic!("V-T8 open_topdown failed: {e}"));
    let admitted = guest
        .admitted_image("assets/atlas.png")
        .expect("init must admit assets/atlas.png via ac.host.table/5");
    assert_eq!(admitted.sha256, TOPDOWN_ATLAS_SHA);
    assert_eq!(admitted.byte_length, 258);
    assert_eq!((admitted.width, admitted.height), (96, 32));
    assert_eq!(guest.read_i32("last_node").unwrap(), -1);
    assert_eq!(guest.read_f32("speed").unwrap(), 8.0);

    // Author hook `load_atlas` runs in native AC and returns PNG byte length 258.
    let hook_host = Rc::new(RefCell::new(NeutralGfxHost::new(base_rows.clone(), &root)));
    let mut hook_session = AgeGfxSession::new(Box::new(StagedGfx(Rc::clone(&hook_host))));
    hook_session.begin_tick();
    let atlas_len = guest
        .run_graphics_hook_i32(Some(hook_session.begin_callback().expect("callback")))
        .expect("load_atlas hook");
    assert_eq!(atlas_len, 258);
    hook_session.stop();

    // 40 real native AC machine `Life.Tick`s walking +X into `wall_a` (stop x=8.6 at tick 35).
    const DT: f32 = 1.0 / 60.0;
    let host = Rc::new(RefCell::new(NeutralGfxHost::new(base_rows.clone(), &root)));
    let mut session = AgeGfxSession::new(Box::new(StagedGfx(Rc::clone(&host))));
    let mut first_contact_tick = None;
    for tick in 1..=40u32 {
        {
            let mut h = host.borrow_mut();
            h.set_input(2, 1.0, 0.0, false);
            h.set_dt(DT);
            h.clear_tick_observations();
            h.clear_calls();
        }
        session.begin_tick();
        guest
            .tick_with_graphics(session.begin_callback().expect("tick callback"))
            .unwrap_or_else(|e| panic!("AC tick {tick} failed: {e}"));
        assert_eq!(session.credits_used(), 32, "tick {tick}: exact 32 credits");
        let h = host.borrow();
        let sweep = h.last_sweep().expect("sweep ran in machine code");
        let seg = h.last_segment().expect("segment ran in machine code");
        assert_eq!(h.publishes().len(), 1, "tick {tick}: same-Tick publish");
        assert_eq!(h.frames().len(), 1, "tick {tick}: same-Tick frame");
        let world_x = h.row(1).expect("player row").world[0];
        let last_node = guest.read_i32("last_node").unwrap();
        let vx = guest.read_f32("vx").unwrap();
        if tick == 1 {
            assert_eq!(last_node, 4, "tick 1 selects target_a (ordinal 4)");
            assert!((vx - 8.0 * DT).abs() <= 1e-5, "tick 1 vx={vx}");
            assert!((world_x - (4.0 + 8.0 * DT)).abs() <= 1e-5);
            assert!(seg.hit && seg.node == 4);
        } else if tick == 35 {
            first_contact_tick = Some(tick);
            assert!(sweep.hit && sweep.node == 2 && !sweep.start_overlap);
            assert!((sweep.t - 0.5).abs() <= 1e-3, "tick 35 t={}", sweep.t);
            assert!((world_x - 8.6).abs() <= 1e-4, "tick 35 stop={world_x}");
            assert_eq!(last_node, -1, "tick 35 at x=8.6 is past target_a, so segment misses (-1)");
        } else if tick >= 36 {
            assert!(sweep.hit && sweep.node == 2 && sweep.start_overlap && sweep.t == 0.0);
            assert!((world_x - 8.6).abs() <= 1e-4, "tick {tick} pinned={world_x}");
            assert_eq!(last_node, -2, "tick {tick}: blocked branch writes -2");
            assert!(vx.abs() <= 1e-6, "tick {tick}: zero achieved dx");
        }
    }
    session.stop();
    assert_eq!(first_contact_tick, Some(35));
    drop(guest);

    // 2. Cold reload (`AcAssetModule::load_topdown`) + V-T5 `-Y` wall_b check in AC.
    let reloaded = AcAssetModule::load_topdown(modules.clone(), "main", &build_dir)
        .unwrap_or_else(|e| panic!("V-T8 cold load_topdown failed: {e}"));
    let mut guest2 =
        AcAssetGuest::open_topdown(reloaded, &root, &compiled_desc.description).expect("reopen");
    let host2 = Rc::new(RefCell::new(NeutralGfxHost::new(base_rows.clone(), &root)));
    let mut session2 = AgeGfxSession::new(Box::new(StagedGfx(Rc::clone(&host2))));
    for tick in 1..=9u32 {
        {
            let mut h = host2.borrow_mut();
            h.set_input(2, 0.0, -1.0, false);
            h.set_dt(DT);
            h.clear_tick_observations();
        }
        session2.begin_tick();
        guest2
            .tick_with_graphics(session2.begin_callback().expect("tick2 callback"))
            .unwrap_or_else(|e| panic!("AC -Y tick {tick} failed: {e}"));
        assert_eq!(session2.credits_used(), 32);
        let h = host2.borrow();
        let sweep = h.last_sweep().expect("sweep");
        let world_y = h.row(1).expect("player").world[1];
        if tick == 8 {
            assert!(sweep.hit && sweep.node == 3 && !sweep.start_overlap);
            assert!((sweep.t - 0.5).abs() <= 1e-3);
            assert!((world_y - -1.0).abs() <= 1e-4, "AC -Y wall_b stop={world_y}");
        } else if tick == 9 {
            assert!(sweep.hit && sweep.node == 3 && sweep.start_overlap && sweep.t == 0.0);
            assert!((world_y - -1.0).abs() <= 1e-4);
        }
    }
    session2.stop();
    drop(guest2);

    // 3. Missing-asset refusal & recovery through the same AC consumer entry.
    fs::remove_file(&atlas_path).expect("remove atlas.png");
    let missing_err = match AcAssetGuest::open_topdown(
        Rc::clone(&module),
        &root,
        &compiled_desc.description,
    ) {
        Ok(_) => panic!("missing atlas.png must be refused at AC init"),
        Err(e) => e.to_string(),
    };
    assert!(
        missing_err.contains("age-gfx.image-missing"),
        "expected named missing-image refusal, got: {missing_err}"
    );
    fs::write(&atlas_path, TOPDOWN_ATLAS).expect("restore atlas.png");
    let mut recovered = AcAssetGuest::open_topdown(module, &root, &compiled_desc.description)
        .expect("reopen after restoring atlas.png");
    let host3 = Rc::new(RefCell::new(NeutralGfxHost::new(base_rows, &root)));
    let mut session3 = AgeGfxSession::new(Box::new(StagedGfx(Rc::clone(&host3))));
    host3.borrow_mut().set_input(2, 1.0, 0.0, false);
    host3.borrow_mut().set_dt(DT);
    session3.begin_tick();
    recovered
        .tick_with_graphics(session3.begin_callback().expect("recovered callback"))
        .expect("recovered tick");
    assert_eq!(recovered.read_i32("last_node").unwrap(), 4);
    session3.stop();
    drop(recovered);

    // 4. Refusal controls on the SAME AutoUI entry: omitted root (`None`) and
    //    nonexistent root (`Some("NoSuchRoot")`) must refuse by name & emit zero files.
    let err_none = match AcAssetModule::build_topdown(modules.clone(), "main", None, &none_dir, None) {
        Ok(_) => panic!("omitted root name on two-component UI058 source must be refused"),
        Err(e) => e.to_string(),
    };
    assert!(
        err_none.contains("source.age.component-shape")
            && err_none.contains("declares 2 components")
            && err_none.contains("Target")
            && err_none.contains("Player")
            && err_none.contains("name the root node"),
        "expected named ambiguity refusal, got: {err_none}"
    );
    assert!(
        !none_dir.exists() || fs::read_dir(&none_dir).unwrap().next().is_none(),
        "omitted-root refusal must emit zero artifacts"
    );

    let err_unknown = match AcAssetModule::build_topdown(
        modules,
        "main",
        Some("NoSuchRoot"),
        &missing_root_dir,
        None,
    ) {
        Ok(_) => panic!("nonexistent root name must be refused"),
        Err(e) => e.to_string(),
    };
    assert!(
        err_unknown.contains("source.age.component-shape")
            && err_unknown.contains("NoSuchRoot")
            && err_unknown.contains("Target")
            && err_unknown.contains("Player"),
        "expected named nonexistent-root refusal, got: {err_unknown}"
    );
    assert!(
        !missing_root_dir.exists() || fs::read_dir(&missing_root_dir).unwrap().next().is_none(),
        "nonexistent-root refusal must emit zero artifacts"
    );

    let _ = fs::remove_dir_all(&root);
    println!(
        "PLAN103_TIMING test=v_t8_topdown_explicit_root_player_and_refusals ms={} ticks=40 stop_x=8.6 wall_b_y=-1.0 atlas=258 abi=ac.host.table/5",
        t0.elapsed().as_millis()
    );
}
