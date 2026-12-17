//! AutoUI/Iced Studio 4.0 Four-Pane Docked IDE chrome for `age-2d-studio` (`SurfaceUi`).

use std::collections::BTreeMap;

use agp::host::iced_surface::{SurfaceElement, SurfaceUi};
use agp::render2d::{AutoTileMode, GridLayout};
use iced::widget::{button, column, container, row, text};
use iced::Length;
use iced_wgpu::core::Color;
use serde::{Deserialize, Serialize};

use super::debug_profiler::DebugOverlayFlags;
use super::scene_editor::Gizmo2dMode;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StudioUiTab {
    TileSet,
    TileMap,
    SpriteAnim,
    Scene2d,
    Profiler,
    UiLayout,
    Assets,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioToolMode {
    SelectGizmo,
    PaintTile,
    EraseTile,
    EditPolygon,
    EditPath2d,
    EditUi,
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
    SelectNode(String),
    ToggleDebugFlag(String),
    AddTimelineKey,
    ScrubTimeline(f32),
    StepExport { node: String, key: String, delta: f32 },
    AddPolygonVertex,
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
    SelectUiNode(String),
    AddUiChild,
    SaveUiTree,
    ScanAssets,
    ExportWebBundle,
    ValidateScripts,
    ReloadProject,
    ToggleLayerVisible(usize),
    ScatterFoliage,
    CycleAtmosphereLut,
    AdjustAudioBus { bus: String, delta: f32 },
    SaveFoliageJson,
    AddHitbox,
    AddHurtbox,
    AddSocket,
    SaveCombatBoxesJson,
    AddDialogueNode,
    AiAssistDialogue,
    AddQuestDag,
    AddSkillTimeline,
    GeneratePbr2dPack,
    RunSim1k,
    RunEcon30d,
    SyncCsvJson,
}

/// Declarative Studio 4.0 Four-Pane Docked IDE state rendered via `IcedSurface`.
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
    pub scene_node_names: Vec<String>,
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
    pub polygon_count: usize,
    pub path_count: usize,
    pub timeline_clip: String,
    pub timeline_playhead: f32,
    pub timeline_duration: f32,
    pub timeline_key_count: usize,
    pub timeline_tracks_summary: Vec<String>,
    pub inspector_exports: Vec<(String, String, f32)>,
    pub debug_flags: DebugOverlayFlags,
    pub live_draw_calls: usize,
    pub live_batch_savings: f32,
    pub live_active_chunks: usize,
    pub dock_left_w: f32,
    pub dock_right_w: f32,
    pub dock_top_h: f32,
    pub dock_bottom_h: f32,
    pub ui_node_ids: Vec<String>,
    pub selected_ui_node: Option<String>,
    pub asset_summaries: Vec<String>,
    pub web_bundle_count: usize,
    pub script_diag_count: usize,
    pub script_error_count: usize,
    pub script_diag_summary: Vec<String>,
    pub reload_count: usize,
    pub layer_visibility: Vec<(String, bool)>,
    pub prefab_count: usize,
    pub foliage_instance_count: usize,
    pub atmosphere_lut: String,
    pub atmosphere_fog: f32,
    pub audio_mixer_buses: BTreeMap<String, f32>,
    pub combat_hitbox_count: usize,
    pub combat_hurtbox_count: usize,
    pub combat_guardbox_count: usize,
    pub sprite_socket_names: Vec<String>,
    pub dialogue_graph_nodes: usize,
    pub dialogue_validation_issues: usize,
    pub ai_dialogue_suggestions: usize,
    pub quest_dag_count: usize,
    pub skill_timeline_count: usize,
    pub pbr2d_generated_count: usize,
    pub balance_curve_count: usize,
    pub balance_table_rows: usize,
    pub balance_schema_errors: usize,
    pub combat_sim_win_rate: f32,
    pub combat_sim_avg_ttk: f32,
    pub economy_sim_final_gold: f32,
    pub economy_sim_alerts: usize,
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
            scene_node_names: vec!["Root".into()],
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
            polygon_count: 0,
            path_count: 0,
            timeline_clip: "default_clip".into(),
            timeline_playhead: 0.0,
            timeline_duration: 2.0,
            timeline_key_count: 0,
            timeline_tracks_summary: Vec::new(),
            inspector_exports: Vec::new(),
            debug_flags: DebugOverlayFlags::default(),
            live_draw_calls: 0,
            live_batch_savings: 0.0,
            live_active_chunks: 0,
            dock_left_w: 210.0,
            dock_right_w: 210.0,
            dock_top_h: 78.0,
            dock_bottom_h: 126.0,
            ui_node_ids: Vec::new(),
            selected_ui_node: None,
            asset_summaries: Vec::new(),
            web_bundle_count: 0,
            script_diag_count: 0,
            script_error_count: 0,
            script_diag_summary: Vec::new(),
            reload_count: 0,
            layer_visibility: Vec::new(),
            prefab_count: 0,
            foliage_instance_count: 0,
            atmosphere_lut: "None".into(),
            atmosphere_fog: 0.0,
            audio_mixer_buses: BTreeMap::from([
                ("master".into(), 1.0),
                ("bgm".into(), 0.8),
                ("sfx".into(), 1.0),
                ("ambience".into(), 0.7),
                ("voice".into(), 1.0),
            ]),
            combat_hitbox_count: 0,
            combat_hurtbox_count: 0,
            combat_guardbox_count: 0,
            sprite_socket_names: Vec::new(),
            dialogue_graph_nodes: 0,
            dialogue_validation_issues: 0,
            ai_dialogue_suggestions: 0,
            quest_dag_count: 0,
            skill_timeline_count: 0,
            pbr2d_generated_count: 0,
            balance_curve_count: 0,
            balance_table_rows: 0,
            balance_schema_errors: 0,
            combat_sim_win_rate: 0.0,
            combat_sim_avg_ttk: 0.0,
            economy_sim_final_gold: 0.0,
            economy_sim_alerts: 0,
        }
    }
}

