//! PLAN-1193 (T-02 / T-03 / T-04, V-01..V-06): AutoUI real driver & zero-VM GPU
//! host proofs for both W-A2R (`image2d.png` + `render2d.spawn/frame` strings on
//! verbatim UI058 `main.at`/`atlas.png`) and W-TOUCH (`IF-TOPDOWN-TOUCH-ROUTE`
//! checked scene-row -> instance routing on real AC and A2R guests).
//!
//! 2026-11-14 test discipline:
//! - Explicit pre-test build stage (`#[ignore] p1193_prepare_prebuilt_modules`)
//!   compiles the AC and A2R modules into `PLAN1193_PREBUILT_MODULES` (default
//!   `D:/autostack/plan-artifacts/plan-1193/modules`).
//! - All three daily `#[test]` cases consume ONLY prebuilt modules via
//!   `A2rAssetModule::load_topdown` / `AcAssetModule::load_topdown` (zero
//!   `rustc`, zero `cargo`, zero VM fallback) and complete well under 10s each.

#![cfg(windows)]

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use ace_av::age_gfx::{AgeGfxFault, AgeGfxHost, AgeGfxReturn};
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
use autographics_auto_driver::a2r_asset::{A2rAssetGuest, A2rAssetModule};
use autographics_auto_driver::ac_asset::{AcAssetGuest, AcAssetModule};
use autographics_auto_driver::authoring::document::Layer;
use autographics_auto_driver::authoring::gfx_host_arms::{HostRow, NeutralGfxHost};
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

/// Real Topdown author source extending verbatim UI058 `Player` + two `Target`
/// instances with the frozen `IF-TOPDOWN-TOUCH-ROUTE` handlers. Identical source
/// is compiled and executed on BOTH AC (`ac.mod/1`) and A2R (`a2r.mod/1`).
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

/// V-03 negative control source: `on RouteTouch` omits `instance.dispatch`.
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
        if last_node >= 0 {
            dispatched = dispatched + 0
        }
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

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn prebuilt_dir_path() -> PathBuf {
    std::env::var_os("PLAN1193_PREBUILT_MODULES")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("D:/autostack/plan-artifacts/plan-1193/modules"))
}

fn prebuilt_root() -> PathBuf {
    let dir = prebuilt_dir_path();
    assert!(
        dir.is_dir(),
        "preparation failure: prebuilt PLAN-1193 module directory `{}` is missing; run \
         `cargo test --test plan1193_topdown_ac_a2r p1193_prepare_prebuilt_modules -- --ignored --nocapture` first",
        dir.display()
    );
    dir
}

struct ScratchDir(PathBuf);

