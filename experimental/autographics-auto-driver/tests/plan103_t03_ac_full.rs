//! PLAN-103 T-03 + T-02(AC): Complete Topdown 2D native AC acceptance suite
//! covering every AC cell of PLAN-058 (`V-S01..V-S08`) and PLAN-103
//! (`V-T1`, `V-T3(AC)`, `V-T4(AC)`, `V-T5(AC)`), with zero AutoVM execution.
//!
//! Test discipline (2026-11-14):
//! - Explicit pre-test build stage (`#[ignore] p103_prepare_ac_modules`) compiles
//!   the AC Topdown modules into `PLAN103_AC_PREBUILT` (default
//!   `D:/autostack/plan-artifacts/plan-103/ac-prebuilt`) using the pinned
//!   `ACE_TEXT_RUNTIME_LIB` built from `auto-lang 534855a917`.
//! - All daily `#[test]` cases load ONLY prebuilt modules via
//!   `AcAssetModule::load_topdown` (zero `rustc`, zero `cargo`, zero VM fallback)
//!   and complete well under 10s each.

#![cfg(windows)]

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use ace_av::age_gfx::{AgeGfxCall, AgeGfxFault, AgeGfxHost, AgeGfxReturn};
use ace_av_core::contract::Value;
use ace_core::source::age_h0::LegacyWidgetAlias;
use ace_core::source::age_package::{
    checked_scene_instances, compile_age_package, AgePackageDescription, AgeRowLayer,
    AgeSceneValue, CheckedSceneInstance,
};
use ace_core::source::age_resources::{
    gfx_by_symbol, gfx_credit_cost, CAP_AGE2D_INPUT, CAP_AGE2D_QUERY, CAP_AGE2D_SCENE,
    CAP_AGE2D_SPRITE, GFX_CALLBACK_CREDIT_BUDGET, INSTANCE_DISPATCH_SYMBOL,
};
use ace_core::source::packages::{PackageModuleInput, PACKAGES_CAPABILITY};
use ace_native::acmod_host;
use agp::assets::decode_png_bytes;
use agp::core::scene::Color;
use agp::host::surface_runtime::{Game2dContent, SurfaceContent, SurfaceRuntime};
use agp::renderer::sprite::SpriteCmd;
use agp::renderer::GpuDevice;
use autographics_auto_driver::ac_asset::{AcAssetGuest, AcAssetModule};
use autographics_auto_driver::authoring::document::Layer;
use autographics_auto_driver::authoring::gfx_host_arms::{
    HostRow, NeutralGfxHost, QueryTokenBook,
};
use autographics_auto_driver::authoring::play;
use sha2::{Digest, Sha256};

const VERBATIM_UI058_MAIN_AT: &str = include_str!("../fixtures/plan058/topdown-node/main.at");
const VERBATIM_UI058_SHA256: &str =
    "d39b786ee9850114029e7d0f6938dd5d3bc4f11857968d7c6f8d5ee4dfe357e6";
const VERBATIM_ATLAS_PNG: &[u8] = include_bytes!(
    "../../autographics-node2d-pilot/fixtures/sprites2d/assets/95a08525ebe48c2423f04ecb8105965109c5a1c6b55fb6d15c154f3338a5bbb1.png"
);
const EXPECTED_ATLAS_SHA256: &str =
    "95a08525ebe48c2423f04ecb8105965109c5a1c6b55fb6d15c154f3338a5bbb1";
const EXPECTED_ATLAS_LEN: i32 = 258;
const EXPECTED_ATLAS_W: i32 = 96;
const EXPECTED_ATLAS_H: i32 = 32;
const DT: f32 = 1.0 / 60.0;
const SPEED: f32 = 8.0;

/// Static over-32 source (33 callsite credits) rejected at AC lowering (`lower.age-gfx-credits`).
const STATIC_OVER32_MAIN_AT: &str = r#"let atlas = image2d.png("assets/atlas.png")
let frame0 = frame2d.at(atlas, 0, 0, 32, 32)

node Player {
    model {
        last_node i32 = -1
    }
    on Life.Tick {
        let ix f32 = input.x()
        let a Sweep2D = query2d.sweep(1, true, ix, 0.0)
        let b Sweep2D = query2d.sweep(1, true, ix, 0.0)
        last_node = a.node + b.node
    }
    view-2d {
        shape2d ground {
            kind: quad
            position: (8.0, 0.0)
            size: (12.0, 8.0)
            visible: true
            layer: render-only
        }
        shape2d player {
            kind: quad
            position: (4.0, 0.0)
            size: (0.8, 1.0)
            image: atlas
            frame: frame0
        }
        shape2d wall_a {
            kind: quad
            position: (10.0, 0.0)
            size: (2.0, 6.0)
        }
    }
}
"#;

/// Verbatim Topdown touch routing source (aligned with PLAN-1193 W-TOUCH / IF-TOPDOWN-TOUCH-ROUTE).
const TOPDOWN_TOUCH_MAIN_AT: &str = r#"let atlas = image2d.png("assets/atlas.png")
let frame0 = frame2d.at(atlas, 0, 0, 32, 32)

pub fn load_atlas() i32 {
    let img Image2D = image2d.png("assets/atlas.png")
    return img.byte_length
}

node Target {
    model {
        hits int = 0
    }
    msg {
        Touch
    }
    on {
        .Touch -> {
            .hits += 1
        }
    }
    view-2d {
        shape2d body {
            kind: quad
            size: (1.0, 1.0)
            visible: true
        }
    }
}

node Player {
    model {
        last_node i32 = -1
        vx f32 = 0.0
        vy f32 = 0.0
        speed f32 = 8.0
        dispatched i32 = 0
    }
    msg {
        RouteTouch
        DirectTouch
        BadNonInstance
        BadOob
        BadMsg
        StickyProbe
    }
    on RouteTouch {
        if last_node >= 0 {
            let sent i32 = instance.dispatch(last_node, "Touch")
            dispatched = dispatched + sent
        }
    }
    on DirectTouch {
        let px f32 = row.world(1, 0)
        let py f32 = row.world(1, 1)
        let s Cast2D = query2d.segment(1, true, px, py, px, py + 6.0)
        last_node = s.node
        if s.node >= 0 {
            let sent i32 = instance.dispatch(s.node, "Touch")
            dispatched = dispatched + sent
        }
    }
    on BadNonInstance {
        let sent i32 = instance.dispatch(0, "Touch")
        dispatched = dispatched + sent
    }
    on BadOob {
        let sent i32 = instance.dispatch(99, "Touch")
        dispatched = dispatched + sent
    }
    on BadMsg {
        let sent i32 = instance.dispatch(4, "NoSuchMsg")
        dispatched = dispatched + sent
    }
    on StickyProbe {
        let px f32 = row.world(1, 0)
        let sent i32 = instance.dispatch(4, "Touch")
        vx = px
        dispatched = dispatched + sent
    }
    on Life.Tick {
        let ix f32 = input.x()
        let iy f32 = input.y()
        vx = ix
        vy = iy
        if ix != 0.0 {
            if iy != 0.0 {
                vx = ix * 0.70710677
                vy = iy * 0.70710677
            }
        }
        let dt f32 = tick.dt()
        let dx f32 = vx * speed * dt
        let dy f32 = vy * speed * dt
        let px f32 = row.world(1, 0)
        let py f32 = row.world(1, 1)
        let q Sweep2D = query2d.sweep(1, true, dx, dy)
        let nx f32 = px + dx * q.t
        let ny f32 = py + dy * q.t
        let placed i32 = row.place(1, nx, ny)
        let s Cast2D = query2d.segment(1, true, nx, ny, nx, ny + 6.0)
        let token i32 = render2d.spawn("player", nx, ny)
        let framed i32 = render2d.frame(token, "assets/atlas.png", 0, 0)
        vx = nx - px
        vy = ny - py
        if ix != 0.0 {
            if nx == px {
                last_node = -2
            } else {
                last_node = s.node
            }
        } else {
            last_node = s.node
        }
    }
    view-2d {
        shape2d ground {
            kind: quad
            position: (8.0, 0.0)
            size: (12.0, 8.0)
            visible: true
            layer: render-only
        }
        shape2d player {
            kind: quad
            position: (4.0, 0.0)
            size: (0.8, 1.0)
            image: atlas
            frame: frame0
        }
        shape2d wall_a {
            kind: quad
            position: (10.0, 0.0)
            size: (2.0, 6.0)
        }
        shape2d wall_b {
            kind: quad
            position: (4.0, -2.5)
            size: (2.0, 2.0)
        }
        Target target_a {
            position: (4.0, 2.0)
            size: (1.0, 1.0)
        }
        Target target_b {
            position: (4.0, 3.25)
            size: (1.0, 1.0)
        }
    }
}
"#;

/// Negative control: `on RouteTouch` omits `instance.dispatch` (stays on table/5).
const TOPDOWN_TOUCH_DISABLED_AT: &str = r#"let atlas = image2d.png("assets/atlas.png")
let frame0 = frame2d.at(atlas, 0, 0, 32, 32)

node Target {
    model {
        hits int = 0
    }
    msg {
        Touch
    }
    on {
        .Touch -> {
            .hits += 1
        }
    }
    view-2d {
        shape2d body {
            kind: quad
            size: (1.0, 1.0)
            visible: true
        }
    }
}

