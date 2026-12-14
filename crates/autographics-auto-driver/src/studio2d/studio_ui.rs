//! AutoUI/Iced workbench panel for `age-2d-studio` (`SurfaceUi`).

use agp::host::iced_surface::{SurfaceElement, SurfaceUi};
use agp::render2d::{AutoTileMode, GridLayout};
use iced::widget::{button, column, container, row, text};
use iced_wgpu::core::Color;

use super::scene_editor::Gizmo2dMode;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StudioUiTab {
    TileSet,
    TileMap,
    SpriteAnim,
    Scene2d,
    Profiler,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StudioUiMsg {
    SelectTab(StudioUiTab),
    Undo,
    Redo,
    ToggleLayout,
    RunAutoBump,
    ToggleLockBump,
    Save,
    PlayPreview,
    SelectTile(u32),
    GeneratePromptAnim,
    ToggleOnionSkin,
}

/// Declarative Studio 2D workbench UI rendered via `IcedSurface`.
#[derive(Clone, Debug)]
pub struct Studio2dUi {
    pub tab: StudioUiTab,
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
    pub selected_node_name: Option<String>,
    pub profiler_avg_ms: f32,
    pub status_line: String,
    pub last_msg: Option<StudioUiMsg>,
}

impl Default for Studio2dUi {
    fn default() -> Self {
        Self {
            tab: StudioUiTab::TileSet,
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
            selected_node_name: None,
            profiler_avg_ms: 0.0,
            status_line: "Ready".into(),
            last_msg: None,
        }
    }
}

impl SurfaceUi for Studio2dUi {
    type Message = StudioUiMsg;

    fn view(&self) -> SurfaceElement<'_, Self::Message> {
        let layout_str = match self.layout {
            GridLayout::Square => "Square",
            GridLayout::IsometricDiamond => "IsoDiamond",
            GridLayout::IsometricStaggered => "IsoStaggered",
        };
        let mode_str = match self.autotile_mode {
            AutoTileMode::Cardinal4 => "Cardinal4",
            AutoTileMode::Blob47 => "Blob47",
            AutoTileMode::TerrainPeering => "Peering",
        };

        let toolbar = row![
            button(text("TileSet").size(13)).on_press(StudioUiMsg::SelectTab(StudioUiTab::TileSet)),
            button(text("TileMap").size(13)).on_press(StudioUiMsg::SelectTab(StudioUiTab::TileMap)),
            button(text("SpriteAnim").size(13)).on_press(StudioUiMsg::SelectTab(StudioUiTab::SpriteAnim)),
            button(text("Scene2D").size(13)).on_press(StudioUiMsg::SelectTab(StudioUiTab::Scene2d)),
            button(text("Profiler").size(13)).on_press(StudioUiMsg::SelectTab(StudioUiTab::Profiler)),
            button(text("Undo").size(13)).on_press(StudioUiMsg::Undo),
            button(text("Redo").size(13)).on_press(StudioUiMsg::Redo),
            button(text(format!("Layout: {layout_str}")).size(13)).on_press(StudioUiMsg::ToggleLayout),
            button(text("AutoBump").size(13)).on_press(StudioUiMsg::RunAutoBump),
            button(text("GenAnim").size(13)).on_press(StudioUiMsg::GeneratePromptAnim),
            button(text("Save").size(13)).on_press(StudioUiMsg::Save),
            button(text("Play ▶").size(13)).on_press(StudioUiMsg::PlayPreview),
        ]
        .spacing(6);

        let inspector = container(
            column![
                text(format!("Active Tab: {:?}", self.tab)).size(14),
                text(format!(
                    "Tiles: {} | Layers: {} | AutoTile: {} | Sprite: {} frames / {} clips (jitter {:.2}px)",
                    self.tile_count,
                    self.layer_count,
                    mode_str,
                    self.sprite_frames,
                    self.sprite_clips,
                    self.sprite_max_jitter_px
                ))
                .size(13),
                text(format!(
                    "Selected Tile #{} | solid={} | locked={} | onion={}",
                    self.selected_tile_id, self.selected_solid, self.bump_locked, self.onion_skin_enabled
                ))
                .size(13),
                row![
                    button(text("Select #1").size(12)).on_press(StudioUiMsg::SelectTile(1)),
                    button(text("Toggle Lock").size(12)).on_press(StudioUiMsg::ToggleLockBump),
                    button(text("Onion Skin").size(12)).on_press(StudioUiMsg::ToggleOnionSkin),
                ]
                .spacing(6),
                text(format!(
                    "SceneNodes: {} | Sel: {} | Gizmo: {:?} (zoom {:.2}x) | AvgFrame: {:.2}ms | Validation: {} issues | {}",
                    self.scene_nodes,
                    self.selected_node_name.as_deref().unwrap_or("None"),
                    self.gizmo_mode,
                    self.viewport_zoom,
                    self.profiler_avg_ms,
                    self.validation_issues,
                    self.status_line
                ))
                .size(12),
            ]
            .spacing(6),
        )
        .padding(8);

        container(column![toolbar, inspector].spacing(8).padding(10)).into()
    }

    fn update(&mut self, message: Self::Message) {
        match &message {
            StudioUiMsg::SelectTab(t) => self.tab = t.clone(),
            StudioUiMsg::ToggleLayout => {
                self.layout = match self.layout {
                    GridLayout::Square => GridLayout::IsometricDiamond,
                    _ => GridLayout::Square,
                };
            }
            StudioUiMsg::ToggleLockBump => self.bump_locked = !self.bump_locked,
            StudioUiMsg::SelectTile(id) => self.selected_tile_id = *id,
            StudioUiMsg::ToggleOnionSkin => self.onion_skin_enabled = !self.onion_skin_enabled,
            _ => {}
        }
        self.last_msg = Some(message);
    }

    fn background(&self) -> Color {
        Color::from_rgba(0.11, 0.12, 0.15, 1.0)
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}
