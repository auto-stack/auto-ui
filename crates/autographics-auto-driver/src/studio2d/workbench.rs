//! Live Studio 4.0 Four-Pane Docked IDE renderer & viewport editor controller (`W2D-22`).
//!
//! Composites full-window [`IcedSurface`] (Top toolbar + Left SceneTree/TileSet +
//! Right Inspector/Debugger + Bottom Timeline/Profiler) around a central live
//! `wgpu` TileMap + Polygon/Path2D + Scene2D Gizmo viewport, shared between
//! `age-2d-studio --window` and headless verification gates.

use std::borrow::Cow;

use agp::gameplay2d::{ActionVfxKind, CombatBoxKind, SlashArc2d};
use agp::host::iced_surface::IcedSurface;
use agp::render2d::primitives2d::{Line2d, Polygon2d, Vector2dPipeline};
use agp::render2d::tilemap_v2::{TileMapV2Camera, TileMapV2Renderer, DEFAULT_TILEMAP_V2_CAPACITY};
use agp::render2d::TileCellV2;
use agp::renderer::capture::capture_png;
use agp::renderer::target::OffscreenTarget;
use agp::renderer::GpuDevice;
use iced_wgpu::core::keyboard::{self, key::Named, Key, Location, Modifiers};
use iced_wgpu::core::{mouse, Event, Point, Size};
use iced_wgpu::wgpu;

use super::node_graph::PortDirection;
use super::scene_editor::Gizmo2dMode;
use super::environment_editor::{EnvironmentMsg, EnvironmentTool};
use super::session::Studio2dSession;
use super::studio_ui::{StudioToolMode, StudioUiTab, StudioViewMode};
use super::viewport_editors::{EditablePolygon2d, PolygonLayerKind};

/// Interactive dock border handle for live splitter dragging.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplitterAxis {
    Left,
    Right,
    Bottom,
}

/// Pixel thicknesses of the 4 docked IDE chrome panes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DockRects {
    pub top_h: u32,
    pub bottom_h: u32,
    pub left_w: u32,
    pub right_w: u32,
}

impl Default for DockRects {
    fn default() -> Self {
        Self {
            top_h: 80,
            bottom_h: 152,
            left_w: 220,
            right_w: 252,
        }
    }
}

impl DockRects {
    pub fn clamp_for(self, width: u32, height: u32) -> Self {
        let max_lr = width.saturating_sub(160) / 2;
        let max_tb = height.saturating_sub(140) / 2;
        Self {
            top_h: self.top_h.min(max_tb),
            bottom_h: self.bottom_h.min(max_tb),
            left_w: self.left_w.min(max_lr),
            right_w: self.right_w.min(max_lr),
        }
    }

    pub fn center_rect_px(self, width: u32, height: u32) -> [u32; 4] {
        let cw = width.saturating_sub(self.left_w + self.right_w).max(64);
        let ch = height.saturating_sub(self.top_h + self.bottom_h).max(64);
        [self.left_w, self.top_h, cw, ch]
    }
}

/// Interactive Studio 4.0 compositor + pointer/keyboard bridge for [`Studio2dSession`].
pub struct Studio2dWorkbench {
    pub dock: DockRects,
    width: u32,
    height: u32,
    iced_surface: Option<IcedSurface>,
    canvas_target: Option<OffscreenTarget>,
    tilemap_renderer: Option<TileMapV2Renderer>,
    registered_atlas_count: usize,
    vector_pipeline: Option<Vector2dPipeline>,
    blit_pipeline: Option<StudioSplitBlit>,
    blit_format: Option<wgpu::TextureFormat>,
    pub cursor_px: [f32; 2],
    left_down: bool,
    middle_down: bool,
    last_pan_px: Option<[f32; 2]>,
    pending_iced_events: Vec<Event>,
    active_splitter: Option<SplitterAxis>,
    iced_pointer_captured: bool,
    dragging_graph_node: Option<(String, [f32; 2])>,
}

impl Default for Studio2dWorkbench {
    fn default() -> Self {
        Self::new()
    }
}

impl Studio2dWorkbench {
    pub fn new() -> Self {
        Self {
            dock: DockRects::default(),
            width: 1280,
            height: 720,
            iced_surface: None,
            canvas_target: None,
            tilemap_renderer: None,
            registered_atlas_count: 0,
            vector_pipeline: None,
            blit_pipeline: None,
            blit_format: None,
            cursor_px: [0.0, 0.0],
            left_down: false,
            middle_down: false,
            last_pan_px: None,
            pending_iced_events: Vec::new(),
            active_splitter: None,
            iced_pointer_captured: false,
            dragging_graph_node: None,
        }
    }

    pub fn iced_has_text_focus(&self) -> bool {
        self.iced_surface
            .as_ref()
            .is_some_and(|s| s.last_change.caret.is_some())
    }

    pub fn active_graph_camera_rect(&self, session: &Studio2dSession) -> [f32; 4] {
        let zoom = session.node_graph.zoom.max(0.25);
        let w = 14.5 / zoom;
        let h = 8.5 / zoom;
        [session.node_graph.pan[0], session.node_graph.pan[1], w, h]
    }

    fn canvas_px_to_graph_world(&self, session: &Studio2dSession, px: [f32; 2]) -> Option<[f32; 2]> {
        if !self.is_inside_canvas(px) {
            return None;
        }
        let [cx, cy, cw, ch] = self.effective_dock().center_rect_px(self.width, self.height);
        let u = ((px[0] - cx as f32) / (cw as f32).max(1.0)).clamp(0.0, 1.0);
        let v = ((px[1] - cy as f32) / (ch as f32).max(1.0)).clamp(0.0, 1.0);
        let cam = self.active_graph_camera_rect(session);
        Some([cam[0] + u * cam[2], cam[1] + v * cam[3]])
    }

    fn hit_splitter(&self, px: [f32; 2]) -> Option<SplitterAxis> {
        let d = self.effective_dock();
        let top = d.top_h as f32;
        let bot = self.height.saturating_sub(d.bottom_h) as f32;
        let left = d.left_w as f32;
        let right = self.width.saturating_sub(d.right_w) as f32;
        if px[1] >= top && px[1] <= bot {
            if (px[0] - left).abs() <= 5.0 {
                return Some(SplitterAxis::Left);
            }
            if (px[0] - right).abs() <= 5.0 {
                return Some(SplitterAxis::Right);
            }
        }
        if px[0] >= left && px[0] <= right && (px[1] - bot).abs() <= 5.0 {
            return Some(SplitterAxis::Bottom);
        }
        None
    }

    pub fn invalidate_atlases(&mut self) {
        self.tilemap_renderer = None;
        self.registered_atlas_count = 0;
    }

    pub fn active_camera_rect(&self, session: &Studio2dSession) -> [f32; 4] {
        if session.ui.view_mode == StudioViewMode::Environment {
            if let Some(editor) = &session.environment_editor {
                let [x, y, w, h] = editor.camera;
                let [_, _, cw, ch] = self.effective_dock().center_rect_px(self.width, self.height);
                let height = w * ch as f32 / cw as f32;
                return [x, y + (h - height) * 0.5, w, height];
            }
        }
        let zoom = session.scene_editor.viewport_zoom.max(0.1);
        let pan = session.scene_editor.viewport_pan;
        let base_w = session.camera[2].max(1.0);
        let base_h = session.camera[3].max(1.0);
        let w = base_w / zoom;
        let h = base_h / zoom;
        let cx = session.camera[0] + base_w * 0.5 + pan[0];
        let cy = session.camera[1] + base_h * 0.5 + pan[1];
        [cx - w * 0.5, cy - h * 0.5, w, h]
    }

    fn environment_pixel(&self, session: &Studio2dSession) -> f32 {
        let [_, _, w, _] = self.effective_dock().center_rect_px(self.width, self.height);
        self.active_camera_rect(session)[2] / w as f32
    }

    fn effective_dock(&self) -> DockRects {
        self.dock.clamp_for(self.width, self.height)
    }

    fn is_inside_canvas(&self, px: [f32; 2]) -> bool {
        let [cx, cy, cw, ch] = self.effective_dock().center_rect_px(self.width, self.height);
        px[0] >= cx as f32
            && px[0] <= (cx + cw) as f32
            && px[1] >= cy as f32
            && px[1] <= (cy + ch) as f32
    }

    /// Converts window pixel coordinates into world coordinates when inside the center viewport.
    pub fn canvas_px_to_world(&self, session: &Studio2dSession, px: [f32; 2]) -> Option<[f32; 2]> {
        if !self.is_inside_canvas(px) {
            return None;
        }
        let [cx, cy, cw, ch] = self.effective_dock().center_rect_px(self.width, self.height);
        let u = ((px[0] - cx as f32) / (cw as f32).max(1.0)).clamp(0.0, 1.0);
        let v = ((px[1] - cy as f32) / (ch as f32).max(1.0)).clamp(0.0, 1.0);
        let cam = self.active_camera_rect(session);
        Some([cam[0] + u * cam[2], cam[1] + v * cam[3]])
    }