impl SurfaceUi for Studio2dUi {
    type Message = StudioUiMsg;

    fn view(&self) -> SurfaceElement<'_, Self::Message> {
        let fg = Color::from_rgb(0.92, 0.95, 0.99);
        let accent = Color::from_rgb(1.0, 0.84, 0.42);
        let muted = Color::from_rgb(0.68, 0.78, 0.88);
        let ok_col = Color::from_rgb(0.45, 0.90, 0.65);

        let top_row1 = row![
            text(format!("AGE Studio 7.5 · {}", self.project_title))
                .size(13)
                .color(accent),
            button(text("TileSet").size(11)).on_press(StudioUiMsg::SelectTab(StudioUiTab::TileSet)),
            button(text("TileMap").size(11)).on_press(StudioUiMsg::SelectTab(StudioUiTab::TileMap)),
            button(text("Sprite").size(11)).on_press(StudioUiMsg::SelectTab(StudioUiTab::SpriteAnim)),
            button(text("Scene2D").size(11)).on_press(StudioUiMsg::SelectTab(StudioUiTab::Scene2d)),
            button(text("UI Layout").size(11)).on_press(StudioUiMsg::SelectTab(StudioUiTab::UiLayout)),
            button(text("Assets").size(11)).on_press(StudioUiMsg::SelectTab(StudioUiTab::Assets)),
            button(text("Profiler").size(11)).on_press(StudioUiMsg::SelectTab(StudioUiTab::Profiler)),
            button(text("Undo").size(11)).on_press(StudioUiMsg::Undo),
            button(text("Redo").size(11)).on_press(StudioUiMsg::Redo),
            button(text("Save").size(11)).on_press(StudioUiMsg::Save),
            button(text("Check .at").size(11)).on_press(StudioUiMsg::ValidateScripts),
            button(text("Reload").size(11)).on_press(StudioUiMsg::ReloadProject),
            button(text("Export .pck").size(11)).on_press(StudioUiMsg::ExportPck),
            button(text("Web Export").size(11)).on_press(StudioUiMsg::ExportWebBundle),
            button(text("Play").size(11)).on_press(StudioUiMsg::PlayPreview),
        ]
        .spacing(4);

