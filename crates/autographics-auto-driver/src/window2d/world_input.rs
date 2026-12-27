//! Opt-in presentation controller. Only released construction anchors enter the simulation.
use super::super::builder_hud;
use super::super::{
    compute_stretch_viewport, frame_uv, TileMapV2Camera, Window2dSession, WorldDisplayConfig,
};
use super::{builder::Builder, BuilderConfig, FixedCommand, FixedSimulation, Input, State};
use agp::gameplay2d::{ControlKind2d, UiRect2d};
use serde::Deserialize;
use std::collections::BTreeSet;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldInputConfig {
    /// Half-open cell bounds. The fixed_v1 argument packs two signed byte coordinates.
    pub bounds: [i32; 4],
    pub footprint: [i32; 2],
    pub command: String,
    pub min_zoom: f32,
    pub max_zoom: f32,
    pub display: Option<WorldDisplayConfig>,
    pub builder: Option<BuilderConfig>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum WorldPointer {
    Move { position: [f32; 2] },
    LeftDown,
    LeftUp,
    MiddleDown,
    MiddleUp,
    Wheel { lines: f32 },
    Cancel,
    Leave,
}

#[derive(Default)]
struct Stroke {
    last: Option<[i32; 2]>,
    anchors: Vec<[i32; 2]>,
    seen: BTreeSet<[i32; 2]>,
}

impl Stroke {
    fn extend(&mut self, cell: [i32; 2], stride: [i32; 2]) {
        let from = self.last.unwrap_or(cell);
        let dx = (cell[0] - from[0]) / stride[0];
        let dy = (cell[1] - from[1]) / stride[1];
        let steps = dx.abs().max(dy.abs());
        if self.anchors.is_empty() {
            self.last = Some(cell);
            self.seen.insert(cell);
            self.anchors.push(cell);
        }
        for i in 1..=steps {
            // Integer nearest-point interpolation. Neither the frame rate nor a long
            // jump between two cursor samples should leave gaps in a straight row.
            let offset = |d: i32| d.signum() * ((i * d.abs() + steps / 2) / steps);
            let next = [
                from[0] + offset(dx) * stride[0],
                from[1] + offset(dy) * stride[1],
            ];
            self.last = Some(next);
            if self.seen.insert(next) {
                self.anchors.push(next);
            }
        }
    }
}

pub(super) struct WorldController {
    pub(super) config: WorldInputConfig,
    pub(super) builder: Option<Builder>,
    zoom: f32,
    pointer: Option<[f32; 2]>,
    pan: Option<[f32; 2]>,
    stroke: Stroke,
}

impl WorldController {
    pub(super) fn new(
        config: &WorldInputConfig,
        commands: &[String],
        initial: &State,
    ) -> Result<Self, String> {
        let [l, t, r, b] = config.bounds;
        let [w, h] = config.footprint;
        if l < -128
            || t < -128
            || r > 128
            || b > 128
            || l >= r
            || t >= b
            || w < 1
            || h < 1
            || w > r - l
            || h > b - t
            || !(0.0 < config.min_zoom
                && config.min_zoom <= 1.0
                && config.max_zoom >= 1.0
                && config.max_zoom.is_finite())
            || !commands.contains(&config.command)
        {
            return Err("invalid world_input bounds, footprint, zoom or command".into());
        }
        if let Some(display) = &config.display {
            display.validate()?
        }
        Ok(Self {
            config: config.clone(),
            builder: config
                .builder
                .as_ref()
                .map(|spec| Builder::new(spec, config, commands, initial))
                .transpose()?,
            zoom: 1.0,
            pointer: None,
            pan: None,
            stroke: Stroke::default(),
        })
    }

    pub(super) fn preview(&self) -> &[[i32; 2]] {
        &self.stroke.anchors
    }

    pub(super) fn cancel(&mut self, leave: bool) {
        self.stroke = Stroke::default();
        self.pan = None;
        if let Some(b) = &mut self.builder {
            b.hover_cell = None;
            b.outside = false;
            b.hovered = None;
        }
        if leave {
            self.pointer = None;
        }
    }

    fn clamp(&self, cam: &mut TileMapV2Camera, tile: [f32; 2], visible: [f32; 4]) {
        let [left, top, right, bottom] = self.config.bounds;
        let fit = |v: f32, span: f32, min: f32, max: f32| {
            if span >= max - min {
                (min + max - span) * 0.5
            } else {
                v.clamp(min, max - span)
            }
        };
        // The map fills the physical target. Only its unobscured portion
        // must fit: clamping the entire target strands cells behind black bars.
        let [x, y, w, h] = visible;
        let dx = x * cam.width;
        let dy = y * cam.height;
        cam.left = fit(
            cam.left + dx,
            w * cam.width,
            left as f32 * tile[0],
            right as f32 * tile[0],
        ) - dx;
        cam.top = fit(
            cam.top + dy,
            h * cam.height,
            top as f32 * tile[1],
            bottom as f32 * tile[1],
        ) - dy;
    }
}

impl FixedSimulation {
    pub(super) fn stroke_command(
        &self,
        action: &str,
        index: usize,
        [x, y]: [i32; 2],
    ) -> Result<FixedCommand, String> {
        Ok(FixedCommand {
            session: self.schedule.session,
            target_tick: self
                .schedule
                .clock
                .tick()
                .checked_add(1)
                .ok_or("world tick overflow")?,
            seq: self
                .schedule
                .last_seq
                .checked_add(index as u64 + 1)
                .ok_or("world sequence overflow")?,
            action: action.to_string(),
            arg: Some((y + 128) * 256 + x + 128),
        })
    }
    fn send_stroke(&mut self) -> Result<(), String> {
        let control = self.world.as_ref().unwrap();
        if control.stroke.anchors.is_empty() {
            return Ok(());
        }
        let action = control.config.command.clone();
        let remove = control
            .builder
            .as_ref()
            .is_some_and(|b| b.selected == b.cards.len());
        let anchors = if remove {
            let cells = self.removal_cells();
            self.world.as_mut().unwrap().cancel(false);
            cells?
        } else {
            std::mem::take(&mut self.world.as_mut().unwrap().stroke).anchors
        };
        // Reserve the sequence range before enqueuing the first command.
        self.schedule
            .last_seq
            .checked_add(anchors.len() as u64)
            .ok_or("world sequence overflow")?;
        for cell in anchors {
            let cmd = self.stroke_command(&action, 0, cell)?;
            self.submit(Input::QueueCommand(cmd))?;
        }
        Ok(())
    }
}

// Intersect the entire pointer segment with a visible rectangle. Windows may
// coalesce moves, so checking just the last sampled point misses narrow controls.
fn crosses_ui(from: [f32; 2], to: [f32; 2], rect: UiRect2d, clip: Option<[f32; 4]>) -> bool {
    let mut lo = [rect.x, rect.y];
    let mut hi = [rect.x + rect.w, rect.y + rect.h];
    if let Some([x, y, w, h]) = clip {
        lo = [lo[0].max(x), lo[1].max(y)];
        hi = [hi[0].min(x + w), hi[1].min(y + h)];
    }
    let (mut enter, mut exit) = (0.0_f32, 1.0_f32);
    for axis in 0..2 {
        if hi[axis] <= lo[axis] {
            return false;
        }
        let delta = to[axis] - from[axis];
        if delta == 0.0 {
            if !(lo[axis]..=hi[axis]).contains(&from[axis]) {
                return false;
            }
        } else {
            let a = (lo[axis] - from[axis]) / delta;
            let b = (hi[axis] - from[axis]) / delta;
            enter = enter.max(a.min(b));
            exit = exit.min(a.max(b));
        }
    }
    enter <= exit
}

impl Window2dSession {
    fn world_visible_fraction(&self) -> [f32; 4] {
        let [w, h] = self.viewport.map(|v| v.max(1) as f32);
        let [x, y, rw, rh] = compute_stretch_viewport(
            self.base_viewport,
            self.viewport,
            self.stretch_mode,
            self.stretch_aspect,
        )
        .render_rect_px;
        let l = (x / w).max(0.0);
        let t = (y / h).max(0.0);
        let edge = if self
            .fixed
            .as_ref()
            .and_then(|f| f.world.as_ref())
            .is_some_and(|c| c.builder.is_some())
        {
            1.0 - builder_hud::sidebar_width(self.viewport) / w
        } else {
            1.0
        };
        [
            l,
            t,
            (((x + rw) / w).min(edge) - l).max(0.0),
            ((y + rh) / h).min(1.0) - t,
        ]
    }

    pub fn has_world_input(&self) -> bool {
        self.fixed.as_ref().is_some_and(|f| f.world.is_some())
    }

    pub(in crate::window2d) fn init_world_input(&mut self) -> Result<(), String> {
        let Some(world) = self.fixed.as_ref().and_then(|f| f.world.as_ref()) else {
            return Ok(());
        };
        let grid = self.map.projection();
        let c = &self.cam;
        if grid.layout != agp::render2d::GridLayout::Square
            || ![c.left, c.top, c.width, c.height]
                .into_iter()
                .all(f32::is_finite)
            || [c.width, c.height].into_iter().any(|size| {
                size <= 0.0
                    || !(size / world.config.min_zoom).is_finite()
                    || size / world.config.max_zoom < 0.0001
            })
        {
            return Err("world_input requires square grid and finite camera".into());
        }
        if let Some(display) = &world.config.display {
            let image = self
                .atlas_images
                .get(&display.atlas)
                .ok_or_else(|| format!("unknown world display atlas {}", display.atlas))?;
            let tools = world
                .builder
                .iter()
                .flat_map(|b| b.cards.iter().map(|c| c.rect));
            if let Some(prod) = world
                .config
                .builder
                .as_ref()
                .and_then(|spec| spec.production.as_ref())
            {
                let [x, y, w, h] = world.builder.as_ref().unwrap().cards[1].rect;
                let strip = [
                    x,
                    y,
                    w.checked_mul(4).ok_or("production belt atlas overflow")?,
                    h,
                ];
                for rect in [strip, prod.cargo_rect] {
                    frame_uv(rect, image.width, image.height, false)
                        .map_err(|e| format!("production atlas: {e}"))?;
                }
            }
            for rect in [display.built_rect, display.preview_rect]
                .into_iter()
                .chain(tools)
            {
                frame_uv(rect, image.width, image.height, false)
                    .map_err(|e| format!("world display: {e}"))?;
            }
        }
        // Script playback and a freshly opened desktop window use the same projection.
        self.world_resize(self.viewport);
        Ok(())
    }

    pub fn world_resize(&mut self, size: [u32; 2]) {
        let Some(world) = self.fixed.as_mut().and_then(|f| f.world.as_mut()) else {
            return;
        };
        world.cancel(true);
        if size.contains(&0) {
            return;
        }
        let grid = self.map.projection();
        let center = self.cam.left + self.cam.width * 0.5;
        self.viewport = size;
        self.cam.width = self.cam.height * (size[0] as f32 / size[1] as f32);
        self.cam.left = center - self.cam.width * 0.5;
        let visible = self.world_visible_fraction();
        let world = self.fixed.as_ref().unwrap().world.as_ref().unwrap();
        world.clamp(&mut self.cam, [grid.tile_w, grid.tile_h], visible);
    }

    fn world_ui_hit(&self, px: [f32; 2], previous: Option<[f32; 2]>) -> bool {
        let Some(tree) = &self.ui_tree else {
            return false;
        };
        if tree.active_modal().is_some() || tree.has_focused_line_edit() {
            return true;
        }
        let (vp, point) = self.logical_ui_viewport_and_point(px);
        let start = previous
            .map(|p| self.logical_ui_viewport_and_point(p).1)
            .unwrap_or(point);
        let layout = tree.compute_layout(vp);
        let hit = |r: &UiRect2d| crosses_ui(start, point, *r, None);
        layout.focusables.iter().any(|(_, _, r)| hit(r))
            || layout.tab_rects.iter().any(|(_, _, _, r)| hit(r))
            || layout.draw_order.iter().rev().any(|id| {
                // Disabled and non-focusable controls are still painted. Their
                // visible region consumes world input, but an empty panel does not.
                if !layout.rects.get(id).is_some_and(|r| {
                    crosses_ui(start, point, *r, layout.clip_rects.get(id).copied())
                }) {
                    return false;
                }
                tree.find(id).is_some_and(|node| {
                    matches!(
                        node.kind,
                        ControlKind2d::Button { .. }
                            | ControlKind2d::Slider { .. }
                            | ControlKind2d::CheckBox { .. }
                            | ControlKind2d::LineEdit { .. }
                            | ControlKind2d::ItemSlot { .. }
                            | ControlKind2d::ScrollContainer { .. }
                    )
                })
            })
    }

    pub fn world_pointer(&mut self, event: WorldPointer) -> Result<(), String> {
        use WorldPointer::*;
        let f = self.fixed.as_mut().ok_or("world_input requires fixed_v1")?;
        let world = f.world.as_mut().ok_or("world_input is disabled")?;
        if matches!(event, Cancel | Leave) {
            world.cancel(matches!(event, Leave));
            if matches!(event, Cancel) {
                if let Some(tree) = &mut self.ui_tree {
                    if tree.has_focused_line_edit() {
                        tree.focused_id = None;
                    }
                }
            }
            return Ok(());
        }
        let previous = if world.pan.is_some() || !world.stroke.anchors.is_empty() {
            world.pointer
        } else {
            None
        };
        if let Move { position } = event {
            if !position.into_iter().all(f32::is_finite) {
                world.cancel(true);
                return Err("invalid pointer position".into());
            }
            world.pointer = Some(position);
        }
        let Some(px) = world.pointer else {
            return Ok(());
        };
        let [w, h] = self.viewport.map(|n| n as f32);
        let [l, t, rw, rh] = compute_stretch_viewport(
            self.base_viewport,
            self.viewport,
            self.stretch_mode,
            self.stretch_aspect,
        )
        .render_rect_px;
        // The builder overlay uses physical pixels, including letterbox margins.
        let rail = world.builder.is_some()
            && (w - builder_hud::sidebar_width(self.viewport)..w).contains(&px[0])
            && (0.0..h).contains(&px[1]);
        if !rail
            && (!(l.max(0.0)..(l + rw).min(w)).contains(&px[0])
                || !(t.max(0.0)..(t + rh).min(h)).contains(&px[1]))
        {
            world.cancel(false);
            return Ok(());
        }
        if self.world_ui_hit(px, previous) {
            self.fixed
                .as_mut()
                .unwrap()
                .world
                .as_mut()
                .unwrap()
                .cancel(false);
            match event {
                LeftDown => {
                    self.ui_click_controls(px)?;
                }
                Wheel { lines } => {
                    self.ui_scroll(px, lines);
                }
                _ => {}
            }
            return Ok(());
        }
        let visible = self.world_visible_fraction();
        let f = self.fixed.as_mut().unwrap();
        f.check_running()?;
        let world = f.world.as_mut().unwrap();
        if let Some(b) = &mut world.builder {
            b.hovered = None;
            if rail {
                let production = world
                    .config
                    .builder
                    .as_ref()
                    .is_some_and(|c| c.production.is_some());
                let button = if production {
                    builder_hud::production_hit(self.viewport, px)
                } else {
                    builder_hud::hit(self.viewport, px, b.cards.len())
                };
                world.cancel(false);
                if matches!(event, LeftDown) {
                    if production {
                        if let Some(action) =
                            builder_hud::production_action(self.viewport, px, f.schedule.paused)
                        {
                            return f.local(action);
                        }
                    }
                    if let Some(index) = button {
                        world.select_tool(index);
                    }
                }
                world.builder.as_mut().unwrap().hovered = button;
                return Ok(());
            }
        }
        let grid = self.map.projection();
        let tile = [grid.tile_w, grid.tile_h];
        let cam = &mut self.cam;
        let uv = [px[0] / w, px[1] / h];
        let point = [cam.left + uv[0] * cam.width, cam.top + uv[1] * cam.height];
        match event {
            MiddleDown => {
                world.cancel(false);
                world.pan = Some(px);
            }
            MiddleUp => world.pan = None,
            Move { .. } if world.pan.is_some() => {
                let before = world.pan.replace(px).unwrap();
                cam.left += (before[0] - px[0]) / w * cam.width;
                cam.top += (before[1] - px[1]) / h * cam.height;
                world.clamp(cam, tile, visible);
            }
            Wheel { lines } if world.pan.is_none() && world.stroke.anchors.is_empty() => {
                if !lines.is_finite() {
                    return Err("invalid wheel delta".into());
                }
                let zoom = (world.zoom * 1.25f32.powf(lines.clamp(-32.0, 32.0)))
                    .clamp(world.config.min_zoom, world.config.max_zoom);
                if zoom != world.zoom {
                    let ratio = world.zoom / zoom;
                    cam.width *= ratio;
                    cam.height *= ratio;
                    cam.left = point[0] - uv[0] * cam.width;
                    cam.top = point[1] - uv[1] * cam.height;
                    world.zoom = zoom;
                    world.clamp(cam, tile, visible);
                    if world.builder.is_some() {
                        return self.world_pointer(Move { position: px });
                    }
                }
            }
            Move { .. } if world.stroke.anchors.is_empty() && world.builder.is_some() => {
                let [x, y] = grid.world_to_cell(point[0], point[1], 0.0);
                let [l, t, r, b] = world.config.bounds;
                let builder = world.builder.as_mut().unwrap();
                builder.outside = !(l..r).contains(&x) || !(t..b).contains(&y);
                builder.hover_cell = (!builder.outside).then_some([x, y]);
                builder.last = None;
            }
            LeftDown | Move { .. } if world.pan.is_none() => {
                if matches!(event, LeftDown) {
                    world.cancel(false)
                } else if world.stroke.anchors.is_empty() {
                    return Ok(());
                }
                let [x, y] = grid.world_to_cell(point[0], point[1], 0.0);
                let [l, t, r, b] = world.config.bounds;
                if !(l..r).contains(&x) || !(t..b).contains(&y) {
                    world.cancel(false);
                    if let Some(builder) = &mut world.builder {
                        builder.outside = true;
                    }
                } else {
                    world.stroke.extend([x, y], world.config.footprint);
                }
            }
            LeftUp => f.send_stroke()?,
            _ => {}
        }
        Ok(())
    }
}