    pub fn on_cursor_moved(&mut self, session: &mut Studio2dSession, x: f32, y: f32) {
        self.cursor_px = [x, y];
        if let Some(axis) = self.active_splitter {
            match axis {
                SplitterAxis::Left => {
                    self.dock.left_w = (x.round().max(140.0) as u32).min(self.width / 2);
                }
                SplitterAxis::Right => {
                    self.dock.right_w =
                        ((self.width as f32 - x).round().max(160.0) as u32).min(self.width / 2);
                }
                SplitterAxis::Bottom => {
                    self.dock.bottom_h =
                        ((self.height as f32 - y).round().max(96.0) as u32).min(self.height / 2);
                }
            }
            return;
        }
        if !self.is_inside_canvas([x, y]) || self.iced_pointer_captured {
            self.pending_iced_events
                .push(Event::Mouse(mouse::Event::CursorMoved {
                    position: Point::new(x, y),
                }));
            if self.iced_pointer_captured {
                return;
            }
        }

        if session.ui.view_mode == StudioViewMode::ScriptIde {
            return;
        }
        if session.ui.view_mode == StudioViewMode::NodeGraph {
            if let Some(gp) = self.canvas_px_to_graph_world(session, [x, y]) {
                session.ui.cursor_world = gp;
                if self.middle_down {
                    if let Some(prev) = self.last_pan_px {
                        let cam = self.active_graph_camera_rect(session);
                        let [_, _, cw, ch] =
                            self.effective_dock().center_rect_px(self.width, self.height);
                        session.node_graph.pan[0] -= (x - prev[0]) / (cw as f32).max(1.0) * cam[2];
                        session.node_graph.pan[1] -= (y - prev[1]) / (ch as f32).max(1.0) * cam[3];
                    }
                    self.last_pan_px = Some([x, y]);
                    return;
                }
                if self.left_down {
                    if let Some((ref nid, offset)) = self.dragging_graph_node {
                        let _ = session
                            .node_graph
                            .move_node(nid, [gp[0] - offset[0], gp[1] - offset[1]]);
                    }
                }
            }
            return;
        }

        if let Some(wp) = self.canvas_px_to_world(session, [x, y]) {
            session.ui.cursor_world = wp;
        }

        if self.middle_down {
            if let Some(prev) = self.last_pan_px {
                let cam = self.active_camera_rect(session);
                let [_, _, cw, ch] = self.effective_dock().center_rect_px(self.width, self.height);
                let dx_w = (x - prev[0]) / (cw as f32).max(1.0) * cam[2];
                let dy_w = (y - prev[1]) / (ch as f32).max(1.0) * cam[3];
                if session.ui.view_mode == StudioViewMode::Environment {
                    if let Some(editor) = &mut session.environment_editor {
                        editor.camera[0] -= dx_w;
                        editor.camera[1] -= dy_w;
                    }
                } else {
                    session.scene_editor.viewport_pan[0] -= dx_w;
                    session.scene_editor.viewport_pan[1] -= dy_w;
                }
            }
            self.last_pan_px = Some([x, y]);
            return;
        }

        if self.left_down {
            if let Some(wp) = self.canvas_px_to_world(session, [x, y]) {
                if session.ui.view_mode == StudioViewMode::Environment {
                    session.environment_pointer(wp, false, self.environment_pixel(session));
                    return;
                }
                match session.ui.tool {
                    StudioToolMode::SelectGizmo => {
                        let _ = session.scene_editor.update_gizmo_drag(wp);
                    }
                    StudioToolMode::PaintTile => {
                        let _ = session.map_editor.paint_tile(
                            0,
                            wp[0].floor() as i32,
                            wp[1].floor() as i32,
                            TileCellV2::new(session.ui.selected_tile_id.max(1)),
                        );
                    }
                    StudioToolMode::EraseTile => {
                        let _ = session.map_editor.erase_tile(
                            0,
                            wp[0].floor() as i32,
                            wp[1].floor() as i32,
                        );
                    }
                    StudioToolMode::EditPolygon => {
                        if let Some(poly) = session.polygons.last_mut() {
                            if let Some(idx) = poly.selected_vertex {
                                let _ = poly.move_vertex(idx, wp);
                            }
                        }
                    }
                    StudioToolMode::EditPath2d => {
                        if let Some(path) = session.paths.last_mut() {
                            if let Some(idx) = path.selected_point {
                                let _ = path.move_point(idx, wp);
                            }
                        }
                    }
                    StudioToolMode::EditUi => {
                        if let (Some(sel), Some(prev)) =
                            (session.selected_ui_node.clone(), self.last_pan_px)
                        {
                            let [_, _, cw, ch] =
                                self.effective_dock().center_rect_px(self.width, self.height);
                            let dx_ui = (x - prev[0]) / (cw as f32).max(1.0) * 1280.0;
                            let dy_ui = (y - prev[1]) / (ch as f32).max(1.0) * 720.0;
                            let _ = session.move_ui_node(&sel, dx_ui, dy_ui);
                            self.last_pan_px = Some([x, y]);
                        }
                    }
                }
            }
        }
    }

    pub fn on_mouse_button(
        &mut self,
        session: &mut Studio2dSession,
        left: bool,
        middle: bool,
        pressed: bool,
    ) {
        let [x, y] = self.cursor_px;

        if middle {
            self.middle_down = pressed;
            self.last_pan_px = if pressed { Some([x, y]) } else { None };
            return;
        }

        if left {
            self.left_down = pressed;
            if !pressed && session.ui.view_mode == StudioViewMode::Environment {
                // Finish the gesture even if the pointer left the canvas.
                session.end_environment_drag();
            }
            if !pressed && self.active_splitter.is_some() {
                self.active_splitter = None;
                return;
            }
            if pressed {
                if let Some(axis) = self.hit_splitter([x, y]) {
                    self.active_splitter = Some(axis);
                    return;
                }
            }
            if !self.is_inside_canvas([x, y]) || (self.iced_pointer_captured && !pressed) {
                self.iced_pointer_captured = pressed;
                let btn = mouse::Button::Left;
                let ev = if pressed {
                    mouse::Event::ButtonPressed(btn)
                } else {
                    mouse::Event::ButtonReleased(btn)
                };
                self.pending_iced_events.push(Event::Mouse(ev));
                return;
            }

            if session.ui.view_mode == StudioViewMode::ScriptIde {
                if pressed {
                    let [cx, cy, _cw, ch] = self.effective_dock().center_rect_px(self.width, self.height);
                    if x >= cx as f32 && x <= cx as f32 + 68.0 && ch > 0 {
                        let wy = ((y - cy as f32) / ch as f32) * 9.0;
                        let line_num = ((wy - 0.8) / 0.36).floor() as i32 + 1;
                        if line_num >= 1 {
                            let ln = line_num as usize;
                            if let Some(pos) = session.ui.script_breakpoints.iter().position(|b| *b == ln) {
                                session.ui.script_breakpoints.remove(pos);
                            } else {
                                session.ui.script_breakpoints.push(ln);
                                session.ui.script_breakpoints.sort_unstable();
                            }
                            session.script_dap.breakpoints =
                                session.ui.script_breakpoints.iter().copied().collect();
                        }
                    }
                }
                return;
            }
            if session.ui.view_mode == StudioViewMode::NodeGraph {
                let Some(gp) = self.canvas_px_to_graph_world(session, [x, y]) else {
                    return;
                };
                session.ui.cursor_world = gp;
                if pressed {
                    if let Some((nid, pid, dir)) = session.node_graph.pick_port_at(gp, 0.28) {
                        if dir == PortDirection::Output {
                            session.node_graph.wiring_from = Some((nid, pid));
                            return;
                        }
                    }
                    if let Some(nid) = session.node_graph.pick_node_at(gp) {
                        session.node_graph.selected_node = Some(nid.clone());
                        if let Some(n) = session.node_graph.nodes.get(&nid) {
                            self.dragging_graph_node =
                                Some((nid, [gp[0] - n.pos[0], gp[1] - n.pos[1]]));
                        }
                    } else {
                        session.node_graph.selected_node = None;
                    }
                } else {
                    if let Some((from_n, from_p)) = session.node_graph.wiring_from.take() {
                        if let Some((to_n, to_p, dir)) = session.node_graph.pick_port_at(gp, 0.34) {
                            if dir == PortDirection::Input {
                                match session
                                    .node_graph
                                    .connect(&from_n, &from_p, &to_n, &to_p, "")
                                {
                                    Ok(eid) => {
                                        session.ui.status_line = format!("Connected {eid}");
                                    }
                                    Err(err) => {
                                        session.ui.status_line = err;
                                    }
                                }
                            }
                        }
                    }
                    self.dragging_graph_node = None;
                }
                return;
            }

            let Some(wp) = self.canvas_px_to_world(session, [x, y]) else {
                return;
            };
            session.ui.cursor_world = wp;
            if session.ui.view_mode == StudioViewMode::Environment {
                if pressed {
                    session.environment_pointer(wp, true, self.environment_pixel(session));
                }
                return;
            }
            match session.ui.tool {
                StudioToolMode::SelectGizmo => {
                    if pressed {
                        if session.scene_editor.pick_node_at(wp, 0.85).is_some() {
                            let _ = session.scene_editor.begin_gizmo_drag(wp);
                        }
                    } else {
                        let _ = session.scene_editor.end_gizmo_drag();
                    }
                }
                StudioToolMode::PaintTile => {
                    if pressed {
                        let _ = session.map_editor.paint_tile(
                            0,
                            wp[0].floor() as i32,
                            wp[1].floor() as i32,
                            TileCellV2::new(session.ui.selected_tile_id.max(1)),
                        );
                    }
                }
                StudioToolMode::EraseTile => {
                    if pressed {
                        let _ = session.map_editor.erase_tile(
                            0,
                            wp[0].floor() as i32,
                            wp[1].floor() as i32,
                        );
                    }
                }
                StudioToolMode::EditPolygon => {
                    if pressed {
                        if session.polygons.is_empty() {
                            session.polygons.push(EditablePolygon2d::new(
                                "poly_0",
                                PolygonLayerKind::Collision,
                                Vec::new(),
                            ));
                        }
                        if let Some(poly) = session.polygons.last_mut() {
                            if poly.pick_vertex(wp, 0.45).is_none() {
                                poly.add_vertex(wp);
                            }
                        }
                    }
                }
                StudioToolMode::EditPath2d => {
                    if pressed {
                        if let Some(path) = session.paths.last_mut() {
                            if path.pick_point(wp, 0.45).is_none() {
                                path.add_point(wp, [-0.5, 0.0], [0.5, 0.0]);
                            }
                        }
                    }
                }
                StudioToolMode::EditUi => {
                    if pressed {
                        let [cx, cy, cw, ch] =
                            self.effective_dock().center_rect_px(self.width, self.height);
                        let u = ((x - cx as f32) / (cw as f32).max(1.0)).clamp(0.0, 1.0);
                        let v = ((y - cy as f32) / (ch as f32).max(1.0)).clamp(0.0, 1.0);
                        let ui_pt = [u * 1280.0, v * 720.0];
                        if let Some(tree) = &session.ui_tree {
                            let layout = tree.compute_layout([1280.0, 720.0]);
                            if let Some(hit) = layout.draw_order.iter().rev().find(|id| {
                                layout.rects.get(*id).is_some_and(|r| r.contains(ui_pt))
                            }) {
                                session.selected_ui_node = Some(hit.clone());
                            }
                        }
                        self.last_pan_px = Some([x, y]);
                    } else {
                        self.last_pan_px = None;
                    }
                }
            }
        }
    }

    pub fn on_mouse_wheel(&mut self, session: &mut Studio2dSession, delta_y: f32) {
        if !self.is_inside_canvas(self.cursor_px) {
            self.pending_iced_events
                .push(Event::Mouse(mouse::Event::WheelScrolled {
                    delta: mouse::ScrollDelta::Lines {
                        x: 0.0,
                        y: delta_y * 2.0,
                    },
                }));
            return;
        }
        let factor = (1.0 + delta_y * 0.12).clamp(0.5, 2.0);
        if session.ui.view_mode == StudioViewMode::Environment {
            let [x, y, w, h] = self.active_camera_rect(session);
            if let Some([px, py]) = self.canvas_px_to_world(session, self.cursor_px) {
                if let Some(editor) = &mut session.environment_editor {
                    let k = (w / factor).clamp(1.0, 250.0) / w;
                    editor.camera = [px + (x-px)*k, py + (y-py)*k, w*k, h*k];
                }
            }
            return;
        }
        if session.ui.view_mode == StudioViewMode::ScriptIde {
            return;
        }
        if session.ui.view_mode == StudioViewMode::NodeGraph {
            session.node_graph.zoom = (session.node_graph.zoom * factor).clamp(0.35, 3.0);
        } else {
            session.scene_editor.viewport_zoom =
                (session.scene_editor.viewport_zoom * factor).clamp(0.25, 4.0);
        }
    }