        let top_row2 = row![
            button(text("Select[V]").size(11)).on_press(StudioUiMsg::SetTool(StudioToolMode::SelectGizmo)),
            button(text("Paint[B]").size(11)).on_press(StudioUiMsg::SetTool(StudioToolMode::PaintTile)),
            button(text("Erase[X]").size(11)).on_press(StudioUiMsg::SetTool(StudioToolMode::EraseTile)),
            button(text("Poly[P]").size(11)).on_press(StudioUiMsg::SetTool(StudioToolMode::EditPolygon)),
            button(text("Path[C]").size(11)).on_press(StudioUiMsg::SetTool(StudioToolMode::EditPath2d)),
            button(text("EditUI[U]").size(11)).on_press(StudioUiMsg::SetTool(StudioToolMode::EditUi)),
            button(text("Move[W]").size(11)).on_press(StudioUiMsg::SetGizmo(Gizmo2dMode::Translate)),
            button(text("Rot[E]").size(11)).on_press(StudioUiMsg::SetGizmo(Gizmo2dMode::Rotate)),
            button(text("Scale[R]").size(11)).on_press(StudioUiMsg::SetGizmo(Gizmo2dMode::Scale)),
            button(text("+Node").size(11)).on_press(StudioUiMsg::AddSceneNode),
            button(text("+UINode").size(11)).on_press(StudioUiMsg::AddUiChild),
            button(text("ScanAssets").size(11)).on_press(StudioUiMsg::ScanAssets),
            button(text("Scatter").size(11)).on_press(StudioUiMsg::ScatterFoliage),
            button(text("SaveFol").size(11)).on_press(StudioUiMsg::SaveFoliageJson),
            button(text("LUT").size(11)).on_press(StudioUiMsg::CycleAtmosphereLut),
            button(text("+Hit").size(11)).on_press(StudioUiMsg::AddHitbox),
            button(text("+Hurt").size(11)).on_press(StudioUiMsg::AddHurtbox),
            button(text("+Sock").size(11)).on_press(StudioUiMsg::AddSocket),
            button(text("SaveBox").size(11)).on_press(StudioUiMsg::SaveCombatBoxesJson),
            button(text("Zoom-").size(11)).on_press(StudioUiMsg::ZoomStep(-0.2)),
            button(text("Zoom+").size(11)).on_press(StudioUiMsg::ZoomStep(0.2)),
        ]
        .spacing(4);

        let top_bar = container(column![top_row1, top_row2].spacing(5).padding([6, 10]))
            .width(Length::Fill)
            .height(Length::Fixed(self.dock_top_h));

