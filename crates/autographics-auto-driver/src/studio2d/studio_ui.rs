//! AutoUI/Iced Studio 8.0 Four-Pane Docked IDE chrome for `age-2d-studio` (`SurfaceUi`).

use std::collections::BTreeMap;

use agp::gameplay2d::{ConsumableEffect2d, ItemCategory, ItemDef};
use agp::host::iced_surface::{SurfaceElement, SurfaceUi};
use agp::render2d::{AutoTileMode, GridLayout};
use iced::widget::{
    button, checkbox, column, container, pick_list, row, scrollable, slider, text, text_input,
};
use iced::{Alignment, Length};
use iced_wgpu::core::{Background, Border, Color, Theme};

fn dark_input_style(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    let border_col = match status {
        text_input::Status::Focused { .. } => Color::from_rgb(0.42, 0.88, 1.0),
        text_input::Status::Hovered => Color::from_rgb(0.55, 0.68, 0.86),
        _ => Color::from_rgb(0.32, 0.42, 0.56),
    };
    text_input::Style {
        background: Background::Color(Color::from_rgb(0.13, 0.17, 0.24)),
        border: Border {
            radius: 3.0.into(),
            width: 1.0,
            color: border_col,
        },
        icon: Color::from_rgb(0.86, 0.92, 0.98),
        placeholder: Color::from_rgb(0.56, 0.65, 0.78),
        value: Color::from_rgb(0.96, 0.98, 1.0),
        selection: Color::from_rgb(0.24, 0.52, 0.88),
    }
}
use serde::{Deserialize, Serialize};