    pub fn on_winit_keyboard(
        &mut self,
        session: &mut Studio2dSession,
        code_name: &str,
        text_str: Option<&str>,
        pressed: bool,
        repeat: bool,
        ctrl: bool,
        shift: bool,
        alt: bool,
    ) {
        let mut modifiers = Modifiers::NONE;
        if ctrl {
            modifiers |= Modifiers::CTRL;
        }
        if shift {
            modifiers |= Modifiers::SHIFT;
        }
        if alt {
            modifiers |= Modifiers::ALT;
        }
        let key = match code_name {
            "Backspace" => Key::Named(Named::Backspace),
            "Delete" => Key::Named(Named::Delete),
            "Enter" | "NumpadEnter" => Key::Named(Named::Enter),
            "Tab" => Key::Named(Named::Tab),
            "Escape" => Key::Named(Named::Escape),
            "ArrowLeft" => Key::Named(Named::ArrowLeft),
            "ArrowRight" => Key::Named(Named::ArrowRight),
            "ArrowUp" => Key::Named(Named::ArrowUp),
            "ArrowDown" => Key::Named(Named::ArrowDown),
            "Home" => Key::Named(Named::Home),
            "End" => Key::Named(Named::End),
            "Space" => Key::Named(Named::Space),
            _ => match text_str {
                Some(t) if !t.is_empty() && !t.chars().all(|c| c.is_control()) => {
                    Key::Character(t.into())
                }
                _ => Key::Unidentified,
            },
        };
        let physical_key = keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        );
        if pressed {
            let clean_text = text_str
                .filter(|t| !t.is_empty() && !t.chars().all(|c| c.is_control()))
                .map(|t| t.into());
            self.pending_iced_events
                .push(Event::Keyboard(keyboard::Event::KeyPressed {
                    key: key.clone(),
                    modified_key: key,
                    physical_key,
                    location: Location::Standard,
                    modifiers,
                    text: clean_text,
                    repeat,
                }));
        } else {
            self.pending_iced_events
                .push(Event::Keyboard(keyboard::Event::KeyReleased {
                    key: key.clone(),
                    modified_key: key,
                    physical_key,
                    location: Location::Standard,
                    modifiers,
                }));
        }
        if pressed {
            self.on_key_pressed(session, code_name, ctrl);
        }
    }

    pub fn on_key_pressed(&mut self, session: &mut Studio2dSession, key: &str, ctrl: bool) {
        if session.ui.view_mode == StudioViewMode::Environment {
            // Don't change tools or history underneath a captured drag.
            if self.left_down {
                if key == "Escape" && !self.iced_pointer_captured && self.active_splitter.is_none() {
                    self.left_down = false;
                    session.cancel_environment_drag();
                }
                return;
            }
            let action = match (key, ctrl) {
                ("KeyZ", true) => EnvironmentMsg::Undo,
                ("KeyY", true) => EnvironmentMsg::Redo,
                ("KeyS", true) => EnvironmentMsg::Save,
                ("KeyW", false) => EnvironmentMsg::Tool(EnvironmentTool::Wind),
                ("KeyP", false) => EnvironmentMsg::Tool(EnvironmentTool::Prop),
                ("KeyG", false) => EnvironmentMsg::Guides(!session.ui.environment.guides),
                ("KeyN", false) if session.ui.environment.tool == EnvironmentTool::Wind => EnvironmentMsg::DrawRegion(true),
                ("Delete", false) => EnvironmentMsg::DeleteRegion,
                ("Escape", _) if session.ui.environment.drawing => EnvironmentMsg::DrawRegion(false),
                ("KeyB", false) => EnvironmentMsg::Erase(false),
                ("KeyX", false) => EnvironmentMsg::Erase(true),
                ("Space", false) => EnvironmentMsg::Animate(!session.ui.environment.animate),
                ("Escape", _) => {
                    session.ui.view_mode = StudioViewMode::Scene2d;
                    return;
                }
                _ => return,
            };
            if let Err(e) = session.environment_msg(action) {session.ui.status_line = e;}
            return;
        }
        if ctrl {
            match key {
                "KeyZ" => {
                    session.scene_editor.undo();
                    session.map_editor.undo();
                    session.node_graph.undo();
                    session.timeline.undo();
                    return;
                }
                "KeyY" => {
                    session.scene_editor.redo();
                    session.map_editor.redo();
                    session.node_graph.redo();
                    session.timeline.redo();
                    return;
                }
                "KeyS" => {
                    let _ = session.apply_ui_msg_side_effects(super::studio_ui::StudioUiMsg::Save);
                    return;
                }
                _ => {}
            }
        }
        if self.iced_has_text_focus() {
            return;
        }
        match key {
            "KeyV" => session.ui.tool = StudioToolMode::SelectGizmo,
            "KeyB" => session.ui.tool = StudioToolMode::PaintTile,
            "KeyX" => session.ui.tool = StudioToolMode::EraseTile,
            "KeyP" => session.ui.tool = StudioToolMode::EditPolygon,
            "KeyC" => session.ui.tool = StudioToolMode::EditPath2d,
            "KeyU" => session.ui.tool = StudioToolMode::EditUi,
            "KeyW" => session.scene_editor.set_gizmo_mode(Gizmo2dMode::Translate),
            "KeyE" => session.scene_editor.set_gizmo_mode(Gizmo2dMode::Rotate),
            "KeyR" => session.scene_editor.set_gizmo_mode(Gizmo2dMode::Scale),
            "F5" => {
                let _ = session.hot_reload_changed();
            }
            _ => {}
        }
    }

    fn ensure_targets(
        &mut self,
        gpu: &GpuDevice,
        width: u32,
        height: u32,
    ) -> Result<DockRects, String> {
        let w = width.max(480);
        let h = height.max(360);
        self.width = w;
        self.height = h;
        let dock = self.effective_dock();
        let [_, _, canvas_w, canvas_h] = dock.center_rect_px(w, h);

        let full_sz = Size::new(w as f32, h as f32);
        match &mut self.iced_surface {
            Some(s) => {
                let (pw, ph) = s.physical_size();
                if pw != w || ph != h {
                    s.resize(gpu, full_sz)
                        .map_err(|e| format!("IcedSurface::resize: {e}"))?;
                }
            }
            None => {
                self.iced_surface = Some(
                    IcedSurface::new(gpu, full_sz, 1.0)
                        .map_err(|e| format!("IcedSurface::new: {e}"))?,
                );
            }
        }

        let need_canvas = match &self.canvas_target {
            Some(t) => t.width != canvas_w || t.height != canvas_h || !t.is_sampled(),
            None => true,
        };
        if need_canvas {
            self.canvas_target = Some(
                OffscreenTarget::new_sampled(gpu, canvas_w, canvas_h)
                    .map_err(|e| format!("canvas OffscreenTarget: {e}"))?,
            );
        }
        Ok(dock)
    }

    pub fn render_to_view(
        &mut self,
        gpu: &GpuDevice,
        session: &mut Studio2dSession,
        dest_format: wgpu::TextureFormat,
        dest_view: &wgpu::TextureView,
        width: u32,
        height: u32,
    ) -> Result<(), String> {
        let dock = self.ensure_targets(gpu, width, height)?;
        session.ui.dock_left_w = dock.left_w as f32;
        session.ui.dock_right_w = dock.right_w as f32;
        session.ui.dock_top_h = dock.top_h as f32;
        session.ui.dock_bottom_h = dock.bottom_h as f32;
        session.sync_ui();

        let cursor = if !self.is_inside_canvas(self.cursor_px) {
            mouse::Cursor::Available(Point::new(self.cursor_px[0], self.cursor_px[1]))
        } else {
            mouse::Cursor::Unavailable
        };
        let events = std::mem::take(&mut self.pending_iced_events);
        let msgs = {
            let surf = self.iced_surface.as_mut().expect("iced_surface ensured");
            surf.frame(&mut session.ui, &events, cursor)
        };
        for m in msgs {
            if let Err(e) = session.apply_ui_msg_side_effects(m) { session.ui.status_line = e; }
        }
        if !matches!(session.ui.tool, StudioToolMode::SelectGizmo) {
            session.sync_ui();
        }

        // Render live TileMapV2 OR Universal NodeGraph Canvas into center viewport
        let mut cam_rect = self.active_camera_rect(session);
        let mut lines = Vec::new();
        let mut polys = Vec::new();

        if session.ui.view_mode == StudioViewMode::ScriptIde {
            cam_rect = [0.0, 0.0, 12.0, 9.0];
            let _canvas_view = self.canvas_target.as_ref().expect("canvas_target").view();
            polys.push(Polygon2d {
                points: vec![[0.0, 0.0], [12.0, 0.0], [12.0, 9.0], [0.0, 9.0]],
                fill_color: [0.055, 0.070, 0.105, 1.0],
                outline_color: [0.12, 0.16, 0.24, 1.0],
                outline_width: 0.02,
            });
            polys.push(Polygon2d {
                points: vec![[0.0, 0.0], [1.15, 0.0], [1.15, 9.0], [0.0, 9.0]],
                fill_color: [0.075, 0.095, 0.140, 1.0],
                outline_color: [0.18, 0.24, 0.34, 0.65],
                outline_width: 0.015,
            });
            polys.push(Polygon2d {
                points: vec![[0.0, 0.0], [12.0, 0.0], [12.0, 0.58], [0.0, 0.58]],
                fill_color: [0.095, 0.125, 0.190, 1.0],
                outline_color: [0.24, 0.34, 0.48, 0.8],
                outline_width: 0.02,
            });

            let diag_lines: std::collections::BTreeSet<usize> = session
                .lsp_diags_cached
                .iter()
                .map(|d| d.line as usize + 1)
                .collect();
            let bps = &session.ui.script_breakpoints;
            let stop_ln = session.ui.dap_stop_line;

            for (idx, line_txt) in session.ui.script_source_text.lines().enumerate().take(21) {
                let ln = idx + 1;
                let y0 = 0.72 + (idx as f32) * 0.37;
                let y1 = y0 + 0.28;
                let yc = 0.5 * (y0 + y1);

                if stop_ln == ln {
                    polys.push(Polygon2d {
                        points: vec![[1.16, y0 - 0.02], [11.9, y0 - 0.02], [11.9, y1 + 0.02], [1.16, y1 + 0.02]],
                        fill_color: [0.42, 0.34, 0.10, 0.65],
                        outline_color: [0.96, 0.78, 0.22, 0.92],
                        outline_width: 0.025,
                    });
                    polys.push(Polygon2d {
                        points: vec![[0.68, yc - 0.08], [0.96, yc], [0.68, yc + 0.08]],
                        fill_color: [0.98, 0.82, 0.24, 1.0],
                        outline_color: [0.98, 0.82, 0.24, 1.0],
                        outline_width: 0.0,
                    });
                }
                if bps.contains(&ln) {
                    let r = 0.10;
                    polys.push(Polygon2d {
                        points: vec![[0.36, yc - r], [0.36 + r, yc], [0.36, yc + r], [0.36 - r, yc]],
                        fill_color: [0.92, 0.24, 0.28, 1.0],
                        outline_color: [1.0, 0.60, 0.60, 1.0],
                        outline_width: 0.02,
                    });
                }
                if diag_lines.contains(&ln) {
                    lines.push(Line2d {
                        points: vec![[1.30, y1 + 0.02], [9.80, y1 + 0.02]],
                        width: 0.035,
                        color_start: [0.98, 0.28, 0.28, 0.95],
                        color_end: [0.98, 0.28, 0.28, 0.95],
                        closed: false,
                    });
                }

                let indent = line_txt.bytes().take_while(|b| *b == b' ').count() as f32;
                let mut cur_x = 1.32 + (indent * 0.11).min(2.4);
                for tok in line_txt.split_whitespace().take(10) {
                    let w = (tok.len() as f32 * 0.115).clamp(0.24, 2.2);
                    let color = if matches!(tok, "fn" | "let" | "if" | "else" | "return" | "while" | "for") {
                        [0.68, 0.48, 0.95, 0.92]
                    } else if tok.contains("node2d.")
                        || tok.contains("state.")
                        || tok.contains("vec2.")
                        || tok.contains("phys2d.")
                        || tok.contains("coro.")
                        || tok.contains("fx2d.")
                    {
                        [0.24, 0.84, 0.88, 0.95]
                    } else if tok.starts_with('"') || tok.contains('"') {
                        [0.48, 0.84, 0.44, 0.90]
                    } else if tok.starts_with("//") {
                        [0.42, 0.48, 0.56, 0.70]
                    } else {
                        [0.72, 0.78, 0.88, 0.80]
                    };
                    if cur_x + w < 11.75 {
                        polys.push(Polygon2d {
                            points: vec![
                                [cur_x, y0 + 0.06],
                                [cur_x + w, y0 + 0.06],
                                [cur_x + w, y1 - 0.06],
                                [cur_x, y1 - 0.06],
                            ],
                            fill_color: color,
                            outline_color: color,
                            outline_width: 0.0,
                        });
                    }
                    cur_x += w + 0.12;
                }
            }
        } else if session.ui.view_mode == StudioViewMode::NodeGraph {
            let gcam = self.active_graph_camera_rect(session);
            cam_rect = gcam;
            let [_, _, canvas_w, canvas_h] = dock.center_rect_px(width, height);
            let canvas_view = self.canvas_target.as_ref().expect("canvas_target").view();
            let _ = canvas_w;
            let _ = canvas_h;
            // Clear center canvas with deep slate IDE canvas background
            polys.push(Polygon2d {
                points: vec![
                    [gcam[0] - 1.0, gcam[1] - 1.0],
                    [gcam[0] + gcam[2] + 1.0, gcam[1] - 1.0],
                    [gcam[0] + gcam[2] + 1.0, gcam[1] + gcam[3] + 1.0],
                    [gcam[0] - 1.0, gcam[1] + gcam[3] + 1.0],
                ],
                fill_color: [0.06, 0.08, 0.12, 1.0],
                outline_color: [0.06, 0.08, 0.12, 1.0],
                outline_width: 0.0,
            });
            let _ = canvas_view;
            let gx0 = gcam[0].floor() as i32;
            let gx1 = (gcam[0] + gcam[2]).ceil() as i32;
            let gy0 = gcam[1].floor() as i32;
            let gy1 = (gcam[1] + gcam[3]).ceil() as i32;
            for gx in gx0..=gx1 {
                lines.push(Line2d {
                    points: vec![[gx as f32, gy0 as f32], [gx as f32, gy1 as f32]],
                    width: 0.022,
                    color_start: [0.22, 0.27, 0.36, 0.36],
                    color_end: [0.22, 0.27, 0.36, 0.36],
                    closed: false,
                });
            }
            for gy in gy0..=gy1 {
                lines.push(Line2d {
                    points: vec![[gx0 as f32, gy as f32], [gx1 as f32, gy as f32]],
                    width: 0.022,
                    color_start: [0.22, 0.27, 0.36, 0.36],
                    color_end: [0.22, 0.27, 0.36, 0.36],
                    closed: false,
                });
            }

            // Edges (cubic Bezier)
            for edge in &session.node_graph.edges {
                let (Some(src), Some(dst)) = (
                    session.node_graph.nodes.get(&edge.from_node),
                    session.node_graph.nodes.get(&edge.to_node),
                ) else {
                    continue;
                };
                let p0 = src
                    .port_world_pos(&edge.from_port, PortDirection::Output)
                    .unwrap_or([src.pos[0] + src.world_size()[0], src.pos[1] + 0.7]);
                let p3 = dst
                    .port_world_pos(&edge.to_port, PortDirection::Input)
                    .unwrap_or([dst.pos[0], dst.pos[1] + 0.7]);
                let dx = ((p3[0] - p0[0]).abs() * 0.45).max(0.8);
                let p1 = [p0[0] + dx, p0[1]];
                let p2 = [p3[0] - dx, p3[1]];
                let mut bez = Vec::with_capacity(13);
                for s in 0..=12 {
                    let t = s as f32 / 12.0;
                    let mt = 1.0 - t;
                    let bx = mt * mt * mt * p0[0]
                        + 3.0 * mt * mt * t * p1[0]
                        + 3.0 * mt * t * t * p2[0]
                        + t * t * t * p3[0];
                    let by = mt * mt * mt * p0[1]
                        + 3.0 * mt * mt * t * p1[1]
                        + 3.0 * mt * t * t * p2[1]
                        + t * t * t * p3[1];
                    bez.push([bx, by]);
                }
                lines.push(Line2d {
                    points: bez,
                    width: 0.055,
                    color_start: [0.42, 0.88, 1.0, 0.94],
                    color_end: [1.0, 0.84, 0.36, 0.94],
                    closed: false,
                });
            }

            if let Some((ref fn_id, ref fp_id)) = session.node_graph.wiring_from {
                if let Some(src) = session.node_graph.nodes.get(fn_id) {
                    if let Some(p0) = src.port_world_pos(fp_id, PortDirection::Output) {
                        lines.push(Line2d {
                            points: vec![p0, session.ui.cursor_world],
                            width: 0.05,
                            color_start: [1.0, 0.86, 0.25, 0.95],
                            color_end: [1.0, 0.86, 0.25, 0.95],
                            closed: false,
                        });
                    }
                }
            }

            // Node cards + header strips + typed port sockets
            for (nid, n) in &session.node_graph.nodes {
                let [w, h] = n.world_size();
                let is_sel = session.node_graph.selected_node.as_deref() == Some(nid.as_str());
                polys.push(Polygon2d {
                    points: vec![
                        [n.pos[0], n.pos[1]],
                        [n.pos[0] + w, n.pos[1]],
                        [n.pos[0] + w, n.pos[1] + h],
                        [n.pos[0], n.pos[1] + h],
                    ],
                    fill_color: [0.12, 0.16, 0.24, 0.96],
                    outline_color: if is_sel {
                        [1.0, 0.88, 0.28, 1.0]
                    } else {
                        [0.44, 0.56, 0.74, 0.88]
                    },
                    outline_width: if is_sel { 0.065 } else { 0.032 },
                });
                polys.push(Polygon2d {
                    points: vec![
                        [n.pos[0] + 0.03, n.pos[1] + 0.03],
                        [n.pos[0] + w - 0.03, n.pos[1] + 0.03],
                        [n.pos[0] + w - 0.03, n.pos[1] + 0.30],
                        [n.pos[0] + 0.03, n.pos[1] + 0.30],
                    ],
                    fill_color: n.color,
                    outline_color: n.color,
                    outline_width: 0.0,
                });
                for p in n.inputs.iter().chain(n.outputs.iter()) {
                    if let Some([px, py]) = n.port_world_pos(&p.id, p.direction) {
                        let d = 0.11;
                        let pc = p.data_type.badge_color();
                        polys.push(Polygon2d {
                            points: vec![[px, py - d], [px + d, py], [px, py + d], [px - d, py]],
                            fill_color: pc,
                            outline_color: [0.05, 0.07, 0.11, 1.0],
                            outline_width: 0.025,
                        });
                    }
                }
            }
        } else if session.ui.view_mode == StudioViewMode::Environment {
            let editor = session.environment_editor.as_mut().ok_or("Environment preview not ready")?;
            let game = &mut editor.preview;
            let canvas = self.canvas_target.as_ref().expect("canvas_target");
            let panel = &session.ui.environment;
            let now = std::time::Instant::now();
            if panel.animate {
                let dt = now.duration_since(editor.tick).as_secs_f32().min(0.1);
                game.elapsed_sec += dt;
                game.step_foliage(dt);
            }
            editor.tick = now;
            game.viewport = [canvas.width, canvas.height];
            game.clock.minutes_of_day = (panel.hour * 60.0).round() as u32;
            game.set_dusk(!(6.0..18.0).contains(&panel.hour));
            game.set_environment_preview_camera(cam_rect);
            game.render_to_view(gpu, OffscreenTarget::FORMAT, canvas.view())?;

            super::environment_gizmos::draw(
                panel,
                self.canvas_px_to_world(session, self.cursor_px),
                cam_rect,
                cam_rect[2] / canvas.width as f32,
                &mut lines,
                &mut polys,
            );
        } else {
            let atlas_count = session.ts_editor.tileset.atlases().len();
            if self.tilemap_renderer.is_none() || self.registered_atlas_count != atlas_count {
                let mut tr =
                    TileMapV2Renderer::new(gpu, OffscreenTarget::FORMAT, DEFAULT_TILEMAP_V2_CAPACITY)?;
                if atlas_count > 0 {
                    let _ = tr.register_tileset_atlases(gpu, &session.work_dir, &session.ts_editor.tileset);
                }
                self.tilemap_renderer = Some(tr);
                self.registered_atlas_count = atlas_count;
            }
            let cam = TileMapV2Camera {
                left: cam_rect[0],
                top: cam_rect[1],
                width: cam_rect[2],
                height: cam_rect[3],
                clear_color: wgpu::Color {
                    r: 0.08,
                    g: 0.10,
                    b: 0.14,
                    a: 1.0,
                },
            };
            {
                let canvas_view = self.canvas_target.as_ref().expect("canvas_target").view();
                let tr = self.tilemap_renderer.as_mut().expect("tilemap_renderer");
                let _ = tr.sync_and_render(
                    gpu,
                    canvas_view,
                    &mut session.map_editor.map,
                    &cam,
                    0.0,
                    &[],
                );
            }
            let gx0 = cam_rect[0].floor() as i32;
            let gx1 = (cam_rect[0] + cam_rect[2]).ceil() as i32;
            let gy0 = cam_rect[1].floor() as i32;
            let gy1 = (cam_rect[1] + cam_rect[3]).ceil() as i32;
            for gx in gx0..=gx1 {
                let c = if gx == 0 {
                    [0.45, 0.72, 0.96, 0.55]
                } else {
                    [0.35, 0.42, 0.55, 0.24]
                };
                lines.push(Line2d {
                    points: vec![[gx as f32, gy0 as f32], [gx as f32, gy1 as f32]],
                    width: if gx == 0 { 0.045 } else { 0.024 },
                    color_start: c,
                    color_end: c,
                    closed: false,
                });
            }
            for gy in gy0..=gy1 {
                let c = if gy == 0 {
                    [0.92, 0.52, 0.42, 0.55]
                } else {
                    [0.35, 0.42, 0.55, 0.24]
                };
                lines.push(Line2d {
                    points: vec![[gx0 as f32, gy as f32], [gx1 as f32, gy as f32]],
                    width: if gy == 0 { 0.045 } else { 0.024 },
                    color_start: c,
                    color_end: c,
                    closed: false,
                });
            }

        if session.ui.view_mode == StudioViewMode::Scene2d && session.live_debugger.show_colliders {
            for r in &session.solid_rects_debug {
                polys.push(Polygon2d {
                    points: vec![[r[0], r[1]], [r[2], r[1]], [r[2], r[3]], [r[0], r[3]]],
                    fill_color: [0.95, 0.45, 0.20, 0.18],
                    outline_color: [1.0, 0.58, 0.25, 0.72],
                    outline_width: 0.035,
                });
            }
        }
        if session.ui.view_mode == StudioViewMode::Scene2d && session.live_debugger.show_navmesh {
            for poly in &session.nav_polys_debug {
                if poly.len() >= 3 {
                    polys.push(Polygon2d {
                        points: poly.clone(),
                        fill_color: [0.22, 0.86, 0.96, 0.18],
                        outline_color: [0.35, 0.94, 1.0, 0.78],
                        outline_width: 0.035,
                    });
                }
            }
        }
        if session.ui.view_mode == StudioViewMode::Scene2d && session.live_debugger.show_lights {
            for &(pos, rad) in &session.light_circles_debug {
                let mut pts = Vec::with_capacity(8);
                for i in 0..8 {
                    let a = (i as f32 / 8.0) * std::f32::consts::TAU;
                    pts.push([pos[0] + rad * a.cos(), pos[1] + rad * a.sin()]);
                }
                polys.push(Polygon2d {
                    points: pts,
                    fill_color: [1.0, 0.86, 0.30, 0.14],
                    outline_color: [1.0, 0.88, 0.36, 0.76],
                    outline_width: 0.03,
                });
            }
        }
        if session.ui.view_mode == StudioViewMode::Scene2d
            && (matches!(session.ui.tab, StudioUiTab::UiLayout)
                || session.ui.tool == StudioToolMode::EditUi)
        {
            if let Some(tree) = &session.ui_tree {
                let layout = tree.compute_layout([1280.0, 720.0]);
                for id in &layout.draw_order {
                    let Some(r) = layout.rects.get(id) else {
                        continue;
                    };
                    let sel = session.selected_ui_node.as_deref() == Some(id.as_str());
                    let x0 = cam_rect[0] + (r.x / 1280.0) * cam_rect[2];
                    let y0 = cam_rect[1] + (r.y / 720.0) * cam_rect[3];
                    let x1 = cam_rect[0] + ((r.x + r.w) / 1280.0) * cam_rect[2];
                    let y1 = cam_rect[1] + ((r.y + r.h) / 720.0) * cam_rect[3];
                    polys.push(Polygon2d {
                        points: vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]],
                        fill_color: if sel {
                            [1.0, 0.86, 0.24, 0.22]
                        } else {
                            [0.24, 0.62, 0.96, 0.10]
                        },
                        outline_color: if sel {
                            [1.0, 0.88, 0.28, 0.98]
                        } else {
                            [0.42, 0.78, 1.0, 0.72]
                        },
                        outline_width: if sel { 0.06 } else { 0.025 },
                    });
                }
            }
        }

        // Studio 4.0 Editable Collision / NavMesh / Occluder Polygons + Vertex Handles
        for poly in &session.polygons {
            if poly.vertices.len() >= 3 {
                let (fill, outline) = match poly.kind {
                    PolygonLayerKind::Collision => ([0.96, 0.48, 0.18, 0.26], [1.0, 0.62, 0.25, 0.96]),
                    PolygonLayerKind::NavMesh => ([0.20, 0.84, 0.92, 0.24], [0.35, 0.92, 1.0, 0.96]),
                    PolygonLayerKind::Occluder => ([0.88, 0.34, 0.94, 0.24], [0.98, 0.52, 1.0, 0.96]),
                };
                polys.push(Polygon2d {
                    points: poly.vertices.clone(),
                    fill_color: fill,
                    outline_color: outline,
                    outline_width: 0.045,
                });
            }
            for (vi, &v) in poly.vertices.iter().enumerate() {
                let sel = poly.selected_vertex == Some(vi);
                let h = if sel { 0.12 } else { 0.085 };
                polys.push(Polygon2d {
                    points: vec![
                        [v[0] - h, v[1] - h],
                        [v[0] + h, v[1] - h],
                        [v[0] + h, v[1] + h],
                        [v[0] - h, v[1] + h],
                    ],
                    fill_color: if sel { [1.0, 0.90, 0.25, 1.0] } else { [0.95, 0.96, 1.0, 0.95] },
                    outline_color: [0.08, 0.10, 0.14, 1.0],
                    outline_width: 0.025,
                });
            }
        }

        // Studio 4.0 Editable Bezier Path2D + Control Points & Tangent Handles
        for path in &session.paths {
            let curve_pts = path.sample_polyline(12);
            if curve_pts.len() >= 2 {
                lines.push(Line2d {
                    points: curve_pts,
                    width: 0.055,
                    color_start: [0.34, 0.94, 0.58, 0.98],
                    color_end: [0.58, 0.98, 0.72, 0.98],
                    closed: path.closed,
                });
            }
            for (pi, pt) in path.points.iter().enumerate() {
                let ho = [pt.pos[0] + pt.out_ctrl[0], pt.pos[1] + pt.out_ctrl[1]];
                lines.push(Line2d {
                    points: vec![pt.pos, ho],
                    width: 0.025,
                    color_start: [0.98, 0.76, 0.24, 0.85],
                    color_end: [0.98, 0.76, 0.24, 0.85],
                    closed: false,
                });
                let sel = path.selected_point == Some(pi);
                let d = if sel { 0.13 } else { 0.095 };
                polys.push(Polygon2d {
                    points: vec![
                        [pt.pos[0], pt.pos[1] - d],
                        [pt.pos[0] + d, pt.pos[1]],
                        [pt.pos[0], pt.pos[1] + d],
                        [pt.pos[0] - d, pt.pos[1]],
                    ],
                    fill_color: if sel { [1.0, 0.86, 0.22, 1.0] } else { [0.38, 0.96, 0.62, 0.96] },
                    outline_color: [0.06, 0.10, 0.08, 1.0],
                    outline_width: 0.025,
                });
            }
        }

        if session.live_debugger.show_gizmos {
            let nodes = session.scene_editor.node_world_positions_multi();
            let mut sel_positions: Vec<[f32; 2]> = Vec::new();
            for (_name, pos, is_primary, is_multi) in nodes {
                let sz = if is_primary { 0.24 } else if is_multi { 0.20 } else { 0.14 };
                let fill = if is_primary {
                    [1.0, 0.88, 0.24, 0.96]
                } else if is_multi {
                    [0.36, 0.96, 0.72, 0.92]
                } else {
                    [0.42, 0.78, 1.0, 0.82]
                };
                if is_multi {
                    sel_positions.push(pos);
                }
                polys.push(Polygon2d {
                    points: vec![
                        [pos[0], pos[1] - sz],
                        [pos[0] + sz, pos[1]],
                        [pos[0], pos[1] + sz],
                        [pos[0] - sz, pos[1]],
                    ],
                    fill_color: fill,
                    outline_color: [0.08, 0.10, 0.14, 0.95],
                    outline_width: 0.03,
                });
            }

            if let Some((lo, hi)) = session.scene_editor.marquee_rect {
                polys.push(Polygon2d {
                    points: vec![[lo[0], lo[1]], [hi[0], lo[1]], [hi[0], hi[1]], [lo[0], hi[1]]],
                    fill_color: [0.25, 0.86, 1.0, 0.14],
                    outline_color: [0.38, 0.94, 1.0, 0.95],
                    outline_width: 0.04,
                });
            }

            if sel_positions.len() >= 2 {
                let mut min_x = f32::INFINITY;
                let mut max_x = f32::NEG_INFINITY;
                let mut min_y = f32::INFINITY;
                let mut max_y = f32::NEG_INFINITY;
                for p in &sel_positions {
                    min_x = min_x.min(p[0]);
                    max_x = max_x.max(p[0]);
                    min_y = min_y.min(p[1]);
                    max_y = max_y.max(p[1]);
                }
                let pad = 0.42;
                polys.push(Polygon2d {
                    points: vec![
                        [min_x - pad, min_y - pad],
                        [max_x + pad, min_y - pad],
                        [max_x + pad, max_y + pad],
                        [min_x - pad, max_y + pad],
                    ],
                    fill_color: [1.0, 0.86, 0.25, 0.07],
                    outline_color: [1.0, 0.86, 0.25, 0.82],
                    outline_width: 0.035,
                });
            }

            if let Some(pivot) = session.scene_editor.selection_centroid() {
                let red = [0.96, 0.30, 0.30, 0.98];
                let green = [0.30, 0.94, 0.46, 0.98];
                let gold = [1.0, 0.86, 0.24, 0.98];
                match session.scene_editor.gizmo_mode {
                    Gizmo2dMode::Translate => {
                        lines.push(Line2d {
                            points: vec![pivot, [pivot[0] + 1.05, pivot[1]]],
                            width: 0.06,
                            color_start: red,
                            color_end: red,
                            closed: false,
                        });
                        polys.push(Polygon2d {
                            points: vec![
                                [pivot[0] + 1.22, pivot[1]],
                                [pivot[0] + 0.98, pivot[1] - 0.13],
                                [pivot[0] + 0.98, pivot[1] + 0.13],
                            ],
                            fill_color: red,
                            outline_color: red,
                            outline_width: 0.01,
                        });
                        lines.push(Line2d {
                            points: vec![pivot, [pivot[0], pivot[1] + 1.05]],
                            width: 0.06,
                            color_start: green,
                            color_end: green,
                            closed: false,
                        });
                        polys.push(Polygon2d {
                            points: vec![
                                [pivot[0], pivot[1] + 1.22],
                                [pivot[0] - 0.13, pivot[1] + 0.98],
                                [pivot[0] + 0.13, pivot[1] + 0.98],
                            ],
                            fill_color: green,
                            outline_color: green,
                            outline_width: 0.01,
                        });
                        polys.push(Polygon2d {
                            points: vec![
                                [pivot[0] - 0.14, pivot[1] - 0.14],
                                [pivot[0] + 0.14, pivot[1] - 0.14],
                                [pivot[0] + 0.14, pivot[1] + 0.14],
                                [pivot[0] - 0.14, pivot[1] + 0.14],
                            ],
                            fill_color: gold,
                            outline_color: [0.08, 0.10, 0.14, 1.0],
                            outline_width: 0.02,
                        });
                    }
                    Gizmo2dMode::Rotate => {
                        let r = 0.88;
                        let segs = 24usize;
                        let mut ring = Vec::with_capacity(segs + 1);
                        for i in 0..=segs {
                            let a = std::f32::consts::TAU * (i as f32 / segs as f32);
                            ring.push([pivot[0] + a.cos() * r, pivot[1] + a.sin() * r]);
                        }
                        lines.push(Line2d {
                            points: ring,
                            width: 0.055,
                            color_start: gold,
                            color_end: gold,
                            closed: false,
                        });
                        let ang = session
                            .scene_editor
                            .selected
                            .and_then(|id| session.scene_editor.tree.get(id))
                            .map(|n| n.local.rotation)
                            .unwrap_or(0.0);
                        lines.push(Line2d {
                            points: vec![pivot, [pivot[0] + ang.cos() * r, pivot[1] + ang.sin() * r]],
                            width: 0.06,
                            color_start: [0.35, 0.92, 1.0, 0.98],
                            color_end: [0.35, 0.92, 1.0, 0.98],
                            closed: false,
                        });
                    }
                    Gizmo2dMode::Scale => {
                        lines.push(Line2d {
                            points: vec![pivot, [pivot[0] + 0.95, pivot[1]]],
                            width: 0.055,
                            color_start: red,
                            color_end: red,
                            closed: false,
                        });
                        polys.push(Polygon2d {
                            points: vec![
                                [pivot[0] + 0.85, pivot[1] - 0.12],
                                [pivot[0] + 1.09, pivot[1] - 0.12],
                                [pivot[0] + 1.09, pivot[1] + 0.12],
                                [pivot[0] + 0.85, pivot[1] + 0.12],
                            ],
                            fill_color: red,
                            outline_color: [0.08, 0.10, 0.14, 1.0],
                            outline_width: 0.02,
                        });
                        lines.push(Line2d {
                            points: vec![pivot, [pivot[0], pivot[1] + 0.95]],
                            width: 0.055,
                            color_start: green,
                            color_end: green,
                            closed: false,
                        });
                        polys.push(Polygon2d {
                            points: vec![
                                [pivot[0] - 0.12, pivot[1] + 0.85],
                                [pivot[0] + 0.12, pivot[1] + 0.85],
                                [pivot[0] + 0.12, pivot[1] + 1.09],
                                [pivot[0] - 0.12, pivot[1] + 1.09],
                            ],
                            fill_color: green,
                            outline_color: [0.08, 0.10, 0.14, 1.0],
                            outline_width: 0.02,
                        });
                    }
                }
            }
        }

        // Studio 9.0: AutoTile 3x3 Live Brush Ghost Overlay
        if !session.autotile_preview_cells.is_empty() {
            for cell in &session.autotile_preview_cells {
                let x0 = cell.x as f32;
                let y0 = cell.y as f32;
                let x1 = x0 + 1.0;
                let y1 = y0 + 1.0;
                let (fill, outline) = if cell.is_center {
                    ([1.0, 0.84, 0.22, 0.30], [1.0, 0.90, 0.35, 0.98])
                } else {
                    ([0.24, 0.90, 1.0, 0.22], [0.40, 0.95, 1.0, 0.95])
                };
                polys.push(Polygon2d {
                    points: vec![[x0 + 0.04, y0 + 0.04], [x1 - 0.04, y0 + 0.04], [x1 - 0.04, y1 - 0.04], [x0 + 0.04, y1 - 0.04]],
                    fill_color: fill,
                    outline_color: outline,
                    outline_width: if cell.is_center { 0.06 } else { 0.045 },
                });
                let cx = x0 + 0.5;
                let cy = y0 + 0.5;
                let pip = 0.14;
                polys.push(Polygon2d {
                    points: vec![[cx, cy - pip], [cx + pip, cy], [cx, cy + pip], [cx - pip, cy]],
                    fill_color: outline,
                    outline_color: [0.06, 0.08, 0.12, 0.95],
                    outline_width: 0.02,
                });
            }
        }

        // Studio 9.0: Asset Thumbnail 4x4 Mosaic Gallery in Assets tab
        if session.ui.tab == StudioUiTab::Assets && !session.thumb_cache.entries.is_empty() {
            let [cl, ct, cw, ch] = cam_rect;
            polys.push(Polygon2d {
                points: vec![
                    [cl + cw * 0.04, ct + ch * 0.05],
                    [cl + cw * 0.96, ct + ch * 0.05],
                    [cl + cw * 0.96, ct + ch * 0.95],
                    [cl + cw * 0.04, ct + ch * 0.95],
                ],
                fill_color: [0.06, 0.08, 0.12, 0.88],
                outline_color: [0.28, 0.42, 0.62, 0.92],
                outline_width: 0.04,
            });
            let cols = 4usize;
            let card_w = (cw * 0.84) / cols as f32;
            let card_h = ch * 0.36;
            for (idx, info) in session.thumb_cache.entries.values().take(8).enumerate() {
                let col = idx % cols;
                let row = idx / cols;
                let bx = cl + cw * 0.08 + col as f32 * (card_w + cw * 0.02);
                let by = ct + ch * 0.10 + row as f32 * (card_h + ch * 0.06);
                let border_col = if info.cache_hit {
                    [0.36, 0.92, 0.56, 0.96]
                } else {
                    [0.42, 0.78, 1.0, 0.96]
                };
                polys.push(Polygon2d {
                    points: vec![[bx, by], [bx + card_w * 0.9, by], [bx + card_w * 0.9, by + card_h], [bx, by + card_h]],
                    fill_color: [0.11, 0.15, 0.21, 0.98],
                    outline_color: border_col,
                    outline_width: 0.035,
                });
                let mw = card_w * 0.76;
                let mh = card_h * 0.76;
                let mx0 = bx + card_w * 0.07;
                let my0 = by + card_h * 0.12;
                let cw_cell = mw / 4.0;
                let ch_cell = mh / 4.0;
                for (ci, rgba) in info.mosaic_4x4.iter().take(16).enumerate() {
                    let gx = (ci % 4) as f32;
                    let gy = (ci / 4) as f32;
                    let px0 = mx0 + gx * cw_cell;
                    let py0 = my0 + gy * ch_cell;
                    polys.push(Polygon2d {
                        points: vec![
                            [px0, py0],
                            [px0 + cw_cell * 0.92, py0],
                            [px0 + cw_cell * 0.92, py0 + ch_cell * 0.92],
                            [px0, py0 + ch_cell * 0.92],
                        ],
                        fill_color: [
                            rgba[0] as f32 / 255.0,
                            rgba[1] as f32 / 255.0,
                            rgba[2] as f32 / 255.0,
                            (rgba[3] as f32 / 255.0).max(0.35),
                        ],
                        outline_color: [0.08, 0.10, 0.14, 0.55],
                        outline_width: 0.01,
                    });
                }
            }
        }

        if !session.foliage_instances.is_empty() {
            let step = (session.foliage_instances.len() / 240).max(1);
            for inst in session.foliage_instances.iter().step_by(step) {
                let sz = 0.11;
                let p = inst.pos;
                polys.push(Polygon2d {
                    points: vec![
                        [p[0], p[1] - sz],
                        [p[0] + sz, p[1]],
                        [p[0], p[1] + sz],
                        [p[0] - sz, p[1]],
                    ],
                    fill_color: [0.32, 0.88, 0.42, 0.78],
                    outline_color: [0.12, 0.36, 0.16, 0.90],
                    outline_width: 0.02,
                });
            }
        }
        if session.atmosphere_fog > 0.01 || session.atmosphere_lut != "None" {
            let tint = match session.atmosphere_lut.to_ascii_lowercase().as_str() {
                "warm_golden" | "warmgolden" | "warm" => {
                    [1.0, 0.82, 0.42, (0.12 + session.atmosphere_fog * 0.25).min(0.45)]
                }
                "misty_jade" | "mistyjade" | "misty" => {
                    [0.42, 0.90, 0.78, (0.12 + session.atmosphere_fog * 0.25).min(0.45)]
                }
                "twilight_cinema" | "twilightcinema" | "twilight" => {
                    [0.48, 0.44, 0.86, (0.14 + session.atmosphere_fog * 0.25).min(0.45)]
                }
                _ => [0.78, 0.86, 0.94, (0.10 + session.atmosphere_fog * 0.25).min(0.45)],
            };
            let [l, t, w, _h] = cam_rect;
            polys.push(Polygon2d {
                points: vec![[l, t], [l + w, t], [l + w, t + 0.35], [l, t + 0.35]],
                fill_color: tint,
                outline_color: [tint[0], tint[1], tint[2], 0.55],
                outline_width: 0.02,
            });
        }

        if !session.combat_boxes.is_empty() || !session.sprite_editor.doc.sockets.is_empty() {
            let origin = session.map_editor.spawn;
            for boxes in session.combat_boxes.values() {
                for b in boxes {
                    let cx = origin[0] + b.offset[0];
                    let cy = origin[1] + b.offset[1];
                    let hw = b.size[0].abs() * 0.5;
                    let hh = b.size[1].abs() * 0.5;
                    let (fill, out) = match b.kind {
                        agp::gameplay2d::CombatBoxKind::Hitbox => (
                            [0.96, 0.24, 0.22, 0.38],
                            [1.0, 0.36, 0.32, 0.96],
                        ),
                        agp::gameplay2d::CombatBoxKind::Hurtbox => (
                            [0.24, 0.88, 0.42, 0.34],
                            [0.36, 0.98, 0.52, 0.96],
                        ),
                        agp::gameplay2d::CombatBoxKind::Guardbox => (
                            [0.25, 0.86, 0.98, 0.36],
                            [0.45, 0.94, 1.0, 0.96],
                        ),
                    };
                    polys.push(Polygon2d {
                        points: vec![
                            [cx - hw, cy - hh],
                            [cx + hw, cy - hh],
                            [cx + hw, cy + hh],
                            [cx - hw, cy + hh],
                        ],
                        fill_color: fill,
                        outline_color: out,
                        outline_width: 0.04,
                    });
                }
            }
            for offset in session.sprite_editor.doc.sockets.values() {
                let sx = origin[0] + offset[0];
                let sy = origin[1] + offset[1];
                let d = 0.22;
                let gold = [1.0, 0.86, 0.22, 0.98];
                lines.push(Line2d {
                    points: vec![[sx - d, sy], [sx + d, sy]],
                    width: 0.05,
                    color_start: gold,
                    color_end: gold,
                    closed: false,
                });
                lines.push(Line2d {
                    points: vec![[sx, sy - d], [sx, sy + d]],
                    width: 0.05,
                    color_start: gold,
                    color_end: gold,
                    closed: false,
                });
            }
        }

        // Phase 12 Studio 7.0: Dialogue Graph node cards/connectors + Quest Waypoints overlay
        for g in session.dialogue_graphs.values() {
            for node in g.nodes.values() {
                let p = if node.pos_hint[0].abs() < 1e-4 && node.pos_hint[1].abs() < 1e-4 {
                    [session.map_editor.spawn[0] + 1.5, session.map_editor.spawn[1] - 1.2]
                } else {
                    node.pos_hint
                };
                if let Some(next_id) = &node.next_node {
                    if let Some(target) = g.nodes.get(next_id) {
                        lines.push(Line2d {
                            points: vec![p, target.pos_hint],
                            width: 0.055,
                            color_start: [0.45, 0.88, 1.0, 0.92],
                            color_end: [0.85, 0.95, 1.0, 0.92],
                            closed: false,
                        });
                    }
                }
                for ch in &node.choices {
                    if let Some(next_id) = &ch.next_node {
                        if let Some(target) = g.nodes.get(next_id) {
                            lines.push(Line2d {
                                points: vec![p, target.pos_hint],
                                width: 0.055,
                                color_start: [1.0, 0.84, 0.28, 0.92],
                                color_end: [0.45, 0.92, 0.62, 0.92],
                                closed: false,
                            });
                        }
                    }
                }
                let hw = 0.58;
                let hh = 0.34;
                let col = node.emotion.badge_color();
                polys.push(Polygon2d {
                    points: vec![
                        [p[0] - hw, p[1] - hh],
                        [p[0] + hw, p[1] - hh],
                        [p[0] + hw, p[1] + hh],
                        [p[0] - hw, p[1] + hh],
                    ],
                    fill_color: [0.10, 0.14, 0.22, 0.88],
                    outline_color: col,
                    outline_width: 0.05,
                });
            }
        }
        for q in session.quest_dags.values() {
            for st in q.stages.values() {
                if let Some(wp) = st.waypoint_pos {
                    let s = 0.28;
                    polys.push(Polygon2d {
                        points: vec![
                            [wp[0], wp[1] - s],
                            [wp[0] + s, wp[1]],
                            [wp[0], wp[1] + s],
                            [wp[0] - s, wp[1]],
                        ],
                        fill_color: [1.0, 0.86, 0.22, 0.92],
                        outline_color: [1.0, 1.0, 0.85, 0.98],
                        outline_width: 0.04,
                    });
                }
            }
        }

        // Phase 13 Studio 7.5: Growth Curve & 30-Day Economy Polyline Chart in bottom-right viewport
        if !session.balance_curves.is_empty() || session.last_economy_sim.is_some() {
            let cw = cam_rect[2] * 0.30;
            let ch = cam_rect[3] * 0.28;
            let x0 = cam_rect[0] + cam_rect[2] - cw - 0.35;
            let y0 = cam_rect[1] + cam_rect[3] - ch - 0.35;
            polys.push(Polygon2d {
                points: vec![[x0, y0], [x0 + cw, y0], [x0 + cw, y0 + ch], [x0, y0 + ch]],
                fill_color: [0.06, 0.09, 0.16, 0.86],
                outline_color: [0.42, 0.88, 1.0, 0.92],
                outline_width: 0.04,
            });
            if let Some(curve) = session.balance_curves.values().next() {
                let pts = curve.sample_series(16);
                let ymin = pts.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
                let ymax = pts.iter().map(|p| p[1]).fold(f32::NEG_INFINITY, f32::max);
                let yspan = (ymax - ymin).max(1e-3);
                let xmin = pts.first().map(|p| p[0]).unwrap_or(0.0);
                let xmax = pts.last().map(|p| p[0]).unwrap_or(1.0);
                let xspan = (xmax - xmin).max(1e-3);
                let mapped: Vec<[f32; 2]> = pts
                    .into_iter()
                    .map(|[x, y]| {
                        let u = (x - xmin) / xspan;
                        let v = (y - ymin) / yspan;
                        [
                            x0 + 0.18 + u * (cw - 0.36),
                            y0 + ch - 0.18 - v * (ch - 0.36),
                        ]
                    })
                    .collect();
                lines.push(Line2d {
                    points: mapped,
                    width: 0.055,
                    color_start: [0.38, 0.92, 1.0, 0.98],
                    color_end: [0.38, 0.92, 1.0, 0.98],
                    closed: false,
                });
            }
            if let Some(es) = &session.last_economy_sim {
                let max_g = es.peak_gold.max(100.0);
                let n = es.daily_series.len().max(2) - 1;
                let col = if es.alerts.is_empty() {
                    [1.0, 0.84, 0.26, 0.98]
                } else {
                    [1.0, 0.34, 0.32, 0.98]
                };
                let mapped: Vec<[f32; 2]> = es
                    .daily_series
                    .iter()
                    .enumerate()
                    .map(|(i, s)| {
                        let u = i as f32 / n as f32;
                        let v = (s.gold / max_g).clamp(0.0, 1.0);
                        [
                            x0 + 0.18 + u * (cw - 0.36),
                            y0 + ch - 0.18 - v * (ch - 0.36),
                        ]
                    })
                    .collect();
                if mapped.len() >= 2 {
                    lines.push(Line2d {
                        points: mapped,
                        width: 0.055,
                        color_start: col,
                        color_end: col,
                        closed: false,
                    });
                }
            }
        }

        // Phase 14 Studio 8.0: Timeline 2.0 Eased Curve & Playhead Overlay in bottom-left viewport
        if session.timeline.show_curve_overlay && !session.timeline.tracks.is_empty() {
            let cw = cam_rect[2] * 0.30;
            let ch = cam_rect[3] * 0.28;
            let x0 = cam_rect[0] + 0.35;
            let y0 = cam_rect[1] + cam_rect[3] - ch - 0.35;
            polys.push(Polygon2d {
                points: vec![[x0, y0], [x0 + cw, y0], [x0 + cw, y0 + ch], [x0, y0 + ch]],
                fill_color: [0.06, 0.08, 0.14, 0.86],
                outline_color: [1.0, 0.84, 0.36, 0.90],
                outline_width: 0.04,
            });
            let dur = session.timeline.duration.max(0.05);
            let mut vmin = f32::INFINITY;
            let mut vmax = f32::NEG_INFINITY;
            for tr in &session.timeline.tracks {
                for &(_, v) in &tr.keyframes {
                    vmin = vmin.min(v);
                    vmax = vmax.max(v);
                }
            }
            if !vmin.is_finite() || !vmax.is_finite() {
                vmin = 0.0;
                vmax = 1.0;
            }
            let vspan = (vmax - vmin).max(0.5);
            for (ti, tr) in session.timeline.tracks.iter().enumerate() {
                if tr.muted || tr.keyframes.is_empty() {
                    continue;
                }
                let mut pts = Vec::with_capacity(21);
                for s in 0..=20 {
                    let u = s as f32 / 20.0;
                    let t = u * dur;
                    if let Some(val) = session.timeline.sample_eased(&tr.target, &tr.prop, t) {
                        let vn = ((val - vmin) / vspan).clamp(0.0, 1.0);
                        pts.push([
                            x0 + 0.16 + u * (cw - 0.32),
                            y0 + ch - 0.16 - vn * (ch - 0.32),
                        ]);
                    }
                }
                if pts.len() >= 2 {
                    lines.push(Line2d {
                        points: pts,
                        width: 0.048,
                        color_start: tr.color,
                        color_end: tr.color,
                        closed: false,
                    });
                }
                for (ki, &(kt, kv)) in tr.keyframes.iter().enumerate() {
                    let u = (kt / dur).clamp(0.0, 1.0);
                    let vn = ((kv - vmin) / vspan).clamp(0.0, 1.0);
                    let kx = x0 + 0.16 + u * (cw - 0.32);
                    let ky = y0 + ch - 0.16 - vn * (ch - 0.32);
                    let sel = session.timeline.selected_key == Some((ti, ki));
                    let d = if sel { 0.10 } else { 0.065 };
                    polys.push(Polygon2d {
                        points: vec![[kx, ky - d], [kx + d, ky], [kx, ky + d], [kx - d, ky]],
                        fill_color: if sel { [1.0, 0.90, 0.25, 1.0] } else { tr.color },
                        outline_color: [0.04, 0.06, 0.10, 1.0],
                        outline_width: 0.02,
                    });
                }
            }
            let pu = (session.timeline.playhead / dur).clamp(0.0, 1.0);
            let px = x0 + 0.16 + pu * (cw - 0.32);
            lines.push(Line2d {
                points: vec![[px, y0 + 0.10], [px, y0 + ch - 0.10]],
                width: 0.045,
                color_start: [1.0, 0.28, 0.28, 0.98],
                color_end: [1.0, 0.28, 0.28, 0.98],
                closed: false,
            });
        }

        // Phase 17 Studio 9.5: 4-Bone Weight Heatmap + Skeleton + IK Crosshair + Frame-Data Action Overlay
        if session.ui.view_mode == StudioViewMode::RigAction {
            let anchor = session
                .rig_editor
                .active_skeleton()
                .map_or(session.map_editor.spawn, |s| s.root_pos);
            if let (Some(skel), Some(mesh)) = (
                session.rig_editor.active_skeleton(),
                session.rig_editor.active_mesh(),
            ) {
                let poses = skel.world_poses();
                let deformed = mesh.deform(&poses);
                for tri in mesh.indices.chunks_exact(3) {
                    let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
                    if let (Some(pa), Some(pb), Some(pc)) =
                        (deformed.get(a), deformed.get(b), deformed.get(c))
                    {
                        lines.push(Line2d {
                            points: vec![pa.pos, pb.pos, pc.pos, pa.pos],
                            width: 0.03,
                            color_start: [0.35, 0.78, 0.96, 0.65],
                            color_end: [0.35, 0.78, 0.96, 0.65],
                            closed: true,
                        });
                    }
                }
                if session.rig_editor.show_weight_heatmap {
                    for (vi, dv) in deformed.iter().enumerate() {
                        let col = mesh.weight_heatmap_color(vi, session.rig_editor.focus_bone_idx);
                        let r = 0.09;
                        polys.push(Polygon2d {
                            points: vec![
                                [dv.pos[0], dv.pos[1] - r],
                                [dv.pos[0] + r, dv.pos[1]],
                                [dv.pos[0], dv.pos[1] + r],
                                [dv.pos[0] - r, dv.pos[1]],
                            ],
                            fill_color: col,
                            outline_color: [0.06, 0.08, 0.12, 0.95],
                            outline_width: 0.02,
                        });
                    }
                }
            }
            if let Some(skel) = session.rig_editor.active_skeleton() {
                let poses = skel.world_poses();
                for (bi, pose) in poses.iter().enumerate() {
                    let is_focus = bi == session.rig_editor.focus_bone_idx;
                    let bcol = if is_focus {
                        [1.0, 0.88, 0.24, 0.98]
                    } else {
                        [0.86, 0.94, 1.0, 0.92]
                    };
                    lines.push(Line2d {
                        points: vec![pose.origin, pose.tip],
                        width: if is_focus { 0.08 } else { 0.055 },
                        color_start: bcol,
                        color_end: bcol,
                        closed: false,
                    });
                    let s = 0.075;
                    polys.push(Polygon2d {
                        points: vec![
                            [pose.origin[0] - s, pose.origin[1] - s],
                            [pose.origin[0] + s, pose.origin[1] - s],
                            [pose.origin[0] + s, pose.origin[1] + s],
                            [pose.origin[0] - s, pose.origin[1] + s],
                        ],
                        fill_color: bcol,
                        outline_color: [0.08, 0.10, 0.16, 1.0],
                        outline_width: 0.02,
                    });
                }
                for st in &session.rig_editor.ik_stacks {
                    if st.skeleton_id != skel.id {
                        continue;
                    }
                    for c in &st.constraints {
                        if !c.enabled {
                            continue;
                        }
                        if let Some(tip_idx) = c.tip_bone_idx() {
                            if let Some(tip) = poses.get(tip_idx).map(|p| p.tip) {
                                lines.push(Line2d {
                                    points: vec![tip, c.target],
                                    width: 0.03,
                                    color_start: [0.98, 0.36, 0.88, 0.72],
                                    color_end: [0.98, 0.36, 0.88, 0.72],
                                    closed: false,
                                });
                            }
                        }
                        let d = 0.22;
                        let mag = [1.0, 0.28, 0.92, 0.98];
                        lines.push(Line2d {
                            points: vec![[c.target[0] - d, c.target[1]], [c.target[0] + d, c.target[1]]],
                            width: 0.05,
                            color_start: mag,
                            color_end: mag,
                            closed: false,
                        });
                        lines.push(Line2d {
                            points: vec![[c.target[0], c.target[1] - d], [c.target[0], c.target[1] + d]],
                            width: 0.05,
                            color_start: mag,
                            color_end: mag,
                            closed: false,
                        });
                    }
                }
            }

            let sample = session.rig_editor.current_sample();
            for b in &sample.boxes {
                let cx = anchor[0] + b.offset[0];
                let cy = anchor[1] + b.offset[1];
                let hw = b.size[0].abs() * 0.5;
                let hh = b.size[1].abs() * 0.5;
                let (fill, out) = match b.kind {
                    CombatBoxKind::Hitbox => ([0.98, 0.22, 0.22, 0.36], [1.0, 0.36, 0.32, 0.98]),
                    CombatBoxKind::Hurtbox => ([0.24, 0.88, 0.42, 0.34], [0.36, 0.98, 0.52, 0.98]),
                    CombatBoxKind::Guardbox => ([0.24, 0.86, 0.98, 0.34], [0.46, 0.94, 1.0, 0.98]),
                };
                polys.push(Polygon2d {
                    points: vec![
                        [cx - hw, cy - hh],
                        [cx + hw, cy - hh],
                        [cx + hw, cy + hh],
                        [cx - hw, cy + hh],
                    ],
                    fill_color: fill,
                    outline_color: out,
                    outline_width: 0.045,
                });
            }
            if let Some(clip) = session.rig_editor.active_clip() {
                if session.rig_editor.show_root_motion_path && !clip.root_motion.keyframes.is_empty()
                {
                    let rm_pts: Vec<[f32; 2]> = clip
                        .root_motion
                        .keyframes
                        .iter()
                        .map(|k| [anchor[0] + k.pos[0], anchor[1] + k.pos[1]])
                        .collect();
                    if rm_pts.len() >= 2 {
                        lines.push(Line2d {
                            points: rm_pts.clone(),
                            width: 0.055,
                            color_start: [1.0, 0.84, 0.25, 0.95],
                            color_end: [1.0, 0.54, 0.20, 0.95],
                            closed: false,
                        });
                    }
                    let cur_rm = [
                        anchor[0] + sample.root_motion_pos[0],
                        anchor[1] + sample.root_motion_pos[1],
                    ];
                    let r = 0.14;
                    polys.push(Polygon2d {
                        points: vec![
                            [cur_rm[0], cur_rm[1] - r],
                            [cur_rm[0] + r, cur_rm[1]],
                            [cur_rm[0], cur_rm[1] + r],
                            [cur_rm[0] - r, cur_rm[1]],
                        ],
                        fill_color: [1.0, 0.88, 0.28, 0.96],
                        outline_color: [0.1, 0.1, 0.12, 1.0],
                        outline_width: 0.025,
                    });
                }
                if session.rig_editor.show_vfx_preview {
                    for cue in &clip.vfx_cues {
                        if !cue.is_active_at(sample.frame) {
                            continue;
                        }
                        if let ActionVfxKind::SlashRibbon {
                            inner_radius,
                            outer_radius,
                            start_rad,
                            end_rad,
                            color,
                            bone_idx,
                        } = &cue.kind
                        {
                            let arc_origin = bone_idx
                                .and_then(|bi| {
                                    session
                                        .rig_editor
                                        .active_skeleton()
                                        .and_then(|s| s.end_effector(bi))
                                })
                                .unwrap_or(anchor);
                            let arc = SlashArc2d {
                                origin: arc_origin,
                                inner_radius: *inner_radius,
                                outer_radius: *outer_radius,
                                start_rad: *start_rad,
                                end_rad: *end_rad,
                                color: *color,
                                age: 0.0,
                                max_age: 1.0,
                            };
                            polys.push(Polygon2d {
                                points: arc.to_polygon_points(12),
                                fill_color: [color[0], color[1], color[2], color[3] * 0.42],
                                outline_color: *color,
                                outline_width: 0.035,
                            });
                        }
                    }
                }
            }
        }

        } // end if session.ui.view_mode != StudioViewMode::NodeGraph

        if let Some(vp) = &self.vector_pipeline {
            let canvas_view = self.canvas_target.as_ref().expect("canvas_target").view();
            vp.render(gpu, canvas_view, cam_rect, &lines, &polys, &[]);
        } else {
            let vp = Vector2dPipeline::new(gpu, OffscreenTarget::FORMAT)
                .map_err(|e| format!("Vector2dPipeline: {e}"))?;
            let canvas_view = self.canvas_target.as_ref().expect("canvas_target").view();
            vp.render(gpu, canvas_view, cam_rect, &lines, &polys, &[]);
            self.vector_pipeline = Some(vp);
        }

        // Composite full-window Iced 4-pane dock + center viewport slot
        if self.blit_pipeline.is_none() || self.blit_format != Some(dest_format) {
            self.blit_pipeline = Some(StudioSplitBlit::new(gpu, dest_format));
            self.blit_format = Some(dest_format);
        }
        let [cx, cy, cw, ch] = dock.center_rect_px(self.width, self.height);
        let fw = self.width.max(1) as f32;
        let fh = self.height.max(1) as f32;
        let rect_uv = [
            cx as f32 / fw,
            cy as f32 / fh,
            (cx + cw) as f32 / fw,
            (cy + ch) as f32 / fh,
        ];
        let chrome_view = self.iced_surface.as_ref().expect("iced_surface").content();
        let canvas_view = self.canvas_target.as_ref().expect("canvas_target").view();
        self.blit_pipeline
            .as_ref()
            .expect("blit")
            .render(gpu, dest_view, chrome_view, canvas_view, rect_uv);
        Ok(())
    }

    pub fn capture_png(
        &mut self,
        gpu: &GpuDevice,
        session: &mut Studio2dSession,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>, String> {
        let out = OffscreenTarget::new(gpu, width, height)
            .map_err(|e| format!("workbench OffscreenTarget: {e}"))?;
        self.render_to_view(
            gpu,
            session,
            OffscreenTarget::FORMAT,
            out.view(),
            width,
            height,
        )?;
        let (png, _) = capture_png(gpu, &out).map_err(|e| format!("workbench capture_png: {e}"))?;
        Ok(png)
    }
}