node Player {
    model {
        last_node i32 = -1
        vx f32 = 0.0
        vy f32 = 0.0
        speed f32 = 8.0
        dispatched i32 = 0
    }
    msg {
        RouteTouch
    }
    on RouteTouch {
        dispatched = dispatched + 0
    }
    on Life.Tick {
        let ix f32 = input.x()
        let iy f32 = input.y()
        vx = ix
        vy = iy
        let dt f32 = tick.dt()
        let dx f32 = vx * speed * dt
        let dy f32 = vy * speed * dt
        let px f32 = row.world(1, 0)
        let py f32 = row.world(1, 1)
        let q Sweep2D = query2d.sweep(1, true, dx, dy)
        let nx f32 = px + dx * q.t
        let ny f32 = py + dy * q.t
        let placed i32 = row.place(1, nx, ny)
        let s Cast2D = query2d.segment(1, true, nx, ny, nx, ny + 6.0)
        let token i32 = render2d.spawn("player", nx, ny)
        let framed i32 = render2d.frame(token, "assets/atlas.png", 0, 0)
        vx = nx - px
        vy = ny - py
        last_node = s.node
    }
    view-2d {
        shape2d ground {
            kind: quad
            position: (8.0, 0.0)
            size: (12.0, 8.0)
            visible: true
            layer: render-only
        }
        shape2d player {
            kind: quad
            position: (4.0, 0.0)
            size: (0.8, 1.0)
            image: atlas
            frame: frame0
        }
        shape2d wall_a {
            kind: quad
            position: (10.0, 0.0)
            size: (2.0, 6.0)
        }
        shape2d wall_b {
            kind: quad
            position: (4.0, -2.5)
            size: (2.0, 2.0)
        }
        Target target_a {
            position: (4.0, 2.0)
            size: (1.0, 1.0)
        }
        Target target_b {
            position: (4.0, 3.25)
            size: (1.0, 1.0)
        }
    }
}
"#;

fn source_changed_ui058() -> String {
    VERBATIM_UI058_MAIN_AT.replacen("speed f32 = 8.0", "speed f32 = 10.0", 1)
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    format!("{:x}", h.finalize())
}