        // Left Dock: SceneTree + TileSet Palette
        let mut left_items: Vec<SurfaceElement<'_, Self::Message>> = vec![
            text("SCENE TREE").size(12).color(accent).into(),
            text(format!("Nodes: {} | Poly: {} | Path: {}", self.scene_nodes, self.polygon_count, self.path_count))
                .size(11)
                .color(muted)
                .into(),
        ];
        for node_name in self.scene_node_names.iter().take(6) {
            let is_sel = self.selected_node_name.as_deref() == Some(node_name.as_str());
            let label = if is_sel {
                format!("> {node_name}")
            } else {
                format!("  {node_name}")
            };
            left_items.push(
                button(text(label).size(11).color(if is_sel { accent } else { fg }))
                    .width(Length::Fill)
                    .on_press(StudioUiMsg::SelectNode(node_name.clone()))
                    .into(),
            );
        }
        left_items.push(text("TILESET / AUTOTILE").size(12).color(accent).into());
        left_items.push(
            row![
                button(text("-").size(11)).on_press(StudioUiMsg::TileStep(-1)),
                text(format!("Tile#{} ({})", self.selected_tile_id, if self.selected_solid { "Solid" } else { "Pass" }))
                    .size(11)
                    .color(fg),
                button(text("+").size(11)).on_press(StudioUiMsg::TileStep(1)),
            ]
            .spacing(4)
            .into(),
        );
        left_items.push(
            text(format!("Tiles: {} | Layers: {} | {:?}", self.tile_count, self.layer_count, self.autotile_mode))
                .size(11)
                .color(muted)
                .into(),
        );
        if !self.layer_visibility.is_empty() {
            left_items.push(text("LAYERS").size(11).color(accent).into());
            for (li, (lname, vis)) in self.layer_visibility.iter().enumerate().take(4) {
                left_items.push(
                    button(
                        text(format!("{} {}", if *vis { "[v]" } else { "[ ]" }, lname))
                            .size(10)
                            .color(if *vis { ok_col } else { muted }),
                    )
                    .width(Length::Fill)
                    .on_press(StudioUiMsg::ToggleLayerVisible(li))
                    .into(),
                );
            }
        }
        left_items.push(text("BALANCE & SIM 7.5").size(12).color(accent).into());
        left_items.push(
            text(format!(
                "Crv:{} Rows:{} Err:{}",
                self.balance_curve_count, self.balance_table_rows, self.balance_schema_errors
            ))
            .size(10)
            .color(if self.balance_schema_errors == 0 { ok_col } else { accent })
            .into(),
        );
        left_items.push(
            text(format!(
                "Win:{:.0}% TTK:{:.1}s",
                self.combat_sim_win_rate * 100.0,
                self.combat_sim_avg_ttk
            ))
            .size(10)
            .color(fg)
            .into(),
        );
        left_items.push(
            text(format!(
                "Econ:{:.0}g Alrt:{}",
                self.economy_sim_final_gold, self.economy_sim_alerts
            ))
            .size(10)
            .color(if self.economy_sim_alerts == 0 { muted } else { accent })
            .into(),
        );
        left_items.push(
            row![
                button(text("Sim1k").size(10)).on_press(StudioUiMsg::RunSim1k),
                button(text("Econ30d").size(10)).on_press(StudioUiMsg::RunEcon30d),
                button(text("CSV<>JSON").size(10)).on_press(StudioUiMsg::SyncCsvJson),
            ]
            .spacing(3)
            .into(),
        );
        if self.tab == StudioUiTab::UiLayout {
            left_items.push(text("UI TREE 2.0").size(12).color(accent).into());
            for uid in self.ui_node_ids.iter().take(6) {
                let sel = self.selected_ui_node.as_deref() == Some(uid.as_str());
                left_items.push(
                    button(text(if sel { format!("> {uid}") } else { format!("  {uid}") }).size(10))
                        .width(Length::Fill)
                        .on_press(StudioUiMsg::SelectUiNode(uid.clone()))
                        .into(),
                );
            }
        } else if self.tab == StudioUiTab::Assets {
            left_items.push(
                text(format!("ASSETS ({})", self.asset_summaries.len()))
                    .size(12)
                    .color(accent)
                    .into(),
            );
            for a in self.asset_summaries.iter().take(6) {
                left_items.push(text(a.clone()).size(10).color(fg).into());
            }
        }

        let left_dock = container(column(left_items).spacing(4).padding(8))
            .width(Length::Fixed(self.dock_left_w))
            .height(Length::Fill);

        // Center slot: punched out by StudioSplitBlit to reveal live GPU viewport
        let center_slot = container(text(""))
            .width(Length::Fill)
            .height(Length::Fill);

        // Right Dock: Inspector + @export Script Variables + Live Debugger
        let mut right_items: Vec<SurfaceElement<'_, Self::Message>> = vec![
            text("INSPECTOR").size(12).color(accent).into(),
            text(format!(
                "Sel: {}",
                self.selected_node_name.as_deref().unwrap_or("None")
            ))
            .size(11)
            .color(fg)
            .into(),
            text(format!(
                "Tool: {:?} | Zoom: {:.2}x",
                self.tool, self.viewport_zoom
            ))
            .size(11)
            .color(muted)
            .into(),
            text(format!(
                "Cursor: ({:.2}, {:.2})",
                self.cursor_world[0], self.cursor_world[1]
            ))
            .size(11)
            .color(muted)
            .into(),
            text("SCRIPT @EXPORTS").size(12).color(accent).into(),
        ];
        if self.inspector_exports.is_empty() {
            right_items.push(text("(No @export vars)").size(11).color(muted).into());
        } else {
            for (node, key, val) in self.inspector_exports.iter().take(4) {
                right_items.push(
                    row![
                        text(format!("{key}: {val:.1}")).size(11).color(ok_col),
                        button(text("-").size(10)).on_press(StudioUiMsg::StepExport {
                            node: node.clone(),
                            key: key.clone(),
                            delta: -10.0,
                        }),
                        button(text("+").size(10)).on_press(StudioUiMsg::StepExport {
                            node: node.clone(),
                            key: key.clone(),
                            delta: 10.0,
                        }),
                    ]
                    .spacing(4)
                    .into(),
                );
            }
        }
        right_items.push(text("LIVE DEBUGGER").size(12).color(accent).into());
        right_items.push(
            row![
                button(text(if self.debug_flags.colliders { "[x]Col" } else { "[ ]Col" }).size(10))
                    .on_press(StudioUiMsg::ToggleDebugFlag("colliders".into())),
                button(text(if self.debug_flags.navmesh { "[x]Nav" } else { "[ ]Nav" }).size(10))
                    .on_press(StudioUiMsg::ToggleDebugFlag("navmesh".into())),
                button(text(if self.debug_flags.gizmos { "[x]Giz" } else { "[ ]Giz" }).size(10))
                    .on_press(StudioUiMsg::ToggleDebugFlag("gizmos".into())),
            ]
            .spacing(4)
            .into(),
        );
        right_items.push(
            text(format!(
                "Draws: {} ({:.0}% saved) | Chunks: {}",
                self.live_draw_calls,
                self.live_batch_savings * 100.0,
                self.live_active_chunks
            ))
            .size(11)
            .color(muted)
            .into(),
        );
        right_items.push(text("ATMOSPHERE & AUDIO 6.0").size(12).color(accent).into());
        right_items.push(
            text(format!(
                "Fol: {} | LUT: {} | Fog: {:.2}",
                self.foliage_instance_count, self.atmosphere_lut, self.atmosphere_fog
            ))
            .size(11)
            .color(ok_col)
            .into(),
        );
        for bus_name in ["master", "bgm", "sfx"] {
            let v = self.audio_mixer_buses.get(bus_name).copied().unwrap_or(1.0);
            right_items.push(
                row![
                    text(format!("{bus_name}: {:.2}", v)).size(10).color(fg),
                    button(text("-").size(10)).on_press(StudioUiMsg::AdjustAudioBus {
                        bus: bus_name.into(),
                        delta: -0.1,
                    }),
                    button(text("+").size(10)).on_press(StudioUiMsg::AdjustAudioBus {
                        bus: bus_name.into(),
                        delta: 0.1,
                    }),
                ]
                .spacing(4)
                .into(),
            );
        }
        right_items.push(text("COMBAT & SOCKETS 6.5").size(12).color(accent).into());
        right_items.push(
            text(format!(
                "Hit:{} Hurt:{} Guard:{}",
                self.combat_hitbox_count, self.combat_hurtbox_count, self.combat_guardbox_count
            ))
            .size(11)
            .color(ok_col)
            .into(),
        );
        right_items.push(
            text(format!("Sockets: {}", self.sprite_socket_names.len()))
                .size(10)
                .color(muted)
                .into(),
        );
        right_items.push(text("RPG CONTENT 7.0").size(12).color(accent).into());
        right_items.push(
            text(format!(
                "Dlg:{} Iss:{} AI:{}",
                self.dialogue_graph_nodes, self.dialogue_validation_issues, self.ai_dialogue_suggestions
            ))
            .size(10)
            .color(ok_col)
            .into(),
        );
        right_items.push(
            text(format!(
                "Qst:{} Skl:{} PBR:{}",
                self.quest_dag_count, self.skill_timeline_count, self.pbr2d_generated_count
            ))
            .size(10)
            .color(muted)
            .into(),
        );
        right_items.push(
            row![
                button(text("+Dlg").size(10)).on_press(StudioUiMsg::AddDialogueNode),
                button(text("AI+").size(10)).on_press(StudioUiMsg::AiAssistDialogue),
                button(text("+Qst").size(10)).on_press(StudioUiMsg::AddQuestDag),
            ]
            .spacing(3)
            .into(),
        );
        right_items.push(
            row![
                button(text("+Skl").size(10)).on_press(StudioUiMsg::AddSkillTimeline),
                button(text("PBR2D").size(10)).on_press(StudioUiMsg::GeneratePbr2dPack),
            ]
            .spacing(3)
            .into(),
        );

        let right_dock = container(column(right_items).spacing(4).padding(8))
            .width(Length::Fixed(self.dock_right_w))
            .height(Length::Fill);

        let middle_row = row![left_dock, center_slot, right_dock]
            .width(Length::Fill)
            .height(Length::Fill);

        // Bottom Dock: Animation Timeline + Profiler Status
        let timeline_hdr = row![
            text(format!(
                "TIMELINE [{}]  t={:.2}s / {:.2}s  (Keys: {})",
                self.timeline_clip, self.timeline_playhead, self.timeline_duration, self.timeline_key_count
            ))
            .size(12)
            .color(accent),
            button(text("<< 0s").size(10)).on_press(StudioUiMsg::ScrubTimeline(0.0)),
            button(text("0.5s").size(10)).on_press(StudioUiMsg::ScrubTimeline(0.5)),
            button(text("1.0s").size(10)).on_press(StudioUiMsg::ScrubTimeline(1.0)),
            button(text("+Key").size(10)).on_press(StudioUiMsg::AddTimelineKey),
        ]
        .spacing(6);

        let tracks_line = if self.timeline_tracks_summary.is_empty() {
            "Tracks: (none — click +Key or run AddTimelineKeyframe)".to_string()
        } else {
            self.timeline_tracks_summary.join("   |   ")
        };

        let bottom_dock = container(
            column![
                timeline_hdr,
                text(tracks_line).size(11).color(fg),
                text(format!(
                    "Profiler avg: {:.2}ms | Issues: {} | Scripts: {} ({} err) | Reloads: {} | Prefabs: {} | {}",
                    self.profiler_avg_ms,
                    self.validation_issues,
                    self.script_diag_count,
                    self.script_error_count,
                    self.reload_count,
                    self.prefab_count,
                    self.status_line
                ))
                .size(11)
                .color(if self.script_error_count > 0 { accent } else { muted }),
            ]
            .spacing(4)
            .padding([6, 10]),
        )
        .width(Length::Fill)
        .height(Length::Fixed(self.dock_bottom_h));

        container(column![top_bar, middle_row, bottom_dock].width(Length::Fill).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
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
            StudioUiMsg::ScrubTimeline(t) => {
                self.timeline_playhead = t.clamp(0.0, self.timeline_duration.max(0.01));
            }
            StudioUiMsg::SelectUiNode(id) => {
                self.selected_ui_node = Some(id.clone());
            }
            _ => {}
        }
        self.last_msg = Some(message);
    }

    fn background(&self) -> Color {
        Color::from_rgba(0.09, 0.11, 0.15, 1.0)
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}
