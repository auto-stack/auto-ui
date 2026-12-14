//! AutoUI/Iced workbench panel for `age-2d-studio` (`SurfaceUi`).

use agp::host::iced_surface::{SurfaceElement, SurfaceUi};
use agp::render2d::{AutoTileMode, GridLayout};
use iced::widget::{button, column, container, row, text};
use iced_wgpu::core::Color;
use serde::{Deserialize, Serialize};

use super::scene_editor::Gizmo2dMode;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StudioUiTab {
    TileSet,
    TileMap,
    SpriteAnim,
    Scene2d,
    Profiler,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioToolMode {
    SelectGizmo,
    PaintTile,
    EraseTile,
}

impl Default for StudioToolMode {
    fn default() -> Self {
        Self::SelectGizmo
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum StudioUiMsg {
    SelectTab(StudioUiTab),
    SetTool(StudioToolMode),
    SetGizmo(Gizmo2dMode),
    TileStep(i32),
    ZoomStep(f32),
    AddSceneNode,
    Undo,
    Redo,
    ToggleLayout,
    RunAutoBump,
    ToggleLockBump,
    Save,
    ExportPck,
    PlayPreview,
    SelectTile(u32),
    GeneratePromptAnim,
    ToggleOnionSkin,
}

/// Declarative Studio 2D workbench UI rendered via `IcedSurface`.
#[derive(Clone, Debug)]
pub struct Studio2dUi {
    pub tab: StudioUiTab,
    pub tool: StudioToolMode,
    pub layout: GridLayout,
    pub autotile_mode: AutoTileMode,
    pub selected_tile_id: u32,
    pub selected_solid: bool,
    pub bump_locked: bool,
    pub tile_count: usize,
    pub layer_count: usize,
    pub validation_issues: usize,
    pub sprite_clips: usize,
    pub sprite_frames: usize,
    pub sprite_max_jitter_px: f32,
    pub onion_skin_enabled: bool,
    pub scene_nodes: usize,
    pub gizmo_mode: Gizmo2dMode,
    pub viewport_zoom: f32,
    pub viewport_pan: [f32; 2],
    pub cursor_world: [f32; 2],
    pub selected_node_name: Option<String>,
    pub project_title: String,
    pub last_pck_path: Option<String>,
    pub profiler_avg_ms: f32,
    pub status_line: String,
    pub last_msg: Option<StudioUiMsg>,
}

impl Default for Studio2dUi {
    fn default() -> Self {
        Self {
            tab: StudioUiTab::Scene2d,
            tool: StudioToolMode::SelectGizmo,
            layout: GridLayout::Square,
            autotile_mode: AutoTileMode::Cardinal4,
            selected_tile_id: 1,
            selected_solid: false,
            bump_locked: false,
            tile_count: 0,
            layer_count: 1,
            validation_issues: 0,
            sprite_clips: 0,
            sprite_frames: 0,
            sprite_max_jitter_px: 0.0,
            onion_skin_enabled: true,
            scene_nodes: 0,
            gizmo_mode: Gizmo2dMode::Translate,
            viewport_zoom: 1.0,
            viewport_pan: [0.0, 0.0],
            cursor_world: [0.0, 0.0],
            selected_node_name: None,
            project_title: "Untitled".into(),
            last_pck_path: None,
            profiler_avg_ms: 0.0,
            status_line: "Ready".into(),
            last_msg: None,
        }
    }
}

impl SurfaceUi for Studio2dUi {
    type Message = StudioUiMsg;

    fn view(&self) -> SurfaceElement<'_, Self::Message> {
        let fg = Color::from_rgb(0.92, 0.95, 0.99);
        let accent = Color::from_rgb(1.0, 0.84, 0.42);
        let muted = Color::from_rgb(0.68, 0.78, 0.88);
        let layout_str = match self.layout {
            GridLayout::Square => "Square",
            GridLayout::IsometricDiamond => "IsoDiamond",
            GridLayout::IsometricStaggered => "IsoStaggered",
        };
        let tool_str = match self.tool {
            StudioToolMode::SelectGizmo => "Select/Gizmo",
            StudioToolMode::PaintTile => "PaintTile",
            StudioToolMode::EraseTile => "EraseTile",
        };

        let row1 = row![
            button(text("TileSet").size(12)).on_press(StudioUiMsg::SelectTab(StudioUiTab::TileSet)),
            button(text("TileMap").size(12)).on_press(StudioUiMsg::SelectTab(StudioUiTab::TileMap)),
            button(text("SpriteAnim").size(12)).on_press(StudioUiMsg::SelectTab(StudioUiTab::SpriteAnim)),
            button(text("Scene2D").size(12)).on_press(StudioUiMsg::SelectTab(StudioUiTab::Scene2d)),
            button(text("Profiler").size(12)).on_press(StudioUiMsg::SelectTab(StudioUiTab::Profiler)),
            button(text("Undo").size(12)).on_press(StudioUiMsg::Undo),
            button(text("Redo").size(12)).on_press(StudioUiMsg::Redo),
            button(text(format!("Layout:{layout_str}")).size(12)).on_press(StudioUiMsg::ToggleLayout),
            button(text("Save").size(12)).on_press(StudioUiMsg::Save),
            button(text("Export .pck").size(12)).on_press(StudioUiMsg::ExportPck),
            button(text("Play ▶").size(12)).on_press(StudioUiMsg::PlayPreview),
        ]
        .spacing(5);

        let row2 = row![
            button(text("Select[V]").size(12)).on_press(StudioUiMsg::SetTool(StudioToolMode::SelectGizmo)),
            button(text("Paint[B]").size(12)).on_press(StudioUiMsg::SetTool(StudioToolMode::PaintTile)),
            button(text("Erase[X]").size(12)).on_press(StudioUiMsg::SetTool(StudioToolMode::EraseTile)),
            button(text("Move[W]").size(12)).on_press(StudioUiMsg::SetGizmo(Gizmo2dMode::Translate)),
            button(text("Rot[E]").size(12)).on_press(StudioUiMsg::SetGizmo(Gizmo2dMode::Rotate)),
            button(text("Scale[R]").size(12)).on_press(StudioUiMsg::SetGizmo(Gizmo2dMode::Scale)),
            button(text("Tile-").size(12)).on_press(StudioUiMsg::TileStep(-1)),
            text(format!("Tile#{}", self.selected_tile_id)).size(12).color(accent),
            button(text("Tile+").size(12)).on_press(StudioUiMsg::TileStep(1)),
            button(text("+Node").size(12)).on_press(StudioUiMsg::AddSceneNode),
            button(text("Zoom-").size(12)).on_press(StudioUiMsg::ZoomStep(-0.2)),
            button(text("Zoom+").size(12)).on_press(StudioUiMsg::ZoomStep(0.2)),
        ]
        .spacing(5);

        let inspector = container(
            column![
                text(format!(
                    "AGE Studio 3.0 — {} | Tab: {:?} | Tool: {} | Gizmo: {:?} | Sel: {} | Zoom: {:.2}x",
                    self.project_title,
                    self.tab,
                    tool_str,
                    self.gizmo_mode,
                    self.selected_node_name.as_deref().unwrap_or("None"),
                    self.viewport_zoom,
                ))
                .size(13)
                .color(fg),
                text(format!(
                    "Tiles: {} | Layers: {} | Nodes: {} | Cursor: ({:.2}, {:.2}) | Issues: {} | {}",
                    self.tile_count,
                    self.layer_count,
                    self.scene_nodes,
                    self.cursor_world[0],
                    self.cursor_world[1],
                    self.validation_issues,
                    self.status_line
                ))
                .size(12)
                .color(muted),
            ]
            .spacing(3),
        )
        .padding(4);

        container(column![row1, row2, inspector].spacing(5).padding(8)).into()
    }

    fn update(&mut self, message: Self::Message) {
        match &message {
            StudioUiMsg::SelectTab(t) => self.tab = t.clone(),
            StudioUiMsg::SetTool(t) => self.tool = *t,
            StudioUiMsg::SetGizmo(g) => self.gizmo_mode = *g,
            StudioUiMsg::ToggleLayout => {
                self.layout = match self.layout {
                    GridLayout::Square => GridLayout::IsometricDiamond,
                    _ => GridLayout::Square,
                };
            }
            StudioUiMsg::ToggleLockBump => self.bump_locked = !self.bump_locked,
            StudioUiMsg::SelectTile(id) => self.selected_tile_id = *id,
            StudioUiMsg::TileStep(d) => {
                let next = (self.selected_tile_id as i32 + *d).max(1) as u32;
                self.selected_tile_id = next;
            }
            StudioUiMsg::ToggleOnionSkin => self.onion_skin_enabled = !self.onion_skin_enabled,
            _ => {}
        }
        self.last_msg = Some(message);
    }

    fn background(&self) -> Color {
        Color::from_rgba(0.10, 0.12, 0.16, 1.0)
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}