struct StudioSplitBlit {
    pipeline: wgpu::RenderPipeline,
    bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
}

impl StudioSplitBlit {
    fn new(gpu: &GpuDevice, format: wgpu::TextureFormat) -> Self {
        let shader = gpu.device().create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("studio_split_blit"),
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(SPLIT_BLIT_WGSL)),
        });
        let bgl = gpu
            .device()
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("studio_split_bgl"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 3,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                ],
            });
        let pl = gpu
            .device()
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("studio_split_pl"),
                bind_group_layouts: &[&bgl],
                push_constant_ranges: &[],
            });
        let pipeline = gpu
            .device()
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("studio_split_pipe"),
                layout: Some(&pl),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    buffers: &[],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_main"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            });
        let sampler = gpu.device().create_sampler(&wgpu::SamplerDescriptor {
            label: Some("studio_split_samp"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            pipeline,
            bgl,
            sampler,
        }
    }

    fn render(
        &self,
        gpu: &GpuDevice,
        dest_view: &wgpu::TextureView,
        chrome_view: &wgpu::TextureView,
        canvas_view: &wgpu::TextureView,
        rect_uv: [f32; 4],
    ) {
        use wgpu::util::DeviceExt;
        let mut raw = [0u8; 16];
        for (i, f) in rect_uv.iter().enumerate() {
            raw[i * 4..(i + 1) * 4].copy_from_slice(&f.to_le_bytes());
        }
        let ubo = gpu
            .device()
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("studio_split_ubo"),
                contents: &raw,
                usage: wgpu::BufferUsages::UNIFORM,
            });

        let bg = gpu.device().create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("studio_split_bg"),
            layout: &self.bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(chrome_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(canvas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: ubo.as_entire_binding(),
                },
            ],
        });

        let mut enc = gpu
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("studio_split_enc"),
            });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("studio_split_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: dest_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bg, &[]);
            pass.draw(0..3, 0..1);
        }
        gpu.queue().submit(Some(enc.finish()));
    }
}