use super::debug_profiler::DebugOverlayFlags;
use super::environment_editor::{EnvironmentMsg, EnvironmentPanel};
use super::node_graph::NodeGraphDomain;
use super::scene_editor::Gizmo2dMode;
use super::viewport_editors::KeyframeEasing;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StudioUiTab {
    TileSet,
    TileMap,
    SpriteAnim,
    Scene2d,
    NodeGraph,
    ScriptIde,
    Profiler,
    UiLayout,
    Assets,
    Items,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioViewMode {
    #[default]
    Scene2d,
    NodeGraph,
    ScriptIde,
    RigAction,
    ItemDb,
    Environment,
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
pub struct TimelineTrackUiRow {
    pub track_idx: usize,
    pub label: String,
    pub muted: bool,
    pub locked: bool,
    pub keyframes: Vec<(f32, f32)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StudioUiMsg {
    Environment(EnvironmentMsg),
    SelectTab(StudioUiTab),
    SetViewMode(StudioViewMode),
    SetTool(StudioToolMode),
    SetGizmo(Gizmo2dMode),
    TileStep(i32),
    ZoomStep(f32),
    SetViewportZoom(f32),
    AddSceneNode,
    SelectNode(String),
    ToggleDebugFlag(String),
    AddTimelineKey,
    ScrubTimeline(f32),
    ToggleTimelinePlay,
    ToggleTimelineLoop(bool),
    ToggleTimelineCurveOverlay,
    SelectTimelineKey(usize, usize),
    SetTimelineEasing(KeyframeEasing),
    SetTimelineKeyTimeText(String),
    SetTimelineKeyValText(String),
    CommitTimelineKeyEdit,
    DeleteSelectedKey,
    ToggleTrackMute(usize),
    SaveTimelineAnim,
    StepExport { node: String, key: String, delta: f32 },
    SetExportSlider { node: String, key: String, value: f32 },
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
    SelectLut(String),
    SetFogDensity(f32),
    AdjustAudioBus { bus: String, delta: f32 },
    SetAudioBusSlider { bus: String, value: f32 },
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
    // Studio 8.0 Interactive Inspector
    SetInspectorFilter(String),
    ToggleNodeVisible(bool),
    SetNodePosXText(String),
    SetNodePosYText(String),
    CommitNodeTransform,
    SetNodeColorChannel { channel: usize, value: f32 },
    SetNodeColorHex(String),
    // Studio 8.0 Universal Node Graph
    SelectGraphDomain(NodeGraphDomain),
    GraphAddNode,
    GraphAutoLayout,
    GraphCompileOrSync,
    SelectGraphNode(String),
    SetGraphNodeTitle(String),
    SetGraphParamValue { key: String, value: String },
    GraphDeleteSelected,
    // Studio 8.5 Script IDE + LSP + DAP
    SelectScriptFile(String),
    SetScriptSourceText(String),
    ToggleScriptBreakpoint(usize),
    ScriptLspCheck,
    ScriptDapLaunch,
    ScriptDapStep,
    ScriptDapContinue,
    ScriptDapReset,
    // Studio 9.0 Productivity
    DocTabNew,
    DocTabSwitch(String),
    DocTabClose(String),
    HistoryJumpTo(usize),
    ToggleGizmoSnap,
    ToggleAutoTilePreview,
    AlignSelected(String),
    BuildThumbnails,
    HotReloadChanged,
    // Studio 9.5 Rig & Frame-Data Action
    RigSelectBone(usize),
    RigBuildAutoMesh,
    RigAddDemoIk,
    ActionScrubFrame(usize),
    ActionSaveClip,
    ExportExe,
    // Item & Consumable Database Editor
    SelectItemDef(String),
    SetItemFilter(String),
    NewItemDef,
    DeleteSelectedItem,
    SetItemName(String),
    SetItemDesc(String),
    SetItemCategory(String),
    SetItemSellPrice(String),
    SetItemMaxStack(String),
    ToggleItemEdible(bool),
    SetItemStaminaRestore(f32),
    SetItemHpRestore(f32),
    ToggleItemQualityScales(bool),
    SetItemBuffKind(String),
    SetItemBuffMag(f32),
    SetItemBuffDur(f32),
    SelectItemPreviewTheme(String),
    SaveItemDefs,
}

/// Declarative Studio 8.0 Four-Pane Docked IDE state rendered via `IcedSurface`.
#[derive(Clone, Debug)]
pub struct Studio2dUi {
    pub environment: EnvironmentPanel,
    pub tab: StudioUiTab,
    pub view_mode: StudioViewMode,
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
    pub timeline_playing: bool,
    pub timeline_looping: bool,
    pub timeline_curve_overlay: bool,
    pub timeline_selected_key: Option<(usize, usize)>,
    pub timeline_selected_easing: KeyframeEasing,
    pub timeline_key_t_text: String,
    pub timeline_key_v_text: String,
    pub timeline_tracks_summary: Vec<String>,
    pub timeline_tracks_ui: Vec<TimelineTrackUiRow>,
    pub inspector_exports: Vec<(String, String, f32)>,
    pub inspector_filter: String,
    pub selected_node_visible: bool,
    pub selected_node_pos_x_text: String,
    pub selected_node_pos_y_text: String,
    pub selected_node_color: [f32; 4],
    pub selected_node_color_hex: String,
    pub lut_options: Vec<String>,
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
    // Studio 8.0 Node Graph UI state
    pub graph_domain: NodeGraphDomain,
    pub graph_node_count: usize,
    pub graph_edge_count: usize,
    pub graph_issue_count: usize,
    pub graph_node_ids: Vec<String>,
    pub graph_selected_node: Option<String>,
    pub graph_selected_title: String,
    pub graph_selected_params: Vec<(String, String)>,
    pub graph_wgsl_preview: String,
    // Studio 8.5 Script IDE + LSP + DAP UI state
    pub script_files: Vec<String>,
    pub active_script_path: Option<String>,
    pub script_source_text: String,
    pub script_breakpoints: Vec<usize>,
    pub lsp_diagnostics: Vec<String>,
    pub dap_stop_line: usize,
    pub dap_terminated: bool,
    pub dap_frames: Vec<String>,
    pub dap_locals: Vec<(String, String)>,
    pub dap_script3_vars: Vec<(String, String)>,
    // Studio 9.0 Productivity UI state
    pub doc_tabs: Vec<(String, String, bool, bool)>,
    pub multi_selected_names: Vec<String>,
    pub snap_enabled: bool,
    pub autotile_preview_enabled: bool,
    pub autotile_preview_count: usize,
    pub history_rows: Vec<(usize, String, bool)>,
    pub history_cursor: usize,
    pub asset_thumb_rows: Vec<(String, String, u32, u32, bool)>,
    pub thumbnail_cache_hits: usize,
    pub thumbnail_cache_misses: usize,
    pub hot_reload_changed_count: usize,
    // Studio 9.5 Rig & Frame-Data Action UI state
    pub rig_bones: Vec<(usize, String)>,
    pub rig_focus_bone: usize,
    pub rig_mesh_verts: usize,
    pub rig_ik_count: usize,
    pub rig_ik_err: f32,
    pub action_clip_id: String,
    pub action_scrub_frame: usize,
    pub action_total_frames: usize,
    pub action_active_boxes: usize,
    pub action_root_motion_pos: [f32; 2],
    pub action_vfx_ids: Vec<String>,
    // Item & Consumable Database Editor state
    pub item_defs: Vec<ItemDef>,
    pub selected_item_id: Option<String>,
    pub item_filter_category: String,
    pub item_theme_preset: String,
    pub item_category_options: Vec<String>,
    pub item_buff_options: Vec<String>,
    pub item_theme_options: Vec<String>,
    pub item_name_text: String,
    pub item_desc_text: String,
    pub item_sell_price_text: String,
    pub item_max_stack_text: String,
    pub item_edible: bool,
    pub item_stamina_restore: f32,
    pub item_hp_restore: f32,
    pub item_quality_scales: bool,
    pub item_buff_kind: String,
    pub item_buff_mag: f32,
    pub item_buff_dur: f32,
}

impl Default for Studio2dUi {
    fn default() -> Self {
        Self {
            environment: EnvironmentPanel::default(),
            tab: StudioUiTab::Scene2d,
            view_mode: StudioViewMode::Scene2d,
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
            timeline_playing: false,
            timeline_looping: true,
            timeline_curve_overlay: true,
            timeline_selected_key: None,
            timeline_selected_easing: KeyframeEasing::Linear,
            timeline_key_t_text: "0.00".into(),
            timeline_key_v_text: "0.00".into(),
            timeline_tracks_summary: Vec::new(),
            timeline_tracks_ui: Vec::new(),
            inspector_exports: Vec::new(),
            inspector_filter: String::new(),
            selected_node_visible: true,
            selected_node_pos_x_text: "0.00".into(),
            selected_node_pos_y_text: "0.00".into(),
            selected_node_color: [1.0, 1.0, 1.0, 1.0],
            selected_node_color_hex: "#FFFFFFFF".into(),
            lut_options: vec![
                "None".into(),
                "WarmSun".into(),
                "CoolNight".into(),
                "AutumnAmber".into(),
                "EmeraldMist".into(),
            ],
            debug_flags: DebugOverlayFlags::default(),
            live_draw_calls: 0,
            live_batch_savings: 0.0,
            live_active_chunks: 0,
            dock_left_w: 220.0,
            dock_right_w: 252.0,
            dock_top_h: 80.0,
            dock_bottom_h: 152.0,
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
            graph_domain: NodeGraphDomain::Dialogue,
            graph_node_count: 0,
            graph_edge_count: 0,
            graph_issue_count: 0,
            graph_node_ids: Vec::new(),
            graph_selected_node: None,
            graph_selected_title: String::new(),
            graph_selected_params: Vec::new(),
            graph_wgsl_preview: String::new(),
            script_files: Vec::new(),
            active_script_path: None,
            script_source_text: String::new(),
            script_breakpoints: Vec::new(),
            lsp_diagnostics: Vec::new(),
            dap_stop_line: 0,
            dap_terminated: false,
            dap_frames: Vec::new(),
            dap_locals: Vec::new(),
            dap_script3_vars: Vec::new(),
            doc_tabs: vec![("main".into(), "Main Scene".into(), false, true)],
            multi_selected_names: Vec::new(),
            snap_enabled: false,
            autotile_preview_enabled: false,
            autotile_preview_count: 0,
            history_rows: vec![(0, "00 Init State".into(), true)],
            history_cursor: 0,
            asset_thumb_rows: Vec::new(),
            thumbnail_cache_hits: 0,
            thumbnail_cache_misses: 0,
            hot_reload_changed_count: 0,
            rig_bones: Vec::new(),
            rig_focus_bone: 0,
            rig_mesh_verts: 0,
            rig_ik_count: 0,
            rig_ik_err: 0.0,
            action_clip_id: "slash_combo".into(),
            action_scrub_frame: 0,
            action_total_frames: 12,
            action_active_boxes: 0,
            action_root_motion_pos: [0.0, 0.0],
            action_vfx_ids: Vec::new(),
            item_defs: Vec::new(),
            selected_item_id: None,
            item_filter_category: "all".into(),
            item_theme_preset: "bamboo_scroll".into(),
            item_category_options: ItemCategory::ALL
                .iter()
                .map(|c| c.key().to_string())
                .collect(),
            item_buff_options: vec![
                "none".into(),
                "speed_boost".into(),
                "mining_luck".into(),
                "fishing_focus".into(),
                "farming_yield".into(),
            ],
            item_theme_options: vec![
                "bamboo_scroll".into(),
                "cozy_wood".into(),
                "dark_slate".into(),
            ],
            item_name_text: String::new(),
            item_desc_text: String::new(),
            item_sell_price_text: "0".into(),
            item_max_stack_text: "99".into(),
            item_edible: false,
            item_stamina_restore: 0.0,
            item_hp_restore: 0.0,
            item_quality_scales: true,
            item_buff_kind: "none".into(),
            item_buff_mag: 0.0,
            item_buff_dur: 60.0,
        }
    }
}

impl Studio2dUi {
    pub fn load_item_into_editor(&mut self, item_id: &str) {
        if let Some(def) = self.item_defs.iter().find(|d| d.id == item_id).cloned() {
            self.selected_item_id = Some(def.id.clone());
            self.item_name_text = def.name.clone();
            self.item_desc_text = def.description.clone();
            self.item_sell_price_text = def.sell_price.to_string();
            self.item_max_stack_text = def.max_stack.to_string();
            self.item_edible = def.is_consumable();
            if let Some(c) = &def.consumable {
                self.item_stamina_restore = c.stamina_restore as f32;
                self.item_hp_restore = c.hp_restore as f32;
                self.item_quality_scales = c.quality_scales;
                self.item_buff_kind = c.buff_kind.clone().unwrap_or_else(|| "none".into());
                self.item_buff_mag = c.buff_magnitude;
                self.item_buff_dur = c.buff_duration_sec.max(0.0);
            } else if def.edible {
                self.item_stamina_restore = 15.0;
                self.item_hp_restore = 8.0;
                self.item_quality_scales = true;
                self.item_buff_kind = "none".into();
                self.item_buff_mag = 0.0;
                self.item_buff_dur = 60.0;
            } else {
                self.item_stamina_restore = 0.0;
                self.item_hp_restore = 0.0;
                self.item_quality_scales = true;
                self.item_buff_kind = "none".into();
                self.item_buff_mag = 0.0;
                self.item_buff_dur = 60.0;
            }
        }
    }

    pub fn build_edited_item_def(&self) -> Option<ItemDef> {
        let id = self.selected_item_id.clone()?;
        let existing = self.item_defs.iter().find(|d| d.id == id);
        let category = existing
            .map(|d| d.category)
            .unwrap_or(ItemCategory::Misc);
        let tool_kind = existing.and_then(|d| d.tool_kind.clone());
        let buy_price = existing.map(|d| d.buy_price).unwrap_or(0);
        let consumable = if self.item_edible {
            Some(ConsumableEffect2d {
                stamina_restore: self.item_stamina_restore.round() as i32,
                hp_restore: self.item_hp_restore.round() as i32,
                quality_scales: self.item_quality_scales,
                buff_kind: if self.item_buff_kind == "none" || self.item_buff_kind.is_empty() {
                    None
                } else {
                    Some(self.item_buff_kind.clone())
                },
                buff_magnitude: self.item_buff_mag,
                buff_duration_sec: self.item_buff_dur,
                use_sfx: existing
                    .and_then(|d| d.consumable.as_ref())
                    .and_then(|c| c.use_sfx.clone()),
                use_particles: existing
                    .and_then(|d| d.consumable.as_ref())
                    .and_then(|c| c.use_particles.clone()),
            })
        } else {
            None
        };
        Some(ItemDef {
            id,
            name: self.item_name_text.trim().to_string(),
            max_stack: self.item_max_stack_text.trim().parse::<u32>().unwrap_or(99).max(1),
            sell_price: self.item_sell_price_text.trim().parse::<u32>().unwrap_or(0),
            edible: self.item_edible,
            tool_kind,
            category,
            description: self.item_desc_text.clone(),
            buy_price,
            consumable,
        })
    }
}

pub fn rgba_to_hex(c: [f32; 4]) -> String {
    let r = (c[0].clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (c[1].clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (c[2].clamp(0.0, 1.0) * 255.0).round() as u8;
    let a = (c[3].clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
}

pub fn parse_hex_rgba(s: &str) -> Option<[f32; 4]> {
    let hex = s.trim().trim_start_matches('#');
    if hex.len() == 6 {
        let r = u8::from_str_radix(&hex[0..2], 16).ok()? as f32 / 255.0;
        let g = u8::from_str_radix(&hex[2..4], 16).ok()? as f32 / 255.0;
        let b = u8::from_str_radix(&hex[4..6], 16).ok()? as f32 / 255.0;
        Some([r, g, b, 1.0])
    } else if hex.len() == 8 {
        let r = u8::from_str_radix(&hex[0..2], 16).ok()? as f32 / 255.0;
        let g = u8::from_str_radix(&hex[2..4], 16).ok()? as f32 / 255.0;
        let b = u8::from_str_radix(&hex[4..6], 16).ok()? as f32 / 255.0;
        let a = u8::from_str_radix(&hex[6..8], 16).ok()? as f32 / 255.0;
        Some([r, g, b, a])
    } else {
        None
    }
}

impl SurfaceUi for Studio2dUi {
    type Message = StudioUiMsg;

    fn view(&self) -> SurfaceElement<'_, Self::Message> {
        if self.view_mode == StudioViewMode::Environment {
            return super::environment_panel::view(self);
        }
        let fg = Color::from_rgb(0.92, 0.95, 0.99);
        let accent = Color::from_rgb(1.0, 0.84, 0.42);
        let muted = Color::from_rgb(0.68, 0.78, 0.88);
        let ok_col = Color::from_rgb(0.45, 0.90, 0.65);

        let top_row1 = row![
            text(format!("AGE Studio 9.0 · {}", self.project_title))
                .size(13)
                .color(accent),
            button(text("TileSet").size(10)).on_press(StudioUiMsg::SelectTab(StudioUiTab::TileSet)),
            button(text("TileMap").size(10)).on_press(StudioUiMsg::SelectTab(StudioUiTab::TileMap)),
            button(text("Sprite").size(10)).on_press(StudioUiMsg::SelectTab(StudioUiTab::SpriteAnim)),
            button(text(if self.view_mode == StudioViewMode::Scene2d { "[Scene2D]" } else { "Scene2D" }).size(10))
                .on_press(StudioUiMsg::SetViewMode(StudioViewMode::Scene2d)),
            button(text(if self.view_mode == StudioViewMode::NodeGraph { "[NodeGraph]" } else { "NodeGraph" }).size(10))
                .on_press(StudioUiMsg::SetViewMode(StudioViewMode::NodeGraph)),
            button(text(if self.view_mode == StudioViewMode::ScriptIde { "[ScriptIDE]" } else { "ScriptIDE" }).size(10))
                .on_press(StudioUiMsg::SetViewMode(StudioViewMode::ScriptIde)),
            button(text("UI").size(10)).on_press(StudioUiMsg::SelectTab(StudioUiTab::UiLayout)),
            button(text("Assets").size(10)).on_press(StudioUiMsg::SelectTab(StudioUiTab::Assets)),
            button(text("Undo").size(10)).on_press(StudioUiMsg::Undo),
            button(text("Redo").size(10)).on_press(StudioUiMsg::Redo),
            button(text("Save").size(10)).on_press(StudioUiMsg::Save),
            button(text("Check .at").size(10)).on_press(StudioUiMsg::ValidateScripts),
            button(text("Hot[F5]").size(10)).on_press(StudioUiMsg::HotReloadChanged),
            button(text("Export .pck").size(10)).on_press(StudioUiMsg::ExportPck),
            button(text("Web Export").size(10)).on_press(StudioUiMsg::ExportWebBundle),
            button(text("Play").size(10)).on_press(StudioUiMsg::PlayPreview),
        ]
        .spacing(4)
        .align_y(Alignment::Center);

        let top_row2 = row![
            button(text("Environment").size(10)).on_press(StudioUiMsg::SetViewMode(StudioViewMode::Environment)),
            button(text("Select[V]").size(10)).on_press(StudioUiMsg::SetTool(StudioToolMode::SelectGizmo)),
            button(text("Paint[B]").size(10)).on_press(StudioUiMsg::SetTool(StudioToolMode::PaintTile)),
            button(text("Erase[X]").size(10)).on_press(StudioUiMsg::SetTool(StudioToolMode::EraseTile)),
            button(text("Poly[P]").size(10)).on_press(StudioUiMsg::SetTool(StudioToolMode::EditPolygon)),
            button(text("Path[C]").size(10)).on_press(StudioUiMsg::SetTool(StudioToolMode::EditPath2d)),
            button(text("EditUI[U]").size(10)).on_press(StudioUiMsg::SetTool(StudioToolMode::EditUi)),
            button(text("Move[W]").size(10)).on_press(StudioUiMsg::SetGizmo(Gizmo2dMode::Translate)),
            button(text("Rot[E]").size(10)).on_press(StudioUiMsg::SetGizmo(Gizmo2dMode::Rotate)),
            button(text("Scale[R]").size(10)).on_press(StudioUiMsg::SetGizmo(Gizmo2dMode::Scale)),
            button(text(if self.snap_enabled { "Snap*" } else { "Snap" }).size(10))
                .on_press(StudioUiMsg::ToggleGizmoSnap),
            button(text(if self.autotile_preview_enabled { "AutoT*" } else { "AutoT" }).size(10))
                .on_press(StudioUiMsg::ToggleAutoTilePreview),
            button(text("+Node").size(10)).on_press(StudioUiMsg::AddSceneNode),
            button(text("+UINode").size(10)).on_press(StudioUiMsg::AddUiChild),
            button(text(if self.view_mode == StudioViewMode::RigAction { "[Rig]" } else { "Rig" }).size(10))
                .on_press(StudioUiMsg::SetViewMode(StudioViewMode::RigAction)),
            button(text(if self.view_mode == StudioViewMode::ItemDb { "[Items]" } else { "Items" }).size(10))
                .on_press(StudioUiMsg::SetViewMode(StudioViewMode::ItemDb)),
            button(text("Scatter").size(10)).on_press(StudioUiMsg::ScatterFoliage),
            button(text("Zoom-").size(10)).on_press(StudioUiMsg::ZoomStep(-0.2)),
            button(text("Zoom+").size(10)).on_press(StudioUiMsg::ZoomStep(0.2)),
            button(text("Export .exe").size(10)).on_press(StudioUiMsg::ExportExe),
        ]
        .spacing(4)
        .align_y(Alignment::Center);

        let top_bar = container(column![top_row1, top_row2].spacing(5).padding([6, 10]))
            .width(Length::Fill)
            .height(Length::Fixed(self.dock_top_h));

        // Left Dock (Scrollable): SceneTree / NodeGraph Tree + TileSet + Layers + Balance 7.5
        let mut left_items: Vec<SurfaceElement<'_, Self::Message>> = Vec::new();
        if self.view_mode == StudioViewMode::ItemDb {
            left_items.push(text("ITEMS DATABASE").size(12).color(accent).into());
            left_items.push(
                row![
                    button(text("All").size(9)).on_press(StudioUiMsg::SetItemFilter("all".into())),
                    button(text("Fruit").size(9)).on_press(StudioUiMsg::SetItemFilter("fruit".into())),
                    button(text("Food").size(9)).on_press(StudioUiMsg::SetItemFilter("food".into())),
                    button(text("Crop").size(9)).on_press(StudioUiMsg::SetItemFilter("crop".into())),
                ]
                .spacing(2)
                .into(),
            );
            left_items.push(
                row![
                    button(text("Tool").size(9)).on_press(StudioUiMsg::SetItemFilter("tool".into())),
                    button(text("Mat").size(9)).on_press(StudioUiMsg::SetItemFilter("material".into())),
                    button(text("+New").size(9)).on_press(StudioUiMsg::NewItemDef),
                ]
                .spacing(2)
                .into(),
            );
            for def in &self.item_defs {
                if self.item_filter_category != "all"
                    && def.category.key() != self.item_filter_category
                {
                    continue;
                }
                let is_sel = self.selected_item_id.as_deref() == Some(def.id.as_str());
                let badge = if def.is_consumable() { " [E]" } else { "" };
                left_items.push(
                    button(
                        text(format!(
                            "{}{} ({}){}",
                            if is_sel { "> " } else { "  " },
                            def.name,
                            def.category.display_label(),
                            badge
                        ))
                        .size(10)
                        .color(if is_sel { accent } else { fg }),
                    )
                    .width(Length::Fill)
                    .on_press(StudioUiMsg::SelectItemDef(def.id.clone()))
                    .into(),
                );
            }
        } else if self.view_mode == StudioViewMode::ScriptIde {
            left_items.push(text("SCRIPTS 8.5").size(12).color(accent).into());
            for sp in self.script_files.iter().take(12) {
                let is_sel = self.active_script_path.as_deref() == Some(sp.as_str());
                left_items.push(
                    button(
                        text(if is_sel { format!("> {sp}") } else { format!("  {sp}") })
                            .size(10)
                            .color(if is_sel { accent } else { fg }),
                    )
                    .width(Length::Fill)
                    .on_press(StudioUiMsg::SelectScriptFile(sp.clone()))
                    .into(),
                );
            }
            left_items.push(text("BREAKPOINT LINES").size(11).color(accent).into());
            for (idx, line_txt) in self.script_source_text.lines().enumerate().take(18) {
                let ln = idx + 1;
                let has_bp = self.script_breakpoints.contains(&ln);
                let is_cur = self.dap_stop_line == ln;
                let mark = match (has_bp, is_cur) {
                    (true, true) => "*>",
                    (true, false) => "* ",
                    (false, true) => ">>",
                    (false, false) => "  ",
                };
                let snippet: String = line_txt.trim().chars().take(18).collect();
                left_items.push(
                    button(
                        text(format!("{mark}{ln:02} {snippet}"))
                            .size(9)
                            .color(if is_cur {
                                accent
                            } else if has_bp {
                                Color::from_rgb(0.95, 0.42, 0.42)
                            } else {
                                fg
                            }),
                    )
                    .width(Length::Fill)
                    .on_press(StudioUiMsg::ToggleScriptBreakpoint(ln))
                    .into(),
                );
            }
        } else if self.view_mode == StudioViewMode::NodeGraph {
            left_items.push(text("GRAPH NODES").size(12).color(accent).into());
            left_items.push(
                text(format!(
                    "{} | N:{} E:{} Err:{}",
                    self.graph_domain, self.graph_node_count, self.graph_edge_count, self.graph_issue_count
                ))
                .size(10)
                .color(if self.graph_issue_count == 0 { ok_col } else { accent })
                .into(),
            );
            for gid in self.graph_node_ids.iter().take(12) {
                let is_sel = self.graph_selected_node.as_deref() == Some(gid.as_str());
                left_items.push(
                    button(text(if is_sel { format!("> {gid}") } else { format!("  {gid}") }).size(10).color(if is_sel { accent } else { fg }))
                        .width(Length::Fill)
                        .on_press(StudioUiMsg::SelectGraphNode(gid.clone()))
                        .into(),
                );
            }
        } else if self.view_mode == StudioViewMode::RigAction {
            left_items.push(text("RIG & ACTION 9.5").size(12).color(accent).into());
            left_items.push(
                row![
                    button(text("AutoMesh4B").size(9)).on_press(StudioUiMsg::RigBuildAutoMesh),
                    button(text("+IK").size(9)).on_press(StudioUiMsg::RigAddDemoIk),
                ]
                .spacing(4)
                .into(),
            );
            left_items.push(text("SKELETON BONES").size(11).color(accent).into());
            for (bi, bname) in self.rig_bones.iter().take(8) {
                let sel = *bi == self.rig_focus_bone;
                left_items.push(
                    button(
                        text(format!("{} #{bi} {bname}", if sel { ">" } else { " " }))
                            .size(10)
                            .color(if sel { accent } else { fg }),
                    )
                    .width(Length::Fill)
                    .on_press(StudioUiMsg::RigSelectBone(*bi))
                    .into(),
                );
            }
            left_items.push(
                text(format!(
                    "FRAME DATA [{}] F{}/{}",
                    self.action_clip_id, self.action_scrub_frame, self.action_total_frames
                ))
                .size(10)
                .color(accent)
                .into(),
            );
            let step = (self.action_total_frames / 6).max(1);
            let mut fbtns = Vec::new();
            let mut fr = 0usize;
            while fr <= self.action_total_frames && fbtns.len() < 6 {
                let active = fr == self.action_scrub_frame;
                fbtns.push(
                    button(text(format!("F{fr}")).size(9).color(if active { accent } else { fg }))
                        .on_press(StudioUiMsg::ActionScrubFrame(fr))
                        .into(),
                );
                fr += step;
            }
            left_items.push(row(fbtns).spacing(3).into());
        } else {
            left_items.push(
                row![
                    text(format!("SCENES 9.0 ({})", self.doc_tabs.len()))
                        .size(11)
                        .color(accent),
                    button(text("+Tab").size(9)).on_press(StudioUiMsg::DocTabNew),
                ]
                .spacing(4)
                .align_y(Alignment::Center)
                .into(),
            );
            for (tid, ttitle, dirty, is_active) in self.doc_tabs.iter().take(4) {
                let dmark = if *dirty { "*" } else { "" };
                let prefix = if *is_active { "> " } else { "  " };
                left_items.push(
                    button(
                        text(format!("{prefix}{ttitle}{dmark}"))
                            .size(9)
                            .color(if *is_active { accent } else { fg }),
                    )
                    .width(Length::Fill)
                    .on_press(StudioUiMsg::DocTabSwitch(tid.clone()))
                    .into(),
                );
            }
            left_items.push(text("SCENE TREE").size(12).color(accent).into());
            left_items.push(
                text(format!(
                    "Nodes: {} | Sel: {} | Poly: {}",
                    self.scene_nodes,
                    self.multi_selected_names.len().max(usize::from(self.selected_node_name.is_some())),
                    self.polygon_count
                ))
                .size(10)
                .color(muted)
                .into(),
            );
            for node_name in self.scene_node_names.iter().take(10) {
                let is_primary = self.selected_node_name.as_deref() == Some(node_name.as_str());
                let is_multi = self.multi_selected_names.iter().any(|m| m == node_name);
                let label = if is_primary {
                    format!("> {node_name}")
                } else if is_multi {
                    format!("+ {node_name}")
                } else {
                    format!("  {node_name}")
                };
                left_items.push(
                    button(text(label).size(10).color(if is_primary {
                        accent
                    } else if is_multi {
                        ok_col
                    } else {
                        fg
                    }))
                    .width(Length::Fill)
                    .on_press(StudioUiMsg::SelectNode(node_name.clone()))
                    .into(),
                );
            }
        }

        left_items.push(text("TILESET / AUTOTILE").size(11).color(accent).into());
        left_items.push(
            row![
                button(text("-").size(10)).on_press(StudioUiMsg::TileStep(-1)),
                text(format!("Tile#{} ({})", self.selected_tile_id, if self.selected_solid { "Solid" } else { "Pass" }))
                    .size(10)
                    .color(fg),
                button(text("+").size(10)).on_press(StudioUiMsg::TileStep(1)),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .into(),
        );
        left_items.push(
            text(format!("Tiles: {} | Layers: {} | {:?}", self.tile_count, self.layer_count, self.autotile_mode))
                .size(10)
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
        left_items.push(text("BALANCE & SIM 7.5").size(11).color(accent).into());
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
                "Win:{:.0}% TTK:{:.1}s | Econ:{:.0}g",
                self.combat_sim_win_rate * 100.0,
                self.combat_sim_avg_ttk,
                self.economy_sim_final_gold,
            ))
            .size(10)
            .color(fg)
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
            left_items.push(text("UI TREE 2.0").size(11).color(accent).into());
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
                row![
                    text(format!("ASSETS 9.0 ({})", self.asset_summaries.len()))
                        .size(11)
                        .color(accent),
                    button(text("Thumbs").size(9)).on_press(StudioUiMsg::BuildThumbnails),
                ]
                .spacing(4)
                .align_y(Alignment::Center)
                .into(),
            );
            left_items.push(
                text(format!(
                    "Cache Hit:{} Miss:{}",
                    self.thumbnail_cache_hits, self.thumbnail_cache_misses
                ))
                .size(9)
                .color(ok_col)
                .into(),
            );
            for (rel, kind, w, h, hit) in self.asset_thumb_rows.iter().take(6) {
                let badge = if *hit { "HIT" } else { "NEW" };
                let short_name = rel.rsplit('/').next().unwrap_or(rel);
                left_items.push(
                    text(format!("[{badge}] {short_name} ({kind} {w}x{h})"))
                        .size(9)
                        .color(fg)
                        .into(),
                );
            }
            if self.asset_thumb_rows.is_empty() {
                for a in self.asset_summaries.iter().take(6) {
                    left_items.push(text(a.clone()).size(10).color(fg).into());
                }
            }
        }

        let left_dock = container(
            scrollable(column(left_items).spacing(4).padding(8).width(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .width(Length::Fixed(self.dock_left_w))
        .height(Length::Fill);

        // Center slot: punched out by StudioSplitBlit to reveal live GPU viewport
        let center_slot = container(text(""))
            .width(Length::Fill)
            .height(Length::Fill);

        // Right Dock (Scrollable): Studio 8.0 Interactive Inspector / Node Graph Inspector
        let filter_lc = self.inspector_filter.trim().to_ascii_lowercase();
        let matches_filter = |needle: &str| -> bool {
            filter_lc.is_empty() || needle.to_ascii_lowercase().contains(&filter_lc)
        };

        let mut right_items: Vec<SurfaceElement<'_, Self::Message>> = vec![
            text("INSPECTOR 8.0").size(12).color(accent).into(),
            text_input("Filter props...", &self.inspector_filter)
                .size(11)
                .padding(4)
                .style(dark_input_style)
                .on_input(StudioUiMsg::SetInspectorFilter)
                .into(),
        ];

        if self.view_mode == StudioViewMode::ScriptIde {
            right_items.push(text("LSP + DAP INSPECTOR").size(11).color(accent).into());
            right_items.push(
                text(format!(
                    "File: {}",
                    self.active_script_path.as_deref().unwrap_or("None")
                ))
                .size(10)
                .color(fg)
                .into(),
            );
            right_items.push(
                row![
                    button(text("LSP Check").size(10)).on_press(StudioUiMsg::ScriptLspCheck),
                    button(text("Launch").size(10)).on_press(StudioUiMsg::ScriptDapLaunch),
                    button(text("Step").size(10)).on_press(StudioUiMsg::ScriptDapStep),
                    button(text("Cont").size(10)).on_press(StudioUiMsg::ScriptDapContinue),
                    button(text("Reset").size(10)).on_press(StudioUiMsg::ScriptDapReset),
                ]
                .spacing(3)
                .into(),
            );
            right_items.push(
                text(format!(
                    "Stop Line: {} | BPs: {:?} | Diags: {}",
                    self.dap_stop_line,
                    self.script_breakpoints,
                    self.lsp_diagnostics.len()
                ))
                .size(10)
                .color(if self.lsp_diagnostics.is_empty() { ok_col } else { accent })
                .into(),
            );
            right_items.push(text("CALL STACK").size(11).color(accent).into());
            for fr in self.dap_frames.iter().take(6) {
                right_items.push(text(fr.clone()).size(10).color(fg).into());
            }
            right_items.push(text("LOCALS").size(11).color(accent).into());
            for (k, v) in self.dap_locals.iter().take(8) {
                if !matches_filter(k) {
                    continue;
                }
                right_items.push(text(format!("{k} = {v}")).size(10).color(ok_col).into());
            }
            right_items.push(text("SCRIPT3 STATE / CORO").size(11).color(accent).into());
            for (k, v) in self.dap_script3_vars.iter().take(8) {
                right_items.push(text(format!("{k}: {v}")).size(10).color(fg).into());
            }
        } else if self.view_mode == StudioViewMode::NodeGraph {
            right_items.push(text("NODE GRAPH DOMAIN").size(11).color(accent).into());
            right_items.push(
                pick_list(
                    &NodeGraphDomain::ALL[..],
                    Some(self.graph_domain),
                    StudioUiMsg::SelectGraphDomain,
                )
                .text_size(11)
                .width(Length::Fill)
                .into(),
            );
            right_items.push(
                row![
                    button(text("+Node").size(10)).on_press(StudioUiMsg::GraphAddNode),
                    button(text("Layout").size(10)).on_press(StudioUiMsg::GraphAutoLayout),
                    button(text("Sync/Compile").size(10)).on_press(StudioUiMsg::GraphCompileOrSync),
                    button(text("Del").size(10)).on_press(StudioUiMsg::GraphDeleteSelected),
                ]
                .spacing(3)
                .into(),
            );
            right_items.push(
                text(format!(
                    "Sel: {} (Issues: {})",
                    self.graph_selected_node.as_deref().unwrap_or("None"),
                    self.graph_issue_count
                ))
                .size(10)
                .color(if self.graph_issue_count == 0 { ok_col } else { accent })
                .into(),
            );
            right_items.push(
                text_input("Node title...", &self.graph_selected_title)
                    .size(11)
                    .padding(4)
                    .style(dark_input_style)
                    .on_input(StudioUiMsg::SetGraphNodeTitle)
                    .into(),
            );
            for (k, v) in self.graph_selected_params.iter().take(4) {
                let key_owned = k.clone();
                right_items.push(
                    row![
                        text(format!("{k}:")).size(10).color(muted),
                        text_input("value", v)
                            .size(10)
                            .padding(3)
                            .style(dark_input_style)
                            .on_input(move |nv| StudioUiMsg::SetGraphParamValue {
                                key: key_owned.clone(),
                                value: nv,
                            }),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center)
                    .into(),
                );
            }
            if self.graph_domain == NodeGraphDomain::VisualShader && !self.graph_wgsl_preview.is_empty() {
                right_items.push(text("WGSL CODEGEN").size(11).color(accent).into());
                for line in self.graph_wgsl_preview.lines().take(5) {
                    right_items.push(text(line.to_string()).size(9).color(ok_col).into());
                }
            }
        } else if self.view_mode == StudioViewMode::ItemDb {
            right_items.push(text("ITEM & CONSUMABLE EDITOR").size(11).color(accent).into());
            let sel_cat = self
                .selected_item_id
                .as_deref()
                .and_then(|id| self.item_defs.iter().find(|d| d.id == id))
                .map(|d| d.category.key().to_string())
                .unwrap_or_else(|| "misc".into());
            right_items.push(
                text_input("Item Name", &self.item_name_text)
                    .size(10)
                    .padding(3)
                    .style(dark_input_style)
                    .on_input(StudioUiMsg::SetItemName)
                    .into(),
            );
            right_items.push(
                text_input("Description...", &self.item_desc_text)
                    .size(10)
                    .padding(3)
                    .style(dark_input_style)
                    .on_input(StudioUiMsg::SetItemDesc)
                    .into(),
            );
            right_items.push(
                row![
                    text("Cat:").size(9).color(muted),
                    pick_list(
                        &self.item_category_options[..],
                        Some(sel_cat.clone()),
                        StudioUiMsg::SetItemCategory,
                    )
                    .text_size(9)
                    .width(Length::Fill),
                ]
                .spacing(4)
                .align_y(Alignment::Center)
                .into(),
            );
            right_items.push(
                row![
                    text("Sell").size(9).color(muted),
                    text_input("0", &self.item_sell_price_text)
                        .size(10)
                        .padding(3)
                        .style(dark_input_style)
                        .on_input(StudioUiMsg::SetItemSellPrice),
                    text("Stk").size(9).color(muted),
                    text_input("99", &self.item_max_stack_text)
                        .size(10)
                        .padding(3)
                        .style(dark_input_style)
                        .on_input(StudioUiMsg::SetItemMaxStack),
                ]
                .spacing(3)
                .align_y(Alignment::Center)
                .into(),
            );
            right_items.push(
                row![
                    checkbox(self.item_edible)
                        .size(14)
                        .on_toggle(StudioUiMsg::ToggleItemEdible),
                    text("Edible / Consumable").size(10).color(fg),
                ]
                .spacing(4)
                .align_y(Alignment::Center)
                .into(),
            );
            if self.item_edible {
                right_items.push(
                    row![
                        text(format!("STA:+{:.0}", self.item_stamina_restore))
                            .size(9)
                            .color(ok_col),
                        slider(
                            0.0_f32..=200.0_f32,
                            self.item_stamina_restore,
                            StudioUiMsg::SetItemStaminaRestore,
                        )
                        .step(1.0_f32)
                        .width(Length::Fill),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center)
                    .into(),
                );
                right_items.push(
                    row![
                        text(format!("HP:+{:.0}", self.item_hp_restore))
                            .size(9)
                            .color(Color::from_rgb(0.95, 0.48, 0.42)),
                        slider(
                            0.0_f32..=200.0_f32,
                            self.item_hp_restore,
                            StudioUiMsg::SetItemHpRestore,
                        )
                        .step(1.0_f32)
                        .width(Length::Fill),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center)
                    .into(),
                );
                right_items.push(
                    row![
                        checkbox(self.item_quality_scales)
                            .size(13)
                            .on_toggle(StudioUiMsg::ToggleItemQualityScales),
                        text("Quality Scales").size(9).color(muted),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center)
                    .into(),
                );
                right_items.push(
                    pick_list(
                        &self.item_buff_options[..],
                        Some(&self.item_buff_kind),
                        StudioUiMsg::SetItemBuffKind,
                    )
                    .text_size(9)
                    .width(Length::Fill)
                    .into(),
                );
                if self.item_buff_kind != "none" {
                    right_items.push(
                        row![
                            text(format!("Mag:{:.2}", self.item_buff_mag)).size(9).color(fg),
                            slider(0.05_f32..=1.0_f32, self.item_buff_mag.max(0.05), StudioUiMsg::SetItemBuffMag)
                                .step(0.05_f32)
                                .width(Length::Fill),
                        ]
                        .spacing(4)
                        .into(),
                    );
                    right_items.push(
                        row![
                            text(format!("Dur:{:.0}s", self.item_buff_dur)).size(9).color(fg),
                            slider(10.0_f32..=300.0_f32, self.item_buff_dur.max(10.0), StudioUiMsg::SetItemBuffDur)
                                .step(5.0_f32)
                                .width(Length::Fill),
                        ]
                        .spacing(4)
                        .into(),
                    );
                }
            }
            right_items.push(text("DETAIL CARD PREVIEW").size(10).color(accent).into());
            right_items.push(
                pick_list(
                    &self.item_theme_options[..],
                    Some(&self.item_theme_preset),
                    StudioUiMsg::SelectItemPreviewTheme,
                )
                .text_size(9)
                .width(Length::Fill)
                .into(),
            );
            let (card_bg, card_border, card_fg, card_accent) = match self.item_theme_preset.as_str() {
                "bamboo_scroll" => (
                    Color::from_rgb(0.95, 0.90, 0.78),
                    Color::from_rgb(0.36, 0.23, 0.13),
                    Color::from_rgb(0.16, 0.12, 0.08),
                    Color::from_rgb(0.68, 0.22, 0.15),
                ),
                "cozy_wood" => (
                    Color::from_rgb(0.14, 0.10, 0.07),
                    Color::from_rgb(0.92, 0.74, 0.34),
                    Color::from_rgb(0.96, 0.94, 0.88),
                    Color::from_rgb(0.98, 0.84, 0.38),
                ),
                _ => (
                    Color::from_rgb(0.10, 0.12, 0.16),
                    Color::from_rgb(0.32, 0.62, 0.92),
                    Color::from_rgb(0.94, 0.96, 0.99),
                    Color::from_rgb(0.46, 0.84, 1.0),
                ),
            };
            let stats_preview = if self.item_edible {
                format!(
                    "+{:.0} STA  |  +{:.0} HP",
                    self.item_stamina_restore, self.item_hp_restore
                )
            } else {
                "Non-edible Item".into()
            };
            let preview_card = container(
                column![
                    text(if self.item_name_text.is_empty() { "Unnamed Item" } else { self.item_name_text.as_str() })
                        .size(12)
                        .color(card_accent),
                    text(format!("{} | {}g", sel_cat, self.item_sell_price_text))
                        .size(9)
                        .color(card_fg),
                    text(stats_preview).size(10).color(card_fg),
                    text(if self.item_desc_text.is_empty() { "No description." } else { self.item_desc_text.as_str() })
                        .size(9)
                        .color(card_fg),
                ]
                .spacing(3),
            )
            .width(Length::Fill)
            .padding(8)
            .style(move |_| iced::widget::container::Style {
                background: Some(Background::Color(card_bg)),
                border: Border {
                    radius: 4.0.into(),
                    width: 2.0,
                    color: card_border,
                },
                ..Default::default()
            });
            right_items.push(preview_card.into());
            right_items.push(
                row![
                    button(text("Save Items").size(10)).on_press(StudioUiMsg::SaveItemDefs),
                    button(text("Delete").size(10)).on_press(StudioUiMsg::DeleteSelectedItem),
                ]
                .spacing(4)
                .into(),
            );
        } else if self.view_mode == StudioViewMode::RigAction {
            right_items.push(text("SKIN WEIGHTS & IK 9.5").size(12).color(accent).into());
            right_items.push(
                text(format!(
                    "Mesh4B Verts: {} | Focus Bone: #{}",
                    self.rig_mesh_verts, self.rig_focus_bone
                ))
                .size(10)
                .color(fg)
                .into(),
            );
            right_items.push(
                text(format!(
                    "IK Stack: {} | Err: {:.3}",
                    self.rig_ik_count, self.rig_ik_err
                ))
                .size(10)
                .color(ok_col)
                .into(),
            );
            right_items.push(
                text(format!(
                    "Frame {} | Boxes: {} | RM: ({:.2},{:.2})",
                    self.action_scrub_frame,
                    self.action_active_boxes,
                    self.action_root_motion_pos[0],
                    self.action_root_motion_pos[1],
                ))
                .size(10)
                .color(fg)
                .into(),
            );
            right_items.push(text("VFX CUES").size(11).color(accent).into());
            if self.action_vfx_ids.is_empty() {
                right_items.push(text("(No active VFX at frame)").size(9).color(muted).into());
            } else {
                for vid in self.action_vfx_ids.iter().take(6) {
                    right_items.push(text(format!("* {vid}")).size(9).color(ok_col).into());
                }
            }
            right_items.push(
                button(text("Save .action.json").size(10)).on_press(StudioUiMsg::ActionSaveClip).into(),
            );
        } else {
            right_items.push(
                text(format!(
                    "Sel: {} | Tool: {:?}",
                    self.selected_node_name.as_deref().unwrap_or("None"),
                    self.tool
                ))
                .size(10)
                .color(fg)
                .into(),
            );

            if matches_filter("transform visible position x y zoom") {
                right_items.push(
                    row![
                        checkbox(self.selected_node_visible)
                            .size(14)
                            .on_toggle(StudioUiMsg::ToggleNodeVisible),
                        text("Visible").size(11).color(fg),
                        text(format!("  Zoom {:.2}x", self.viewport_zoom))
                            .size(10)
                            .color(muted),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center)
                    .into(),
                );
                right_items.push(
                    slider(0.25_f32..=4.0_f32, self.viewport_zoom, StudioUiMsg::SetViewportZoom)
                        .step(0.05_f32)
                        .width(Length::Fill)
                        .into(),
                );
                right_items.push(
                    row![
                        text("X").size(10).color(muted),
                        text_input("X", &self.selected_node_pos_x_text)
                            .size(10)
                            .padding(3)
                            .style(dark_input_style)
                            .on_input(StudioUiMsg::SetNodePosXText)
                            .on_submit(StudioUiMsg::CommitNodeTransform),
                        text("Y").size(10).color(muted),
                        text_input("Y", &self.selected_node_pos_y_text)
                            .size(10)
                            .padding(3)
                            .style(dark_input_style)
                            .on_input(StudioUiMsg::SetNodePosYText)
                            .on_submit(StudioUiMsg::CommitNodeTransform),
                        button(text("Set").size(10)).on_press(StudioUiMsg::CommitNodeTransform),
                    ]
                    .spacing(3)
                    .align_y(Alignment::Center)
                    .into(),
                );
            }

            if matches_filter("color modulate picker rgba hex") {
                let swatch_col = Color::from_rgba(
                    self.selected_node_color[0],
                    self.selected_node_color[1],
                    self.selected_node_color[2],
                    self.selected_node_color[3],
                );
                right_items.push(text("COLOR PICKER").size(11).color(accent).into());
                right_items.push(
                    row![
                        container(text(""))
                            .width(Length::Fixed(24.0))
                            .height(Length::Fixed(20.0))
                            .style(move |_| iced::widget::container::background(swatch_col)),
                        text_input("#RRGGBBAA", &self.selected_node_color_hex)
                            .size(10)
                            .padding(3)
                            .style(dark_input_style)
                            .on_input(StudioUiMsg::SetNodeColorHex),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center)
                    .into(),
                );
                for (ch_idx, ch_lbl) in ["R", "G", "B", "A"].iter().enumerate() {
                    let val = self.selected_node_color[ch_idx];
                    right_items.push(
                        row![
                            text(format!("{ch_lbl}:{val:.2}")).size(9).color(fg),
                            slider(0.0_f32..=1.0_f32, val, move |nv| StudioUiMsg::SetNodeColorChannel {
                                channel: ch_idx,
                                value: nv,
                            })
                            .step(0.02_f32)
                            .width(Length::Fill),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center)
                        .into(),
                    );
                }
            }

            if matches_filter("export script vars") {
                right_items.push(text("SCRIPT @EXPORTS").size(11).color(accent).into());
                if self.inspector_exports.is_empty() {
                    right_items.push(text("(No @export vars)").size(10).color(muted).into());
                } else {
                    for (node, key, val) in self.inspector_exports.iter().take(4) {
                        let n_cl = node.clone();
                        let k_cl = key.clone();
                        right_items.push(
                            row![
                                text(format!("{key}:{val:.1}")).size(10).color(ok_col),
                                slider(-100.0_f32..=400.0_f32, *val, move |nv| StudioUiMsg::SetExportSlider {
                                    node: n_cl.clone(),
                                    key: k_cl.clone(),
                                    value: nv,
                                })
                                .step(1.0_f32)
                                .width(Length::Fill),
                            ]
                            .spacing(4)
                            .align_y(Alignment::Center)
                            .into(),
                        );
                    }
                }
            }

            if matches_filter("atmosphere lut fog audio bus mixer") {
                right_items.push(text("ATMOSPHERE & AUDIO").size(11).color(accent).into());
                right_items.push(
                    pick_list(
                        &self.lut_options[..],
                        Some(&self.atmosphere_lut),
                        StudioUiMsg::SelectLut,
                    )
                    .text_size(10)
                    .width(Length::Fill)
                    .into(),
                );
                right_items.push(
                    row![
                        text(format!("Fog:{:.2}", self.atmosphere_fog)).size(10).color(ok_col),
                        slider(0.0_f32..=1.0_f32, self.atmosphere_fog, StudioUiMsg::SetFogDensity)
                            .step(0.02_f32)
                            .width(Length::Fill),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center)
                    .into(),
                );
                for bus_name in ["master", "bgm", "sfx"] {
                    let v = self.audio_mixer_buses.get(bus_name).copied().unwrap_or(1.0);
                    let b_own = bus_name.to_string();
                    right_items.push(
                        row![
                            text(format!("{bus_name}:{v:.2}")).size(9).color(fg),
                            slider(0.0_f32..=1.5_f32, v, move |nv| StudioUiMsg::SetAudioBusSlider {
                                bus: b_own.clone(),
                                value: nv,
                            })
                            .step(0.05_f32)
                            .width(Length::Fill),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center)
                        .into(),
                    );
                }
            }

            if matches_filter("debugger colliders nav gizmos draws") {
                right_items.push(text("LIVE DEBUGGER").size(11).color(accent).into());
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
                        "Draws:{} ({:.0}%) | Chk:{}",
                        self.live_draw_calls,
                        self.live_batch_savings * 100.0,
                        self.live_active_chunks
                    ))
                    .size(10)
                    .color(muted)
                    .into(),
                );
            }

            if matches_filter("combat rpg dialogue quest skill pbr") {
                right_items.push(
                    text(format!(
                        "Hit:{} Hurt:{} | Dlg:{} Qst:{} Skl:{} PBR:{}",
                        self.combat_hitbox_count,
                        self.combat_hurtbox_count,
                        self.dialogue_graph_nodes,
                        self.quest_dag_count,
                        self.skill_timeline_count,
                        self.pbr2d_generated_count
                    ))
                    .size(9)
                    .color(muted)
                    .into(),
                );
                right_items.push(
                    row![
                        button(text("+Dlg").size(9)).on_press(StudioUiMsg::AddDialogueNode),
                        button(text("AI+").size(9)).on_press(StudioUiMsg::AiAssistDialogue),
                        button(text("+Qst").size(9)).on_press(StudioUiMsg::AddQuestDag),
                        button(text("PBR2D").size(9)).on_press(StudioUiMsg::GeneratePbr2dPack),
                    ]
                    .spacing(3)
                    .into(),
                );
            }

            if self.multi_selected_names.len() >= 2 && matches_filter("align distribute multi") {
                right_items.push(
                    text(format!("MULTI GIZMO ({} sel)", self.multi_selected_names.len()))
                        .size(10)
                        .color(ok_col)
                        .into(),
                );
                right_items.push(
                    row![
                        button(text("AlignY").size(9)).on_press(StudioUiMsg::AlignSelected("center_y".into())),
                        button(text("DistX").size(9)).on_press(StudioUiMsg::AlignSelected("distribute_x".into())),
                        button(text("DistY").size(9)).on_press(StudioUiMsg::AlignSelected("distribute_y".into())),
                    ]
                    .spacing(3)
                    .into(),
                );
            }

            if matches_filter("history undo redo stack") {
                right_items.push(
                    text(format!(
                        "HISTORY 9.0 (Cursor:{}/{})",
                        self.history_cursor,
                        self.history_rows.len().saturating_sub(1)
                    ))
                    .size(11)
                    .color(accent)
                    .into(),
                );
                for (cur, lbl, is_cur) in self.history_rows.iter().rev().take(5).rev() {
                    let prefix = if *is_cur { ">> " } else { "   " };
                    right_items.push(
                        button(
                            text(format!("{prefix}{lbl}"))
                                .size(9)
                                .color(if *is_cur { accent } else { fg }),
                        )
                        .width(Length::Fill)
                        .on_press(StudioUiMsg::HistoryJumpTo(*cur))
                        .into(),
                    );
                }
            }
        }

        let right_dock = container(
            scrollable(column(right_items).spacing(4).padding(8).width(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .width(Length::Fixed(self.dock_right_w))
        .height(Length::Fill);

        let middle_row = row![left_dock, center_slot, right_dock]
            .width(Length::Fill)
            .height(Length::Fill);

        // Bottom Dock: Multi-Track Keyframe Timeline 2.0 (DopeSheet + Easing + Slider)
        let max_dur = self.timeline_duration.max(0.05);
        let timeline_hdr = row![
            text(format!(
                "TIMELINE 2.0 [{}] t={:.2}/{:.2}s (K:{})",
                self.timeline_clip, self.timeline_playhead, self.timeline_duration, self.timeline_key_count
            ))
            .size(11)
            .color(accent),
            button(text(if self.timeline_playing { "Pause" } else { "Play" }).size(10))
                .on_press(StudioUiMsg::ToggleTimelinePlay),
            checkbox(self.timeline_looping)
                .size(13)
                .on_toggle(StudioUiMsg::ToggleTimelineLoop),
            text("Loop").size(10).color(fg),
            button(text(if self.timeline_curve_overlay { "Curve*" } else { "Curve" }).size(10))
                .on_press(StudioUiMsg::ToggleTimelineCurveOverlay),
            slider(0.0_f32..=max_dur, self.timeline_playhead.clamp(0.0, max_dur), StudioUiMsg::ScrubTimeline)
                .step(0.02_f32)
                .width(Length::Fixed(120.0)),
            pick_list(
                &KeyframeEasing::ALL[..],
                Some(self.timeline_selected_easing),
                StudioUiMsg::SetTimelineEasing,
            )
            .text_size(10),
            text("t:").size(10).color(muted),
            text_input("t", &self.timeline_key_t_text)
                .size(10)
                .padding(2)
                .width(Length::Fixed(44.0))
                .style(dark_input_style)
                .on_input(StudioUiMsg::SetTimelineKeyTimeText)
                .on_submit(StudioUiMsg::CommitTimelineKeyEdit),
            text("v:").size(10).color(muted),
            text_input("v", &self.timeline_key_v_text)
                .size(10)
                .padding(2)
                .width(Length::Fixed(48.0))
                .style(dark_input_style)
                .on_input(StudioUiMsg::SetTimelineKeyValText)
                .on_submit(StudioUiMsg::CommitTimelineKeyEdit),
            button(text("Set").size(10)).on_press(StudioUiMsg::CommitTimelineKeyEdit),
            button(text("+Key").size(10)).on_press(StudioUiMsg::AddTimelineKey),
            button(text("Del").size(10)).on_press(StudioUiMsg::DeleteSelectedKey),
            button(text("Save.anim").size(10)).on_press(StudioUiMsg::SaveTimelineAnim),
        ]
        .spacing(4)
        .align_y(Alignment::Center);

        let mut track_rows: Vec<SurfaceElement<'_, Self::Message>> = Vec::new();
        if self.view_mode == StudioViewMode::ScriptIde {
            if self.lsp_diagnostics.is_empty() {
                track_rows.push(
                    text("LSP: 0 errors (age2d.script3 checked)")
                        .size(10)
                        .color(ok_col)
                        .into(),
                );
            } else {
                for d in self.lsp_diagnostics.iter().take(4) {
                    track_rows.push(text(format!("LSP ERR: {d}")).size(10).color(accent).into());
                }
            }
            for (idx, line_txt) in self.script_source_text.lines().enumerate().take(6) {
                let ln = idx + 1;
                let bp = if self.script_breakpoints.contains(&ln) { "[BP]" } else { "    " };
                let cur = if self.dap_stop_line == ln { ">>" } else { "  " };
                track_rows.push(
                    text(format!("{bp}{cur} {ln:02} | {line_txt}"))
                        .size(10)
                        .color(if self.dap_stop_line == ln { accent } else { fg })
                        .into(),
                );
            }
        } else if self.timeline_tracks_ui.is_empty() {
            track_rows.push(
                text("DopeSheet: (no tracks — click +Key or run AddTimelineKeyframe)")
                    .size(10)
                    .color(muted)
                    .into(),
            );
        } else {
            for tr in &self.timeline_tracks_ui {
                let mut cells: Vec<SurfaceElement<'_, Self::Message>> = vec![
                    button(text(if tr.muted { "M" } else { "v" }).size(9))
                        .on_press(StudioUiMsg::ToggleTrackMute(tr.track_idx))
                        .into(),
                    text(tr.label.clone())
                        .size(10)
                        .color(if tr.muted { muted } else { fg })
                        .width(Length::Fixed(130.0))
                        .into(),
                ];
                for (ki, (kt, kv)) in tr.keyframes.iter().enumerate().take(8) {
                    let is_sel = self.timeline_selected_key == Some((tr.track_idx, ki));
                    let chip = format!(
                        "{}{:.2}s:{:.1}{}",
                        if is_sel { "[" } else { "" },
                        kt,
                        kv,
                        if is_sel { "]" } else { "" }
                    );
                    cells.push(
                        button(text(chip).size(9).color(if is_sel { accent } else { fg }))
                            .on_press(StudioUiMsg::SelectTimelineKey(tr.track_idx, ki))
                            .into(),
                    );
                }
                track_rows.push(
                    row(cells)
                        .spacing(4)
                        .align_y(Alignment::Center)
                        .into(),
                );
            }
        }

        let dopesheet = scrollable(column(track_rows).spacing(3).width(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill);

        let bottom_dock = container(
            column![
                timeline_hdr,
                dopesheet,
                text(format!(
                    "Profiler:{:.2}ms | Issues:{} | Scripts:{} ({} err) | Reloads:{} | Prefabs:{} | {}",
                    self.profiler_avg_ms,
                    self.validation_issues,
                    self.script_diag_count,
                    self.script_error_count,
                    self.reload_count,
                    self.prefab_count,
                    self.status_line
                ))
                .size(10)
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
            StudioUiMsg::SelectTab(t) => {
                self.tab = t.clone();
                self.view_mode = match t {
                    StudioUiTab::NodeGraph => StudioViewMode::NodeGraph,
                    StudioUiTab::ScriptIde => StudioViewMode::ScriptIde,
                    _ => StudioViewMode::Scene2d,
                };
            }
            StudioUiMsg::SetViewMode(m) => {
                self.view_mode = *m;
                match *m {
                    StudioViewMode::NodeGraph => self.tab = StudioUiTab::NodeGraph,
                    StudioViewMode::ScriptIde => self.tab = StudioUiTab::ScriptIde,
                    StudioViewMode::ItemDb => self.tab = StudioUiTab::Items,
                    StudioViewMode::Scene2d | StudioViewMode::RigAction | StudioViewMode::Environment => {
                        if matches!(self.tab, StudioUiTab::NodeGraph | StudioUiTab::ScriptIde) {
                            self.tab = StudioUiTab::Scene2d;
                        }
                    }
                }
            }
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
            StudioUiMsg::ToggleTimelinePlay => self.timeline_playing = !self.timeline_playing,
            StudioUiMsg::ToggleTimelineLoop(v) => self.timeline_looping = *v,
            StudioUiMsg::ToggleTimelineCurveOverlay => {
                self.timeline_curve_overlay = !self.timeline_curve_overlay;
            }
            StudioUiMsg::SetTimelineKeyTimeText(s) => self.timeline_key_t_text = s.clone(),
            StudioUiMsg::SetTimelineKeyValText(s) => self.timeline_key_v_text = s.clone(),
            StudioUiMsg::SetTimelineEasing(e) => self.timeline_selected_easing = *e,
            StudioUiMsg::SelectUiNode(id) => self.selected_ui_node = Some(id.clone()),
            StudioUiMsg::SetInspectorFilter(s) => self.inspector_filter = s.clone(),
            StudioUiMsg::SetNodePosXText(s) => self.selected_node_pos_x_text = s.clone(),
            StudioUiMsg::SetNodePosYText(s) => self.selected_node_pos_y_text = s.clone(),
            StudioUiMsg::ToggleNodeVisible(v) => self.selected_node_visible = *v,
            StudioUiMsg::SetNodeColorChannel { channel, value } => {
                if *channel < 4 {
                    self.selected_node_color[*channel] = value.clamp(0.0, 1.0);
                    self.selected_node_color_hex = rgba_to_hex(self.selected_node_color);
                }
            }
            StudioUiMsg::SetNodeColorHex(s) => {
                self.selected_node_color_hex = s.clone();
                if let Some(rgba) = parse_hex_rgba(s) {
                    self.selected_node_color = rgba;
                }
            }
            StudioUiMsg::SelectLut(l) => self.atmosphere_lut = l.clone(),
            StudioUiMsg::SetFogDensity(f) => self.atmosphere_fog = f.clamp(0.0, 1.0),
            StudioUiMsg::SetAudioBusSlider { bus, value } => {
                self.audio_mixer_buses.insert(bus.clone(), value.clamp(0.0, 1.5));
            }
            StudioUiMsg::SetViewportZoom(z) => self.viewport_zoom = z.clamp(0.25, 4.0),
            StudioUiMsg::SelectGraphDomain(d) => self.graph_domain = *d,
            StudioUiMsg::SelectGraphNode(id) => self.graph_selected_node = Some(id.clone()),
            StudioUiMsg::SetGraphNodeTitle(t) => self.graph_selected_title = t.clone(),
            StudioUiMsg::SelectScriptFile(p) => self.active_script_path = Some(p.clone()),
            StudioUiMsg::SetScriptSourceText(s) => self.script_source_text = s.clone(),
            StudioUiMsg::ToggleScriptBreakpoint(ln) => {
                if let Some(pos) = self.script_breakpoints.iter().position(|x| x == ln) {
                    self.script_breakpoints.remove(pos);
                } else {
                    self.script_breakpoints.push(*ln);
                    self.script_breakpoints.sort_unstable();
                }
            }
            StudioUiMsg::ToggleGizmoSnap => self.snap_enabled = !self.snap_enabled,
            StudioUiMsg::ToggleAutoTilePreview => {
                self.autotile_preview_enabled = !self.autotile_preview_enabled;
            }
            StudioUiMsg::SelectItemDef(id) => {
                self.load_item_into_editor(id);
            }
            StudioUiMsg::SetItemFilter(f) => {
                self.item_filter_category = f.clone();
            }
            StudioUiMsg::SetItemName(s) => self.item_name_text = s.clone(),
            StudioUiMsg::SetItemDesc(s) => self.item_desc_text = s.clone(),
            StudioUiMsg::SetItemSellPrice(s) => self.item_sell_price_text = s.clone(),
            StudioUiMsg::SetItemMaxStack(s) => self.item_max_stack_text = s.clone(),
            StudioUiMsg::ToggleItemEdible(v) => self.item_edible = *v,
            StudioUiMsg::SetItemStaminaRestore(v) => self.item_stamina_restore = *v,
            StudioUiMsg::SetItemHpRestore(v) => self.item_hp_restore = *v,
            StudioUiMsg::ToggleItemQualityScales(v) => self.item_quality_scales = *v,
            StudioUiMsg::SetItemBuffKind(s) => self.item_buff_kind = s.clone(),
            StudioUiMsg::SetItemBuffMag(v) => self.item_buff_mag = *v,
            StudioUiMsg::SetItemBuffDur(v) => self.item_buff_dur = *v,
            StudioUiMsg::SelectItemPreviewTheme(t) => self.item_theme_preset = t.clone(),
            StudioUiMsg::SetItemCategory(c) => {
                if let Some(id) = self.selected_item_id.as_deref() {
                    if let Some(def) = self.item_defs.iter_mut().find(|d| d.id == id) {
                        def.category = ItemCategory::from_key(c);
                    }
                }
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