fn prebuilt_dir_path() -> PathBuf {
    std::env::var_os("PLAN103_AC_PREBUILT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("D:/autostack/plan-artifacts/plan-103/ac-prebuilt"))
}

fn prebuilt_root() -> PathBuf {
    let dir = prebuilt_dir_path();
    assert!(
        dir.join("ac-ui058-player/main.acmod.dll").is_file(),
        "PLAN-103 AC prebuilt modules not found at {}. Run `cargo test --test plan103_t03_ac_full p103_prepare_ac_modules -- --ignored --nocapture` first.",
        dir.display()
    );
    dir
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        static SEQ: AtomicUsize = AtomicUsize::new(0);
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "plan103-t03-ac-{tag}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn stage_assets(root: &Path, atlas_bytes: Option<&[u8]>) {
    let assets_dir = root.join("assets");
    fs::create_dir_all(&assets_dir).expect("create assets dir");
    if let Some(bytes) = atlas_bytes {
        fs::write(assets_dir.join("atlas.png"), bytes).expect("write atlas.png");
    }
}

fn topdown_caps() -> Vec<String> {
    vec![
        PACKAGES_CAPABILITY.into(),
        "ac.runtime.text.v1".into(),
        CAP_AGE2D_QUERY.into(),
        CAP_AGE2D_INPUT.into(),
        CAP_AGE2D_SCENE.into(),
        CAP_AGE2D_SPRITE.into(),
    ]
}

fn compile_description(source: &str) -> AgePackageDescription {
    let units = vec![PackageModuleInput {
        package: "app".into(),
        version: "1.0.0".into(),
        id: "main".into(),
        source: source.into(),
        provider: None,
    }];
    compile_age_package(&units, "app::main", LegacyWidgetAlias::Reject, &topdown_caps())
        .unwrap_or_else(|d| panic!("compile_age_package failed: {d:?}"))
        .description
}

fn rows_from_description(description: &AgePackageDescription) -> Vec<HostRow> {
    let player = description
        .components
        .iter()
        .find(|c| c.name == "Player")
        .expect("Player component");
    player
        .scene
        .iter()
        .enumerate()
        .map(|(ordinal, row)| {
            let floats = |key: &str| -> Option<Vec<f32>> {
                row.cpu.iter().find(|(k, _)| k == key).and_then(|(_, v)| {
                    if let AgeSceneValue::Floats(f) = v {
                        Some(f.clone())
                    } else {
                        None
                    }
                })
            };
            let position = floats("position").unwrap_or_else(|| panic!("row {ordinal} position"));
            let size = floats("size").unwrap_or_else(|| panic!("row {ordinal} size"));
            let visible = row
                .cpu
                .iter()
                .find(|(k, _)| k == "visible")
                .map(|(_, v)| matches!(v, AgeSceneValue::Bool(true)))
                .unwrap_or(true);
            HostRow {
                ordinal,
                world: [position[0], position[1]],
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

/// Callback-scoped metering + epoch/generation host wrapper for native AC.
/// Mirrors `AgeGfxSession`'s credit accounting, sticky budget refusal, and
/// `AgeGfxCall` epoch/generation facts so `NeutralGfxHost::dispatch_with_ctx`
/// records and enforces the exact PLAN-058 fault-13 / fault-33 / 32-credit rules.
struct MeteredAcState {
    neutral: NeutralGfxHost,
    tick: u64,
    callback: u64,
    query_epoch: u32,
    credits_used: u32,
    budget_tripped: bool,
    dispatch_count: u32,
}

impl MeteredAcState {
    fn new(rows: Vec<HostRow>, asset_root: &Path) -> Self {
        let mut neutral = NeutralGfxHost::new(rows, asset_root);
        neutral.set_dt(DT);
        Self {
            neutral,
            tick: 0,
            callback: 0,
            query_epoch: 0,
            credits_used: 0,
            budget_tripped: false,
            dispatch_count: 0,
        }
    }

    fn begin_tick(&mut self) {
        self.tick += 1;
        self.begin_callback();
    }

    fn begin_callback(&mut self) {
        self.callback += 1;
        self.query_epoch = 0;
        self.credits_used = 0;
        self.budget_tripped = false;
        self.neutral.clear_tick_observations();
    }
}

struct MeteredAcHost {
    state: Rc<RefCell<MeteredAcState>>,
}

impl AgeGfxHost for MeteredAcHost {
    fn dispatch(&mut self, symbol: &str, args: &[Value]) -> Result<AgeGfxReturn, AgeGfxFault> {
        let mut st = self.state.borrow_mut();
        st.dispatch_count += 1;
        if st.budget_tripped {
            return Err(AgeGfxFault::new(
                "credits",
                format!(
                    "callback credit budget already exceeded ({} > {})",
                    st.credits_used, GFX_CALLBACK_CREDIT_BUDGET
                ),
            ));
        }
        let cost = gfx_by_symbol(symbol)
            .map(|spec| gfx_credit_cost(spec.callee))
            .ok_or_else(|| {
                AgeGfxFault::new("unknown-op", format!("unregistered gfx symbol `{symbol}`"))
            })?;
        let next = st.credits_used.saturating_add(cost);
        if next > GFX_CALLBACK_CREDIT_BUDGET {
            st.budget_tripped = true;
            return Err(AgeGfxFault::new(
                "credits",
                format!(
                    "`{symbol}` costs {cost} credit(s), pushing callback to {next} > {GFX_CALLBACK_CREDIT_BUDGET}"
                ),
            ));
        }
        st.credits_used = next;
        if matches!(symbol, "age.query2d.sweep.v1" | "age.query2d.segment.v1") {
            st.query_epoch += 1;
        }
        let call = AgeGfxCall {
            tick: st.tick,
            callback: st.callback,
            query_epoch: st.query_epoch,
            credits_used: st.credits_used,
            symbol,
        };
        st.neutral.dispatch_with_ctx(symbol, args, &call)
    }
}

fn copy_bundle_files(src_dir: &Path, dst_dir: &Path, entry: &str) {
    fs::create_dir_all(dst_dir).expect("create cold bundle dir");
    for suffix in ["acmod.dll", "acmod.json", "ac-assets.json"] {
        let name = format!("{entry}.{suffix}");
        fs::copy(src_dir.join(&name), dst_dir.join(&name))
            .unwrap_or_else(|e| panic!("copy {name}: {e}"));
    }
}

// ============================================================================
// Explicit pre-test build stage (compile all PLAN-103 AC modules once)
// ============================================================================

#[test]
#[ignore = "explicit pre-test build stage: compile PLAN-103 Topdown AC modules into PLAN103_AC_PREBUILT"]
fn p103_prepare_ac_modules() {
    let t0 = Instant::now();
    let dir = prebuilt_dir_path();
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create PLAN103_AC_PREBUILT dir");

    assert_eq!(sha256_hex(VERBATIM_UI058_MAIN_AT.as_bytes()), VERBATIM_UI058_SHA256);
    assert_eq!(sha256_hex(VERBATIM_ATLAS_PNG), EXPECTED_ATLAS_SHA256);

    let assets = TempDir::new("prep-assets");
    stage_assets(assets.path(), Some(VERBATIM_ATLAS_PNG));

    let ui058_desc = compile_description(VERBATIM_UI058_MAIN_AT);
    let ui058_sources = vec![("main".to_string(), VERBATIM_UI058_MAIN_AT.to_string())];

    let build_and_freeze = |name: &str,
                            sources: Vec<(String, String)>,
                            root: &str,
                            hook: Option<&str>,
                            desc: &AgePackageDescription|
     -> (String, String) {
        let out = dir.join(name);
        let module = AcAssetModule::build_topdown(sources, "main", Some(root), &out, hook)
            .unwrap_or_else(|e| panic!("build {name} failed: {e}"));
        let receipt_text =
            fs::read_to_string(out.join("main.acmod.json")).expect("read receipt json");
        let receipt: serde_json::Value =
            serde_json::from_str(&receipt_text).expect("parse receipt json");
        let module_sha = receipt["module"]["sha256"]
            .as_str()
            .expect("module.sha256")
            .to_string();
        let abi = module.table_abi().unwrap_or("").to_string();
        let _guest = AcAssetGuest::open_topdown(module, assets.path(), desc)
            .unwrap_or_else(|e| panic!("freeze asset manifest for {name} failed: {e}"));
        (module_sha, abi)
    };

    let mut manifest = BTreeMap::<String, serde_json::Value>::new();

    for (name, hook) in [
        ("ac-ui058-player", Some("load_atlas")),
        ("ac-ui058-load-missing", Some("load_missing")),
        ("ac-ui058-frame-after-despawn", Some("frame_after_despawn")),
        ("ac-ui058-sweep-only", Some("sweep_only")),
        ("ac-ui058-peek", Some("peek")),
    ] {
        let (sha, abi) =
            build_and_freeze(name, ui058_sources.clone(), "Player", hook, &ui058_desc);
        manifest.insert(
            name.into(),
            serde_json::json!({"module_sha256": sha, "table_abi": abi, "hook": hook}),
        );
    }

    // Verify static AC lowering refuses >32 callsite credits (`lower.age-gfx-credits`).
    let static_err = AcAssetModule::build_topdown(
        vec![("main".to_string(), STATIC_OVER32_MAIN_AT.to_string())],
        "main",
        Some("Player"),
        &dir.join("ac-ui058-static-over32-rejected"),
        None,
    )
    .err()
    .expect("static >32 credits must be rejected by AC lowering");
    assert!(
        static_err.detail.contains("lower.age-gfx-credits"),
        "expected lower.age-gfx-credits, got {static_err:?}"
    );

    let v2_source = source_changed_ui058();
    let v2_desc = compile_description(&v2_source);
    let (sha, abi) = build_and_freeze(
        "ac-ui058-v2",
        vec![("main".to_string(), v2_source)],
        "Player",
        Some("load_atlas"),
        &v2_desc,
    );
    manifest.insert(
        "ac-ui058-v2".into(),
        serde_json::json!({"module_sha256": sha, "table_abi": abi}),
    );

    let touch_desc = compile_description(TOPDOWN_TOUCH_MAIN_AT);
    let touch_sources = vec![("main".to_string(), TOPDOWN_TOUCH_MAIN_AT.to_string())];
    for (name, root, hook) in [
        ("ac-touch-player", "Player", Some("load_atlas")),
        ("ac-touch-target", "Target", None),
    ] {
        let (sha, abi) = build_and_freeze(name, touch_sources.clone(), root, hook, &touch_desc);
        manifest.insert(
            name.into(),
            serde_json::json!({"module_sha256": sha, "table_abi": abi, "root": root}),
        );
    }

    let disabled_desc = compile_description(TOPDOWN_TOUCH_DISABLED_AT);
    let (sha, abi) = build_and_freeze(
        "ac-touch-disabled",
        vec![("main".to_string(), TOPDOWN_TOUCH_DISABLED_AT.to_string())],
        "Player",
        None,
        &disabled_desc,
    );
    manifest.insert(
        "ac-touch-disabled".into(),
        serde_json::json!({"module_sha256": sha, "table_abi": abi}),
    );

    let summary = serde_json::json!({
        "verbatim_main_at_sha256": VERBATIM_UI058_SHA256,
        "verbatim_atlas_sha256": EXPECTED_ATLAS_SHA256,
        "runtime_lib": std::env::var("ACE_TEXT_RUNTIME_LIB").unwrap_or_default(),
        "modules": manifest,
    });
    fs::write(
        dir.join("manifest.json"),
        serde_json::to_vec_pretty(&summary).expect("serialize manifest"),
    )
    .expect("write manifest.json");

    println!(
        "PLAN103_PREPARE_AC dir={} ms={}",
        dir.display(),
        t0.elapsed().as_millis()
    );
}

// ============================================================================
// 1. V-T1 + V-S01 + V-S06 + V-S08: Verbatim UI058 AC continuous 40 ticks +
//    real wgpu GPU frames + atlas identity + render-only + fake-machine counterexample
// ============================================================================

#[test]
fn v_t1_s01_s06_ac_verbatim_ui058_continuous_gpu_and_counterexample() {
    let t0 = Instant::now();
    assert_eq!(sha256_hex(VERBATIM_UI058_MAIN_AT.as_bytes()), VERBATIM_UI058_SHA256);
    assert_eq!(sha256_hex(VERBATIM_ATLAS_PNG), EXPECTED_ATLAS_SHA256);

    let prebuilt = prebuilt_root();
    let assets = TempDir::new("vt1-assets");
    stage_assets(assets.path(), Some(VERBATIM_ATLAS_PNG));

    let desc = compile_description(VERBATIM_UI058_MAIN_AT);
    let rows = rows_from_description(&desc);
    assert_eq!(rows.len(), 6, "ground, player, wall_a, wall_b, target_a, target_b");
    assert_eq!(rows[0].layer, Layer::RenderOnly, "ground is render-only (V-S01)");

    let module = AcAssetModule::load_topdown(
        vec![("main".into(), VERBATIM_UI058_MAIN_AT.into())],
        "main",
        &prebuilt.join("ac-ui058-player"),
    )
    .expect("load prebuilt ac-ui058-player");
    assert_eq!(module.table_abi(), Some(acmod_host::IMAGE_TABLE_ABI_NAME));

    let mut guest = AcAssetGuest::open_topdown(module, assets.path(), &desc)
        .expect("open prebuilt AC Player guest");
    let admitted = guest
        .admitted_image("assets/atlas.png")
        .expect("admitted atlas.png");
    assert_eq!(admitted.sha256, EXPECTED_ATLAS_SHA256);
    assert_eq!(admitted.byte_length, EXPECTED_ATLAS_LEN);
    assert_eq!((admitted.width, admitted.height), (EXPECTED_ATLAS_W, EXPECTED_ATLAS_H));

    // V-S08: author-call `load_atlas` returns 258 on native AC (zero VM).
    let hook_len = guest
        .run_graphics_hook_i32(None)
        .expect("AC load_atlas hook");
    assert_eq!(hook_len, EXPECTED_ATLAS_LEN);

    // Real wgpu offscreen GPU surface (zero AutoVM).
    let gpu = GpuDevice::new().expect("real wgpu GpuDevice");
    let image_data = decode_png_bytes(VERBATIM_ATLAS_PNG, &admitted.sha256)
        .expect("decode admitted verbatim atlas.png");
    let mut g2d = Game2dContent::simple(&gpu, Color::rgb(0.05, 0.08, 0.12));
    g2d.sprite_store
        .get_or_upload(&gpu, &admitted.sha256, &image_data)
        .expect("upload atlas sprite texture");
    assert_eq!(g2d.sprite_store.created, 1);

    let mut runtime = SurfaceRuntime::new(gpu).expect("SurfaceRuntime");
    let surface = runtime
        .add_surface([256.0, 128.0], SurfaceContent::Game2d(Box::new(g2d)))
        .expect("add Game2d surface");
    runtime.add_view(surface, true).expect("add view");

    let state = Rc::new(RefCell::new(MeteredAcState::new(rows.clone(), assets.path())));
    let mut oracle_x = 4.0f32;
    let wall_stop_x = 8.6f32; // wall_a left = 9.0, player half = 0.4
    let step_dx = SPEED * DT;

    let mut gpu_samples: BTreeMap<u32, ([f32; 2], [u8; 4], [u8; 4])> = BTreeMap::new();
    let mut observed_trajectory: Vec<(u32, f32, i32, u32)> = Vec::new();

    for tick in 1u32..=40 {
        {
            let mut st = state.borrow_mut();
            st.begin_tick();
            st.neutral.set_input(0, 1.0, 0.0, false);
        }
        guest
            .tick_with_graphics(Box::new(MeteredAcHost {
                state: Rc::clone(&state),
            }))
            .unwrap_or_else(|e| panic!("AC UI058 tick {tick} failed: {e}"));

        // Independent analytical oracle for +X sweep against wall_a and +Y segment against target_a.
        let next_oracle_x = (oracle_x + step_dx).min(wall_stop_x);
        let blocked = (next_oracle_x - oracle_x).abs() < 1e-6;
        oracle_x = next_oracle_x;
        let expected_last_node = if blocked {
            -2
        } else if oracle_x <= 4.5 {
            4 // target_a at x=4.0, half_x=0.5
        } else {
            -1
        };

        let (pub_pos, credits, leaf, image_path) = {
            let st = state.borrow();
            assert_eq!(st.credits_used, 32, "tick {tick}: exact 32 credits");
            assert_eq!(st.neutral.publishes().len(), 1, "tick {tick}: 1 spawn");
            assert_eq!(st.neutral.frames().len(), 1, "tick {tick}: 1 frame");
            let p = &st.neutral.publishes()[0];
            let f = &st.neutral.frames()[0];
            assert_eq!(f.token, p.token);
            assert_eq!((f.ordinal, f.flip), (0, 0));
            ([p.x, p.y], st.credits_used, p.leaf.clone(), f.image.clone())
        };
        assert_eq!(leaf, "player");
        assert_eq!(image_path, "assets/atlas.png");
        assert!(
            (pub_pos[0] - oracle_x).abs() < 1e-3 && pub_pos[1].abs() < 1e-5,
            "tick {tick}: AC pos {pub_pos:?} != oracle ({oracle_x}, 0.0)"
        );
        let last_node = guest.read_i32("last_node").expect("read last_node");
        assert_eq!(
            last_node, expected_last_node,
            "tick {tick} (x={oracle_x}): last_node mismatch"
        );
        observed_trajectory.push((tick, pub_pos[0], last_node, credits));

        // Continuous real GPU frames on key checkpoints (Tick 1, 18, 35, 36).
        if matches!(tick, 1 | 18 | 35 | 36) {
            let sx = pub_pos[0] * 20.0;
            let sy = 64.0 - pub_pos[1] * 20.0;
            let tex_key = admitted.sha256.clone();
            runtime
                .with_game2d_mut(surface, |g| {
                    g.sprites = vec![SpriteCmd {
                        center: [sx, sy],
                        size: [32.0, 32.0],
                        uv: [0.0, 0.0, 32.0 / 96.0, 1.0],
                        color: [1.0, 1.0, 1.0, 1.0],
                        texture: tex_key,
                    }];
                })
                .expect("update GPU sprites");
            runtime.frame(None, &Default::default()).expect("GPU frame");
            let at_sprite = runtime
                .probe_pixel(surface, [sx, sy])
                .expect("probe at sprite");
            let at_clear = runtime
                .probe_pixel(surface, [8.0, 8.0])
                .expect("probe at clear");
            gpu_samples.insert(tick, (pub_pos, at_sprite, at_clear));
        }
    }

    // Verify GPU sprite painted at every checkpoint, moved between T1 -> T18 -> T35,
    // and held steady between T35 and T36.
    let (p1, c1, bg1) = gpu_samples[&1];
    let (p18, c18, bg18) = gpu_samples[&18];
    let (p35, c35, bg35) = gpu_samples[&35];
    let (p36, c36, _) = gpu_samples[&36];
    assert_ne!(c1, bg1, "Tick 1 sprite pixel differs from clear background");
    assert_ne!(c18, bg18, "Tick 18 sprite pixel differs from clear background");
    assert_ne!(c35, bg35, "Tick 35 sprite pixel differs from clear background");
    assert_eq!(c1, c18);
    assert_eq!(c1, c35);
    assert_eq!(c35, c36);
    assert!(p18[0] > p1[0] + 2.0 && p35[0] > p18[0] + 2.0);
    assert!((p35[0] - 8.6).abs() < 1e-3 && (p36[0] - 8.6).abs() < 1e-3);

    // Anti-cheating fake-machine counterexample (V-T1):
    // Remove wall_a collision (mark RenderOnly) so a fake/broken host lets the player
    // tunnel past x=8.6; verify our oracle verifier catches and rejects it!
    let mut fake_rows = rows;
    fake_rows[2].layer = Layer::RenderOnly; // wall_a silently disabled
    let fake_state = Rc::new(RefCell::new(MeteredAcState::new(fake_rows, assets.path())));
    let fake_module = AcAssetModule::load_topdown(
        vec![("main".into(), VERBATIM_UI058_MAIN_AT.into())],
        "main",
        &prebuilt.join("ac-ui058-player"),
    )
    .expect("load for fake-machine counterexample");
    let mut fake_guest = AcAssetGuest::open_topdown(fake_module, assets.path(), &desc)
        .expect("open for fake-machine counterexample");
    let mut counterexample_mismatch = None;
    for tick in 1u32..=36 {
        {
            let mut st = fake_state.borrow_mut();
            st.begin_tick();
            st.neutral.set_input(0, 1.0, 0.0, false);
        }
        fake_guest
            .tick_with_graphics(Box::new(MeteredAcHost {
                state: Rc::clone(&fake_state),
            }))
            .expect("fake tick runs");
        let fake_x = fake_state.borrow().neutral.publishes()[0].x;
        let expected_x = observed_trajectory[(tick - 1) as usize].1;
        if (fake_x - expected_x).abs() > 1e-3 {
            counterexample_mismatch = Some((tick, fake_x, expected_x));
            break;
        }
    }
    let (ce_tick, ce_fake_x, ce_exp_x) =
        counterexample_mismatch.expect("fake-machine counterexample must be caught by oracle");
    assert_eq!(ce_tick, 35, "wall_a tunneling caught immediately at Tick 35");
    assert!(
        ce_fake_x > ce_exp_x + 0.05,
        "fake host tunneled to {ce_fake_x} past wall stop {ce_exp_x}"
    );

    println!(
        "PLAN103_AC_TIMING test=v_t1_s01_s06_ac_verbatim_ui058_continuous_gpu_and_counterexample ticks=40 ce_tick={ce_tick} ce_fake_x={ce_fake_x:.4} ms={}",
        t0.elapsed().as_millis()
    );
}

// ============================================================================
// 2. V-T5 + V-S02: Real OS input pipeline (4-way, 8-way diagonal, reverse,
//    simultaneous opposite, repeat suppression, focus/pause clear) + AC -Y/-X sweep
// ============================================================================

#[test]
fn v_t5_s02_ac_os_input_8way_reverse_opposite_pause_and_neg_axis() {
    let t0 = Instant::now();
    let prebuilt = prebuilt_root();
    let assets = TempDir::new("vt5-assets");
    stage_assets(assets.path(), Some(VERBATIM_ATLAS_PNG));

    let desc = compile_description(VERBATIM_UI058_MAIN_AT);
    let rows = rows_from_description(&desc);
    let module = AcAssetModule::load_topdown(
        vec![("main".into(), VERBATIM_UI058_MAIN_AT.into())],
        "main",
        &prebuilt.join("ac-ui058-player"),
    )
    .expect("load prebuilt ac-ui058-player");
    let mut guest = AcAssetGuest::open_topdown(module, assets.path(), &desc)
        .expect("open AC Player guest");
    let state = Rc::new(RefCell::new(MeteredAcState::new(rows, assets.path())));

    let run_sampled = |guest: &mut AcAssetGuest,
                       state: &Rc<RefCell<MeteredAcState>>,
                       action: play::Action|
     -> ([f32; 2], i32) {
        {
            let mut st = state.borrow_mut();
            st.begin_tick();
            st.neutral
                .set_input(action.space, action.x as f32, action.y as f32, false);
        }
        guest
            .tick_with_graphics(Box::new(MeteredAcHost {
                state: Rc::clone(state),
            }))
            .expect("AC tick");
        let st = state.borrow();
        assert_eq!(st.credits_used, 32, "exact 32 credits");
        let pos = st.neutral.row(1).expect("player row").world;
        let ln = guest.read_i32("last_node").expect("last_node");
        (pos, ln)
    };

    // Real OS/window input sampler (focus gating, OS repeat suppression, pause clear).
    let mut input = play::Input::default();
    input.focus(2);

    // 1) +X right
    input.key(play::Key::Right, true, false);
    let act = input.sample();
    assert_eq!((act.x, act.y), (1, 0));
    let (p, _) = run_sampled(&mut guest, &state, act);
    assert!((p[0] - (4.0 + SPEED * DT)).abs() < 1e-4 && p[1].abs() < 1e-5, "{p:?}");

    // 2) 8-way diagonal (+X, +Y) normalized
    input.key(play::Key::Up, true, false);
    let act = input.sample();
    assert_eq!((act.x, act.y), (1, 1));
    let prev = p;
    let (p, _) = run_sampled(&mut guest, &state, act);
    let dist = ((p[0] - prev[0]).powi(2) + (p[1] - prev[1]).powi(2)).sqrt();
    assert!((dist - SPEED * DT).abs() < 1e-4, "diagonal speed normalized: {dist}");

    // 3) Simultaneous opposite keys (+X + -X cancel; +Y remains)
    input.key(play::Key::Left, true, false);
    let act = input.sample();
    assert_eq!((act.x, act.y), (0, 1));
    let prev = p;
    let (p, _) = run_sampled(&mut guest, &state, act);
    assert!((p[0] - prev[0]).abs() < 1e-5 && (p[1] - (prev[1] + SPEED * DT)).abs() < 1e-4);

    // 4) Release all -> zero input -> stays put (still 32 credits)
    input.key(play::Key::Up, false, false);
    input.key(play::Key::Left, false, false);
    input.key(play::Key::Right, false, false);
    let act = input.sample();
    assert_eq!((act.x, act.y), (0, 0));
    let prev = p;
    let (p, _) = run_sampled(&mut guest, &state, act);
    assert_eq!(p, prev);

    // 5) OS repeat suppression: repeat=true never injects phantom motion
    input.key(play::Key::Left, true, true);
    assert_eq!((input.sample().x, input.sample().y), (0, 0));

    // 6) Reverse (-X): V-T5 negative-X free motion
    input.key(play::Key::Left, true, false);
    let act = input.sample();
    assert_eq!((act.x, act.y), (-1, 0));
    let prev = p;
    let (p, _) = run_sampled(&mut guest, &state, act);
    assert!(
        (p[0] - (prev[0] - SPEED * DT)).abs() < 1e-4 && (p[1] - prev[1]).abs() < 1e-5,
        "-X motion: prev={prev:?} p={p:?}"
    );

    // 7) Focus loss / pause clearing drops held keys immediately
    input.clear();
    let act = input.sample();
    assert_eq!((act.x, act.y), (0, 0));
    let prev = p;
    let (p, _) = run_sampled(&mut guest, &state, act);
    assert_eq!(p, prev);

    // 8) V-T5 negative-Y sweep to wall_b (center y=-2.5, size 2x2 => top y=-1.5;
    //    player half_y=0.5 => exact stop at y=-1.0, normal_y=+1.0).
    //    Move back near x=4.0 first (we are at ~4.094, well within wall_b x=[3.0, 5.0]).
    assert!(p[0] > 3.5 && p[0] < 4.5, "aligned above wall_b: x={}", p[0]);
    input.key(play::Key::Down, true, false);
    let mut final_y = p[1];
    let mut stopped_at_tick = None;
    let mut first_contact_sweep = None;
    for tick in 1..=20 {
        let act = input.sample();
        assert_eq!((act.x, act.y), (0, -1));
        let (pos, _ln) = run_sampled(&mut guest, &state, act);
        if (pos[1] - (-1.0)).abs() < 1e-3 && stopped_at_tick.is_none() {
            stopped_at_tick = Some(tick);
            first_contact_sweep = state.borrow().neutral.last_sweep();
        }
        assert!(
            pos[1] >= -1.0 - 1e-4,
            "V-T5 AC -Y sweep must never tunnel past wall_b y=-1.0 (tick {tick}, y={})",
            pos[1]
        );
        final_y = pos[1];
    }
    assert!(
        stopped_at_tick.is_some() && (final_y - (-1.0)).abs() < 1e-3,
        "V-T5 AC -Y sweep stopped cleanly at wall_b top y=-1.0 (final_y={final_y}, stopped_at={stopped_at_tick:?})"
    );
    let contact = first_contact_sweep.expect("first contact sweep recorded");
    assert!(contact.hit && contact.node == 3 && !contact.start_overlap, "first contact hit wall_b (row 3): {contact:?}");
    assert!(
        (contact.normal_y - 1.0).abs() < 1e-5,
        "wall_b top normal is +Y on contact tick: {contact:?}"
    );
    let resting = state
        .borrow()
        .neutral
        .last_sweep()
        .expect("resting sweep recorded");
    assert!(resting.hit && resting.node == 3 && resting.start_overlap, "resting on wall_b: {resting:?}");

    println!(
        "PLAN103_AC_TIMING test=v_t5_s02_ac_os_input_8way_reverse_opposite_pause_and_neg_axis stopped_tick={:?} final_y={final_y:.4} ms={}",
        stopped_at_tick,
        t0.elapsed().as_millis()
    );
}

// ============================================================================
// 3. V-S03 + V-S07: Credit accounting, epoch/generation tokens, fault-13 stale
//    query token, fault-33 stale render handle, and sticky >32 budget refusal
// ============================================================================

#[test]
fn v_s03_s07_ac_budget_epochs_fault13_fault33_and_over32_sticky() {
    let t0 = Instant::now();
    let prebuilt = prebuilt_root();
    let assets = TempDir::new("vs03-assets");
    stage_assets(assets.path(), Some(VERBATIM_ATLAS_PNG));

    let desc = compile_description(VERBATIM_UI058_MAIN_AT);
    let rows = rows_from_description(&desc);

    // 1) Epoch & credit trace on native AC `on Life.Tick` (3 consecutive ticks)
    let tick_mod = AcAssetModule::load_topdown(
        vec![("main".into(), VERBATIM_UI058_MAIN_AT.into())],
        "main",
        &prebuilt.join("ac-ui058-player"),
    )
    .expect("load ac-ui058-player");
    let mut tick_guest = AcAssetGuest::open_topdown(tick_mod, assets.path(), &desc)
        .expect("open ac-ui058-player");
    let state = Rc::new(RefCell::new(MeteredAcState::new(rows.clone(), assets.path())));

    for tick in 1u64..=3 {
        {
            let mut st = state.borrow_mut();
            st.begin_tick();
            st.neutral.clear_calls();
            st.neutral.set_input(2, 1.0, 0.0, false);
        }
        tick_guest
            .tick_with_graphics(Box::new(MeteredAcHost {
                state: Rc::clone(&state),
            }))
            .expect("AC tick");

        let st = state.borrow();
        let calls = st.neutral.calls();
        assert!(!calls.is_empty());
        assert_eq!(calls[0].symbol, "age.input.x.v1");
        assert_eq!(calls[0].query_epoch, 0);
        assert_eq!(calls[0].credits_used, 1);

        let sweep = calls
            .iter()
            .find(|c| c.symbol == "age.query2d.sweep.v1")
            .expect("sweep call");
        assert_eq!(sweep.query_epoch, 1);
        assert_eq!(sweep.credits_used, 21);

        let seg = calls
            .iter()
            .find(|c| c.symbol == "age.query2d.segment.v1")
            .expect("segment call");
        assert_eq!(seg.query_epoch, 2);
        assert_eq!(seg.credits_used, 30);

        let last = calls.last().expect("last call");
        assert_eq!(last.symbol, "age.render2d.frame.v1");
        assert_eq!(last.query_epoch, 2);
        assert_eq!(last.credits_used, 32);

        for c in calls {
            assert_eq!(c.tick, tick);
            assert_eq!(c.callback, tick);
        }
    }

    // 2) Fault-13 stale query token across same-callback epoch, callback generation, and tick
    let current_book = state
        .borrow()
        .neutral
        .query_book()
        .expect("latest query book");
    assert_eq!(
        current_book,
        QueryTokenBook {
            tick: 3,
            callback: 3,
            epoch: 2,
            sweep: false,
        }
    );
    assert_eq!(state.borrow().neutral.resolve_query_token(current_book), Ok(()));

    // Same callback, earlier epoch (sweep epoch 1 invalidated by segment epoch 2)
    let stale_same_cb = QueryTokenBook {
        epoch: 1,
        ..current_book
    };
    let err_epoch = state
        .borrow()
        .neutral
        .resolve_query_token(stale_same_cb)
        .expect_err("earlier epoch must be fault-13");
    assert_eq!(err_epoch.code, "age-gfx.stale-query-token");
    assert!(err_epoch.message.contains("epoch 1") && err_epoch.message.contains("2"));

    // Previous callback / previous tick token is dead
    let stale_prev_tick = QueryTokenBook {
        tick: 2,
        callback: 2,
        epoch: 2,
        sweep: false,
    };
    let err_tick = state
        .borrow()
        .neutral
        .resolve_query_token(stale_prev_tick)
        .expect_err("previous tick token must be fault-13");
    assert_eq!(err_tick.code, "age-gfx.stale-query-token");

    // Verify sweep_only (16 credits) and peek (8 credits) hooks also execute on native AC
    let sweep_mod = AcAssetModule::load_topdown(
        vec![("main".into(), VERBATIM_UI058_MAIN_AT.into())],
        "main",
        &prebuilt.join("ac-ui058-sweep-only"),
    )
    .expect("load ac-ui058-sweep-only");
    let mut sweep_guest =
        AcAssetGuest::open_topdown(sweep_mod, assets.path(), &desc).expect("open sweep-only");
    {
        let mut st = state.borrow_mut();
        st.begin_callback();
    }
    let _ = sweep_guest
        .run_graphics_hook_i32(Some(Box::new(MeteredAcHost {
            state: Rc::clone(&state),
        })))
        .expect("AC sweep_only hook");
    assert_eq!(state.borrow().credits_used, 16, "sweep_only exact 16 credits");
    // Previous tick's token is now also invalidated by callback generation 4
    assert_eq!(
        state
            .borrow()
            .neutral
            .resolve_query_token(current_book)
            .expect_err("prev callback token dead")
            .code,
        "age-gfx.stale-query-token"
    );

    let peek_mod = AcAssetModule::load_topdown(
        vec![("main".into(), VERBATIM_UI058_MAIN_AT.into())],
        "main",
        &prebuilt.join("ac-ui058-peek"),
    )
    .expect("load ac-ui058-peek");
    let mut peek_guest =
        AcAssetGuest::open_topdown(peek_mod, assets.path(), &desc).expect("open peek");
    {
        let mut st = state.borrow_mut();
        st.begin_callback();
    }
    let _peek_bits = peek_guest
        .run_graphics_hook_i32(Some(Box::new(MeteredAcHost {
            state: Rc::clone(&state),
        })))
        .expect("AC peek hook");
    assert_eq!(state.borrow().credits_used, 1, "peek (row.world) costs exact 1 credit");

    // 3) Fault-33 stale render handle via real native AC `frame_after_despawn` hook
    let despawn_mod = AcAssetModule::load_topdown(
        vec![("main".into(), VERBATIM_UI058_MAIN_AT.into())],
        "main",
        &prebuilt.join("ac-ui058-frame-after-despawn"),
    )
    .expect("load ac-ui058-frame-after-despawn");
    let mut despawn_guest = AcAssetGuest::open_topdown(despawn_mod, assets.path(), &desc)
        .expect("open frame_after_despawn");
    {
        let mut st = state.borrow_mut();
        st.begin_tick();
    }
    let err_33 = despawn_guest
        .run_graphics_hook_i32(Some(Box::new(MeteredAcHost {
            state: Rc::clone(&state),
        })))
        .expect_err("AC frame_after_despawn must refuse stale render handle (fault-33)");
    assert!(
        err_33.detail.contains("age-gfx.stale-render-handle"),
        "expected fault-33 stale-render-handle, got {err_33:?}"
    );

    // 4) Over-32 sticky budget refusal (`age-gfx.credits`) on verbatim UI058 hooks +
    //    zero trailing side effects + next-tick budget reset!
    //    (a) Run full 32-credit Tick, then invoke `peek` (1 credit -> 33 > 32) without resetting:
    let over_state = Rc::new(RefCell::new(MeteredAcState::new(
        rows,
        assets.path(),
    )));
    {
        let mut st = over_state.borrow_mut();
        st.begin_tick();
        st.neutral.set_input(0, 1.0, 0.0, false);
    }
    tick_guest
        .tick_with_graphics(Box::new(MeteredAcHost {
            state: Rc::clone(&over_state),
        }))
        .expect("32-credit Tick succeeds");
    assert_eq!(over_state.borrow().credits_used, 32);

    // 33rd credit in same tick/callback window -> MUST trip sticky budget refusal
    let err_33rd = peek_guest
        .run_graphics_hook_i32(Some(Box::new(MeteredAcHost {
            state: Rc::clone(&over_state),
        })))
        .expect_err("33rd credit (peek after 32-credit Tick) must be refused");
    assert!(
        err_33rd.detail.contains("age-gfx.credits") || err_33rd.detail.contains("budget"),
        "expected sticky budget refusal on 33rd credit, got {err_33rd:?}"
    );
    assert!(over_state.borrow().budget_tripped);

    // Subsequent call (`sweep_only`) on already-tripped budget stays refused (sticky!)
    let err_sticky = sweep_guest
        .run_graphics_hook_i32(Some(Box::new(MeteredAcHost {
            state: Rc::clone(&over_state),
        })))
        .expect_err("sticky tripped budget refuses subsequent sweep_only");
    assert!(
        err_sticky.detail.contains("age-gfx.credits") || err_sticky.detail.contains("budget"),
        "expected sticky refusal, got {err_sticky:?}"
    );

    //    (b) Mid-Tick exhaustion (pre-charged 25/32 -> sweep(16) trips at 46 > 32 BEFORE
    //        row.place / render2d.spawn / render2d.frame) => ZERO trailing side effects!
    let pos_before = over_state.borrow().neutral.row(1).expect("player").world;
    {
        let mut st = over_state.borrow_mut();
        st.begin_tick();
        st.credits_used = 25;
        st.neutral.set_input(0, 1.0, 0.0, false);
    }
    let mid_err = tick_guest
        .tick_with_graphics(Box::new(MeteredAcHost {
            state: Rc::clone(&over_state),
        }))
        .expect_err("mid-Tick >32 budget exhaustion must abort before publish");
    assert!(
        mid_err.detail.contains("age-gfx.credits") || mid_err.detail.contains("budget"),
        "expected mid-Tick budget refusal, got {mid_err:?}"
    );
    {
        let st = over_state.borrow();
        assert!(st.budget_tripped);
        assert!(
            st.neutral.publishes().is_empty(),
            "zero trailing render publishes after mid-Tick budget fault"
        );
        assert_eq!(
            st.neutral.row(1).expect("player").world,
            pos_before,
            "zero trailing row.place mutation after mid-Tick budget fault"
        );
    }

    //    (c) Next Tick (`begin_tick`) resets budget and succeeds at exact 32 credits!
    {
        let mut st = over_state.borrow_mut();
        st.begin_tick();
        st.neutral.set_input(0, 1.0, 0.0, false);
    }
    tick_guest
        .tick_with_graphics(Box::new(MeteredAcHost {
            state: Rc::clone(&over_state),
        }))
        .expect("next tick resets budget and succeeds");
    assert_eq!(over_state.borrow().credits_used, 32);
    assert_eq!(over_state.borrow().neutral.publishes().len(), 1);
    assert!(over_state.borrow().neutral.row(1).expect("player").world[0] > pos_before[0]);

    println!(
        "PLAN103_AC_TIMING test=v_s03_s07_ac_budget_epochs_fault13_fault33_and_over32_sticky ms={}",
        t0.elapsed().as_millis()
    );
}

// ============================================================================
// 4. V-T3 (T-02 AC leg): Real AC `instance.dispatch` 2:1 Target isolation,
//    budget, stale token, bad-row/oob/bad-msg/sticky-probe, disabled control
// ============================================================================

struct TouchAcState {
    neutral: NeutralGfxHost,
    asset_root: PathBuf,
    instances: Vec<CheckedSceneInstance>,
    targets: BTreeMap<usize, AcAssetGuest>,
    live_generation: BTreeMap<usize, u32>,
    observed_generation: BTreeMap<usize, u32>,
    tick: u64,
    callback: u64,
    query_epoch: u32,
    credits_used: u32,
    budget_tripped: bool,
    dispatch_attempts: usize,
    dispatch_successes: usize,
}

impl TouchAcState {
    fn new(
        rows: Vec<HostRow>,
        asset_root: &Path,
        instances: Vec<CheckedSceneInstance>,
        targets: BTreeMap<usize, AcAssetGuest>,
    ) -> Self {
        let mut neutral = NeutralGfxHost::new(rows, asset_root);
        neutral.set_dt(DT);
        let live_generation: BTreeMap<usize, u32> =
            targets.keys().map(|&row| (row, 1u32)).collect();
        let observed_generation = live_generation.clone();
        Self {
            neutral,
            asset_root: asset_root.to_path_buf(),
            instances,
            targets,
            live_generation,
            observed_generation,
            tick: 0,
            callback: 0,
            query_epoch: 0,
            credits_used: 0,
            budget_tripped: false,
            dispatch_attempts: 0,
            dispatch_successes: 0,
        }
    }

    fn respawn_instance(&mut self, row: usize) {
        if let Some(gen) = self.live_generation.get_mut(&row) {
            *gen += 1;
        }
    }

    fn set_row_world(&mut self, row: usize, world: [f32; 2]) {
        let mut rows = self.neutral.rows().to_vec();
        rows[row].world = world;
        let dt = self.neutral.dt();
        let mut next = NeutralGfxHost::new(rows, &self.asset_root);
        next.set_dt(dt);
        self.neutral = next;
    }

    fn begin_tick(&mut self) {
        self.tick += 1;
        self.begin_callback();
    }

    fn begin_callback(&mut self) {
        self.callback += 1;
        self.query_epoch = 0;
        self.credits_used = 0;
        self.budget_tripped = false;
        self.neutral.clear_tick_observations();
    }
}

struct TouchAcHost(Rc<RefCell<TouchAcState>>);

impl AgeGfxHost for TouchAcHost {
    fn dispatch(&mut self, symbol: &str, args: &[Value]) -> Result<AgeGfxReturn, AgeGfxFault> {
        let mut st = self.0.borrow_mut();
        if st.budget_tripped {
            return Err(AgeGfxFault::new("credits", "callback credit budget exceeded"));
        }
        let cost = gfx_by_symbol(symbol)
            .map(|spec| gfx_credit_cost(spec.callee))
            .ok_or_else(|| {
                AgeGfxFault::new("unknown-op", format!("unregistered symbol `{symbol}`"))
            })?;
        let next = st.credits_used.saturating_add(cost);
        if next > GFX_CALLBACK_CREDIT_BUDGET {
            st.budget_tripped = true;
            return Err(AgeGfxFault::new(
                "credits",
                format!("budget exceeded: {next} > {GFX_CALLBACK_CREDIT_BUDGET}"),
            ));
        }
        st.credits_used = next;
        if symbol == INSTANCE_DISPATCH_SYMBOL {
            st.dispatch_attempts += 1;
            let [Value::I32(row_id), Value::Str(msg)] = args else {
                return Err(AgeGfxFault::new(
                    "bad-args",
                    "instance.dispatch expects (i32, str)",
                ));
            };
            let msg_text = std::str::from_utf8(msg.bytes())
                .map_err(|_| AgeGfxFault::new("bad-args", "non-utf8 dispatch message"))?
                .to_string();
            let row_idx = usize::try_from(*row_id).map_err(|_| {
                AgeGfxFault::new(
                    "invalid-instance-row",
                    format!("row {row_id} is not a checked instance row"),
                )
            })?;
            let inst = st
                .instances
                .iter()
                .find(|i| i.row_ordinal == *row_id)
                .cloned()
                .ok_or_else(|| {
                    AgeGfxFault::new(
                        "invalid-instance-row",
                        format!("row {row_idx} is not a checked component instance"),
                    )
                })?;
            if !inst.accepted_unit_messages.iter().any(|m| m == &msg_text) {
                return Err(AgeGfxFault::new(
                    "unknown-instance-message",
                    format!(
                        "component `{}` has no message `{msg_text}`",
                        inst.target_node
                    ),
                ));
            }
            let live_gen = st.live_generation.get(&row_idx).copied();
            let obs_gen = st.observed_generation.get(&row_idx).copied();
            if live_gen.is_none() || live_gen != obs_gen {
                return Err(AgeGfxFault::new(
                    "stale-instance",
                    format!("row {row_idx} instance generation stale (live={live_gen:?}, observed={obs_gen:?})"),
                ));
            }
            let target_guest = st.targets.get_mut(&row_idx).ok_or_else(|| {
                AgeGfxFault::new(
                    "missing-instance-guest",
                    format!("no mounted AC guest for row {row_idx}"),
                )
            })?;
            target_guest
                .dispatch_message_with_graphics(&msg_text, None)
                .map_err(|e| AgeGfxFault::new("instance-dispatch-failed", format!("{e}")))?;
            st.dispatch_successes += 1;
            return Ok(AgeGfxReturn::Scalar(Value::I32(1)));
        }
        if matches!(symbol, "age.query2d.sweep.v1" | "age.query2d.segment.v1") {
            st.query_epoch += 1;
        }
        let call = AgeGfxCall {
            tick: st.tick,
            callback: st.callback,
            query_epoch: st.query_epoch,
            credits_used: st.credits_used,
            symbol,
        };
        st.neutral.dispatch_with_ctx(symbol, args, &call)
    }
}

#[test]
fn v_t3_ac_touch_routing_2_to_1_budget_stale_and_controls() {
    let t0 = Instant::now();
    let spec = gfx_by_symbol(INSTANCE_DISPATCH_SYMBOL).expect("instance.dispatch registered");
    assert_eq!(gfx_credit_cost(spec.callee), 1);

    let prebuilt = prebuilt_root();
    let assets = TempDir::new("vt3-ac-touch");
    stage_assets(assets.path(), Some(VERBATIM_ATLAS_PNG));

    let desc = compile_description(TOPDOWN_TOUCH_MAIN_AT);
    let instances =
        checked_scene_instances(&desc, "app::main", "Player").expect("checked scene instances");
    assert_eq!(instances.len(), 2);
    assert_eq!((instances[0].row_ordinal, instances[0].row_name.as_str()), (4, "target_a"));
    assert_eq!((instances[1].row_ordinal, instances[1].row_name.as_str()), (5, "target_b"));

    let player_mod = AcAssetModule::load_topdown(
        vec![("main".into(), TOPDOWN_TOUCH_MAIN_AT.into())],
        "main",
        &prebuilt.join("ac-touch-player"),
    )
    .expect("load ac-touch-player");
    assert_eq!(
        player_mod.table_abi(),
        Some(acmod_host::INSTANCE_DISPATCH_TABLE_ABI_NAME),
        "touch-enabled AC module binds ac.host.table/6"
    );
    let target_mod = AcAssetModule::load_topdown(
        vec![("main".into(), TOPDOWN_TOUCH_MAIN_AT.into())],
        "main",
        &prebuilt.join("ac-touch-target"),
    )
    .expect("load ac-touch-target");

    let mut player =
        AcAssetGuest::open_topdown(player_mod, assets.path(), &desc).expect("open AC Player");
    let mut targets = BTreeMap::new();
    for inst in &instances {
        let g = AcAssetGuest::open_topdown(Rc::clone(&target_mod), assets.path(), &desc)
            .expect("open AC Target");
        targets.insert(inst.row_ordinal as usize, g);
    }

    let state = Rc::new(RefCell::new(TouchAcState::new(
        rows_from_description(&desc),
        assets.path(),
        instances,
        targets,
    )));

    // 1) Two-phase Touch A twice -> hits A = 2, B = 0
    for hit_n in 1..=2 {
        {
            let mut st = state.borrow_mut();
            st.begin_tick();
            st.neutral.set_input(0, 0.0, 0.0, false);
        }
        player
            .tick_with_graphics(Box::new(TouchAcHost(Rc::clone(&state))))
            .expect("phase-1 Life.Tick");
        assert_eq!(state.borrow().credits_used, 32);
        assert_eq!(player.read_i32("last_node").expect("last_node"), 4);

        state.borrow_mut().begin_callback();
        player
            .dispatch_message_with_graphics(
                "RouteTouch",
                Some(Box::new(TouchAcHost(Rc::clone(&state)))),
            )
            .expect("phase-2 RouteTouch");
        assert_eq!(state.borrow().credits_used, 1, "RouteTouch costs exact 1 credit");
        assert_eq!(player.read_i32("dispatched").expect("dispatched"), hit_n);
    }

    // 2) Move target_a out of the +Y ray so segment hits target_b (row 5) -> single-callback DirectTouch
    state.borrow_mut().set_row_world(4, [20.0, 2.0]);
    state.borrow_mut().begin_tick();
    player
        .dispatch_message_with_graphics(
            "DirectTouch",
            Some(Box::new(TouchAcHost(Rc::clone(&state)))),
        )
        .expect("single-callback DirectTouch -> target_b");
    // row.world(1) + row.world(1) + segment(8) + instance.dispatch(1) = 11 <= 32
    assert_eq!(state.borrow().credits_used, 11);
    assert_eq!(player.read_i32("last_node").expect("last_node"), 5);
    assert_eq!(player.read_i32("dispatched").expect("dispatched"), 3);

    // Exact A:B = 2:1 instance isolation on real AC Target guests!
    {
        let st = state.borrow();
        let hits_a = st.targets[&4].read_i32("hits").expect("target_a.hits");
        let hits_b = st.targets[&5].read_i32("hits").expect("target_b.hits");
        assert_eq!((hits_a, hits_b), (2, 1), "exact AC Target A:B = 2:1 isolation");
        assert_eq!((st.dispatch_attempts, st.dispatch_successes), (3, 3));
    }

    // 3) Negative controls: non-instance row 0, OOB row 99, unknown message, sticky budget
    for (msg, needle) in [
        ("BadNonInstance", "invalid-instance-row"),
        ("BadOob", "invalid-instance-row"),
        ("BadMsg", "unknown-instance-message"),
    ] {
        state.borrow_mut().begin_callback();
        let err = player
            .dispatch_message_with_graphics(msg, Some(Box::new(TouchAcHost(Rc::clone(&state)))))
            .expect_err(&format!("{msg} must be refused"));
        assert!(err.detail.contains(needle), "{msg}: expected {needle}, got {err:?}");
    }

    // Stale instance refusal: advance row 5's live generation without refreshing
    // Player's observed token, then replay RouteTouch -> MUST refuse with stale-instance!
    state.borrow_mut().respawn_instance(5);
    state.borrow_mut().begin_callback();
    let stale_inst_err = player
        .dispatch_message_with_graphics(
            "RouteTouch",
            Some(Box::new(TouchAcHost(Rc::clone(&state)))),
        )
        .expect_err("stale instance generation must be refused");
    assert!(
        stale_inst_err.detail.contains("stale-instance"),
        "expected stale-instance refusal, got {stale_inst_err:?}"
    );

    // Sticky budget exhaustion right before `instance.dispatch`: seed credits_used=31 so
    // `row.world` takes credit 32 and `instance.dispatch` trips credit 33!
    {
        let mut st = state.borrow_mut();
        st.begin_callback();
        st.credits_used = 31;
    }
    let sticky_err = player
        .dispatch_message_with_graphics(
            "StickyProbe",
            Some(Box::new(TouchAcHost(Rc::clone(&state)))),
        )
        .expect_err("StickyProbe must trip budget");
    assert!(
        sticky_err.detail.contains("age-gfx.credits") || sticky_err.detail.contains("budget"),
        "expected budget fault, got {sticky_err:?}"
    );
    // Counts unchanged after all 4 negative controls!
    {
        let st = state.borrow();
        assert_eq!(st.targets[&4].read_i32("hits").expect("hits_a"), 2);
        assert_eq!(st.targets[&5].read_i32("hits").expect("hits_b"), 1);
    }

    // 4) Disabled-path negative control: stays on ac.host.table/5, zero instance.dispatch
    let disabled_desc = compile_description(TOPDOWN_TOUCH_DISABLED_AT);
    let disabled_mod = AcAssetModule::load_topdown(
        vec![("main".into(), TOPDOWN_TOUCH_DISABLED_AT.into())],
        "main",
        &prebuilt.join("ac-touch-disabled"),
    )
    .expect("load ac-touch-disabled");
    assert_eq!(
        disabled_mod.table_abi(),
        Some(acmod_host::IMAGE_TABLE_ABI_NAME),
        "disabled-path module stays on table/5 (no table/6)"
    );
    let mut disabled_player =
        AcAssetGuest::open_topdown(disabled_mod, assets.path(), &disabled_desc)
            .expect("open disabled player");
    let disabled_state = Rc::new(RefCell::new(TouchAcState::new(
        rows_from_description(&disabled_desc),
        assets.path(),
        Vec::new(),
        BTreeMap::new(),
    )));
    disabled_state.borrow_mut().begin_tick();
    disabled_player
        .dispatch_message_with_graphics(
            "RouteTouch",
            Some(Box::new(TouchAcHost(Rc::clone(&disabled_state)))),
        )
        .expect("disabled RouteTouch succeeds at zero cost");
    assert_eq!(disabled_state.borrow().credits_used, 0);
    assert_eq!(disabled_state.borrow().dispatch_attempts, 0);

    println!(
        "PLAN103_AC_TIMING test=v_t3_ac_touch_routing_2_to_1_budget_stale_and_controls ms={}",
        t0.elapsed().as_millis()
    );
}

// ============================================================================
// 5. V-T4 + V-S04 + V-S05: 20 fresh AC Runs, stale cross-Run handle refusal,
//    cold A->B bundle (no producer root), tamper/source invalidation, and
//    broken-module / missing-asset / corrupt-PNG refusal & same-entry recovery
// ============================================================================

#[test]
fn v_t4_s04_s05_ac_20_runs_cold_bundle_source_invalidation_and_recovery() {
    let t0 = Instant::now();
    let prebuilt = prebuilt_root();

    // 1) Cold A -> B bundle copy: ONLY `.acmod.dll`, `.acmod.json`, `.ac-assets.json`,
    //    and `assets/atlas.png` in an isolated temp dir B (zero producer repo, zero rustc).
    let cold_b = TempDir::new("vt4-cold-b");
    let cold_mod_dir = cold_b.path().join("bundle");
    copy_bundle_files(&prebuilt.join("ac-ui058-player"), &cold_mod_dir, "main");
    stage_assets(cold_b.path(), Some(VERBATIM_ATLAS_PNG));

    let desc = compile_description(VERBATIM_UI058_MAIN_AT);
    let rows = rows_from_description(&desc);
    let cold_module = AcAssetModule::load_topdown(
        vec![("main".into(), VERBATIM_UI058_MAIN_AT.into())],
        "main",
        &cold_mod_dir,
    )
    .expect("cold B load_topdown succeeds with zero producer root");

    // 2) V-S04: 20 consecutive fresh Runs from the same public entry -> deterministic
    //    trajectories, zero residue, and previous-Run render handle refused in Run k+1.
    let mut baseline_traj: Option<Vec<(f32, i32)>> = None;
    let mut prev_run_token: Option<i32> = None;

    for run_idx in 0..20 {
        let mut guest = AcAssetGuest::open_topdown(Rc::clone(&cold_module), cold_b.path(), &desc)
            .unwrap_or_else(|e| panic!("Run {run_idx} open failed: {e}"));
        let state = Rc::new(RefCell::new(MeteredAcState::new(rows.clone(), cold_b.path())));

        // If a previous Run produced a render token, verify this fresh Run refuses it!
        if let Some(old_tok) = prev_run_token {
            let mut arena = ace_av_core::owned_text::StrArena::new();
            let err = state
                .borrow_mut()
                .neutral
                .dispatch(
                    "age.render2d.frame.v1",
                    &[
                        Value::I32(old_tok),
                        Value::Str(arena.alloc(b"assets/atlas.png")),
                        Value::I32(0),
                        Value::I32(0),
                    ],
                )
                .expect_err("stale render token from previous Run must be refused");
            assert_eq!(err.code, "bad-token");
        }

        let mut traj = Vec::with_capacity(5);
        for _tick in 1..=5 {
            {
                let mut st = state.borrow_mut();
                st.begin_tick();
                st.neutral.set_input(0, 1.0, 0.0, false);
            }
            guest
                .tick_with_graphics(Box::new(MeteredAcHost {
                    state: Rc::clone(&state),
                }))
                .unwrap_or_else(|e| panic!("Run {run_idx} tick failed: {e}"));
            let st = state.borrow();
            let p = &st.neutral.publishes()[0];
            prev_run_token = Some(p.token);
            let ln = guest.read_i32("last_node").expect("last_node");
            traj.push((p.x, ln));
        }

        if let Some(ref expected) = baseline_traj {
            assert_eq!(&traj, expected, "Run {run_idx} deterministic parity");
        } else {
            baseline_traj = Some(traj);
        }
    }

    // 3) V-S05 / V-T4 Source invalidation: changed source (`v2`) has a distinct
    //    `module_sha256` AND old prebuilt module refuses changed source!
    let r1: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(prebuilt.join("ac-ui058-player/main.acmod.json")).expect("r1"),
    )
    .expect("parse r1");
    let r2: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(prebuilt.join("ac-ui058-v2/main.acmod.json")).expect("r2"),
    )
    .expect("parse r2");
    assert_ne!(
        r1["module"]["sha256"], r2["module"]["sha256"],
        "source change produces distinct AC module.sha256"
    );
    let err_stale_src = AcAssetModule::load_topdown(
        vec![("main".into(), source_changed_ui058())],
        "main",
        &cold_mod_dir,
    )
    .err()
    .expect("old prebuilt AC module must refuse changed source");
    assert!(
        !err_stale_src.detail.is_empty(),
        "named refusal on changed source: {err_stale_src:?}"
    );

    // 4) Cold bundle tamper refusal: corrupting atlas.png or manifest in dir B is refused,
    //    then restoring exact atlas.png recovers on the SAME entry!
    let tamper_b = TempDir::new("vt4-tamper-b");
    let tamper_mod_dir = tamper_b.path().join("bundle");
    copy_bundle_files(&prebuilt.join("ac-ui058-player"), &tamper_mod_dir, "main");
    stage_assets(tamper_b.path(), Some(b"not-a-valid-png"));

    let tamper_mod = AcAssetModule::load_topdown(
        vec![("main".into(), VERBATIM_UI058_MAIN_AT.into())],
        "main",
        &tamper_mod_dir,
    )
    .expect("load_topdown for tamper test");
    let err_corrupt = AcAssetGuest::open_topdown(Rc::clone(&tamper_mod), tamper_b.path(), &desc)
        .err()
        .expect("corrupt PNG must be refused");
    assert!(!err_corrupt.detail.is_empty());

    // Missing atlas.png refusal
    fs::remove_file(tamper_b.path().join("assets/atlas.png")).expect("remove atlas");
    let err_missing = AcAssetGuest::open_topdown(Rc::clone(&tamper_mod), tamper_b.path(), &desc)
        .err()
        .expect("missing atlas.png must be refused");
    assert!(!err_missing.detail.is_empty());

    // Author-call `load_missing` refusal on real AC guest
    stage_assets(tamper_b.path(), Some(VERBATIM_ATLAS_PNG));
    let missing_hook_mod = AcAssetModule::load_topdown(
        vec![("main".into(), VERBATIM_UI058_MAIN_AT.into())],
        "main",
        &prebuilt.join("ac-ui058-load-missing"),
    )
    .expect("load ac-ui058-load-missing");
    let mut missing_hook_guest =
        AcAssetGuest::open_topdown(missing_hook_mod, tamper_b.path(), &desc)
            .expect("open load_missing guest");
    let err_hook_missing = missing_hook_guest
        .run_graphics_hook_i32(None)
        .expect_err("load_missing author hook must refuse missing PNG");
    assert!(!err_hook_missing.detail.is_empty());

    // Broken source refusal (named front-door diagnostic)
    let broken_units = vec![PackageModuleInput {
        package: "app".into(),
        version: "1.0.0".into(),
        id: "main".into(),
        source: "node Player { model { x i32 = ??? } }".into(),
        provider: None,
    }];
    let broken_err = compile_age_package(
        &broken_units,
        "app::main",
        LegacyWidgetAlias::Reject,
        &topdown_caps(),
    )
    .err()
    .expect("broken source must be refused with named diagnostics");
    assert!(!broken_err.is_empty());

    // Exact fix -> SAME entry `tamper_mod` + `tamper_b` recovers and executes real ticks!
    let mut recovered = AcAssetGuest::open_topdown(tamper_mod, tamper_b.path(), &desc)
        .expect("same entry recovers after exact atlas.png fix");
    assert_eq!(
        recovered.run_graphics_hook_i32(None).expect("load_atlas after fix"),
        EXPECTED_ATLAS_LEN
    );
    let rec_state = Rc::new(RefCell::new(MeteredAcState::new(rows, tamper_b.path())));
    {
        let mut st = rec_state.borrow_mut();
        st.begin_tick();
        st.neutral.set_input(0, 1.0, 0.0, false);
    }
    recovered
        .tick_with_graphics(Box::new(MeteredAcHost {
            state: Rc::clone(&rec_state),
        }))
        .expect("recovered guest ticks cleanly");
    assert_eq!(rec_state.borrow().credits_used, 32);

    println!(
        "PLAN103_AC_TIMING test=v_t4_s04_s05_ac_20_runs_cold_bundle_source_invalidation_and_recovery runs=20 ms={}",
        t0.elapsed().as_millis()
    );
}