const SPLIT_BLIT_WGSL: &str = r#"
struct Params {
    u0: f32,
    v0: f32,
    u1: f32,
    v1: f32,
};

@group(0) @binding(0) var tex_chrome: texture_2d<f32>;
@group(0) @binding(1) var tex_canvas: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var<uniform> params: Params;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var out: VsOut;
    let x = f32((vid & 1u) * 2u) * 2.0 - 1.0;
    let y = f32(((vid >> 1u) & 1u) * 2u) * 2.0 - 1.0;
    out.pos = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>((x + 1.0) * 0.5, (1.0 - y) * 0.5);
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let c_chrome = textureSampleLevel(tex_chrome, samp, in.uv, 0.0);
    let inside = in.uv.x >= params.u0 && in.uv.x <= params.u1 && in.uv.y >= params.v0 && in.uv.y <= params.v1;
    if (inside) {
        let cu = (in.uv.x - params.u0) / max(params.u1 - params.u0, 0.0001);
        let cv = (in.uv.y - params.v0) / max(params.v1 - params.v0, 0.0001);
        let border = abs(in.uv.x - params.u0) < 0.0018 || abs(in.uv.x - params.u1) < 0.0018
            || abs(in.uv.y - params.v0) < 0.0025 || abs(in.uv.y - params.v1) < 0.0025;
        if (border) {
            return vec4<f32>(0.28, 0.56, 0.88, 1.0);
        }
        return textureSampleLevel(tex_canvas, samp, vec2<f32>(cu, cv), 0.0);
    }
    return c_chrome;
}
"#;
