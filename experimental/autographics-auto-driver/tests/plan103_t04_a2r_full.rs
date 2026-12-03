//! PLAN-103 T-04 + T-02(A2R): Complete Topdown 2D A2R (`a2r.mod/1`, real Rust
//! codegen -> `rustc` cdylib -> zero-VM native execution) acceptance suite
//! covering every A2R cell of PLAN-058 (`V-S01..V-S08`) and PLAN-103
//! (`V-T2`, `V-T3(A2R)`, `V-T4(A2R)`, `V-T5(A2R)`), with zero AutoVM execution.
//!
//! Test discipline (2026-11-14):
//! - Explicit pre-test build stage (`#[ignore] p103_prepare_a2r_modules`) runs
//!   real A2R code generation + `rustc` cdylib compilation into
//!   `PLAN103_A2R_PREBUILT` (default
//!   `D:/autostack/plan-artifacts/plan-103/a2r-prebuilt`).
//! - All daily `#[test]` cases load ONLY prebuilt cdylibs via
//!   `A2rAssetModule::load_topdown` (zero `rustc`, zero `cargo`, zero VM fallback)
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
use agp::assets::decode_png_bytes;
use agp::core::scene::Color;
use agp::host::surface_runtime::{Game2dContent, SurfaceContent, SurfaceRuntime};
use agp::renderer::sprite::SpriteCmd;
use agp::renderer::GpuDevice;
use autographics_auto_driver::a2r_asset::{A2rAssetGuest, A2rAssetModule};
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
const V2_SPEED: f32 = 10.0;

/// Valid 1x1 red PNG with a different SHA-256 than `VERBATIM_ATLAS_PNG`
/// (verifies frozen `main.a2r-assets.json` closure rejects valid wrong-SHA PNG).
const ALT_VALID_1X1_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0x00,
    0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D, 0xB0, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E,
    0x44, 0xAE, 0x42, 0x60, 0x82,
];

/// Static over-32 source (33 callsite credits) rejected at A2R lowering (`lower.age-gfx-credits`).
const STATIC_OVER32_MAIN_AT: &str = r#"let atlas = image2d.png("assets/atlas.png")
let frame0 = frame2d.at(atlas, 0, 0, 32, 32)