impl ScratchDir {
    fn new(tag: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "plan1193-{tag}-{}-{}",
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

fn stage_assets(root: &Path, atlas_bytes: Option<&[u8]>) {
    let assets = root.join("assets");
    fs::create_dir_all(&assets).unwrap();
    if let Some(bytes) = atlas_bytes {
        fs::write(assets.join("atlas.png"), bytes).unwrap();
    }
}

fn topdown_caps() -> Vec<String> {
    vec![
        PACKAGES_CAPABILITY.to_string(),
        "ac.runtime.text.v1".to_string(),
        CAP_AGE2D_QUERY.to_string(),
        CAP_AGE2D_INPUT.to_string(),
        CAP_AGE2D_SCENE.to_string(),
        CAP_AGE2D_SPRITE.to_string(),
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
        .expect("checked Topdown description")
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
            let floats = |key: &str| -> Vec<f32> {
                row.cpu
                    .iter()
                    .find(|(k, _)| k == key)
                    .and_then(|(_, v)| match v {
                        AgeSceneValue::Floats(f) => Some(f.clone()),
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("row `{}` missing `{key}`", row.name))
            };
            let pos = floats("position");
            let size = floats("size");
            let visible = row
                .cpu
                .iter()
                .find(|(k, _)| k == "visible")
                .and_then(|(_, v)| match v {
                    AgeSceneValue::Bool(b) => Some(*b),
                    _ => None,
                })
                .unwrap_or(true);
            let layer = match row.layer {
                Some(AgeRowLayer::RenderOnly) => Layer::RenderOnly,
                None => Layer::Collision,
            };
            HostRow {
                ordinal,
                world: [pos[0], pos[1]],
                half: [size[0] * 0.5, size[1] * 0.5],
                layer,
                visible,
            }
        })
        .collect()
}

/// Real native Target instance slot (either `AcAssetGuest` or `A2rAssetGuest`).
trait TargetBackend {
    fn deliver(&mut self, msg: &str) -> Result<(), String>;
    fn hits(&self) -> i32;
}

impl TargetBackend for AcAssetGuest {
    fn deliver(&mut self, msg: &str) -> Result<(), String> {
        self.dispatch_message_with_graphics(msg, None)
            .map_err(|e| e.to_string())
    }
    fn hits(&self) -> i32 {
        self.read_i32("hits").expect("AC Target.hits")
    }
}

impl TargetBackend for A2rAssetGuest {
    fn deliver(&mut self, msg: &str) -> Result<(), String> {
        self.dispatch_message_with_graphics(msg, None)
            .map_err(|e| e.to_string())
    }
    fn hits(&self) -> i32 {
        self.read_i32("hits").expect("A2R Target.hits")
    }
}

struct InstanceSlot<T: TargetBackend> {
    binding: CheckedSceneInstance,
    guest: T,
    alive: bool,
    generation: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct DeliveryEvent {
    row: i32,
    row_name: String,
    for_node_index: usize,
    instance_index: usize,
    message: String,
    generation: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RoutingMode {
    Checked,
    WrongInstanceSwap,
    BroadcastAll,
}

/// Shared metered AutoUI host bridging `NeutralGfxHost` + checked
/// `IF-TOPDOWN-TOUCH-ROUTE` (`instance.dispatch`) onto REAL AC or A2R Target guests.
struct MeteredTopdownHost<T: TargetBackend> {
    neutral: NeutralGfxHost,
    total_rows: usize,
    instances: BTreeMap<usize, InstanceSlot<T>>,
    observed_generations: BTreeMap<usize, u32>,
    credits_used: u32,
    budget_tripped: bool,
    mode: RoutingMode,
    deliveries: Vec<DeliveryEvent>,
    refused_budget_calls: u32,
}

impl<T: TargetBackend> MeteredTopdownHost<T> {
    fn new(
        rows: Vec<HostRow>,
        asset_root: &Path,
        bindings: Vec<CheckedSceneInstance>,
        guests: Vec<T>,
    ) -> Self {
        assert_eq!(bindings.len(), guests.len());
        let total_rows = rows.len();
        let mut neutral = NeutralGfxHost::new(rows, asset_root);
        neutral.set_dt(DT);
        let mut instances = BTreeMap::new();
        let mut observed_generations = BTreeMap::new();
        for (binding, guest) in bindings.into_iter().zip(guests.into_iter()) {
            let row = binding.row_ordinal as usize;
            instances.insert(
                row,
                InstanceSlot {
                    binding,
                    guest,
                    alive: true,
                    generation: 1,
                },
            );
            observed_generations.insert(row, 1);
        }
        Self {
            neutral,
            total_rows,
            instances,
            observed_generations,
            credits_used: 0,
            budget_tripped: false,
            mode: RoutingMode::Checked,
            deliveries: Vec::new(),
            refused_budget_calls: 0,
        }
    }

    fn begin_callback(&mut self) {
        self.credits_used = 0;
        self.budget_tripped = false;
    }

    fn sync_observed_generations(&mut self) {
        self.observed_generations.clear();
        for (&row, slot) in &self.instances {
            if slot.alive {
                self.observed_generations.insert(row, slot.generation);
            }
        }
    }

    fn set_target_world_y(&mut self, row: usize, y: f32) {
        let mut rows = self.neutral.rows().to_vec();
        rows[row].world[1] = y;
        let root = PathBuf::new();
        let dt = self.neutral.dt();
        let mut next = NeutralGfxHost::new(rows, root);
        next.set_dt(dt);
        self.neutral = next;
    }

    fn charge(&mut self, symbol: &str) -> Result<(), AgeGfxFault> {
        if self.budget_tripped {
            self.refused_budget_calls += 1;
            return Err(AgeGfxFault::new(
                "credits",
                format!(
                    "callback budget already tripped ({}/{}); sticky refusal for {symbol}",
                    self.credits_used, GFX_CALLBACK_CREDIT_BUDGET
                ),
            ));
        }
        let cost = gfx_by_symbol(symbol)
            .map(|spec| gfx_credit_cost(spec.callee))
            .ok_or_else(|| AgeGfxFault::new("unknown-symbol", format!("unknown gfx op {symbol}")))?;
        if self.credits_used + cost > GFX_CALLBACK_CREDIT_BUDGET {
            self.budget_tripped = true;
            self.refused_budget_calls += 1;
            return Err(AgeGfxFault::new(
                "credits",
                format!(
                    "{symbol} costs {cost} credits ({} + {cost} > {GFX_CALLBACK_CREDIT_BUDGET})",
                    self.credits_used
                ),
            ));
        }
        self.credits_used += cost;
        Ok(())
    }

    fn dispatch_instance(&mut self, args: &[Value]) -> Result<AgeGfxReturn, AgeGfxFault> {
        let (row, message) = match args {
            [Value::I32(row), Value::Str(msg)] => {
                let text = std::str::from_utf8(msg.bytes())
                    .map_err(|_| AgeGfxFault::new("bad-args", "non-utf8 dispatch message"))?;
                (*row, text.to_string())
            }
            _ => {
                return Err(AgeGfxFault::new(
                    "bad-args",
                    "instance.dispatch expects (i32, str)",
                ))
            }
        };
        if row < 0 || (row as usize) >= self.total_rows {
            return Err(AgeGfxFault::new(
                "bad-instance",
                format!("row ordinal {row} out of scene range 0..{}", self.total_rows),
            ));
        }
        let row_idx = row as usize;
        let Some(slot) = self.instances.get(&row_idx) else {
            return Err(AgeGfxFault::new(
                "not-an-instance",
                format!("scene row {row} is not a component instance"),
            ));
        };
        if !slot
            .binding
            .accepted_unit_messages
            .iter()
            .any(|m| m == &message)
        {
            return Err(AgeGfxFault::new(
                "bad-message",
                format!(
                    "instance `{}` ({}) does not declare unit message `{message}`",
                    slot.binding.row_name, slot.binding.target_node
                ),
            ));
        }
        let observed = self.observed_generations.get(&row_idx).copied();
        if !slot.alive || observed != Some(slot.generation) {
            return Err(AgeGfxFault::new(
                "stale-instance",
                format!(
                    "instance `{}` (row {row}) stale: alive={} live_gen={} observed_gen={:?}",
                    slot.binding.row_name, slot.alive, slot.generation, observed
                ),
            ));
        }

        match self.mode {
            RoutingMode::Checked => {
                let slot = self.instances.get_mut(&row_idx).unwrap();
                slot.guest
                    .deliver(&message)
                    .map_err(|e| AgeGfxFault::new("dispatch-failed", e))?;
                self.deliveries.push(DeliveryEvent {
                    row,
                    row_name: slot.binding.row_name.clone(),
                    for_node_index: slot.binding.for_node_index,
                    instance_index: slot.binding.instance_index,
                    message,
                    generation: slot.generation,
                });
                Ok(AgeGfxReturn::Scalar(Value::I32(1)))
            }
            RoutingMode::WrongInstanceSwap => {
                let other_row = if row_idx == 4 { 5 } else { 4 };
                let slot = self.instances.get_mut(&other_row).unwrap();
                slot.guest
                    .deliver(&message)
                    .map_err(|e| AgeGfxFault::new("dispatch-failed", e))?;
                self.deliveries.push(DeliveryEvent {
                    row: other_row as i32,
                    row_name: slot.binding.row_name.clone(),
                    for_node_index: slot.binding.for_node_index,
                    instance_index: slot.binding.instance_index,
                    message,
                    generation: slot.generation,
                });
                Ok(AgeGfxReturn::Scalar(Value::I32(1)))
            }
            RoutingMode::BroadcastAll => {
                let rows: Vec<usize> = self.instances.keys().copied().collect();
                for r in rows {
                    let slot = self.instances.get_mut(&r).unwrap();
                    slot.guest
                        .deliver(&message)
                        .map_err(|e| AgeGfxFault::new("dispatch-failed", e))?;
                    self.deliveries.push(DeliveryEvent {
                        row: r as i32,
                        row_name: slot.binding.row_name.clone(),
                        for_node_index: slot.binding.for_node_index,
                        instance_index: slot.binding.instance_index,
                        message: message.clone(),
                        generation: slot.generation,
                    });
                }
                Ok(AgeGfxReturn::Scalar(Value::I32(self.instances.len() as i32)))
            }
        }
    }
}

struct SharedTopdownHost<T: TargetBackend>(Rc<RefCell<MeteredTopdownHost<T>>>);

impl<T: TargetBackend + 'static> AgeGfxHost for SharedTopdownHost<T> {
    fn dispatch(&mut self, symbol: &str, args: &[Value]) -> Result<AgeGfxReturn, AgeGfxFault> {
        let mut host = self.0.borrow_mut();
        host.charge(symbol)?;
        if symbol == INSTANCE_DISPATCH_SYMBOL {
            return host.dispatch_instance(args);
        }
        let reply = host.neutral.dispatch(symbol, args)?;
        if matches!(symbol, "age.query2d.segment.v1" | "age.query2d.sweep.v1") {
            host.sync_observed_generations();
        }
        Ok(reply)
    }
}

/// Shared non-dispatch metered host for verbatim UI058 A2R Tick execution (V-04/V-05).
struct SharedNeutralHost {
    neutral: Rc<RefCell<NeutralGfxHost>>,
    credits_used: Rc<RefCell<u32>>,
}

impl AgeGfxHost for SharedNeutralHost {
    fn dispatch(&mut self, symbol: &str, args: &[Value]) -> Result<AgeGfxReturn, AgeGfxFault> {
        let cost = gfx_by_symbol(symbol)
            .map(|s| gfx_credit_cost(s.callee))
            .ok_or_else(|| AgeGfxFault::new("unknown-symbol", format!("unknown {symbol}")))?;
        let mut used = self.credits_used.borrow_mut();
        if *used + cost > GFX_CALLBACK_CREDIT_BUDGET {
            return Err(AgeGfxFault::new(
                "credits",
                format!("{symbol} exceeded 32-credit budget"),
            ));
        }
        *used += cost;
        drop(used);
        self.neutral.borrow_mut().dispatch(symbol, args)
    }
}

/// Independent A2R / AC 2:1 + budget + stale + negative-control oracle shared
/// verbatim by both AC (T-02) and A2R (T-04) daily tests.
fn run_dual_backend_touch_oracle<P, T>(
    backend_label: &str,
    description: &AgePackageDescription,
    asset_root: &Path,
    mut player: P,
    mut disabled_player: P,
    mut open_target_pair: impl FnMut() -> (T, T),
    tick_player: impl Fn(&mut P, Box<dyn AgeGfxHost>) -> Result<(), String>,
    dispatch_player: impl Fn(&mut P, &str, Box<dyn AgeGfxHost>) -> Result<(), String>,
    read_player_i32: impl Fn(&P, &str) -> i32,
) where
    T: TargetBackend + 'static,
{
    let bindings = checked_scene_instances(description, "app::main", "Player")
        .expect("checked_scene_instances for Player");
    assert_eq!(bindings.len(), 2, "{backend_label}: two Target instances");
    assert_eq!(bindings[0].row_ordinal, 4);
    assert_eq!(bindings[0].row_name, "target_a");
    assert_eq!(bindings[0].for_node_index, 0);
    assert_eq!(bindings[0].instance_index, 0);
    assert_eq!(bindings[0].accepted_unit_messages, vec!["Touch"]);
    assert_eq!(bindings[1].row_ordinal, 5);
    assert_eq!(bindings[1].row_name, "target_b");
    assert_eq!(bindings[1].for_node_index, 0);
    assert_eq!(bindings[1].instance_index, 1);
    assert_eq!(bindings[1].accepted_unit_messages, vec!["Touch"]);

    let rows = rows_from_description(description);
    let (target_a, target_b) = open_target_pair();
    let host = Rc::new(RefCell::new(MeteredTopdownHost::new(
        rows.clone(),
        asset_root,
        bindings.clone(),
        vec![target_a, target_b],
    )));

    // --- V-01: same author input -> target_a twice, target_b once (A:B = 2:1), miss = 0 ---
    // Phase 1: player at (4.0, 0.0), target_a at (4.0, 2.0) nearest -> hit #1 on target_a
    for step in 0..2 {
        host.borrow_mut().begin_callback();
        host.borrow_mut().neutral.set_input(0, 0.0, 0.0, false);
        tick_player(&mut player, Box::new(SharedTopdownHost(Rc::clone(&host))))
            .unwrap_or_else(|e| panic!("{backend_label} tick target_a #{step}: {e}"));
        assert_eq!(
            host.borrow().credits_used,
            32,
            "{backend_label}: UI058 Life.Tick uses exact 32 credits"
        );
        assert_eq!(read_player_i32(&player, "last_node"), 4);

        host.borrow_mut().begin_callback();
        dispatch_player(
            &mut player,
            "RouteTouch",
            Box::new(SharedTopdownHost(Rc::clone(&host))),
        )
        .unwrap_or_else(|e| panic!("{backend_label} RouteTouch target_a #{step}: {e}"));
        assert_eq!(
            host.borrow().credits_used,
            1,
            "{backend_label}: RouteTouch uses 1 credit"
        );
    }

    // Move target_a out of forward segment (y=-10) so target_b (ordinal 5) is nearest -> hit #1 on target_b
    host.borrow_mut().set_target_world_y(4, -10.0);
    host.borrow_mut().begin_callback();
    host.borrow_mut().neutral.set_input(0, 0.0, 0.0, false);
    tick_player(&mut player, Box::new(SharedTopdownHost(Rc::clone(&host))))
        .expect("tick target_b");
    assert_eq!(read_player_i32(&player, "last_node"), 5);
    host.borrow_mut().begin_callback();
    dispatch_player(
        &mut player,
        "RouteTouch",
        Box::new(SharedTopdownHost(Rc::clone(&host))),
    )
    .expect("RouteTouch target_b");

    // Miss case: move target_b out of segment (y=-10) -> last_node == -1, RouteTouch dispatches 0
    host.borrow_mut().set_target_world_y(5, -10.0);
    host.borrow_mut().begin_callback();
    host.borrow_mut().neutral.set_input(0, 0.0, 0.0, false);
    tick_player(&mut player, Box::new(SharedTopdownHost(Rc::clone(&host))))
        .expect("tick miss");
    assert_eq!(read_player_i32(&player, "last_node"), -1);
    host.borrow_mut().begin_callback();
    dispatch_player(
        &mut player,
        "RouteTouch",
        Box::new(SharedTopdownHost(Rc::clone(&host))),
    )
    .expect("RouteTouch miss");
    assert_eq!(
        host.borrow().credits_used,
        0,
        "{backend_label}: miss skips instance.dispatch (0 credits, 0 dispatch)"
    );

    // Verify exact A:B = 2:1 isolation in REAL native Target instances + host delivery log
    {
        let h = host.borrow();
        assert_eq!(h.instances[&4].guest.hits(), 2, "{backend_label}: target_a hits == 2");
        assert_eq!(h.instances[&5].guest.hits(), 1, "{backend_label}: target_b hits == 1");
        assert_eq!(read_player_i32(&player, "dispatched"), 3);
        assert_eq!(h.deliveries.len(), 3);
        assert_eq!(
            h.deliveries
                .iter()
                .map(|d| (d.row, d.row_name.as_str(), d.for_node_index, d.instance_index))
                .collect::<Vec<_>>(),
            vec![
                (4, "target_a", 0, 0),
                (4, "target_a", 0, 0),
                (5, "target_b", 0, 1),
            ]
        );
    }

    // Restore target_a to (4.0, 2.0) and verify single-callback DirectTouch (11 <= 32 credits)
    host.borrow_mut().set_target_world_y(4, 2.0);
    host.borrow_mut().begin_callback();
    dispatch_player(
        &mut player,
        "DirectTouch",
        Box::new(SharedTopdownHost(Rc::clone(&host))),
    )
    .expect("DirectTouch single-callback <=32 credits");
    assert_eq!(host.borrow().credits_used, 11);
    assert_eq!(host.borrow().instances[&4].guest.hits(), 3);
    assert_eq!(host.borrow().instances[&5].guest.hits(), 1);

    // --- V-02: 32-credit over-budget sticky refusal, identity/lifecycle negatives, next-callback recovery ---
    // Run full 32-credit Life.Tick and DO NOT reset callback budget -> 33rd credit trips sticky refusal
    host.borrow_mut().begin_callback();
    host.borrow_mut().neutral.set_input(0, 0.0, 0.0, false);
    tick_player(&mut player, Box::new(SharedTopdownHost(Rc::clone(&host))))
        .expect("full 32-credit tick before over-budget probe");
    assert_eq!(host.borrow().credits_used, 32);
    let err_budget = dispatch_player(
        &mut player,
        "RouteTouch",
        Box::new(SharedTopdownHost(Rc::clone(&host))),
    )
    .err()
    .expect("33rd credit must be refused");
    assert!(
        err_budget.contains("age-gfx.credits"),
        "{backend_label} budget err: {err_budget}"
    );
    assert!(host.borrow().budget_tripped);
    assert_eq!(host.borrow().instances[&4].guest.hits(), 3, "zero side effect on budget trip");

    // Sticky refusal inside same callback: subsequent charged op also refused with zero side effects
    let err_sticky = dispatch_player(
        &mut player,
        "StickyProbe",
        Box::new(SharedTopdownHost(Rc::clone(&host))),
    )
    .err()
    .expect("sticky refusal must stay active in tripped callback");
    assert!(
        err_sticky.contains("age-gfx.credits"),
        "{backend_label} sticky err: {err_sticky}"
    );
    assert_eq!(host.borrow().instances[&4].guest.hits(), 3, "zero side effect on sticky refusal");
    assert!(host.borrow().refused_budget_calls >= 2);

    // Non-instance row (0 = ground), out-of-range row (99), undeclared message ("NoSuchMsg")
    host.borrow_mut().begin_callback();
    let err_non_inst = dispatch_player(
        &mut player,
        "BadNonInstance",
        Box::new(SharedTopdownHost(Rc::clone(&host))),
    )
    .err()
    .expect("non-instance row refused");
    assert!(err_non_inst.contains("age-gfx.not-an-instance"), "{err_non_inst}");

    host.borrow_mut().begin_callback();
    let err_oob = dispatch_player(
        &mut player,
        "BadOob",
        Box::new(SharedTopdownHost(Rc::clone(&host))),
    )
    .err()
    .expect("out-of-range row refused");
    assert!(err_oob.contains("age-gfx.bad-instance"), "{err_oob}");

    host.borrow_mut().begin_callback();
    let err_msg = dispatch_player(
        &mut player,
        "BadMsg",
        Box::new(SharedTopdownHost(Rc::clone(&host))),
    )
    .err()
    .expect("bad message refused");
    assert!(err_msg.contains("age-gfx.bad-message"), "{err_msg}");

    // Stale instance generation (target_a respawned to gen 2 after query observed gen 1)
    host.borrow_mut().instances.get_mut(&4).unwrap().generation = 2;
    host.borrow_mut().begin_callback();
    let err_stale = dispatch_player(
        &mut player,
        "RouteTouch",
        Box::new(SharedTopdownHost(Rc::clone(&host))),
    )
    .err()
    .expect("stale instance generation refused");
    assert!(err_stale.contains("age-gfx.stale-instance"), "{err_stale}");
    assert_eq!(host.borrow().instances[&4].guest.hits(), 3, "stale refusal has zero side effect");

    // Dead instance refusal
    host.borrow_mut().sync_observed_generations();
    host.borrow_mut().instances.get_mut(&4).unwrap().alive = false;
    host.borrow_mut().begin_callback();
    let err_dead = dispatch_player(
        &mut player,
        "RouteTouch",
        Box::new(SharedTopdownHost(Rc::clone(&host))),
    )
    .err()
    .expect("dead instance refused");
    assert!(err_dead.contains("age-gfx.stale-instance"), "{err_dead}");

    // Clean recovery on next callback once live instance is restored and freshly queried
    host.borrow_mut().instances.get_mut(&4).unwrap().alive = true;
    host.borrow_mut().begin_callback();
    dispatch_player(
        &mut player,
        "DirectTouch",
        Box::new(SharedTopdownHost(Rc::clone(&host))),
    )
    .expect("next-callback clean recovery");
    assert_eq!(
        host.borrow().instances[&4].guest.hits(),
        4,
        "{backend_label}: clean recovery increments target_a to 4"
    );

    // --- V-03 negative controls: wrong-instance, component broadcast, disabled dispatch ---
    let expected_hits = (2, 1);

    // Control 1: wrong-instance swap produces A:B = 1:2 != 2:1
    {
        let (ta, tb) = open_target_pair();
        let wrong_host = Rc::new(RefCell::new(MeteredTopdownHost::new(
            rows.clone(),
            asset_root,
            bindings.clone(),
            vec![ta, tb],
        )));
        wrong_host.borrow_mut().mode = RoutingMode::WrongInstanceSwap;
        for _ in 0..2 {
            wrong_host.borrow_mut().begin_callback();
            tick_player(&mut player, Box::new(SharedTopdownHost(Rc::clone(&wrong_host)))).unwrap();
            wrong_host.borrow_mut().begin_callback();
            dispatch_player(&mut player, "RouteTouch", Box::new(SharedTopdownHost(Rc::clone(&wrong_host)))).unwrap();
        }
        wrong_host.borrow_mut().set_target_world_y(4, -10.0);
        wrong_host.borrow_mut().begin_callback();
        tick_player(&mut player, Box::new(SharedTopdownHost(Rc::clone(&wrong_host)))).unwrap();
        wrong_host.borrow_mut().begin_callback();
        dispatch_player(&mut player, "RouteTouch", Box::new(SharedTopdownHost(Rc::clone(&wrong_host)))).unwrap();
        let actual = (
            wrong_host.borrow().instances[&4].guest.hits(),
            wrong_host.borrow().instances[&5].guest.hits(),
        );
        assert_eq!(actual, (1, 2));
        assert_ne!(actual, expected_hits, "wrong-instance control fails oracle");
    }

    // Control 2: component-level broadcast produces A:B = 3:3 != 2:1
    {
        let (ta, tb) = open_target_pair();
        let bcast_host = Rc::new(RefCell::new(MeteredTopdownHost::new(
            rows.clone(),
            asset_root,
            bindings.clone(),
            vec![ta, tb],
        )));
        bcast_host.borrow_mut().mode = RoutingMode::BroadcastAll;
        for _ in 0..2 {
            bcast_host.borrow_mut().begin_callback();
            tick_player(&mut player, Box::new(SharedTopdownHost(Rc::clone(&bcast_host)))).unwrap();
            bcast_host.borrow_mut().begin_callback();
            dispatch_player(&mut player, "RouteTouch", Box::new(SharedTopdownHost(Rc::clone(&bcast_host)))).unwrap();
        }
        bcast_host.borrow_mut().set_target_world_y(4, -10.0);
        bcast_host.borrow_mut().begin_callback();
        tick_player(&mut player, Box::new(SharedTopdownHost(Rc::clone(&bcast_host)))).unwrap();
        bcast_host.borrow_mut().begin_callback();
        dispatch_player(&mut player, "RouteTouch", Box::new(SharedTopdownHost(Rc::clone(&bcast_host)))).unwrap();
        let actual = (
            bcast_host.borrow().instances[&4].guest.hits(),
            bcast_host.borrow().instances[&5].guest.hits(),
        );
        assert_eq!(actual, (3, 3));
        assert_ne!(actual, expected_hits, "broadcast control fails oracle");
    }

    // Control 3: disabled dispatch produces A:B = 0:0 != 2:1
    {
        let (ta, tb) = open_target_pair();
        let disabled_host = Rc::new(RefCell::new(MeteredTopdownHost::new(
            rows,
            asset_root,
            bindings,
            vec![ta, tb],
        )));
        for _ in 0..2 {
            disabled_host.borrow_mut().begin_callback();
            tick_player(
                &mut disabled_player,
                Box::new(SharedTopdownHost(Rc::clone(&disabled_host))),
            )
            .unwrap();
            disabled_host.borrow_mut().begin_callback();
            dispatch_player(
                &mut disabled_player,
                "RouteTouch",
                Box::new(SharedTopdownHost(Rc::clone(&disabled_host))),
            )
            .unwrap();
        }
        disabled_host.borrow_mut().set_target_world_y(4, -10.0);
        disabled_host.borrow_mut().begin_callback();
        tick_player(
            &mut disabled_player,
            Box::new(SharedTopdownHost(Rc::clone(&disabled_host))),
        )
        .unwrap();
        disabled_host.borrow_mut().begin_callback();
        dispatch_player(
            &mut disabled_player,
            "RouteTouch",
            Box::new(SharedTopdownHost(Rc::clone(&disabled_host))),
        )
        .unwrap();
        let actual = (
            disabled_host.borrow().instances[&4].guest.hits(),
            disabled_host.borrow().instances[&5].guest.hits(),
        );
        assert_eq!(actual, (0, 0));
        assert!(disabled_host.borrow().deliveries.is_empty());
        assert_ne!(actual, expected_hits, "disabled-dispatch control fails oracle");
    }
}

/// Explicit pre-test build stage (never run inside daily tests).
/// Compiles ALL AC (`ac.mod/1`) and A2R (`a2r.mod/1`, real Rust generation +
/// real `rustc` cdylib) Topdown modules into `PLAN1193_PREBUILT_MODULES`.
#[test]
#[ignore = "explicit pre-test build stage: compile AC and A2R Topdown modules into PLAN1193_PREBUILT_MODULES (Plan 1193)"]
fn p1193_prepare_prebuilt_modules() {
    let t0 = Instant::now();
    assert_eq!(sha256_hex(VERBATIM_UI058_MAIN_AT.as_bytes()), VERBATIM_UI058_SHA256);
    assert_eq!(sha256_hex(VERBATIM_ATLAS_PNG), EXPECTED_ATLAS_SHA256);

    let dir = prebuilt_dir_path();
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let assets = ScratchDir::new("prep-assets");
    stage_assets(assets.path(), Some(VERBATIM_ATLAS_PNG));

    // 1. A2R verbatim UI058 (load_atlas + load_missing) — W-A2R (T-03)
    let ui058_sources = vec![("main".to_string(), VERBATIM_UI058_MAIN_AT.to_string())];
    let a2r_ui058_atlas = A2rAssetModule::build_topdown(
        ui058_sources.clone(),
        "main",
        Some("Player"),
        &dir.join("a2r-ui058-atlas"),
        Some("load_atlas"),
    )
    .expect("build a2r-ui058-atlas");
    let _ = A2rAssetGuest::open_topdown(a2r_ui058_atlas, assets.path())
        .expect("freeze a2r-ui058-atlas asset manifest");

    let a2r_ui058_missing = A2rAssetModule::build_topdown(
        ui058_sources,
        "main",
        Some("Player"),
        &dir.join("a2r-ui058-missing"),
        Some("load_missing"),
    )
    .expect("build a2r-ui058-missing");
    let _ = A2rAssetGuest::open_topdown(a2r_ui058_missing, assets.path())
        .expect("freeze a2r-ui058-missing asset manifest");

    // 2. AC touch routing modules — W-TOUCH AC (T-02)
    let touch_sources = vec![("main".to_string(), TOPDOWN_TOUCH_MAIN_AT.to_string())];
    let disabled_sources = vec![("main".to_string(), TOPDOWN_TOUCH_DISABLED_AT.to_string())];
    let touch_desc = compile_description(TOPDOWN_TOUCH_MAIN_AT);
    let disabled_desc = compile_description(TOPDOWN_TOUCH_DISABLED_AT);
    let ac_touch_player = AcAssetModule::build_topdown(
        touch_sources.clone(),
        "main",
        Some("Player"),
        &dir.join("ac-touch-player"),
        Some("load_atlas"),
    )
    .expect("build ac-touch-player");
    let _ = AcAssetGuest::open_topdown(ac_touch_player, assets.path(), &touch_desc)
        .expect("freeze ac-touch-player asset manifest");

    let ac_touch_target = AcAssetModule::build_topdown(
        touch_sources.clone(),
        "main",
        Some("Target"),
        &dir.join("ac-touch-target"),
        None,
    )
    .expect("build ac-touch-target");
    let _ = AcAssetGuest::open_topdown(ac_touch_target, assets.path(), &touch_desc)
        .expect("freeze ac-touch-target asset manifest");

    let ac_touch_disabled = AcAssetModule::build_topdown(
        disabled_sources.clone(),
        "main",
        Some("Player"),
        &dir.join("ac-touch-disabled"),
        None,
    )
    .expect("build ac-touch-disabled");
    let _ = AcAssetGuest::open_topdown(ac_touch_disabled, assets.path(), &disabled_desc)
        .expect("freeze ac-touch-disabled asset manifest");

    // 3. A2R touch routing modules — W-TOUCH A2R (T-04)
    let a2r_touch_player = A2rAssetModule::build_topdown(
        touch_sources.clone(),
        "main",
        Some("Player"),
        &dir.join("a2r-touch-player"),
        Some("load_atlas"),
    )
    .expect("build a2r-touch-player");
    let _ = A2rAssetGuest::open_topdown(a2r_touch_player, assets.path())
        .expect("freeze a2r-touch-player asset manifest");

    let a2r_touch_target = A2rAssetModule::build_topdown(
        touch_sources,
        "main",
        Some("Target"),
        &dir.join("a2r-touch-target"),
        None,
    )
    .expect("build a2r-touch-target");
    let _ = A2rAssetGuest::open_topdown(a2r_touch_target, assets.path())
        .expect("freeze a2r-touch-target asset manifest");

    let a2r_touch_disabled = A2rAssetModule::build_topdown(
        disabled_sources,
        "main",
        Some("Player"),
        &dir.join("a2r-touch-disabled"),
        None,
    )
    .expect("build a2r-touch-disabled");
    let _ = A2rAssetGuest::open_topdown(a2r_touch_disabled, assets.path())
        .expect("freeze a2r-touch-disabled asset manifest");

    println!(
        "PLAN1193_PREP_COMPLETE dir={} ms={}",
        dir.display(),
        t0.elapsed().as_millis()
    );
}

/// Daily Test 1 (T-03 / W-A2R, V-04 + V-05 + V-06):
/// Verbatim UI058 `main.at` + `atlas.png` running in precompiled A2R cdylib
/// (zero `rustc`, zero VM) with real AutoUI wgpu `SurfaceRuntime` GPU sprite
/// rendering, pixel proof at Tick 1 vs Tick 35, and negative/recovery checks.
#[test]
fn v04_v05_v06_a2r_ui058_png_strings_real_gpu_host_and_recovery() {
    let t0 = Instant::now();
    let modules = prebuilt_root();
    assert_eq!(
        sha256_hex(VERBATIM_UI058_MAIN_AT.as_bytes()),
        VERBATIM_UI058_SHA256,
        "verbatim UI058 main.at SHA-256 pinned"
    );
    assert_eq!(sha256_hex(VERBATIM_ATLAS_PNG), EXPECTED_ATLAS_SHA256);

    let assets = ScratchDir::new("ui058-ok");
    stage_assets(assets.path(), Some(VERBATIM_ATLAS_PNG));
    let sources = vec![("main".to_string(), VERBATIM_UI058_MAIN_AT.to_string())];
    let description = compile_description(VERBATIM_UI058_MAIN_AT);

    // V-04: load precompiled A2R cdylib + verify package-level atlas & author-call load_atlas()
    let module = A2rAssetModule::load_topdown(
        sources.clone(),
        "main",
        &modules.join("a2r-ui058-atlas"),
    )
    .expect("load prebuilt a2r-ui058-atlas");
    let module_sha = module.module_sha256().to_string();
    assert_eq!(module_sha.len(), 64);

    let mut guest = A2rAssetGuest::open_topdown(Rc::clone(&module), assets.path())
        .expect("open A2R UI058 guest");
    let admitted = guest
        .admitted_image("assets/atlas.png")
        .expect("package-level let atlas = image2d.png(...) admitted");
    assert_eq!(admitted.sha256, EXPECTED_ATLAS_SHA256);
    assert_eq!(admitted.byte_length, EXPECTED_ATLAS_LEN);
    assert_eq!((admitted.width, admitted.height), (EXPECTED_ATLAS_W, EXPECTED_ATLAS_H));

    // Author-call `pub fn load_atlas() i32` via `a2r.hook.result.v1`
    let hook_bytes = guest
        .run_graphics_hook_i32(None)
        .expect("a2r.hook.result.v1 load_atlas");
    assert_eq!(hook_bytes, EXPECTED_ATLAS_LEN);

    // V-04 + V-05: 40-tick trajectory on verbatim UI058 with NeutralGfxHost + real wgpu GPU surface
    let rows = rows_from_description(&description);
    let mut neutral = NeutralGfxHost::new(rows, assets.path());
    neutral.set_dt(DT);
    let neutral = Rc::new(RefCell::new(neutral));
    let credits_used = Rc::new(RefCell::new(0u32));

    let gpu = GpuDevice::new().expect("real wgpu GpuDevice");
    let image_data = decode_png_bytes(VERBATIM_ATLAS_PNG, &admitted.sha256)
        .expect("decode admitted verbatim atlas.png");
    let mut g2d = Game2dContent::simple(&gpu, Color::rgb(0.05, 0.05, 0.08));
    g2d.sprite_store
        .get_or_upload(&gpu, &admitted.sha256, &image_data)
        .expect("upload admitted atlas.png to GPU SpriteStore");
    assert_eq!(g2d.sprite_store.created, 1);

    let mut runtime = SurfaceRuntime::new(gpu).expect("SurfaceRuntime");
    let surface = runtime
        .add_surface([256.0, 128.0], SurfaceContent::Game2d(Box::new(g2d)))
        .expect("add Game2d surface");
    runtime.add_view(surface, true).expect("add view");

    let mut tick1_pos = [0.0f32; 2];
    let mut tick35_pos = [0.0f32; 2];
    let mut tick1_pixel_at_t1 = [0u8; 4];
    let mut tick1_pixel_at_t35 = [0u8; 4];
    let mut tick35_pixel_at_t1 = [0u8; 4];
    let mut tick35_pixel_at_t35 = [0u8; 4];

    for tick in 1..=40 {
        *credits_used.borrow_mut() = 0;
        neutral.borrow_mut().clear_tick_observations();
        neutral.borrow_mut().set_input(0, 1.0, 0.0, false);
        guest
            .tick_with_graphics(Box::new(SharedNeutralHost {
                neutral: Rc::clone(&neutral),
                credits_used: Rc::clone(&credits_used),
            }))
            .unwrap_or_else(|e| panic!("UI058 A2R tick {tick} failed: {e}"));
        assert_eq!(*credits_used.borrow(), 32, "UI058 tick {tick} exact 32 credits");

        let n = neutral.borrow();
        assert_eq!(n.publishes().len(), 1, "tick {tick}: one render2d.spawn");
        assert_eq!(n.frames().len(), 1, "tick {tick}: one render2d.frame");
        let pub_ev = &n.publishes()[0];
        let frm_ev = &n.frames()[0];
        assert_eq!(pub_ev.leaf, "player", "V-04 spawn leaf string preserved");
        assert_eq!(
            frm_ev.image, "assets/atlas.png",
            "V-04 frame image string preserved"
        );
        assert_eq!(frm_ev.token, pub_ev.token);
        assert_eq!((frm_ev.ordinal, frm_ev.flip), (0, 0));

        let last_node = guest.read_i32("last_node").expect("last_node");
        if tick == 1 {
            assert_eq!(last_node, 4, "tick 1 segment sees target_a (4)");
            tick1_pos = [pub_ev.x, pub_ev.y];
        } else if tick == 35 {
            assert!((pub_ev.x - 8.6).abs() < 1e-3, "tick 35 stops at wall_a x=8.6, got {}", pub_ev.x);
            tick35_pos = [pub_ev.x, pub_ev.y];
        } else if tick >= 36 {
            assert_eq!(last_node, -2, "tick {tick} blocked against wall_a -> last_node=-2");
            assert!((pub_ev.x - 8.6).abs() < 1e-3);
        }

        // Render real GPU sprite at Tick 1 and Tick 35 from the A2R guest's published coordinates
        if tick == 1 || tick == 35 {
            let sx = pub_ev.x * 20.0;
            let sy = 64.0 - pub_ev.y * 20.0;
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
                .expect("update Game2d sprites");
            runtime.frame(None, &Default::default()).expect("GPU frame");
            let p_at_t1 = runtime
                .probe_pixel(surface, [tick1_pos[0] * 20.0, 64.0])
                .expect("probe t1");
            let p_at_t35 = runtime
                .probe_pixel(surface, [8.6 * 20.0, 64.0])
                .expect("probe t35");
            if tick == 1 {
                tick1_pixel_at_t1 = p_at_t1;
                tick1_pixel_at_t35 = p_at_t35;
            } else {
                tick35_pixel_at_t1 = p_at_t1;
                tick35_pixel_at_t35 = p_at_t35;
            }
        }
    }
    // Verify real GPU sprite moved from Tick 1 position to Tick 35 wall-stop position!
    assert_ne!(
        tick1_pixel_at_t1, tick1_pixel_at_t35,
        "GPU Tick 1 renders atlas sprite at start (t1={tick1_pixel_at_t1:?} vs clear={tick1_pixel_at_t35:?})"
    );
    assert_ne!(
        tick35_pixel_at_t35, tick35_pixel_at_t1,
        "GPU Tick 35 moves atlas sprite to wall stop x=8.6 (t35={tick35_pixel_at_t35:?} vs clear={tick35_pixel_at_t1:?})"
    );
    assert_eq!(
        tick1_pixel_at_t1, tick35_pixel_at_t35,
        "same atlas frame 0 texel painted at both player positions"
    );

    // V-06: bad-type refusal, missing PNG refusal, corrupt PNG refusal, author-call missing refusal,
    // tampered manifest/identity refusal, and same-entry recovery
    let bad_type_units = vec![PackageModuleInput {
        package: "app".into(),
        version: "1.0.0".into(),
        id: "main".into(),
        source: "let bad = image2d.png(123)\nnode Main { view-2d { shape2d q { kind: quad position: (0.0, 0.0) size: (1.0, 1.0) } } }\n".into(),
        provider: None,
    }];
    let bad_type_err = compile_age_package(
        &bad_type_units,
        "app::main",
        LegacyWidgetAlias::Reject,
        &topdown_caps(),
    )
    .err()
    .expect("bad-type image2d.png(123) must be named rejected");
    assert!(
        !bad_type_err.is_empty(),
        "bad-type image2d.png(123) yields named diagnostics"
    );

    let missing_dir = ScratchDir::new("ui058-missing");
    stage_assets(missing_dir.path(), None);
    let err_missing = A2rAssetGuest::open_topdown(Rc::clone(&module), missing_dir.path())
        .err()
        .expect("missing atlas.png refused");
    assert!(!err_missing.is_empty());

    let corrupt_dir = ScratchDir::new("ui058-corrupt");
    stage_assets(corrupt_dir.path(), Some(b"not-a-valid-png-payload"));
    let err_corrupt = A2rAssetGuest::open_topdown(Rc::clone(&module), corrupt_dir.path())
        .err()
        .expect("corrupt atlas.png refused");
    assert!(!err_corrupt.is_empty());

    // Author-call `load_missing()` refuses missing PNG while keeping guest alive
    let missing_hook_mod = A2rAssetModule::load_topdown(
        sources.clone(),
        "main",
        &modules.join("a2r-ui058-missing"),
    )
    .expect("load prebuilt a2r-ui058-missing");
    let missing_hook_guest = A2rAssetGuest::open_topdown(missing_hook_mod, assets.path())
        .expect("open guest with valid package atlas");
    let err_hook = missing_hook_guest
        .run_graphics_hook_i32(None)
        .err()
        .expect("load_missing hook refused");
    assert!(!err_hook.to_string().is_empty());

    // Tampered manifest identity refusal (wrong PNG bytes -> manifest mismatch)
    let wrong_png_dir = ScratchDir::new("ui058-wrong-png");
    let alt_png = agp::assets::encode_png_rgba(4, 4, &vec![255u8; 4 * 4 * 4]).unwrap();
    stage_assets(wrong_png_dir.path(), Some(&alt_png));
    let err_identity = A2rAssetGuest::open_topdown(Rc::clone(&module), wrong_png_dir.path())
        .err()
        .expect("wrong PNG identity refused against frozen .a2r-assets.json manifest");
    assert!(
        err_identity.contains("differs from the manifest"),
        "expected manifest identity refusal, got: {err_identity}"
    );

    // Same-entry recovery after restoring verbatim atlas.png in the previously-failed directory
    stage_assets(corrupt_dir.path(), Some(VERBATIM_ATLAS_PNG));
    let recovered = A2rAssetGuest::open_topdown(Rc::clone(&module), corrupt_dir.path())
        .expect("same-entry recovery with restored verbatim atlas.png");
    assert_eq!(
        recovered.run_graphics_hook_i32(None).expect("recovered load_atlas"),
        EXPECTED_ATLAS_LEN
    );

    println!(
        "PLAN1193_TIMING test=v04_v05_v06_a2r_ui058_png_strings_real_gpu_host_and_recovery \
         ms={} module_sha={} tick1=({:.3},{:.3}) tick35=({:.3},{:.3}) gpu_sprite={:?}",
        t0.elapsed().as_millis(),
        &module_sha[..12],
        tick1_pos[0],
        tick1_pos[1],
        tick35_pos[0],
        tick35_pos[1],
        tick35_pixel_at_t35
    );
}

/// Daily Test 2 (T-02 / W-TOUCH AC, V-01 + V-02 + V-03):
/// Real precompiled AC (`ac.mod/1`, `ac.host.table/6`) Player + 2x isolated Target
/// guests via AutoUI `AcAssetModule::load_topdown` / `AcAssetGuest::open_topdown`.
#[test]
fn v01_v02_v03_ac_driver_touch_routing_2_to_1_budget_stale_and_controls() {
    let t0 = Instant::now();
    let modules = prebuilt_root();
    let assets = ScratchDir::new("ac-touch");
    stage_assets(assets.path(), Some(VERBATIM_ATLAS_PNG));

    let touch_sources = vec![("main".to_string(), TOPDOWN_TOUCH_MAIN_AT.to_string())];
    let disabled_sources = vec![("main".to_string(), TOPDOWN_TOUCH_DISABLED_AT.to_string())];
    let description = compile_description(TOPDOWN_TOUCH_MAIN_AT);
    let disabled_desc = compile_description(TOPDOWN_TOUCH_DISABLED_AT);

    let player_mod = AcAssetModule::load_topdown(
        touch_sources.clone(),
        "main",
        &modules.join("ac-touch-player"),
    )
    .expect("load ac-touch-player");
    assert_eq!(
        player_mod.table_abi(),
        Some(acmod_host::INSTANCE_DISPATCH_TABLE_ABI_NAME),
        "AC Player binds ac.host.table/6"
    );
    let target_mod = AcAssetModule::load_topdown(
        touch_sources,
        "main",
        &modules.join("ac-touch-target"),
    )
    .expect("load ac-touch-target");
    let disabled_mod = AcAssetModule::load_topdown(
        disabled_sources,
        "main",
        &modules.join("ac-touch-disabled"),
    )
    .expect("load ac-touch-disabled");

    let mut player = AcAssetGuest::open_topdown(Rc::clone(&player_mod), assets.path(), &description)
        .expect("open AC Player");
    let admitted = player
        .admitted_image("assets/atlas.png")
        .expect("AC Player admitted verbatim atlas.png");
    assert_eq!(admitted.sha256, EXPECTED_ATLAS_SHA256);
    assert_eq!(
        player.run_graphics_hook_i32(None).expect("AC load_atlas"),
        EXPECTED_ATLAS_LEN
    );
    let disabled_player =
        AcAssetGuest::open_topdown(Rc::clone(&disabled_mod), assets.path(), &disabled_desc)
            .expect("open AC disabled Player");

    run_dual_backend_touch_oracle(
        "AC",
        &description,
        assets.path(),
        player,
        disabled_player,
        || {
            let ta = AcAssetGuest::open_topdown(Rc::clone(&target_mod), assets.path(), &description)
                .expect("open AC target_a");
            let tb = AcAssetGuest::open_topdown(Rc::clone(&target_mod), assets.path(), &description)
                .expect("open AC target_b");
            (ta, tb)
        },
        |p, host| p.tick_with_graphics(host).map_err(|e| e.to_string()),
        |p, msg, host| {
            p.dispatch_message_with_graphics(msg, Some(host))
                .map_err(|e| e.to_string())
        },
        |p, cell| p.read_i32(cell).unwrap(),
    );

    println!(
        "PLAN1193_TIMING test=v01_v02_v03_ac_driver_touch_routing_2_to_1_budget_stale_and_controls \
         ms={} player_sha={} target_sha={}",
        t0.elapsed().as_millis(),
        &player_mod.module_sha256_str()[..12],
        &target_mod.module_sha256_str()[..12]
    );
}

/// Daily Test 3 (T-04 / W-TOUCH A2R, V-01 + V-02 + V-03):
/// Real precompiled A2R (`a2r.mod/1`, Rust + `rustc` cdylib) Player + 2x isolated
/// per-DLL Target guests executing the EXACT SAME author source and oracle as AC.
#[test]
fn v01_v02_v03_a2r_driver_touch_routing_2_to_1_budget_stale_and_controls() {
    let t0 = Instant::now();
    let modules = prebuilt_root();
    let assets = ScratchDir::new("a2r-touch");
    stage_assets(assets.path(), Some(VERBATIM_ATLAS_PNG));

    let touch_sources = vec![("main".to_string(), TOPDOWN_TOUCH_MAIN_AT.to_string())];
    let disabled_sources = vec![("main".to_string(), TOPDOWN_TOUCH_DISABLED_AT.to_string())];
    let description = compile_description(TOPDOWN_TOUCH_MAIN_AT);

    let player_mod = A2rAssetModule::load_topdown(
        touch_sources.clone(),
        "main",
        &modules.join("a2r-touch-player"),
    )
    .expect("load a2r-touch-player");
    let target_mod = A2rAssetModule::load_topdown(
        touch_sources,
        "main",
        &modules.join("a2r-touch-target"),
    )
    .expect("load a2r-touch-target");
    let disabled_mod = A2rAssetModule::load_topdown(
        disabled_sources,
        "main",
        &modules.join("a2r-touch-disabled"),
    )
    .expect("load a2r-touch-disabled");

    let player = A2rAssetGuest::open_topdown(Rc::clone(&player_mod), assets.path())
        .expect("open A2R Player");
    let admitted = player
        .admitted_image("assets/atlas.png")
        .expect("A2R Player admitted verbatim atlas.png");
    assert_eq!(admitted.sha256, EXPECTED_ATLAS_SHA256);
    assert_eq!(
        player.run_graphics_hook_i32(None).expect("A2R load_atlas"),
        EXPECTED_ATLAS_LEN
    );
    let disabled_player = A2rAssetGuest::open_topdown(Rc::clone(&disabled_mod), assets.path())
        .expect("open A2R disabled Player");

    run_dual_backend_touch_oracle(
        "A2R",
        &description,
        assets.path(),
        player,
        disabled_player,
        || {
            let ta = A2rAssetGuest::open_topdown(Rc::clone(&target_mod), assets.path())
                .expect("open A2R target_a");
            let tb = A2rAssetGuest::open_topdown(Rc::clone(&target_mod), assets.path())
                .expect("open A2R target_b");
            (ta, tb)
        },
        |p, host| p.tick_with_graphics(host).map_err(|e| e.to_string()),
        |p, msg, host| {
            p.dispatch_message_with_graphics(msg, Some(host))
                .map_err(|e| e.to_string())
        },
        |p, cell| p.read_i32(cell).unwrap(),
    );

    println!(
        "PLAN1193_TIMING test=v01_v02_v03_a2r_driver_touch_routing_2_to_1_budget_stale_and_controls \
         ms={} player_sha={} target_sha={}",
        t0.elapsed().as_millis(),
        &player_mod.module_sha256()[..12],
        &target_mod.module_sha256()[..12]
    );
}