node Player {
    model {
        last_node i32 = -1
    }
    on Life.Tick {
        let ix f32 = input.x()
        let a Sweep2D = query2d.sweep(1, true, ix, 0.0)
        last_node = a.node
        let b Sweep2D = query2d.sweep(1, true, ix, 0.0)
        last_node = b.node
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

/// Verbatim Topdown touch routing source (identical to AC leg & PLAN-1193 W-TOUCH).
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

/// Negative control: `on RouteTouch` omits `instance.dispatch`.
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
    std::env::var_os("PLAN103_A2R_PREBUILT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("D:/autostack/plan-artifacts/plan-103/a2r-prebuilt"))
}

fn prebuilt_root() -> PathBuf {
    let dir = prebuilt_dir_path();
    assert!(
        dir.join("a2r-ui058-player/main.a2rmod.json").is_file(),
        "PLAN-103 A2R prebuilt modules not found at {}. Run `cargo test --test plan103_t04_a2r_full p103_prepare_a2r_modules -- --ignored --nocapture` first.",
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
            "plan103-t04-a2r-{tag}-{}-{id}",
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

struct MeteredA2rState {
    neutral: NeutralGfxHost,
    tick: u64,
    callback: u64,
    query_epoch: u32,
    credits_used: u32,
    budget_tripped: bool,
    dispatch_count: u32,
    tick_dispatches: u32,
}

impl MeteredA2rState {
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
            tick_dispatches: 0,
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
        self.tick_dispatches = 0;
        self.neutral.clear_tick_observations();
    }
}

struct MeteredA2rHost {
    state: Rc<RefCell<MeteredA2rState>>,
}

impl AgeGfxHost for MeteredA2rHost {
    fn dispatch(&mut self, symbol: &str, args: &[Value]) -> Result<AgeGfxReturn, AgeGfxFault> {
        let mut st = self.state.borrow_mut();
        st.dispatch_count += 1;
        st.tick_dispatches += 1;
        if st.budget_tripped {
            return Err(AgeGfxFault::new(
                "credits",
                format!(
                    "callback credit budget already tripped ({} / {}); sticky refusal for {symbol}",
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

fn copy_a2r_bundle_files(src_dir: &Path, dst_dir: &Path, entry: &str) {
    fs::create_dir_all(dst_dir).expect("create cold A2R bundle dir");
    let receipt_name = format!("{entry}.a2rmod.json");
    let receipt_raw =
        fs::read_to_string(src_dir.join(&receipt_name)).expect("read a2rmod.json");
    let receipt: serde_json::Value =
        serde_json::from_str(&receipt_raw).expect("parse a2rmod.json");
    let dll_file = receipt["module"]["file"]
        .as_str()
        .expect("module.file in a2rmod.json");
    for name in [
        receipt_name.as_str(),
        dll_file,
        &format!("{entry}.a2r-assets.json"),
    ] {
        fs::copy(src_dir.join(name), dst_dir.join(name))
            .unwrap_or_else(|e| panic!("copy {name}: {e}"));
    }
}

struct Ui058TickOracle {
    next_x: f32,
    sweep_hit: bool,
    sweep_node: i32,
    sweep_t: f32,
    sweep_start_overlap: bool,
    seg_hit: bool,
    seg_node: i32,
    seg_t: f32,
    last_node: i32,
}

fn oracle_ui058_plus_x_tick(px: f32, speed: f32) -> Ui058TickOracle {
    let wall_stop_x = 8.6f32;
    let step = speed * DT;
    let (next_x, sweep_hit, sweep_node, sweep_t, sweep_start_overlap, blocked) =
        if (px - wall_stop_x).abs() < 1e-5 {
            (wall_stop_x, true, 2, 0.0, true, true)
        } else if px + step >= wall_stop_x - 1e-6 {
            let t = ((wall_stop_x - px) / step).clamp(0.0, 1.0);
            (wall_stop_x, true, 2, t, false, false)
        } else {
            (px + step, false, -1, 1.0, false, false)
        };
    let (seg_hit, seg_node, seg_t) = if (3.5..=4.5).contains(&next_x) {
        (true, 4, 1.5 / 6.0)
    } else {
        (false, -1, 1.0)
    };
    let last_node = if blocked { -2 } else { seg_node };
    Ui058TickOracle {
        next_x,
        sweep_hit,
        sweep_node,
        sweep_t,
        sweep_start_overlap,
        seg_hit,
        seg_node,
        seg_t,
        last_node,
    }
}

fn verify_ui058_tick(
    tick: u32,
    expected: &Ui058TickOracle,
    row_world: [f32; 2],
    pub_pos: Option<[f32; 2]>,
    credits: u32,
    tick_dispatches: u32,
    last_node: i32,
) -> Result<(), String> {
    if tick_dispatches != 10 {
        return Err(format!(
            "tick {tick}: expected 10 real A2R cdylib host dispatches, got {tick_dispatches}"
        ));
    }
    if credits != 32 {
        return Err(format!("tick {tick}: expected 32 credits, got {credits}"));
    }
    let Some(pub_pos) = pub_pos else {
        return Err(format!("tick {tick}: missing same-Tick render publish"));
    };
    if (row_world[0] - expected.next_x).abs() > 1e-3 || row_world[1].abs() > 1e-5 {
        return Err(format!(
            "tick {tick}: row world {row_world:?} != oracle ({}, 0.0)",
            expected.next_x
        ));
    }
    if (pub_pos[0] - row_world[0]).abs() > 1e-5 || (pub_pos[1] - row_world[1]).abs() > 1e-5 {
        return Err(format!(
            "tick {tick}: published {pub_pos:?} != row world {row_world:?}"
        ));
    }
    if last_node != expected.last_node {
        return Err(format!(
            "tick {tick}: last_node {last_node} != oracle {}",
            expected.last_node
        ));
    }
    Ok(())
}

// ============================================================================
// Explicit pre-test build stage (real A2R codegen -> rustc cdylib build)
// ============================================================================

#[test]
#[ignore = "explicit pre-test build stage: compile PLAN-103 Topdown A2R cdylibs into PLAN103_A2R_PREBUILT"]
fn p103_prepare_a2r_modules() {
    let t0 = Instant::now();
    let dir = prebuilt_dir_path();
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create PLAN103_A2R_PREBUILT dir");

    assert_eq!(sha256_hex(VERBATIM_UI058_MAIN_AT.as_bytes()), VERBATIM_UI058_SHA256);
    assert_eq!(sha256_hex(VERBATIM_ATLAS_PNG), EXPECTED_ATLAS_SHA256);

    let rustc_ver = std::process::Command::new("rustc")
        .arg("--version")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();

    let assets = TempDir::new("prep-assets");
    stage_assets(assets.path(), Some(VERBATIM_ATLAS_PNG));

    let ui058_sources = vec![("main".to_string(), VERBATIM_UI058_MAIN_AT.to_string())];

    let build_and_freeze = |name: &str,
                            sources: Vec<(String, String)>,
                            root: &str,
                            hook: Option<&str>|
     -> (String, String, String) {
        let out = dir.join(name);
        let module = A2rAssetModule::build_topdown(sources, "main", Some(root), &out, hook)
            .unwrap_or_else(|e| panic!("build {name} failed: {e}"));
        let receipt_text =
            fs::read_to_string(out.join("main.a2rmod.json")).expect("read a2rmod.json");
        let receipt: serde_json::Value =
            serde_json::from_str(&receipt_text).expect("parse a2rmod.json");
        let abi = receipt["abi"].as_str().expect("abi").to_string();
        assert_eq!(abi, "a2r.mod/1");
        let dll_file = receipt["module"]["file"]
            .as_str()
            .expect("module.file")
            .to_string();
        let module_sha = module.module_sha256().to_string();
        let _guest = A2rAssetGuest::open_topdown(module, assets.path())
            .unwrap_or_else(|e| panic!("freeze asset manifest for {name} failed: {e}"));
        (module_sha, abi, dll_file)
    };

    let mut manifest = BTreeMap::<String, serde_json::Value>::new();

    for (name, hook) in [
        ("a2r-ui058-player", Some("load_atlas")),
        ("a2r-ui058-load-missing", Some("load_missing")),
        ("a2r-ui058-frame-after-despawn", Some("frame_after_despawn")),
        ("a2r-ui058-sweep-only", Some("sweep_only")),
        ("a2r-ui058-peek", Some("peek")),
    ] {
        let (sha, abi, dll_file) =
            build_and_freeze(name, ui058_sources.clone(), "Player", hook);
        manifest.insert(
            name.into(),
            serde_json::json!({"module_sha256": sha, "abi": abi, "file": dll_file, "hook": hook}),
        );
    }

    // Verify static A2R lowering refuses >32 callsite credits (`lower.age-gfx-credits`).
    let static_err = A2rAssetModule::build_topdown(
        vec![("main".to_string(), STATIC_OVER32_MAIN_AT.to_string())],
        "main",
        Some("Player"),
        &dir.join("a2r-ui058-static-over32-rejected"),
        None,
    )
    .err()
    .expect("static >32 credits must be rejected by A2R lowering");
    assert!(
        static_err.contains("lower.age-gfx-credits") || static_err.contains("budget"),
        "expected static over-32 refusal, got: {static_err}"
    );

    let v2_source = source_changed_ui058();
    let (sha, abi, dll_file) = build_and_freeze(
        "a2r-ui058-v2",
        vec![("main".to_string(), v2_source)],
        "Player",
        Some("load_atlas"),
    );
    manifest.insert(
        "a2r-ui058-v2".into(),
        serde_json::json!({"module_sha256": sha, "abi": abi, "file": dll_file, "speed": V2_SPEED}),
    );

    let touch_sources = vec![("main".to_string(), TOPDOWN_TOUCH_MAIN_AT.to_string())];
    for (name, root, hook) in [
        ("a2r-touch-player", "Player", Some("load_atlas")),
        ("a2r-touch-target", "Target", None),
    ] {
        let (sha, abi, dll_file) = build_and_freeze(name, touch_sources.clone(), root, hook);
        manifest.insert(
            name.into(),
            serde_json::json!({"module_sha256": sha, "abi": abi, "file": dll_file, "root": root}),
        );
    }

    let (sha, abi, dll_file) = build_and_freeze(
        "a2r-touch-disabled",
        vec![("main".to_string(), TOPDOWN_TOUCH_DISABLED_AT.to_string())],
        "Player",
        None,
    );
    manifest.insert(
        "a2r-touch-disabled".into(),
        serde_json::json!({"module_sha256": sha, "abi": abi, "file": dll_file}),
    );

    let summary = serde_json::json!({
        "verbatim_main_at_sha256": VERBATIM_UI058_SHA256,
        "verbatim_atlas_sha256": EXPECTED_ATLAS_SHA256,
        "rustc_version": rustc_ver,
        "static_over32_refusal": static_err,
        "modules": manifest,
    });
    fs::write(
        dir.join("manifest.json"),
        serde_json::to_vec_pretty(&summary).expect("serialize manifest"),
    )
    .expect("write manifest.json");

    println!(
        "PLAN103_PREPARE_A2R dir={} rustc={} ms={}",
        dir.display(),
        rustc_ver,
        t0.elapsed().as_millis()
    );
}

// ============================================================================
// 1. V-T2 + V-S01 + V-S02 + V-S06 + V-S07 + V-S08 (A2R leg):
//    - Verbatim UI058 A2R cdylib (`a2r.mod/1`, zero VM) 40 continuous ticks
//      with per-Tick row/sweep/segment/credits/publish/dispatch_count checks
//    - Real wgpu GPU frames with visible ground + player sprite displacement &
//      vacated-cell check across Ticks 1, 18, 34, 35, 36
//    - V-S08 A2R ground-into-collision mutation counterexample (t=0, start_overlap,
//      oracle RED -> restore Layer::RenderOnly -> oracle GREEN)
//    - V-T2 / V-PHASE-GFX ② TRUE fake-machine counterexample + broken-wall check
// ============================================================================

#[test]
fn v_t2_s01_s06_a2r_verbatim_ui058_continuous_gpu_and_counterexample() {
    let t0 = Instant::now();
    assert_eq!(sha256_hex(VERBATIM_UI058_MAIN_AT.as_bytes()), VERBATIM_UI058_SHA256);
    assert_eq!(sha256_hex(VERBATIM_ATLAS_PNG), EXPECTED_ATLAS_SHA256);

    let prebuilt = prebuilt_root();
    let assets = TempDir::new("vt2-assets");
    stage_assets(assets.path(), Some(VERBATIM_ATLAS_PNG));

    let desc = compile_description(VERBATIM_UI058_MAIN_AT);
    let rows = rows_from_description(&desc);
    assert_eq!(rows.len(), 6, "ground, player, wall_a, wall_b, target_a, target_b");
    assert_eq!(rows[0].layer, Layer::RenderOnly, "V-S08: ground is render-only");
    assert!(rows[0].visible, "V-S08: ground is visible");

    // Verify receipt proves genuine A2R compiled artifact (`a2r.mod/1`, non-empty 64-hex sha256).
    let receipt: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(prebuilt.join("a2r-ui058-player/main.a2rmod.json")).expect("receipt"),
    )
    .expect("parse receipt");
    assert_eq!(receipt["abi"].as_str(), Some("a2r.mod/1"));

    let module = A2rAssetModule::load_topdown(
        vec![("main".into(), VERBATIM_UI058_MAIN_AT.into())],
        "main",
        &prebuilt.join("a2r-ui058-player"),
    )
    .expect("load prebuilt a2r-ui058-player");
    assert_eq!(module.module_sha256().len(), 64);

    let mut guest = A2rAssetGuest::open_topdown(Rc::clone(&module), assets.path())
        .expect("open prebuilt A2R Player guest");
    let admitted = guest
        .admitted_image("assets/atlas.png")
        .expect("admitted atlas.png");
    assert_eq!(admitted.sha256, EXPECTED_ATLAS_SHA256);
    assert_eq!(admitted.byte_length, EXPECTED_ATLAS_LEN);
    assert_eq!((admitted.width, admitted.height), (EXPECTED_ATLAS_W, EXPECTED_ATLAS_H));

    // V-S06/V-S07: author-call `load_atlas` returns 258 via `a2r.hook.result.v1` (zero VM).
    let hook_len = guest
        .run_graphics_hook_i32(None)
        .expect("A2R load_atlas hook");
    assert_eq!(hook_len, EXPECTED_ATLAS_LEN);

    // Real wgpu offscreen GPU surface (zero AutoVM) with visible ground + player atlas sprite.
    let gpu = GpuDevice::new().expect("real wgpu GpuDevice");
    let image_data = decode_png_bytes(VERBATIM_ATLAS_PNG, &admitted.sha256)
        .expect("decode admitted verbatim atlas.png");
    let ground_data = decode_png_bytes(ALT_VALID_1X1_PNG, "ground-solid-1x1")
        .expect("decode 1x1 ground swatch");
    let mut g2d = Game2dContent::simple(&gpu, Color::rgb(0.05, 0.08, 0.12));
    g2d.sprite_store
        .get_or_upload(&gpu, &admitted.sha256, &image_data)
        .expect("upload atlas sprite texture");
    g2d.sprite_store
        .get_or_upload(&gpu, "ground-solid-1x1", &ground_data)
        .expect("upload ground swatch texture");
    assert_eq!(g2d.sprite_store.created, 2);

    let mut runtime = SurfaceRuntime::new(gpu).expect("SurfaceRuntime");
    let surface = runtime
        .add_surface([256.0, 128.0], SurfaceContent::Game2d(Box::new(g2d)))
        .expect("add Game2d surface");
    runtime.add_view(surface, true).expect("add view");

    let state = Rc::new(RefCell::new(MeteredA2rState::new(rows.clone(), assets.path())));
    let mut oracle_px = 4.0f32;
    let mut observed_trajectory: Vec<(u32, f32, i32)> = Vec::new();

    let world_to_screen = |wx: f32, wy: f32| -> [f32; 2] { [wx * 20.0, 64.0 - wy * 20.0] };
    let mut prev_gpu_center: Option<[f32; 2]> = None;
    let mut gpu_centers: BTreeMap<u32, [f32; 2]> = BTreeMap::new();
    let mut ground_pixel_ref: Option<[u8; 4]> = None;
    let mut sprite_pixel_ref: Option<[u8; 4]> = None;

    for tick in 1u32..=40 {
        {
            let mut st = state.borrow_mut();
            st.begin_tick();
            st.neutral.set_input(0, 1.0, 0.0, false);
        }
        guest
            .tick_with_graphics(Box::new(MeteredA2rHost {
                state: Rc::clone(&state),
            }))
            .unwrap_or_else(|e| panic!("A2R UI058 tick {tick} failed: {e}"));

        let expected = oracle_ui058_plus_x_tick(oracle_px, SPEED);
        oracle_px = expected.next_x;

        let last_node = guest.read_i32("last_node").expect("read last_node");
        let (row_world, pub_pos, credits, tick_dispatches) = {
            let st = state.borrow();
            let row_world = st.neutral.row(1).expect("player row").world;
            assert_eq!(st.neutral.publishes().len(), 1, "tick {tick}: 1 spawn");
            assert_eq!(st.neutral.frames().len(), 1, "tick {tick}: 1 frame");
            let p = &st.neutral.publishes()[0];
            let f = &st.neutral.frames()[0];
            assert_eq!(p.leaf, "player", "A2R spawn string preserved");
            assert_eq!(f.image, "assets/atlas.png", "A2R frame string preserved");
            assert_eq!(f.token, p.token);
            assert_eq!((f.ordinal, f.flip), (0, 0));

            let sw = st.neutral.last_sweep().expect("last_sweep recorded");
            assert_eq!(sw.hit, expected.sweep_hit, "tick {tick}: sweep.hit");
            assert_eq!(sw.node, expected.sweep_node, "tick {tick}: sweep.node");
            assert!(
                (sw.t - expected.sweep_t).abs() < 1e-3,
                "tick {tick}: sweep.t {} != oracle {}",
                sw.t,
                expected.sweep_t
            );
            assert_eq!(
                sw.start_overlap, expected.sweep_start_overlap,
                "tick {tick}: sweep.start_overlap"
            );
            assert_ne!(sw.node, 0, "tick {tick}: render-only ground never hit by sweep");

            let sg = st.neutral.last_segment().expect("last_segment recorded");
            assert_eq!(sg.hit, expected.seg_hit, "tick {tick}: segment.hit");
            assert_eq!(sg.node, expected.seg_node, "tick {tick}: segment.node");
            assert!(
                (sg.t - expected.seg_t).abs() < 1e-3,
                "tick {tick}: segment.t {} != oracle {}",
                sg.t,
                expected.seg_t
            );
            assert_ne!(sg.node, 0, "tick {tick}: render-only ground never hit by segment");

            (row_world, Some([p.x, p.y]), st.credits_used, st.tick_dispatches)
        };

        verify_ui058_tick(
            tick,
            &expected,
            row_world,
            pub_pos,
            credits,
            tick_dispatches,
            last_node,
        )
        .unwrap_or_else(|e| panic!("V-T2 oracle verification failed: {e}"));
        observed_trajectory.push((tick, row_world[0], last_node));

        if matches!(tick, 1 | 18 | 34 | 35 | 36) {
            let [sx, sy] = world_to_screen(row_world[0], row_world[1]);
            let tex_key = admitted.sha256.clone();
            runtime
                .with_game2d_mut(surface, |g| {
                    g.sprites = vec![
                        SpriteCmd {
                            center: world_to_screen(rows[0].world[0], rows[0].world[1]),
                            size: [rows[0].half[0] * 40.0, rows[0].half[1] * 40.0],
                            uv: [0.0, 0.0, 1.0, 1.0],
                            color: [0.18, 0.45, 0.22, 1.0],
                            texture: "ground-solid-1x1".into(),
                        },
                        SpriteCmd {
                            center: [sx, sy],
                            size: [16.0, 20.0],
                            uv: [0.0, 0.0, 32.0 / 96.0, 1.0],
                            color: [1.0, 1.0, 1.0, 1.0],
                            texture: tex_key,
                        },
                    ];
                })
                .expect("update GPU sprites");
            runtime.frame(None, &Default::default()).expect("GPU frame");

            let at_clear = runtime.probe_pixel(surface, [8.0, 8.0]).expect("clear px");
            let at_ground = runtime
                .probe_pixel(surface, [220.0, 100.0])
                .expect("ground px");
            let at_sprite = runtime
                .probe_pixel(surface, [sx, sy])
                .expect("player sprite px");

            assert_ne!(at_ground, at_clear, "tick {tick}: visible ground rendered");
            assert_ne!(at_sprite, at_ground, "tick {tick}: player sprite distinct from ground");
            assert_ne!(at_sprite, at_clear, "tick {tick}: player sprite distinct from clear");
            if let Some(gref) = ground_pixel_ref {
                assert_eq!(at_ground, gref);
            } else {
                ground_pixel_ref = Some(at_ground);
            }
            if let Some(sref) = sprite_pixel_ref {
                assert_eq!(at_sprite, sref);
            } else {
                sprite_pixel_ref = Some(at_sprite);
            }

            if let Some(prev_c) = prev_gpu_center {
                if (sx - prev_c[0]).abs() > 20.0 {
                    let vacated = runtime
                        .probe_pixel(surface, prev_c)
                        .expect("vacated cell px");
                    assert_eq!(
                        vacated, at_ground,
                        "tick {tick}: vacated center {prev_c:?} reverted to ground color"
                    );
                }
            }
            prev_gpu_center = Some([sx, sy]);
            gpu_centers.insert(tick, [sx, sy]);
        }
    }
    assert_eq!(state.borrow().dispatch_count, 400, "40 ticks x 10 A2R host dispatches");
    assert!(gpu_centers[&18][0] > gpu_centers[&1][0] + 40.0);
    assert!(gpu_centers[&34][0] > gpu_centers[&18][0] + 40.0);
    assert!(gpu_centers[&35][0] > gpu_centers[&34][0] + 0.5);
    assert!((gpu_centers[&36][0] - gpu_centers[&35][0]).abs() < 1e-3);

    // V-S08 A2R ground-into-collision mutation counterexample (RED -> restore -> GREEN)
    let stripped_src = VERBATIM_UI058_MAIN_AT.replace("layer: render-only", "");
    let stripped_desc = compile_description(&stripped_src);
    let stripped_rows = rows_from_description(&stripped_desc);
    assert_eq!(stripped_rows[0].layer, Layer::Collision);

    let mut mut_guest = A2rAssetGuest::open_topdown(Rc::clone(&module), assets.path())
        .expect("open A2R guest for V-S08 mutation");
    let mut_state = Rc::new(RefCell::new(MeteredA2rState::new(
        stripped_rows,
        assets.path(),
    )));
    {
        let mut st = mut_state.borrow_mut();
        st.begin_tick();
        st.neutral.set_input(0, 1.0, 0.0, false);
    }
    mut_guest
        .tick_with_graphics(Box::new(MeteredA2rHost {
            state: Rc::clone(&mut_state),
        }))
        .expect("A2R tick runs on mutated collision ground");
    {
        let st = mut_state.borrow();
        let sw = st.neutral.last_sweep().expect("mutated sweep");
        assert!(sw.hit && sw.node == 0 && sw.t == 0.0 && sw.start_overlap);
        let exp1 = oracle_ui058_plus_x_tick(4.0, SPEED);
        let err = verify_ui058_tick(
            1,
            &exp1,
            st.neutral.row(1).expect("player").world,
            Some([st.neutral.publishes()[0].x, st.neutral.publishes()[0].y]),
            st.credits_used,
            st.tick_dispatches,
            mut_guest.read_i32("last_node").expect("last_node"),
        )
        .expect_err("V-S08 mutation must turn independent oracle RED");
        assert!(err.contains("row world"));
    }

    let mut restored_guest = A2rAssetGuest::open_topdown(Rc::clone(&module), assets.path())
        .expect("open restored A2R guest");
    let restored_state = Rc::new(RefCell::new(MeteredA2rState::new(rows.clone(), assets.path())));
    {
        let mut st = restored_state.borrow_mut();
        st.begin_tick();
        st.neutral.set_input(0, 1.0, 0.0, false);
    }
    restored_guest
        .tick_with_graphics(Box::new(MeteredA2rHost {
            state: Rc::clone(&restored_state),
        }))
        .expect("restored A2R tick runs");
    {
        let st = restored_state.borrow();
        let exp1 = oracle_ui058_plus_x_tick(4.0, SPEED);
        let sw = st.neutral.last_sweep().expect("restored sweep");
        assert!(!sw.hit && !sw.start_overlap);
        verify_ui058_tick(
            1,
            &exp1,
            st.neutral.row(1).expect("player").world,
            Some([st.neutral.publishes()[0].x, st.neutral.publishes()[0].y]),
            st.credits_used,
            st.tick_dispatches,
            restored_guest.read_i32("last_node").expect("last_node"),
        )
        .expect("restored RenderOnly turns oracle GREEN");
    }

    // TRUE fake-machine counterexample (zero A2R cdylib dispatch -> immediate failure)
    let fake_state = Rc::new(RefCell::new(MeteredA2rState::new(rows.clone(), assets.path())));
    {
        let mut st = fake_state.borrow_mut();
        st.begin_tick();
        st.neutral.set_input(0, 1.0, 0.0, false);
    }
    let exp1 = oracle_ui058_plus_x_tick(4.0, SPEED);
    let fake_err = verify_ui058_tick(
        1,
        &exp1,
        fake_state.borrow().neutral.row(1).expect("player").world,
        None,
        fake_state.borrow().credits_used,
        fake_state.borrow().tick_dispatches,
        -1,
    )
    .expect_err("zero-dispatch fake runner MUST fail");
    assert!(fake_err.contains("real A2R cdylib host dispatches"));

    // Secondary broken-wall host counterexample (wall_a disabled -> caught at Tick 35)
    let mut broken_wall_rows = rows;
    broken_wall_rows[2].layer = Layer::RenderOnly;
    let broken_state = Rc::new(RefCell::new(MeteredA2rState::new(
        broken_wall_rows,
        assets.path(),
    )));
    let mut broken_guest = A2rAssetGuest::open_topdown(module, assets.path())
        .expect("open broken-wall A2R guest");
    let mut ce_tick = None;
    for tick in 1u32..=36 {
        {
            let mut st = broken_state.borrow_mut();
            st.begin_tick();
            st.neutral.set_input(0, 1.0, 0.0, false);
        }
        broken_guest
            .tick_with_graphics(Box::new(MeteredA2rHost {
                state: Rc::clone(&broken_state),
            }))
            .expect("broken-wall tick runs");
        let x = broken_state.borrow().neutral.row(1).expect("player").world[0];
        if (x - observed_trajectory[(tick - 1) as usize].1).abs() > 1e-3 {
            ce_tick = Some(tick);
            break;
        }
    }
    assert_eq!(ce_tick, Some(35));

    println!(
        "PLAN103_A2R_TIMING test=v_t2_s01_s06_a2r_verbatim_ui058_continuous_gpu_and_counterexample ticks=40 dispatches=400 vs08_mut=RED->GREEN fake_machine=CAUGHT ms={}",
        t0.elapsed().as_millis()
    );
}

// ============================================================================
// 2. V-T5 + V-S02 (A2R leg): Exact V-T5 `-X` & `-Y` wall-box runs (`t=0.375`,
//    stops `(-1.5,0)`/`(0,-1.5)`) + real OS `play::Input` pipeline + UI058 `-Y` `wall_b`
// ============================================================================

#[test]
fn v_t5_s02_a2r_os_input_8way_reverse_opposite_pause_and_neg_axis() {
    let t0 = Instant::now();
    let prebuilt = prebuilt_root();
    let assets = TempDir::new("vt5-a2r-assets");
    stage_assets(assets.path(), Some(VERBATIM_ATLAS_PNG));

    let desc = compile_description(VERBATIM_UI058_MAIN_AT);
    let rows = rows_from_description(&desc);
    let module = A2rAssetModule::load_topdown(
        vec![("main".into(), VERBATIM_UI058_MAIN_AT.into())],
        "main",
        &prebuilt.join("a2r-ui058-player"),
    )
    .expect("load prebuilt a2r-ui058-player");

    let vt5_run = |axis: char| {
        let mut guest = A2rAssetGuest::open_topdown(Rc::clone(&module), assets.path())
            .expect("open A2R guest for V-T5 exact wall box");
        let vt5_rows = vec![
            HostRow {
                ordinal: 0,
                world: [0.0, 0.0],
                half: [10.0, 10.0],
                layer: Layer::RenderOnly,
                visible: true,
            },
            HostRow {
                ordinal: 1,
                world: [0.0, 0.0],
                half: [0.5, 0.5],
                layer: Layer::Collision,
                visible: true,
            },
            HostRow {
                ordinal: 2,
                world: if axis == 'X' { [-2.5, 0.0] } else { [50.0, 0.0] },
                half: [0.5, 1.0],
                layer: Layer::Collision,
                visible: true,
            },
            HostRow {
                ordinal: 3,
                world: if axis == 'Y' { [0.0, -2.5] } else { [0.0, 50.0] },
                half: [1.0, 0.5],
                layer: Layer::Collision,
                visible: true,
            },
        ];
        let state = Rc::new(RefCell::new(MeteredA2rState::new(vt5_rows, assets.path())));
        {
            let mut st = state.borrow_mut();
            st.neutral.set_dt(0.5);
            st.begin_tick();
            if axis == 'X' {
                st.neutral.set_input(0, -1.0, 0.0, false);
            } else {
                st.neutral.set_input(0, 0.0, -1.0, false);
            }
        }
        guest
            .tick_with_graphics(Box::new(MeteredA2rHost {
                state: Rc::clone(&state),
            }))
            .expect("A2R V-T5 tick");
        let st = state.borrow();
        assert_eq!(st.credits_used, 32);
        let sw = st.neutral.last_sweep().expect("V-T5 sweep recorded");
        assert!(sw.hit && !sw.start_overlap);
        assert!((sw.t - 0.375).abs() < 1e-5);
        let pos = st.neutral.row(1).expect("player row").world;
        assert_eq!(st.neutral.publishes().len(), 1);
        assert_eq!(st.neutral.frames().len(), 1);
        let pub_ev = &st.neutral.publishes()[0];
        assert!((pub_ev.x - pos[0]).abs() < 1e-5 && (pub_ev.y - pos[1]).abs() < 1e-5);
        if axis == 'X' {
            assert_eq!(sw.node, 2);
            assert!((sw.normal_x - 1.0).abs() < 1e-5 && sw.normal_y.abs() < 1e-5);
            assert!((pos[0] - (-1.5)).abs() < 1e-5 && pos[1].abs() < 1e-5);
        } else {
            assert_eq!(sw.node, 3);
            assert!(sw.normal_x.abs() < 1e-5 && (sw.normal_y - 1.0).abs() < 1e-5);
            assert!(pos[0].abs() < 1e-5 && (pos[1] - (-1.5)).abs() < 1e-5);
        }
    };
    vt5_run('X');
    vt5_run('Y');

    let mut guest = A2rAssetGuest::open_topdown(module, assets.path())
        .expect("open A2R Player guest");
    let state = Rc::new(RefCell::new(MeteredA2rState::new(rows, assets.path())));

    let run_sampled = |guest: &mut A2rAssetGuest,
                       state: &Rc<RefCell<MeteredA2rState>>,
                       action: play::Action|
     -> ([f32; 2], i32) {
        {
            let mut st = state.borrow_mut();
            st.begin_tick();
            st.neutral
                .set_input(action.space, action.x as f32, action.y as f32, false);
        }
        guest
            .tick_with_graphics(Box::new(MeteredA2rHost {
                state: Rc::clone(state),
            }))
            .expect("A2R tick");
        let st = state.borrow();
        assert_eq!(st.credits_used, 32);
        let pos = st.neutral.row(1).expect("player row").world;
        assert_eq!(st.neutral.publishes().len(), 1);
        assert_eq!(st.neutral.frames().len(), 1);
        let pub_ev = &st.neutral.publishes()[0];
        assert!((pub_ev.x - pos[0]).abs() < 1e-5 && (pub_ev.y - pos[1]).abs() < 1e-5);
        let ln = guest.read_i32("last_node").expect("last_node");
        (pos, ln)
    };

    let mut input = play::Input::default();
    input.focus(2);

    input.key(play::Key::Right, true, false);
    let act = input.sample();
    assert_eq!((act.x, act.y), (1, 0));
    let (p, _) = run_sampled(&mut guest, &state, act);
    assert!((p[0] - (4.0 + SPEED * DT)).abs() < 1e-4 && p[1].abs() < 1e-5);

    input.key(play::Key::Up, true, false);
    let act = input.sample();
    assert_eq!((act.x, act.y), (1, 1));
    let prev = p;
    let (p, _) = run_sampled(&mut guest, &state, act);
    let dist = ((p[0] - prev[0]).powi(2) + (p[1] - prev[1]).powi(2)).sqrt();
    assert!((dist - SPEED * DT).abs() < 1e-4);

    input.key(play::Key::Left, true, false);
    let act = input.sample();
    assert_eq!((act.x, act.y), (0, 1));
    let prev = p;
    let (p, _) = run_sampled(&mut guest, &state, act);
    assert!((p[0] - prev[0]).abs() < 1e-5 && (p[1] - (prev[1] + SPEED * DT)).abs() < 1e-4);

    input.key(play::Key::Up, false, false);
    input.key(play::Key::Left, false, false);
    input.key(play::Key::Right, false, false);
    let act = input.sample();
    assert_eq!((act.x, act.y), (0, 0));
    let prev = p;
    let (p, _) = run_sampled(&mut guest, &state, act);
    assert_eq!(p, prev);

    input.key(play::Key::Left, true, true);
    assert_eq!((input.sample().x, input.sample().y), (0, 0));

    input.key(play::Key::Left, true, false);
    let act = input.sample();
    assert_eq!((act.x, act.y), (-1, 0));
    let prev = p;
    let (p, _) = run_sampled(&mut guest, &state, act);
    assert!((p[0] - (prev[0] - SPEED * DT)).abs() < 1e-4 && (p[1] - prev[1]).abs() < 1e-5);

    input.clear();
    let act = input.sample();
    assert_eq!((act.x, act.y), (0, 0));
    let prev = p;
    let (p, _) = run_sampled(&mut guest, &state, act);
    assert_eq!(p, prev);

    assert!(p[0] > 3.5 && p[0] < 4.5);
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
        assert!(pos[1] >= -1.0 - 1e-4);
        final_y = pos[1];
    }
    assert!(stopped_at_tick.is_some() && (final_y - (-1.0)).abs() < 1e-3);
    let contact = first_contact_sweep.expect("first contact sweep");
    assert!(contact.hit && contact.node == 3 && !contact.start_overlap);
    assert!((contact.normal_y - 1.0).abs() < 1e-5);
    let resting = state.borrow().neutral.last_sweep().expect("resting sweep");
    assert!(resting.hit && resting.node == 3 && resting.start_overlap);

    println!(
        "PLAN103_A2R_TIMING test=v_t5_s02_a2r_os_input_8way_reverse_opposite_pause_and_neg_axis vt5_xy=PASS stopped_tick={:?} final_y={final_y:.4} ms={}",
        stopped_at_tick,
        t0.elapsed().as_millis()
    );
}

// ============================================================================
// 3. V-S03 + V-S07 (A2R leg): Credit accounting, explicit 16+16=32 -> 33rd
//    sticky refusal, epoch/generation tokens, fault-13, fault-33, mid-Tick
//    over-budget zero side effects, and next-tick reset
// ============================================================================

#[test]
fn v_s03_s07_a2r_budget_epochs_fault13_fault33_and_over32_sticky() {
    let t0 = Instant::now();
    let prebuilt = prebuilt_root();
    let assets = TempDir::new("vs03-a2r-assets");
    stage_assets(assets.path(), Some(VERBATIM_ATLAS_PNG));

    let manifest_json: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(prebuilt.join("manifest.json")).expect("read manifest.json"),
    )
    .expect("parse manifest.json");
    assert!(
        manifest_json["static_over32_refusal"]
            .as_str()
            .is_some_and(|s| s.contains("lower.age-gfx-credits") || s.contains("budget")),
        "manifest must record static over-32 refusal"
    );

    let desc = compile_description(VERBATIM_UI058_MAIN_AT);
    let rows = rows_from_description(&desc);

    let tick_mod = A2rAssetModule::load_topdown(
        vec![("main".into(), VERBATIM_UI058_MAIN_AT.into())],
        "main",
        &prebuilt.join("a2r-ui058-player"),
    )
    .expect("load a2r-ui058-player");
    let mut tick_guest =
        A2rAssetGuest::open_topdown(tick_mod, assets.path()).expect("open a2r-ui058-player");
    let state = Rc::new(RefCell::new(MeteredA2rState::new(rows.clone(), assets.path())));

    for tick in 1u64..=3 {
        {
            let mut st = state.borrow_mut();
            st.begin_tick();
            st.neutral.clear_calls();
            st.neutral.set_input(2, 1.0, 0.0, false);
        }
        tick_guest
            .tick_with_graphics(Box::new(MeteredA2rHost {
                state: Rc::clone(&state),
            }))
            .expect("A2R tick");

        let st = state.borrow();
        let calls = st.neutral.calls();
        assert_eq!(calls.len(), 10);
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

    let current_book = state.borrow().neutral.query_book().expect("query book");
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

    let stale_prev_tick = QueryTokenBook {
        tick: 2,
        callback: 2,
        epoch: 2,
        sweep: false,
    };
    assert_eq!(
        state
            .borrow()
            .neutral
            .resolve_query_token(stale_prev_tick)
            .expect_err("prev tick token dead")
            .code,
        "age-gfx.stale-query-token"
    );

    // Explicit 16 + 16 = 32 sweep_only chain -> 33rd (`peek`) sticky refused
    let sweep_mod = A2rAssetModule::load_topdown(
        vec![("main".into(), VERBATIM_UI058_MAIN_AT.into())],
        "main",
        &prebuilt.join("a2r-ui058-sweep-only"),
    )
    .expect("load a2r-ui058-sweep-only");
    let sweep_guest =
        A2rAssetGuest::open_topdown(sweep_mod, assets.path()).expect("open sweep-only");
    let peek_mod = A2rAssetModule::load_topdown(
        vec![("main".into(), VERBATIM_UI058_MAIN_AT.into())],
        "main",
        &prebuilt.join("a2r-ui058-peek"),
    )
    .expect("load a2r-ui058-peek");
    let peek_guest = A2rAssetGuest::open_topdown(peek_mod, assets.path()).expect("open peek");

    state.borrow_mut().begin_callback();
    let _ = sweep_guest
        .run_graphics_hook_i32(Some(Box::new(MeteredA2rHost {
            state: Rc::clone(&state),
        })))
        .expect("1st sweep_only (16/32)");
    assert_eq!(state.borrow().credits_used, 16);
    assert_eq!(
        state
            .borrow()
            .neutral
            .resolve_query_token(current_book)
            .expect_err("prev callback token dead")
            .code,
        "age-gfx.stale-query-token"
    );
    let _ = sweep_guest
        .run_graphics_hook_i32(Some(Box::new(MeteredA2rHost {
            state: Rc::clone(&state),
        })))
        .expect("2nd sweep_only (32/32)");
    assert_eq!(state.borrow().credits_used, 32);
    let err_16_16_1 = peek_guest
        .run_graphics_hook_i32(Some(Box::new(MeteredA2rHost {
            state: Rc::clone(&state),
        })))
        .expect_err("16+16+1=33 > 32 refused");
    assert!(err_16_16_1.detail.contains("age-gfx.credits"));
    assert!(state.borrow().budget_tripped);

    state.borrow_mut().begin_callback();
    let _ = peek_guest
        .run_graphics_hook_i32(Some(Box::new(MeteredA2rHost {
            state: Rc::clone(&state),
        })))
        .expect("fresh peek (1/32)");
    assert_eq!(state.borrow().credits_used, 1);

    // Fault-33 stale render handle via real A2R `frame_after_despawn` hook
    let despawn_mod = A2rAssetModule::load_topdown(
        vec![("main".into(), VERBATIM_UI058_MAIN_AT.into())],
        "main",
        &prebuilt.join("a2r-ui058-frame-after-despawn"),
    )
    .expect("load a2r-ui058-frame-after-despawn");
    let despawn_guest =
        A2rAssetGuest::open_topdown(despawn_mod, assets.path()).expect("open frame_after_despawn");
    state.borrow_mut().begin_tick();
    let err_33 = despawn_guest
        .run_graphics_hook_i32(Some(Box::new(MeteredA2rHost {
            state: Rc::clone(&state),
        })))
        .expect_err("A2R frame_after_despawn must refuse stale render handle (fault-33)");
    assert!(
        err_33.detail.contains("age-gfx.stale-render-handle"),
        "expected fault-33 stale-render-handle, got {err_33:?}"
    );

    // Over-32 sticky budget refusal on verbatim UI058 Tick + mid-Tick zero side effects + reset
    let over_state = Rc::new(RefCell::new(MeteredA2rState::new(rows, assets.path())));
    {
        let mut st = over_state.borrow_mut();
        st.begin_tick();
        st.neutral.set_input(0, 1.0, 0.0, false);
    }
    tick_guest
        .tick_with_graphics(Box::new(MeteredA2rHost {
            state: Rc::clone(&over_state),
        }))
        .expect("32-credit Tick succeeds");
    assert_eq!(over_state.borrow().credits_used, 32);

    let err_33rd = peek_guest
        .run_graphics_hook_i32(Some(Box::new(MeteredA2rHost {
            state: Rc::clone(&over_state),
        })))
        .expect_err("33rd credit refused");
    assert!(err_33rd.detail.contains("age-gfx.credits"));
    assert!(over_state.borrow().budget_tripped);

    let err_sticky = sweep_guest
        .run_graphics_hook_i32(Some(Box::new(MeteredA2rHost {
            state: Rc::clone(&over_state),
        })))
        .expect_err("sticky tripped budget refuses subsequent sweep_only");
    assert!(
        err_sticky.detail.contains("already tripped"),
        "expected sticky already-tripped refusal, got {err_sticky:?}"
    );

    let pos_before = over_state.borrow().neutral.row(1).expect("player").world;
    {
        let mut st = over_state.borrow_mut();
        st.begin_tick();
        st.credits_used = 25;
        st.neutral.set_input(0, 1.0, 0.0, false);
    }
    let mid_err = tick_guest
        .tick_with_graphics(Box::new(MeteredA2rHost {
            state: Rc::clone(&over_state),
        }))
        .expect_err("mid-Tick >32 budget exhaustion aborts before publish");
    assert!(mid_err.detail.contains("age-gfx.credits"));
    {
        let st = over_state.borrow();
        assert!(st.budget_tripped);
        assert!(st.neutral.publishes().is_empty());
        assert_eq!(st.neutral.row(1).expect("player").world, pos_before);
    }

    {
        let mut st = over_state.borrow_mut();
        st.begin_tick();
        st.neutral.set_input(0, 1.0, 0.0, false);
    }
    tick_guest
        .tick_with_graphics(Box::new(MeteredA2rHost {
            state: Rc::clone(&over_state),
        }))
        .expect("next tick resets budget and succeeds");
    assert_eq!(over_state.borrow().credits_used, 32);
    assert_eq!(over_state.borrow().neutral.publishes().len(), 1);
    assert!(over_state.borrow().neutral.row(1).expect("player").world[0] > pos_before[0]);

    println!(
        "PLAN103_A2R_TIMING test=v_s03_s07_a2r_budget_epochs_fault13_fault33_and_over32_sticky ms={}",
        t0.elapsed().as_millis()
    );
}

// ============================================================================
// 4. V-T3 (T-02 A2R leg): Real A2R `instance.dispatch` 2:1 Target isolation,
//    miss-input zero-increment, frozen fault codes (not-an-instance / bad-instance /
//    bad-message / stale-instance), sticky budget + same-callback `already tripped`
//    refusal + next-callback recovery, swap/broadcast controls, disabled control
// ============================================================================

struct TouchA2rState {
    neutral: NeutralGfxHost,
    asset_root: PathBuf,
    total_rows: usize,
    instances: Vec<CheckedSceneInstance>,
    targets: BTreeMap<usize, A2rAssetGuest>,
    live_generation: BTreeMap<usize, u32>,
    observed_generation: BTreeMap<usize, u32>,
    tick: u64,
    callback: u64,
    query_epoch: u32,
    credits_used: u32,
    budget_tripped: bool,
    refused_budget_calls: usize,
    dispatch_attempts: usize,
    dispatch_successes: usize,
}

impl TouchA2rState {
    fn new(
        rows: Vec<HostRow>,
        asset_root: &Path,
        instances: Vec<CheckedSceneInstance>,
        targets: BTreeMap<usize, A2rAssetGuest>,
    ) -> Self {
        let total_rows = rows.len();
        let mut neutral = NeutralGfxHost::new(rows, asset_root);
        neutral.set_dt(DT);
        let live_generation: BTreeMap<usize, u32> =
            targets.keys().map(|&row| (row, 1u32)).collect();
        let observed_generation = live_generation.clone();
        Self {
            neutral,
            asset_root: asset_root.to_path_buf(),
            total_rows,
            instances,
            targets,
            live_generation,
            observed_generation,
            tick: 0,
            callback: 0,
            query_epoch: 0,
            credits_used: 0,
            budget_tripped: false,
            refused_budget_calls: 0,
            dispatch_attempts: 0,
            dispatch_successes: 0,
        }
    }

    fn respawn_instance(&mut self, row: usize) {
        if let Some(gen) = self.live_generation.get_mut(&row) {
            *gen += 1;
        }
    }

    fn sync_observed_generations(&mut self) {
        self.observed_generation = self.live_generation.clone();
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

struct TouchA2rHost(Rc<RefCell<TouchA2rState>>);

impl AgeGfxHost for TouchA2rHost {
    fn dispatch(&mut self, symbol: &str, args: &[Value]) -> Result<AgeGfxReturn, AgeGfxFault> {
        let mut st = self.0.borrow_mut();
        if st.budget_tripped {
            st.refused_budget_calls += 1;
            return Err(AgeGfxFault::new(
                "credits",
                format!(
                    "callback budget already tripped ({}/{}); sticky refusal for {symbol}",
                    st.credits_used, GFX_CALLBACK_CREDIT_BUDGET
                ),
            ));
        }
        let cost = gfx_by_symbol(symbol)
            .map(|spec| gfx_credit_cost(spec.callee))
            .ok_or_else(|| {
                AgeGfxFault::new("unknown-op", format!("unregistered symbol `{symbol}`"))
            })?;
        let next = st.credits_used.saturating_add(cost);
        if next > GFX_CALLBACK_CREDIT_BUDGET {
            st.budget_tripped = true;
            st.refused_budget_calls += 1;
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
            if *row_id < 0 || (*row_id as usize) >= st.total_rows {
                return Err(AgeGfxFault::new(
                    "bad-instance",
                    format!("row ordinal {row_id} out of scene range 0..{}", st.total_rows),
                ));
            }
            let row_idx = *row_id as usize;
            let inst = st
                .instances
                .iter()
                .find(|i| i.row_ordinal == *row_id)
                .cloned()
                .ok_or_else(|| {
                    AgeGfxFault::new(
                        "not-an-instance",
                        format!("scene row {row_idx} is not a component instance"),
                    )
                })?;
            if !inst.accepted_unit_messages.iter().any(|m| m == &msg_text) {
                return Err(AgeGfxFault::new(
                    "bad-message",
                    format!(
                        "instance `{}` ({}) does not declare message `{msg_text}`",
                        inst.row_name, inst.target_node
                    ),
                ));
            }
            let live_gen = st.live_generation.get(&row_idx).copied();
            let obs_gen = st.observed_generation.get(&row_idx).copied();
            if live_gen.is_none() || live_gen != obs_gen {
                return Err(AgeGfxFault::new(
                    "stale-instance",
                    format!(
                        "row {row_idx} instance generation stale (live={live_gen:?}, observed={obs_gen:?})"
                    ),
                ));
            }
            let target_guest = st.targets.get_mut(&row_idx).ok_or_else(|| {
                AgeGfxFault::new(
                    "missing-instance-guest",
                    format!("no mounted A2R guest for row {row_idx}"),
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
fn v_t3_a2r_touch_routing_2_to_1_budget_stale_and_controls() {
    let t0 = Instant::now();
    let spec = gfx_by_symbol(INSTANCE_DISPATCH_SYMBOL).expect("instance.dispatch registered");
    assert_eq!(gfx_credit_cost(spec.callee), 1);

    let prebuilt = prebuilt_root();
    let assets = TempDir::new("vt3-a2r-touch");
    stage_assets(assets.path(), Some(VERBATIM_ATLAS_PNG));

    let desc = compile_description(TOPDOWN_TOUCH_MAIN_AT);
    let instances =
        checked_scene_instances(&desc, "app::main", "Player").expect("checked scene instances");
    assert_eq!(instances.len(), 2);
    assert_eq!((instances[0].row_ordinal, instances[0].row_name.as_str()), (4, "target_a"));
    assert_eq!((instances[1].row_ordinal, instances[1].row_name.as_str()), (5, "target_b"));

    let player_mod = A2rAssetModule::load_topdown(
        vec![("main".into(), TOPDOWN_TOUCH_MAIN_AT.into())],
        "main",
        &prebuilt.join("a2r-touch-player"),
    )
    .expect("load a2r-touch-player");
    let target_mod = A2rAssetModule::load_topdown(
        vec![("main".into(), TOPDOWN_TOUCH_MAIN_AT.into())],
        "main",
        &prebuilt.join("a2r-touch-target"),
    )
    .expect("load a2r-touch-target");

    let mut player =
        A2rAssetGuest::open_topdown(player_mod, assets.path()).expect("open A2R Player");
    let mut targets = BTreeMap::new();
    for inst in &instances {
        let g = A2rAssetGuest::open_topdown(Rc::clone(&target_mod), assets.path())
            .expect("open A2R Target");
        targets.insert(inst.row_ordinal as usize, g);
    }

    let state = Rc::new(RefCell::new(TouchA2rState::new(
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
            .tick_with_graphics(Box::new(TouchA2rHost(Rc::clone(&state))))
            .expect("phase-1 Life.Tick");
        assert_eq!(state.borrow().credits_used, 32);
        assert_eq!(player.read_i32("last_node").expect("last_node"), 4);

        state.borrow_mut().begin_callback();
        player
            .dispatch_message_with_graphics(
                "RouteTouch",
                Some(Box::new(TouchA2rHost(Rc::clone(&state)))),
            )
            .expect("phase-2 RouteTouch");
        assert_eq!(state.borrow().credits_used, 1);
        assert_eq!(player.read_i32("dispatched").expect("dispatched"), hit_n);
    }

    // 2) Move target_a out of +Y ray -> single-callback DirectTouch hits target_b (row 5)
    state.borrow_mut().set_row_world(4, [20.0, 2.0]);
    state.borrow_mut().begin_tick();
    player
        .dispatch_message_with_graphics(
            "DirectTouch",
            Some(Box::new(TouchA2rHost(Rc::clone(&state)))),
        )
        .expect("single-callback DirectTouch -> target_b");
    assert_eq!(state.borrow().credits_used, 11);
    assert_eq!(player.read_i32("last_node").expect("last_node"), 5);
    assert_eq!(player.read_i32("dispatched").expect("dispatched"), 3);

    let check_2_to_1 = |hits_a: i32, hits_b: i32| -> Result<(), String> {
        if (hits_a, hits_b) != (2, 1) {
            return Err(format!("expected A:B = 2:1, got ({hits_a}, {hits_b})"));
        }
        Ok(())
    };
    {
        let st = state.borrow();
        let hits_a = st.targets[&4].read_i32("hits").expect("target_a.hits");
        let hits_b = st.targets[&5].read_i32("hits").expect("target_b.hits");
        check_2_to_1(hits_a, hits_b).expect("exact A2R Target A:B = 2:1 isolation");
        assert_eq!((st.dispatch_attempts, st.dispatch_successes), (3, 3));
        assert!(check_2_to_1(hits_b, hits_a).is_err());
        assert!(check_2_to_1(hits_a + hits_b, hits_a + hits_b).is_err());
    }

    // 3) Miss-input zero-increment
    state.borrow_mut().set_row_world(5, [20.0, 3.25]);
    {
        let mut st = state.borrow_mut();
        st.begin_tick();
        st.neutral.set_input(0, 0.0, 0.0, false);
    }
    player
        .tick_with_graphics(Box::new(TouchA2rHost(Rc::clone(&state))))
        .expect("miss phase-1 Life.Tick");
    assert_eq!(player.read_i32("last_node").expect("miss last_node"), -1);

    state.borrow_mut().begin_callback();
    player
        .dispatch_message_with_graphics(
            "RouteTouch",
            Some(Box::new(TouchA2rHost(Rc::clone(&state)))),
        )
        .expect("miss phase-2 RouteTouch");
    assert_eq!(state.borrow().credits_used, 0);

    state.borrow_mut().begin_callback();
    player
        .dispatch_message_with_graphics(
            "DirectTouch",
            Some(Box::new(TouchA2rHost(Rc::clone(&state)))),
        )
        .expect("miss DirectTouch");
    assert_eq!(state.borrow().credits_used, 10);
    assert_eq!(player.read_i32("last_node").expect("miss direct last_node"), -1);
    assert_eq!(player.read_i32("dispatched").expect("miss dispatched unchanged"), 3);
    {
        let st = state.borrow();
        assert_eq!((st.dispatch_attempts, st.dispatch_successes), (3, 3));
        assert_eq!(st.targets[&4].read_i32("hits").expect("hits_a"), 2);
        assert_eq!(st.targets[&5].read_i32("hits").expect("hits_b"), 1);
    }

    // 4) Frozen PLAN-1193 fault codes
    for (msg, needle) in [
        ("BadNonInstance", "age-gfx.not-an-instance"),
        ("BadOob", "age-gfx.bad-instance"),
        ("BadMsg", "age-gfx.bad-message"),
    ] {
        state.borrow_mut().begin_callback();
        let err = player
            .dispatch_message_with_graphics(msg, Some(Box::new(TouchA2rHost(Rc::clone(&state)))))
            .expect_err(&format!("{msg} must be refused"));
        assert!(err.detail.contains(needle), "{msg}: expected {needle}, got {err:?}");
    }

    state.borrow_mut().set_row_world(5, [4.0, 3.25]);
    {
        let mut st = state.borrow_mut();
        st.begin_tick();
        st.neutral.set_input(0, 0.0, 0.0, false);
    }
    player
        .tick_with_graphics(Box::new(TouchA2rHost(Rc::clone(&state))))
        .expect("re-acquire target_b row 5");
    assert_eq!(player.read_i32("last_node").expect("row 5"), 5);
    state.borrow_mut().respawn_instance(5);
    state.borrow_mut().begin_callback();
    let stale_inst_err = player
        .dispatch_message_with_graphics(
            "RouteTouch",
            Some(Box::new(TouchA2rHost(Rc::clone(&state)))),
        )
        .expect_err("stale instance generation refused");
    assert!(stale_inst_err.detail.contains("age-gfx.stale-instance"));

    // 5) Sticky budget exhaustion + SAME-CALLBACK `already tripped` refusal + recovery
    {
        let mut st = state.borrow_mut();
        st.begin_callback();
        st.credits_used = 31;
    }
    let sticky_err = player
        .dispatch_message_with_graphics(
            "StickyProbe",
            Some(Box::new(TouchA2rHost(Rc::clone(&state)))),
        )
        .expect_err("StickyProbe trips budget on credit 33");
    assert!(sticky_err.detail.contains("age-gfx.credits"));
    assert!(state.borrow().budget_tripped);
    let refused_before_followup = state.borrow().refused_budget_calls;

    let followup_err = player
        .dispatch_message_with_graphics(
            "DirectTouch",
            Some(Box::new(TouchA2rHost(Rc::clone(&state)))),
        )
        .expect_err("follow-up in same tripped callback stays refused");
    assert!(
        followup_err.detail.contains("already tripped"),
        "expected sticky already-tripped refusal, got {followup_err:?}"
    );
    assert!(state.borrow().refused_budget_calls > refused_before_followup);
    assert_eq!(player.read_i32("dispatched").expect("dispatched unchanged"), 3);
    {
        let st = state.borrow();
        assert_eq!(st.targets[&4].read_i32("hits").expect("hits_a"), 2);
        assert_eq!(st.targets[&5].read_i32("hits").expect("hits_b"), 1);
    }

    {
        let mut st = state.borrow_mut();
        st.sync_observed_generations();
        st.begin_callback();
    }
    player
        .dispatch_message_with_graphics(
            "DirectTouch",
            Some(Box::new(TouchA2rHost(Rc::clone(&state)))),
        )
        .expect("next callback recovers cleanly");
    assert_eq!(player.read_i32("dispatched").expect("recovered dispatched"), 4);
    assert_eq!(state.borrow().targets[&5].read_i32("hits").expect("recovered hits_b"), 2);

    // 6) Disabled-path negative control
    let disabled_desc = compile_description(TOPDOWN_TOUCH_DISABLED_AT);
    let disabled_mod = A2rAssetModule::load_topdown(
        vec![("main".into(), TOPDOWN_TOUCH_DISABLED_AT.into())],
        "main",
        &prebuilt.join("a2r-touch-disabled"),
    )
    .expect("load a2r-touch-disabled");
    let mut disabled_player =
        A2rAssetGuest::open_topdown(disabled_mod, assets.path()).expect("open disabled player");
    let disabled_state = Rc::new(RefCell::new(TouchA2rState::new(
        rows_from_description(&disabled_desc),
        assets.path(),
        Vec::new(),
        BTreeMap::new(),
    )));
    disabled_state.borrow_mut().begin_tick();
    disabled_player
        .dispatch_message_with_graphics(
            "RouteTouch",
            Some(Box::new(TouchA2rHost(Rc::clone(&disabled_state)))),
        )
        .expect("disabled RouteTouch succeeds at zero cost");
    assert_eq!(disabled_state.borrow().credits_used, 0);
    assert_eq!(disabled_state.borrow().dispatch_attempts, 0);

    println!(
        "PLAN103_A2R_TIMING test=v_t3_a2r_touch_routing_2_to_1_budget_stale_and_controls ms={}",
        t0.elapsed().as_millis()
    );
}

// ============================================================================
// 5. V-T4 + V-S01(changed speed) + V-S04 + V-S05 + V-S07(changed source) (A2R leg):
//    - Cold A->B isolated bundle (ONLY a2rmod.dll + a2rmod.json + a2r-assets.json
//      + assets/atlas.png; zero producer root/target/rustc/network)
//    - 20 consecutive fresh A2R Runs + cross-Run stale render token refusal
//    - Real A2R execution of `a2r-ui058-v2` (speed=10.0 vs 8.0) verifying exact
//      f32 trajectory delta + distinct `module.sha256` + stale-source refusal
//    - Named fault refusals for corrupt PNG, valid wrong-SHA PNG, tampered
//      `main.a2r-assets.json`, tampered `main.a2rmod.dll`, missing PNG, `load_missing`,
//      broken source, and exact fix + same-entry recovery
// ============================================================================

#[test]
fn v_t4_s04_s05_a2r_20_runs_cold_bundle_source_invalidation_and_recovery() {
    let t0 = Instant::now();
    let prebuilt = prebuilt_root();

    // 1) Cold A -> B bundle copy
    let cold_b = TempDir::new("vt4-a2r-cold-b");
    let cold_mod_dir = cold_b.path().join("bundle");
    copy_a2r_bundle_files(&prebuilt.join("a2r-ui058-player"), &cold_mod_dir, "main");
    stage_assets(cold_b.path(), Some(VERBATIM_ATLAS_PNG));

    let desc = compile_description(VERBATIM_UI058_MAIN_AT);
    let rows = rows_from_description(&desc);
    let cold_module = A2rAssetModule::load_topdown(
        vec![("main".into(), VERBATIM_UI058_MAIN_AT.into())],
        "main",
        &cold_mod_dir,
    )
    .expect("cold B load_topdown succeeds with zero producer root");

    // 2) 20 consecutive fresh A2R Runs
    let mut baseline_traj: Option<Vec<(f32, i32)>> = None;
    let mut prev_run_token: Option<i32> = None;

    for run_idx in 0..20 {
        let mut guest = A2rAssetGuest::open_topdown(Rc::clone(&cold_module), cold_b.path())
            .unwrap_or_else(|e| panic!("Run {run_idx} open failed: {e}"));
        let state = Rc::new(RefCell::new(MeteredA2rState::new(rows.clone(), cold_b.path())));

        if let Some(old_tok) = prev_run_token {
            let arena = ace_av_core::owned_text::StrArena::new();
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
                .tick_with_graphics(Box::new(MeteredA2rHost {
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

    // 3) Changed Auto speed (`a2r-ui058-v2`, speed=10.0) real A2R execution + source invalidation
    let v2_source = source_changed_ui058();
    let v2_desc = compile_description(&v2_source);
    let v2_rows = rows_from_description(&v2_desc);
    let v2_module = A2rAssetModule::load_topdown(
        vec![("main".into(), v2_source.clone())],
        "main",
        &prebuilt.join("a2r-ui058-v2"),
    )
    .expect("load prebuilt a2r-ui058-v2");
    assert_ne!(
        cold_module.module_sha256(),
        v2_module.module_sha256(),
        "source change produces distinct A2R module_sha256"
    );

    let err_stale_src = A2rAssetModule::load_topdown(
        vec![("main".into(), v2_source)],
        "main",
        &cold_mod_dir,
    )
    .err()
    .expect("old prebuilt A2R module must refuse changed source");
    assert!(
        err_stale_src.contains("a2r.module.mismatch"),
        "expected a2r.module.mismatch on stale source, got: {err_stale_src}"
    );

    let mut v2_guest =
        A2rAssetGuest::open_topdown(v2_module, cold_b.path()).expect("open v2 A2R guest");
    let v2_state = Rc::new(RefCell::new(MeteredA2rState::new(v2_rows, cold_b.path())));
    for _tick in 1..=5 {
        {
            let mut st = v2_state.borrow_mut();
            st.begin_tick();
            st.neutral.set_input(0, 1.0, 0.0, false);
        }
        v2_guest
            .tick_with_graphics(Box::new(MeteredA2rHost {
                state: Rc::clone(&v2_state),
            }))
            .expect("v2 A2R tick");
        assert_eq!(v2_state.borrow().credits_used, 32);
    }
    let v1_tick5_x = baseline_traj.as_ref().expect("v1 traj")[4].0;
    let v2_tick5_x = v2_state.borrow().neutral.row(1).expect("v2 player").world[0];
    assert!((v1_tick5_x - (4.0 + 5.0 * SPEED * DT)).abs() < 1e-4);
    assert!((v2_tick5_x - (4.0 + 5.0 * V2_SPEED * DT)).abs() < 1e-4);
    assert!((v2_tick5_x - v1_tick5_x - 5.0 * (V2_SPEED - SPEED) * DT).abs() < 1e-4);

    // 4) Named fault refusals & same-entry recovery
    let tamper_b = TempDir::new("vt4-a2r-tamper-b");
    let tamper_mod_dir = tamper_b.path().join("bundle");
    copy_a2r_bundle_files(&prebuilt.join("a2r-ui058-player"), &tamper_mod_dir, "main");
    stage_assets(tamper_b.path(), Some(b"not-a-valid-png"));

    let tamper_mod = A2rAssetModule::load_topdown(
        vec![("main".into(), VERBATIM_UI058_MAIN_AT.into())],
        "main",
        &tamper_mod_dir,
    )
    .expect("load_topdown for tamper test");
    let err_corrupt = A2rAssetGuest::open_topdown(Rc::clone(&tamper_mod), tamper_b.path())
        .err()
        .expect("corrupt PNG refused");
    assert!(
        err_corrupt.contains("age-gfx.image-bad-png") || err_corrupt.contains("PNG"),
        "expected bad-png refusal, got: {err_corrupt}"
    );

    // Valid alt-SHA 1x1 PNG -> refused by frozen `main.a2r-assets.json` closure
    stage_assets(tamper_b.path(), Some(ALT_VALID_1X1_PNG));
    let err_wrong_sha = A2rAssetGuest::open_topdown(Rc::clone(&tamper_mod), tamper_b.path())
        .err()
        .expect("valid PNG with wrong SHA-256 must be refused by frozen manifest");
    assert!(
        err_wrong_sha.contains("manifest") || err_wrong_sha.contains("closure"),
        "expected manifest closure refusal, got: {err_wrong_sha}"
    );

    // Tampered `main.a2r-assets.json` refused at `load_topdown`
    let bad_manifest_dir = tamper_b.path().join("bad-manifest");
    copy_a2r_bundle_files(&prebuilt.join("a2r-ui058-player"), &bad_manifest_dir, "main");
    fs::write(
        bad_manifest_dir.join("main.a2r-assets.json"),
        b"{\"abi\":\"age.a2r.assets/1\",\"module_sha256\":\"0000\",\"assets\":{}}",
    )
    .expect("tamper main.a2r-assets.json");
    let err_bad_manifest = A2rAssetModule::load_topdown(
        vec![("main".into(), VERBATIM_UI058_MAIN_AT.into())],
        "main",
        &bad_manifest_dir,
    )
    .err()
    .expect("tampered main.a2r-assets.json refused");
    assert!(
        err_bad_manifest.contains("a2r.module.mismatch"),
        "expected a2r.module.mismatch, got: {err_bad_manifest}"
    );

    // Tampered DLL bytes refused at `load_topdown`
    let bad_dll_dir = tamper_b.path().join("bad-dll");
    copy_a2r_bundle_files(&prebuilt.join("a2r-ui058-player"), &bad_dll_dir, "main");
    let receipt: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(bad_dll_dir.join("main.a2rmod.json")).expect("receipt"),
    )
    .expect("parse receipt");
    let dll_name = receipt["module"]["file"].as_str().expect("module.file");
    fs::write(bad_dll_dir.join(dll_name), b"tampered-cdylib-bytes").expect("tamper dll");
    let err_bad_dll = A2rAssetModule::load_topdown(
        vec![("main".into(), VERBATIM_UI058_MAIN_AT.into())],
        "main",
        &bad_dll_dir,
    )
    .err()
    .expect("tampered DLL bytes refused");
    assert!(
        err_bad_dll.contains("a2r.module.mismatch"),
        "expected a2r.module.mismatch on tampered dll, got: {err_bad_dll}"
    );

    // Missing atlas.png refusal
    fs::remove_file(tamper_b.path().join("assets/atlas.png")).expect("remove atlas");
    let err_missing = A2rAssetGuest::open_topdown(Rc::clone(&tamper_mod), tamper_b.path())
        .err()
        .expect("missing atlas.png refused");
    assert!(
        err_missing.contains("age-gfx.image-missing"),
        "expected age-gfx.image-missing, got: {err_missing}"
    );

    // Author-call `load_missing` refusal on real A2R guest
    stage_assets(tamper_b.path(), Some(VERBATIM_ATLAS_PNG));
    let missing_hook_mod = A2rAssetModule::load_topdown(
        vec![("main".into(), VERBATIM_UI058_MAIN_AT.into())],
        "main",
        &prebuilt.join("a2r-ui058-load-missing"),
    )
    .expect("load a2r-ui058-load-missing");
    let missing_hook_guest = A2rAssetGuest::open_topdown(missing_hook_mod, tamper_b.path())
        .expect("open load_missing guest");
    let err_hook_missing = missing_hook_guest
        .run_graphics_hook_i32(None)
        .expect_err("load_missing author hook refuses missing PNG");
    assert!(
        err_hook_missing.code == "age-gfx.image-missing"
            || err_hook_missing.detail.contains("age-gfx.image-missing"),
        "expected age-gfx.image-missing from load_missing, got {err_hook_missing:?}"
    );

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
    .expect("broken source refused with named diagnostics");
    assert!(broken_err.iter().any(|d| d.code.starts_with("source.")));

    // Exact fix -> SAME entry recovers and executes real ticks!
    let mut recovered = A2rAssetGuest::open_topdown(tamper_mod, tamper_b.path())
        .expect("same entry recovers after exact atlas.png fix");
    assert_eq!(
        recovered
            .run_graphics_hook_i32(None)
            .expect("load_atlas after fix"),
        EXPECTED_ATLAS_LEN
    );
    let rec_state = Rc::new(RefCell::new(MeteredA2rState::new(rows, tamper_b.path())));
    {
        let mut st = rec_state.borrow_mut();
        st.begin_tick();
        st.neutral.set_input(0, 1.0, 0.0, false);
    }
    recovered
        .tick_with_graphics(Box::new(MeteredA2rHost {
            state: Rc::clone(&rec_state),
        }))
        .expect("recovered A2R guest ticks cleanly");
    assert_eq!(rec_state.borrow().credits_used, 32);
    assert!(rec_state.borrow().neutral.row(1).expect("player").world[0] > 4.0);
    assert_eq!(rec_state.borrow().neutral.publishes().len(), 1);

    println!(
        "PLAN103_A2R_TIMING test=v_t4_s04_s05_a2r_20_runs_cold_bundle_source_invalidation_and_recovery runs=20 v1_x5={v1_tick5_x:.4} v2_x5={v2_tick5_x:.4} ms={}",
        t0.elapsed().as_millis()
    );
}
