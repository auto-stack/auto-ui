//! End-to-end `age-2d-studio` authoring session (`age.studio2d/1`),
//! combining [`TileSetEditor`], [`TileMapEditor`], [`Studio2dUi`] (`IcedSurface`),
//! live `wgpu` viewport capture, JSON project export, and one-click `Window2dSession`
//! play preview.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use agp::assets::{decode_png_bytes, encode_png_rgba, DirAssetSource, ImageData};
use agp::core::hot_reload::HotReloadWatcher;
use agp::gameplay2d::{
    run_combat_monte_carlo, run_economy_sim, ActionVfxCue2d, AiDialogueAssistant, AnchorPreset,
    BalanceCurve2d, BalanceTable2d, BalanceTableSchema, BonePoseKey2d, BoxKeyframe2d, CombatBox2d,
    CombatBoxKind, CombatSimConfig, CombatSimReport, ControlKind2d, ControlNode2d, DialogueGraph2d,
    DialogueGraphNode, EconomySimConfig, EconomySimReport, ItemDef, PortraitEmotion, QuestDagDef,
    QuestStageDef, RootMotionKey2d, SkillTimelineDef, TextAlign2d, UiTheme2d, UiTree2d,
    WarpPortal,
};
use agp::host::iced_surface::IcedSurface;
use agp::render2d::autobump::{AutoBumpConfig, AutoBumpMode};
use agp::render2d::compositor2d::{scatter_foliage_grid, MultiMesh2dInstance};
use agp::render2d::lit_sprite2d::generate_pbr2d_pack;
use agp::render2d::skeleton2d::IkConstraint2d;
use agp::render2d::tilemap_v2::{
    DEFAULT_TILEMAP_V2_CAPACITY, TileMapV2, TileMapV2Camera, TileMapV2Renderer,
};
use agp::render2d::tileset::{is_safe_relative, resolve_safe_relative, AutoTileRule, PropValue, TerrainDef, TileSetAtlas};
use agp::render2d::{AutoTileMode, GridLayout, GridProjection, LayerPass, TileCellV2, TileSetV2};
use agp::renderer::{capture::{capture_png, sha256_hex}, target::OffscreenTarget, GpuDevice};
use agp::scene2d::{
    Curve2DPoint, NodeKind2D, NodeOverride, Prefab2D, SceneDoc2D, SceneNodeDoc, TrackValue,
    PREFAB2D_SCHEMA,
};
use iced_wgpu::core::{mouse, Size};
use serde::{Deserialize, Serialize};

use crate::tilemap_v2::CaptureRecord;
use crate::window2d::{
    AutoScript2dConfig, AutoScript2dHost, AutoScriptModuleDoc, Game2dAction, Game2dProjectDoc,
    PropDoc, Window2dSession,
};

use super::ai_anim::{CloudProviderConfig, PromptAnimRequest, PromptToAnimPipeline};
use super::debug_profiler::{
    DebugOverlay2d, DebugOverlayFlags, DebugOverlayScene, FrameProfiler2d, FrameProfilerSummary,
    ProfileFrameSample,
};
use super::packager::{ExportManifest, ExportPlatform, PckPackager};
use super::productivity::{
    AssetThumbnailCache, DocumentTabManager, HistoryDomain, HotReloadSummary, StudioAssetEntry,
    UndoHistoryLog,
};
use super::rig_action_editor::RigActionEditor2d;
use super::node_graph::{
    GraphNode2d, GraphPort, NodeGraph2d, NodeGraphDomain, PortDataType, PortDirection,
};
use super::scene_editor::{AlignMode2d, Gizmo2dMode, InspectorPropPatch, SceneEditor2d};
use super::script_dap::{DapPausedSnapshot, ScriptDapServer};
use super::script_lsp::{LspDiagnostic, ScriptLspServer};
use super::sprite_editor::{SpriteAnimEditor, SpriteSheetDoc};
use super::studio_ui::{
    parse_hex_rgba, rgba_to_hex, Studio2dUi, StudioToolMode, StudioUiMsg, StudioUiTab,
    StudioViewMode, TimelineTrackUiRow,
};
use super::tilemap_editor::{AutoTilePreviewCell, TileMapEditor};
use super::tileset_editor::TileSetEditor;
use super::viewport_editors::{
    EditablePath2d, EditablePolygon2d, KeyframeEasing, LiveDebuggerState, PolygonLayerKind,
    TimelineEditor2d,
};
use super::workbench::Studio2dWorkbench;
use super::environment_editor::{EnvironmentEditor, EnvironmentMsg};
use crate::window2d::{Environment2d, FoliagePatch2d};

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Studio2dAction {
    AddAtlas {
        id: String,
        path: String,
        width: u32,
        height: u32,
    },
    SliceGrid {
        atlas_id: String,
        cell_w: u32,
        cell_h: u32,
        start_id: u32,
    },
    ConfigureTerrainSet {
        id: u16,
        name: String,
        mode: AutoTileMode,
        terrains: Vec<TerrainDef>,
        rules: Vec<AutoTileRule>,
    },
    SetTileCollision {
        tile_id: u32,
        solid: bool,
        #[serde(default)]
        collider_height: f32,
    },
    SetTileProp {
        tile_id: u32,
        key: String,
        value: PropValue,
    },
    RunAutoBump {
        tile_id: u32,
        atlas_id: String,
        #[serde(default)]
        mode: Option<String>,
        #[serde(default)]
        foot_ratio: Option<f32>,
    },
    SetManualBumpPolygon {
        tile_id: u32,
        vertices: Vec<[f32; 2]>,
        #[serde(default = "default_true")]
        lock: bool,
    },
    TilesetUndo,
    TilesetRedo,
    SetProjection {
        layout: GridLayout,
        tile_w: f32,
        tile_h: f32,
    },
    EnsureLayer {
        name: String,
        #[serde(default)]
        pass: LayerPass,
        #[serde(default)]
        order: i32,
        #[serde(default)]
        elevation: i8,
    },
    PaintTile {
        layer: usize,
        x: i32,
        y: i32,
        tile_id: u32,
    },
    EraseTile {
        layer: usize,
        x: i32,
        y: i32,
    },
    PaintTerrain {
        layer: usize,
        x: i32,
        y: i32,
        terrain_set: u16,
        terrain_id: u8,
    },
    TilemapUndo,
    TilemapRedo,
    PlaceSpawn {
        pos: [f32; 2],
    },
    PlaceProp {
        prop: PropDoc,
    },
    PlaceWarp {
        warp: WarpPortal,
    },
    SetPlayerDoc {
        atlas: String,
        rect: [u32; 4],
        size: [f32; 2],
    },
    SetCamera {
        left: f32,
        top: f32,
        width: f32,
        height: f32,
    },
    SwitchTab {
        tab: String,
    },
    SaveProject {
        #[serde(default = "default_tileset_name")]
        tileset_file: String,
        #[serde(default = "default_tilemap_name")]
        tilemap_file: String,
        #[serde(default = "default_project_name")]
        project_file: String,
        title: String,
    },
    CaptureViewport {
        label: String,
    },
    CaptureStudioUi {
        label: String,
    },
    PlayPreview {
        label: String,
        actions: Vec<Game2dAction>,
    },
    GeneratePromptAnim {
        name: String,
        prompt: String,
        #[serde(default = "default_frame_dim")]
        frame_w: u32,
        #[serde(default = "default_frame_dim")]
        frame_h: u32,
        #[serde(default = "default_frames_per_dir")]
        frames_per_dir: usize,
        #[serde(default = "default_directions")]
        directions: usize,
        #[serde(default = "default_fps")]
        fps: f32,
        #[serde(default = "default_provider")]
        provider: String,
        #[serde(default)]
        seed: u64,
        #[serde(default)]
        atlas_rel_path: Option<String>,
        #[serde(default)]
        palette_ref_atlas: Option<String>,
        #[serde(default)]
        chroma_key: Option<[u8; 3]>,
        #[serde(default = "default_palette_size")]
        palette_size: usize,
    },
    EditSpriteNotify {
        clip: String,
        frame: usize,
        event: String,
    },
    SetSpriteAnchor {
        name: String,
        offset: [f32; 2],
    },
    SetSpriteSocket {
        name: String,
        offset: [f32; 2],
    },
    SaveSpriteSheet {
        #[serde(default = "default_sprite_json_name")]
        json_file: String,
    },
    CaptureOnionSkin {
        label: String,
        clip: String,
        #[serde(default)]
        frame: usize,
    },
    SceneAddNode {
        name: String,
        #[serde(default)]
        parent: Option<String>,
        pos: [f32; 2],
        #[serde(default = "default_node_kind")]
        kind: NodeKind2D,
    },
    SceneSelectNode {
        path: String,
    },
    SceneSetGizmo {
        mode: Gizmo2dMode,
    },
    SceneGizmoTransform {
        delta_pos: [f32; 2],
        #[serde(default)]
        delta_rot: f32,
        #[serde(default = "default_scale_one")]
        scale_mul: [f32; 2],
    },
    SceneUndo,
    SceneRedo,
    SceneInspectorSet {
        patch: InspectorPropPatch,
    },
    SceneAddSignal {
        source: String,
        signal: String,
        target: String,
        method: String,
    },
    SceneAddAnimKey {
        clip: String,
        node_path: String,
        property: String,
        duration: f32,
        time: f32,
        value: TrackValue,
    },
    AddDebugShapes {
        #[serde(default)]
        solid_rects: Vec<[f32; 4]>,
        #[serde(default)]
        nav_polys: Vec<Vec<[f32; 2]>>,
        #[serde(default)]
        light_circles: Vec<([f32; 2], f32)>,
    },
    CaptureDebugOverlay {
        label: String,
        #[serde(default)]
        flags: DebugOverlayFlags,
    },
    RecordProfileFrame {
        frame_ms: f32,
        draw_calls: u32,
        #[serde(default)]
        pass_ms: BTreeMap<String, f32>,
    },
    ExportPck {
        title: String,
        #[serde(default)]
        platform: ExportPlatform,
        entry_point: String,
        out_pck: String,
        out_manifest: String,
    },
    ViewportPanZoom {
        pan: [f32; 2],
        zoom: f32,
        #[serde(default)]
        snap_grid: f32,
    },
    ViewportPick {
        screen_px: [f32; 2],
        #[serde(default = "default_ppu")]
        px_per_unit: f32,
        #[serde(default = "default_pick_radius")]
        pick_radius: f32,
    },
    DragGizmo {
        start_world: [f32; 2],
        end_world: [f32; 2],
    },
    DragPolygonVertex {
        #[serde(default)]
        points: Vec<[f32; 2]>,
        vertex_idx: usize,
        new_pos: [f32; 2],
    },
    DragKeyframe {
        clip: String,
        track_idx: usize,
        key_idx: usize,
        new_time: f32,
        value: TrackValue,
    },
    SaveScene2d {
        #[serde(default = "default_scene_json")]
        scene_file: String,
    },
    LoadScene2d {
        scene_file: String,
    },
    OpenProject,
    EditEnvironment {
        zone: Option<String>,
        environment: Option<Environment2d>,
        camera: Option<[f32; 4]>,
        time: Option<f32>,
        hour: Option<f32>,
    },
    FoliageStroke { patch: FoliagePatch2d },
    SaveEnvironment,
    CaptureWorkbench {
        label: String,
        #[serde(default = "default_wb_w")]
        width: u32,
        #[serde(default = "default_wb_h")]
        height: u32,
    },
    WorkbenchClick {
        px: [f32; 2],
        #[serde(default)]
        middle: bool,
    },
    WorkbenchDrag {
        start_px: [f32; 2],
        end_px: [f32; 2],
        #[serde(default)]
        middle: bool,
    },
    WorkbenchWheel {
        delta_y: f32,
    },
    WorkbenchTool {
        tool: StudioToolMode,
        #[serde(default)]
        tile_id: Option<u32>,
        #[serde(default)]
        gizmo: Option<Gizmo2dMode>,
    },
    AddPolygon {
        id: String,
        kind: PolygonLayerKind,
        vertices: Vec<[f32; 2]>,
    },
    MovePolygonVertex {
        id: String,
        index: usize,
        pos: [f32; 2],
    },
    AddPath2d {
        id: String,
        points: Vec<[f32; 2]>,
        #[serde(default)]
        closed: bool,
    },
    MovePathPoint {
        id: String,
        index: usize,
        pos: [f32; 2],
    },
    AddTimelineKeyframe {
        target: String,
        prop: String,
        time: f32,
        value: f32,
    },
    ScrubTimeline {
        time: f32,
    },
    SetInspectorExport {
        node: String,
        key: String,
        value: f32,
    },
    SetLiveDebugger {
        colliders: bool,
        navmesh: bool,
        lights: bool,
        gizmos: bool,
        #[serde(default)]
        draw_calls: usize,
        #[serde(default)]
        batch_savings: f32,
        #[serde(default)]
        active_chunks: usize,
    },
    LoadUiTree {
        rel_path: String,
    },
    SelectUiNode {
        id: String,
    },
    MoveUiNode {
        id: String,
        dx: f32,
        dy: f32,
    },
    ResizeUiNode {
        id: String,
        w: f32,
        h: f32,
    },
    AddUiChild {
        parent_id: String,
        id: String,
        kind: String,
        #[serde(default)]
        label: String,
    },
    SaveUiTree {
        rel_path: String,
    },
    ScanAssets,
    ExportWebBundle {
        out_dir: String,
    },
    ValidateScripts,
    ReloadProject,
    SetLayerVisible {
        layer: usize,
        visible: bool,
    },
    SavePrefab {
        node_name: String,
        rel_path: String,
    },
    InstantiatePrefab {
        rel_path: String,
        instance_name: String,
        #[serde(default)]
        offset: [f32; 2],
    },
    ScatterFoliage {
        min: [f32; 2],
        max: [f32; 2],
        count: usize,
        #[serde(default)]
        seed: u64,
    },
    SetAtmospherePreview {
        lut: String,
        fog_density: f32,
    },
    SetAudioBusVolume {
        bus: String,
        volume: f32,
    },
    SaveFoliageJson {
        #[serde(default)]
        rel_path: Option<String>,
    },
    AddCombatBox {
        move_id: String,
        combat_box: CombatBox2d,
    },
    SaveCombatBoxesJson {
        #[serde(default)]
        rel_path: Option<String>,
    },
    AddDialogueNode {
        graph_id: String,
        node: DialogueGraphNode,
        #[serde(default)]
        entry_node: Option<String>,
    },
    ValidateDialogueGraph {
        graph_id: String,
    },
    AiAssistDialogue {
        graph_id: String,
        node_id: String,
        persona: String,
    },
    SaveDialogueGraphJson {
        #[serde(default)]
        rel_path: Option<String>,
    },
    AddQuestDag {
        quest: QuestDagDef,
    },
    SaveQuestDagJson {
        #[serde(default)]
        rel_path: Option<String>,
    },
    AddSkillTimeline {
        skill: SkillTimelineDef,
    },
    SaveSkillsJson {
        #[serde(default)]
        rel_path: Option<String>,
    },
    GeneratePbr2dPack {
        atlas_id: String,
        #[serde(default = "default_one_f32")]
        bump_strength: f32,
        #[serde(default = "default_pbr_emissive_th")]
        emissive_threshold: f32,
        #[serde(default)]
        out_prefix: Option<String>,
    },
    SetBalanceCurve {
        curve: BalanceCurve2d,
    },
    SyncBalanceCsvJson {
        table_id: String,
        csv_rel_path: String,
        json_rel_path: String,
        schema: BalanceTableSchema,
        direction: String,
    },
    RunCombatMonteCarlo {
        config: CombatSimConfig,
        #[serde(default)]
        save_report_rel: Option<String>,
    },
    RunEconomySim {
        config: EconomySimConfig,
        #[serde(default)]
        save_report_rel: Option<String>,
    },
    // Phase 14 Studio 8.0 Interactive Inspector, NodeGraph & Timeline 2.0
    SetViewMode {
        mode: StudioViewMode,
    },
    SetDockSizes {
        #[serde(default)]
        left_w: Option<u32>,
        #[serde(default)]
        right_w: Option<u32>,
        #[serde(default)]
        bottom_h: Option<u32>,
    },
    SetInspectorFilter {
        filter: String,
    },
    InspectorEditNode {
        #[serde(default)]
        visible: Option<bool>,
        #[serde(default)]
        position: Option<[f32; 2]>,
        #[serde(default)]
        scale: Option<[f32; 2]>,
        #[serde(default)]
        z_index: Option<i32>,
        #[serde(default)]
        modulate: Option<[f32; 4]>,
        #[serde(default)]
        color_hex: Option<String>,
    },
    TimelineAddKeyframeEased {
        target: String,
        prop: String,
        time: f32,
        value: f32,
        #[serde(default)]
        easing: KeyframeEasing,
    },
    TimelineMoveKeyframe {
        track_idx: usize,
        key_idx: usize,
        time: f32,
        value: f32,
    },
    TimelineSetEasing {
        track_idx: usize,
        key_idx: usize,
        easing: KeyframeEasing,
    },
    TimelineApplyPlayhead,
    SaveTimelineAnim {
        rel_path: String,
    },
    OpenNodeGraph {
        domain: NodeGraphDomain,
        #[serde(default)]
        source_id: Option<String>,
    },
    GraphAddNode {
        id: String,
        kind: String,
        title: String,
        pos: [f32; 2],
        #[serde(default)]
        params: BTreeMap<String, String>,
    },
    GraphMoveNode {
        id: String,
        pos: [f32; 2],
    },
    GraphConnect {
        from_node: String,
        from_port: String,
        to_node: String,
        to_port: String,
        #[serde(default)]
        label: String,
    },
    GraphSetParam {
        node_id: String,
        key: String,
        value: String,
    },
    GraphAutoLayout,
    GraphSyncOrExport {
        #[serde(default)]
        out_rel_path: Option<String>,
    },
    OpenScriptIde {
        script_path: String,
    },
    ScriptLspCheck {
        script_path: String,
    },
    ScriptDapStart {
        script_path: String,
        #[serde(default)]
        entry_fn: Option<String>,
        #[serde(default)]
        breakpoints: Vec<usize>,
        #[serde(default)]
        stop_on_entry: bool,
    },
    ScriptDapStep,
    ScriptDapContinue,
    // Studio 9.0 Productivity actions
    SceneSelectMulti {
        paths: Vec<String>,
    },
    SceneMarqueeSelect {
        min: [f32; 2],
        max: [f32; 2],
        #[serde(default)]
        additive: bool,
    },
    SetGizmoSnap {
        #[serde(default)]
        grid: f32,
        #[serde(default)]
        rot_deg: f32,
        #[serde(default)]
        scale_step: f32,
    },
    SceneMultiTransform {
        #[serde(default)]
        delta_pos: [f32; 2],
        #[serde(default)]
        delta_rot_deg: f32,
        #[serde(default = "default_one_vec2")]
        scale_mul: [f32; 2],
    },
    SceneAlignSelected {
        mode: AlignMode2d,
    },
    DocTabNew {
        id: String,
        title: String,
    },
    DocTabOpen {
        id: String,
        title: String,
        rel_path: String,
    },
    DocTabSwitch {
        id: String,
    },
    DocTabClose {
        id: String,
    },
    HistoryJumpTo {
        target_cursor: usize,
    },
    BuildAssetThumbnails {
        #[serde(default)]
        open_assets_tab: bool,
    },
    PreviewAutoTileBrush {
        #[serde(default)]
        layer: usize,
        x: i32,
        y: i32,
        terrain_set: u16,
        terrain_id: u8,
    },
    PaintAutoTileBrush {
        #[serde(default)]
        layer: usize,
        x: i32,
        y: i32,
        terrain_set: u16,
        terrain_id: u8,
    },
    SaveScriptFile {
        script_path: String,
        content: String,
    },
    HotReloadCheck,
    // Studio 9.5 Rigging & Frame-Data Action Timeline
    OpenRigActionEditor,
    RigBuildAutoMesh {
        mesh_id: String,
        skeleton_id: String,
        origin: [f32; 2],
        size: [f32; 2],
        cols: usize,
        rows: usize,
        #[serde(default = "default_two_f32")]
        falloff: f32,
    },
    RigPaintWeight {
        #[serde(default)]
        mesh_id: Option<String>,
        vert_idx: usize,
        bone_idx: usize,
        target_weight: f32,
    },
    RigAddIkConstraint {
        skeleton_id: String,
        constraint: IkConstraint2d,
    },
    RigSolveIk {
        #[serde(default)]
        skeleton_id: Option<String>,
        #[serde(default)]
        constraint_id: Option<String>,
        #[serde(default)]
        target: Option<[f32; 2]>,
        #[serde(default)]
        weight: Option<f32>,
    },
    ActionAddBoxKey {
        clip_id: String,
        track_id: String,
        #[serde(default)]
        kind: CombatBoxKind,
        key: BoxKeyframe2d,
    },
    ActionAddBoneKey {
        clip_id: String,
        bone_idx: usize,
        key: BonePoseKey2d,
    },
    ActionAddRootMotionKey {
        clip_id: String,
        key: RootMotionKey2d,
    },
    ActionAddVfxCue {
        clip_id: String,
        cue: ActionVfxCue2d,
    },
    ActionScrubFrame {
        #[serde(default)]
        clip_id: Option<String>,
        frame: usize,
    },
    ActionSaveClip {
        rel_path: String,
    },
    ExportStandaloneExe {
        out_exe: String,
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        template_exe: Option<String>,
    },
    UpsertItemDef {
        item: ItemDef,
    },
    SelectItemDef {
        id: String,
    },
    SetUiThemePreset {
        preset: String,
    },
}

fn default_two_f32() -> f32 {
    2.0
}

fn default_one_vec2() -> [f32; 2] {
    [1.0, 1.0]
}

fn default_one_f32() -> f32 {
    1.0
}

fn default_pbr_emissive_th() -> f32 {
    0.72
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StudioScriptDiag {
    pub path: String,
    pub ok: bool,
    pub message: String,
}

fn default_wb_w() -> u32 {
    1024
}

fn default_wb_h() -> u32 {
    640
}

fn default_ppu() -> f32 {
    32.0
}

fn default_pick_radius() -> f32 {
    1.0
}

fn default_scene_json() -> String {
    "scene.scene2d.json".into()
}

fn default_node_kind() -> NodeKind2D {
    NodeKind2D::Node2D
}

fn default_scale_one() -> [f32; 2] {
    [1.0, 1.0]
}

fn default_frame_dim() -> u32 {
    32
}

fn default_frames_per_dir() -> usize {
    4
}

fn default_directions() -> usize {
    4
}

fn default_fps() -> f32 {
    8.0
}

fn default_provider() -> String {
    "offline_procedural".into()
}

fn default_palette_size() -> usize {
    16
}

fn default_sprite_json_name() -> String {
    "sprite.json".into()
}

fn default_true() -> bool {
    true
}

fn default_tileset_name() -> String {
    "tileset.json".into()
}

fn default_tilemap_name() -> String {
    "map.json".into()
}

fn default_project_name() -> String {
    "project.json".into()
}

#[derive(Clone, Debug, Serialize)]
pub struct Studio2dReport {
    pub tile_count: usize,
    pub layer_count: usize,
    pub layout: GridLayout,
    pub spawn: [f32; 2],
    pub autobump_skipped_locked: usize,
    pub validation_issues: Vec<String>,
    pub saved_files: Vec<String>,
    pub viewport_captures: Vec<CaptureRecord>,
    pub ui_captures: Vec<String>,
    pub play_preview_captures: Vec<CaptureRecord>,
    pub sprite_clips: usize,
    pub sprite_frames: usize,
    pub sprite_max_foot_jitter_px: f32,
    pub sprite_notifies: usize,
    pub sprite_sockets: usize,
    pub onion_skin_captures: Vec<String>,
    pub scene_nodes: usize,
    pub scene_selected_pos: Option<[f32; 2]>,
    pub scene_signal_bindings: usize,
    pub scene_anim_clips: usize,
    pub debug_overlay_captures: Vec<String>,
    pub profiler_summary: FrameProfilerSummary,
    pub pck_exports: Vec<ExportManifest>,
    pub pck_verified_entries: usize,
    #[serde(default)]
    pub workbench_captures: Vec<String>,
    #[serde(default)]
    pub polygon_count: usize,
    #[serde(default)]
    pub path_count: usize,
    #[serde(default)]
    pub timeline_key_count: usize,
    #[serde(default)]
    pub timeline_playhead: f32,
    #[serde(default)]
    pub inspector_exports: BTreeMap<String, BTreeMap<String, f32>>,
    #[serde(default)]
    pub ui_nodes_count: usize,
    #[serde(default)]
    pub selected_ui_node: Option<String>,
    #[serde(default)]
    pub assets_scanned: usize,
    #[serde(default)]
    pub web_bundle_files: Vec<String>,
    #[serde(default)]
    pub script_diagnostics: Vec<StudioScriptDiag>,
    #[serde(default)]
    pub script_error_count: usize,
    #[serde(default)]
    pub reload_count: usize,
    #[serde(default)]
    pub hidden_layer_count: usize,
    #[serde(default)]
    pub prefab_count: usize,
    #[serde(default)]
    pub foliage_instance_count: usize,
    #[serde(default)]
    pub atmosphere_lut: String,
    #[serde(default)]
    pub atmosphere_fog: f32,
    #[serde(default)]
    pub audio_mixer_buses: BTreeMap<String, f32>,
    #[serde(default)]
    pub combat_hitbox_count: usize,
    #[serde(default)]
    pub combat_hurtbox_count: usize,
    #[serde(default)]
    pub combat_guardbox_count: usize,
    #[serde(default)]
    pub sprite_socket_names: Vec<String>,
    #[serde(default)]
    pub dialogue_graph_nodes: usize,
    #[serde(default)]
    pub dialogue_validation_issues: Vec<String>,
    #[serde(default)]
    pub ai_dialogue_suggestions: usize,
    #[serde(default)]
    pub quest_dag_count: usize,
    #[serde(default)]
    pub skill_timeline_count: usize,
    #[serde(default)]
    pub pbr2d_generated_files: Vec<String>,
    #[serde(default)]
    pub balance_curve_count: usize,
    #[serde(default)]
    pub balance_table_rows: usize,
    #[serde(default)]
    pub balance_schema_errors: Vec<String>,
    #[serde(default)]
    pub combat_sim_trials: u32,
    #[serde(default)]
    pub combat_sim_win_rate: f32,
    #[serde(default)]
    pub combat_sim_avg_ttk: f32,
    #[serde(default)]
    pub combat_sim_alerts: Vec<String>,
    #[serde(default)]
    pub economy_sim_days: u32,
    #[serde(default)]
    pub economy_sim_final_gold: f32,
    #[serde(default)]
    pub economy_sim_alerts: Vec<String>,
    #[serde(default)]
    pub graph_domain: NodeGraphDomain,
    #[serde(default)]
    pub graph_node_count: usize,
    #[serde(default)]
    pub graph_edge_count: usize,
    #[serde(default)]
    pub graph_validation_issues: Vec<String>,
    #[serde(default)]
    pub compiled_wgsl_bytes: usize,
    #[serde(default)]
    pub timeline_applied_samples: usize,
    #[serde(default)]
    pub workbench_dock_sizes: [u32; 4],
    #[serde(default)]
    pub script_ide_active: bool,
    #[serde(default)]
    pub lsp_diag_count: usize,
    #[serde(default)]
    pub dap_stop_line: usize,
    #[serde(default)]
    pub dap_call_stack_len: usize,
    #[serde(default)]
    pub dap_locals_count: usize,
    // Studio 9.0 Productivity report metrics
    #[serde(default)]
    pub multi_selected_count: usize,
    #[serde(default)]
    pub doc_tab_count: usize,
    #[serde(default)]
    pub active_doc_tab: String,
    #[serde(default)]
    pub history_cursor: usize,
    #[serde(default)]
    pub history_total: usize,
    #[serde(default)]
    pub thumbnail_count: usize,
    #[serde(default)]
    pub thumbnail_cache_hits: usize,
    #[serde(default)]
    pub thumbnail_cache_misses: usize,
    #[serde(default)]
    pub autotile_preview_count: usize,
    #[serde(default)]
    pub hot_reload_count: usize,
    #[serde(default)]
    pub hot_reloaded_scripts: Vec<String>,
    // Studio 9.5 Rigging & Frame-Data Action Timeline metrics
    #[serde(default)]
    pub rig_bone_count: usize,
    #[serde(default)]
    pub rig_mesh_vert_count: usize,
    #[serde(default)]
    pub rig_ik_constraint_count: usize,
    #[serde(default)]
    pub rig_ik_residual_err: f32,
    #[serde(default)]
    pub action_scrub_frame: usize,
    #[serde(default)]
    pub action_active_boxes: usize,
    #[serde(default)]
    pub action_root_motion_pos: [f32; 2],
    #[serde(default)]
    pub action_active_vfx: Vec<String>,
    #[serde(default)]
    pub action_saved_files: Vec<String>,
    #[serde(default)]
    pub exe_exports: Vec<String>,
    #[serde(default)]
    pub item_defs_count: usize,
}

pub struct Studio2dSession {
    pub(super) environment_editor: Option<EnvironmentEditor>,
    pub work_dir: PathBuf,
    pub ts_editor: TileSetEditor,
    pub map_editor: TileMapEditor,
    pub sprite_editor: SpriteAnimEditor,
    pub sprite_image: Option<ImageData>,
    pub scene_editor: SceneEditor2d,
    pub profiler: FrameProfiler2d,
    pub solid_rects_debug: Vec<[f32; 4]>,
    pub nav_polys_debug: Vec<Vec<[f32; 2]>>,
    pub light_circles_debug: Vec<([f32; 2], f32)>,
    pub ui: Studio2dUi,
    pub camera: [f32; 4],
    pub player_atlas: String,
    pub player_rect: [u32; 4],
    pub player_size: [f32; 2],
    atlas_images: BTreeMap<String, ImageData>,
    pub polygons: Vec<EditablePolygon2d>,
    pub paths: Vec<EditablePath2d>,
    pub timeline: TimelineEditor2d,
    pub live_debugger: LiveDebuggerState,
    pub ui_tree: Option<UiTree2d>,
    pub ui_tree_path: Option<String>,
    pub selected_ui_node: Option<String>,
    pub assets: Vec<StudioAssetEntry>,
    pub web_bundle_files: Vec<String>,
    pub script_diagnostics: Vec<StudioScriptDiag>,
    pub reload_count: usize,
    pub prefab_count: usize,
    pub foliage_instances: Vec<MultiMesh2dInstance>,
    pub atmosphere_lut: String,
    pub atmosphere_fog: f32,
    pub audio_mixer_buses: BTreeMap<String, f32>,
    pub combat_boxes: BTreeMap<String, Vec<CombatBox2d>>,
    pub dialogue_graphs: BTreeMap<String, DialogueGraph2d>,
    pub dialogue_validation_issues: Vec<String>,
    pub ai_dialogue_suggestions: usize,
    pub quest_dags: BTreeMap<String, QuestDagDef>,
    pub skill_timelines: BTreeMap<String, SkillTimelineDef>,
    pub pbr2d_generated_files: Vec<String>,
    pub balance_curves: BTreeMap<String, BalanceCurve2d>,
    pub combat_sim_presets: BTreeMap<String, CombatSimConfig>,
    pub economy_sim_presets: BTreeMap<String, EconomySimConfig>,
    pub balance_table_rows: usize,
    pub balance_schema_errors: Vec<String>,
    pub last_combat_sim: Option<CombatSimReport>,
    pub last_economy_sim: Option<EconomySimReport>,
    pub node_graph: NodeGraph2d,
    pub last_compiled_wgsl: Option<String>,
    pub anim_state_machine_json: Option<String>,
    pub timeline_applied_samples: usize,
    pub dock_override: Option<[u32; 3]>,
    last_synced_node_name: Option<String>,
    pub script_lsp: ScriptLspServer,
    pub script_dap: ScriptDapServer,
    pub script_files: Vec<String>,
    pub active_script_path: Option<String>,
    pub active_script_source: String,
    pub lsp_diags_cached: Vec<LspDiagnostic>,
    pub dap_snapshot: Option<DapPausedSnapshot>,
    // Studio 9.0 Productivity state
    pub tab_manager: DocumentTabManager,
    pub history_log: UndoHistoryLog,
    pub thumb_cache: AssetThumbnailCache,
    hot_reload_watcher: Option<HotReloadWatcher>,
    pub autotile_preview_cells: Vec<AutoTilePreviewCell>,
    pub hot_reload_count: usize,
    pub last_hot_reload: HotReloadSummary,
    // Studio 9.5 Rigging & Frame-Data Action state
    pub rig_editor: RigActionEditor2d,
}

impl Studio2dSession {
    pub fn new(work_dir: &Path) -> Result<Self, String> {
        let ts = TileSetV2::empty();
        let proj = GridProjection::square(1.0);
        let ts_editor = TileSetEditor::new(ts.clone());
        let map_editor = TileMapEditor::new(proj, ts)?;
        let sprite_editor = SpriteAnimEditor::new(SpriteSheetDoc::empty(
            "untitled",
            "sprite.png",
            [32, 32],
        ));
        let scene_editor = SceneEditor2d::new()?;
        let tab_manager = DocumentTabManager::init_with_editor("main", "Main Scene", None, &scene_editor);
        Ok(Self {
            work_dir: work_dir.to_path_buf(),
            environment_editor: None,
            ts_editor,
            map_editor,
            sprite_editor,
            sprite_image: None,
            scene_editor,
            profiler: FrameProfiler2d::new(128),
            solid_rects_debug: Vec::new(),
            nav_polys_debug: Vec::new(),
            light_circles_debug: Vec::new(),
            ui: Studio2dUi::default(),
            camera: [0.0, 0.0, 10.0, 6.0],
            player_atlas: "main".into(),
            player_rect: [0, 0, 16, 16],
            player_size: [1.0, 1.0],
            atlas_images: BTreeMap::new(),
            polygons: Vec::new(),
            paths: Vec::new(),
            timeline: TimelineEditor2d::default(),
            live_debugger: LiveDebuggerState::default(),
            ui_tree: None,
            ui_tree_path: None,
            selected_ui_node: None,
            assets: Vec::new(),
            web_bundle_files: Vec::new(),
            script_diagnostics: Vec::new(),
            reload_count: 0,
            prefab_count: 0,
            foliage_instances: Vec::new(),
            atmosphere_lut: "None".into(),
            atmosphere_fog: 0.0,
            audio_mixer_buses: BTreeMap::from([
                ("master".into(), 1.0),
                ("bgm".into(), 0.8),
                ("sfx".into(), 1.0),
                ("ambience".into(), 0.7),
                ("voice".into(), 1.0),
            ]),
            combat_boxes: BTreeMap::new(),
            dialogue_graphs: BTreeMap::new(),
            dialogue_validation_issues: Vec::new(),
            ai_dialogue_suggestions: 0,
            quest_dags: BTreeMap::new(),
            skill_timelines: BTreeMap::new(),
            pbr2d_generated_files: Vec::new(),
            balance_curves: BTreeMap::new(),
            combat_sim_presets: BTreeMap::new(),
            economy_sim_presets: BTreeMap::new(),
            balance_table_rows: 0,
            balance_schema_errors: Vec::new(),
            last_combat_sim: None,
            last_economy_sim: None,
            node_graph: NodeGraph2d::default(),
            last_compiled_wgsl: None,
            anim_state_machine_json: None,
            timeline_applied_samples: 0,
            dock_override: None,
            last_synced_node_name: None,
            script_lsp: ScriptLspServer::default(),
            script_dap: ScriptDapServer::default(),
            script_files: Vec::new(),
            active_script_path: None,
            active_script_source: String::new(),
            lsp_diags_cached: Vec::new(),
            dap_snapshot: None,
            tab_manager,
            history_log: UndoHistoryLog::default(),
            thumb_cache: AssetThumbnailCache::default(),
            hot_reload_watcher: None,
            autotile_preview_cells: Vec::new(),
            hot_reload_count: 0,
            last_hot_reload: HotReloadSummary::default(),
            rig_editor: RigActionEditor2d::default(),
        })
    }

    pub fn scan_script_files(&mut self) {
        let mut found = Vec::new();
        for sub in ["", "scripts"] {
            let dir = if sub.is_empty() {
                self.work_dir.clone()
            } else {
                self.work_dir.join(sub)
            };
            if let Ok(entries) = fs::read_dir(&dir) {
                for ent in entries.flatten() {
                    let p = ent.path();
                    if p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("at") {
                        if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                            let rel = if sub.is_empty() {
                                name.to_string()
                            } else {
                                format!("{sub}/{name}")
                            };
                            found.push(rel);
                        }
                    }
                }
            }
        }
        found.sort();
        found.dedup();
        self.script_files = found;
    }

    pub fn open_script_ide(&mut self, rel_path: &str) -> Result<(), String> {
        self.scan_script_files();
        let p = resolve_safe_relative(&self.work_dir, rel_path)?;
        let src = fs::read_to_string(&p)
            .map_err(|e| format!("studio2d.open_script_ide {}: {e}", p.display()))?;
        if !self.script_files.iter().any(|s| s == rel_path) {
            self.script_files.push(rel_path.to_string());
        }
        self.active_script_path = Some(rel_path.to_string());
        self.active_script_source = src.clone();
        self.lsp_diags_cached = self.script_lsp.check_source(rel_path, &src);
        self.ui.view_mode = StudioViewMode::ScriptIde;
        self.ui.tab = StudioUiTab::ScriptIde;
        Ok(())
    }

    pub fn sync_selected_node_fields_to_ui(&mut self) {
        if let Some(id) = self.scene_editor.selected {
            if let Some(n) = self.scene_editor.tree.get(id) {
                self.ui.selected_node_visible = n.visible;
                self.ui.selected_node_pos_x_text = format!("{:.2}", n.local.position[0]);
                self.ui.selected_node_pos_y_text = format!("{:.2}", n.local.position[1]);
                self.ui.selected_node_color = n.modulate;
                self.ui.selected_node_color_hex = rgba_to_hex(n.modulate);
                self.last_synced_node_name = Some(n.name.clone());
            }
        }
    }

    pub fn open_node_graph(&mut self, domain: NodeGraphDomain, source_id: Option<&str>) {
        self.node_graph = match domain {
            NodeGraphDomain::Dialogue => {
                if let Some(src) = source_id
                    .and_then(|id| self.dialogue_graphs.get(id))
                    .or_else(|| self.dialogue_graphs.values().next())
                {
                    NodeGraph2d::from_dialogue_graph(src)
                } else {
                    let mut g = NodeGraph2d::new("dialogue_graph", NodeGraphDomain::Dialogue);
                    g.add_node(GraphNode2d {
                        id: "entry".into(),
                        kind: "dialogue_line".into(),
                        title: "Mayor: Entry".into(),
                        pos: [1.2, 1.8],
                        size: [2.5, 1.4],
                        color: [0.0; 4],
                        inputs: vec![GraphPort {
                            id: "in".into(),
                            label: "In".into(),
                            direction: PortDirection::Input,
                            data_type: PortDataType::Flow,
                        }],
                        outputs: vec![GraphPort {
                            id: "next".into(),
                            label: "Next".into(),
                            direction: PortDirection::Output,
                            data_type: PortDataType::Flow,
                        }],
                        params: BTreeMap::from([
                            ("speaker".into(), "Mayor".into()),
                            ("text".into(), "Welcome to AGE Studio 8.0!".into()),
                        ]),
                    });
                    g
                }
            }
            NodeGraphDomain::QuestDag => {
                if let Some(src) = source_id
                    .and_then(|id| self.quest_dags.get(id))
                    .or_else(|| self.quest_dags.values().next())
                {
                    NodeGraph2d::from_quest_dag(src)
                } else {
                    NodeGraph2d::new("quest_dag", NodeGraphDomain::QuestDag)
                }
            }
            NodeGraphDomain::AnimStateMachine => NodeGraph2d::default_anim_state_machine(),
            NodeGraphDomain::VisualShader => NodeGraph2d::default_visual_shader(),
        };
        if domain == NodeGraphDomain::VisualShader {
            self.last_compiled_wgsl = self.node_graph.compile_visual_shader_wgsl().ok();
        }
        self.ui.view_mode = StudioViewMode::NodeGraph;
        self.ui.tab = StudioUiTab::NodeGraph;
    }

    fn load_atlas_image(&mut self, id: &str, rel_path: &str) -> Result<(), String> {
        let p = resolve_safe_relative(&self.work_dir, rel_path)?;
        let raw = fs::read(&p).map_err(|e| format!("studio2d.atlas {}: {e}", p.display()))?;
        let sha = sha256_hex(&raw);
        let img = decode_png_bytes(&raw, &sha)?;
        self.atlas_images.insert(id.to_string(), img);
        Ok(())
    }

    fn collect_validation_issues(&self) -> Vec<String> {
        let mut issues = Vec::new();
        let skip_tile = (self.ui.tab == StudioUiTab::SpriteAnim && !self.sprite_editor.doc.frames.is_empty()
            || matches!(self.ui.tab, StudioUiTab::Scene2d | StudioUiTab::Profiler))
            && self.ts_editor.tileset.tiles().is_empty()
            && self.map_editor.map.layers().is_empty();
        if !skip_tile {
            issues.extend(self.ts_editor.validate());
            issues.extend(self.map_editor.validate());
        }
        if !self.sprite_editor.doc.frames.is_empty() {
            issues.extend(self.sprite_editor.doc.validate());
        }
        issues
    }

    pub fn sync_ui(&mut self) {
        self.ui.layout = self.map_editor.map.projection().layout;
        self.ui.tile_count = self.ts_editor.tileset.tiles().len();
        self.ui.layer_count = self.map_editor.map.layers().len();
        self.ui.sprite_clips = self.sprite_editor.doc.clips.len();
        self.ui.sprite_frames = self.sprite_editor.doc.frames.len();
        self.ui.sprite_max_jitter_px = self.sprite_editor.doc.max_foot_jitter_px;
        self.ui.scene_nodes = self.scene_editor.tree.live_count();
        self.ui.scene_node_names = self
            .scene_editor
            .tree
            .iter_preorder()
            .into_iter()
            .filter_map(|id| self.scene_editor.tree.get(id).map(|n| n.name.clone()))
            .collect();
        self.ui.gizmo_mode = self.scene_editor.gizmo_mode;
        self.ui.viewport_zoom = self.scene_editor.viewport_zoom;
        self.ui.viewport_pan = self.scene_editor.viewport_pan;
        self.ui.selected_node_name = self
            .scene_editor
            .selected
            .and_then(|id| self.scene_editor.tree.get(id).map(|n| n.name.clone()));
        if self.ui.selected_node_name != self.last_synced_node_name {
            self.sync_selected_node_fields_to_ui();
        }
        self.ui.profiler_avg_ms = self.profiler.summary().avg_frame_ms;
        self.ui.polygon_count = self.polygons.len();
        self.ui.path_count = self.paths.len();
        self.ui.timeline_clip = self.timeline.clip_name.clone();
        self.ui.timeline_playhead = self.timeline.playhead;
        self.ui.timeline_duration = self.timeline.duration;
        self.ui.timeline_key_count = self.timeline.keyframe_count();
        self.ui.timeline_playing = self.timeline.playing;
        self.ui.timeline_looping = self.timeline.looping;
        self.ui.timeline_curve_overlay = self.timeline.show_curve_overlay;
        self.ui.timeline_selected_key = self.timeline.selected_key;
        if let Some((ti, ki)) = self.timeline.selected_key {
            if let Some(tr) = self.timeline.tracks.get(ti) {
                if let Some(&(kt, kv)) = tr.keyframes.get(ki) {
                    self.ui.timeline_selected_easing = tr.easing_at(ki);
                    self.ui.timeline_key_t_text = format!("{kt:.2}");
                    self.ui.timeline_key_v_text = format!("{kv:.2}");
                }
            }
        }
        self.ui.timeline_tracks_summary = self
            .timeline
            .tracks
            .iter()
            .take(4)
            .map(|tr| format!("{}.{}({})", tr.target, tr.prop, tr.keyframes.len()))
            .collect();
        self.ui.timeline_tracks_ui = self
            .timeline
            .tracks
            .iter()
            .enumerate()
            .map(|(idx, tr)| TimelineTrackUiRow {
                track_idx: idx,
                label: format!("{}.{}", tr.target, tr.prop),
                muted: tr.muted,
                locked: tr.locked,
                keyframes: tr.keyframes.clone(),
            })
            .collect();
        self.ui.graph_domain = self.node_graph.domain;
        self.ui.graph_node_count = self.node_graph.nodes.len();
        self.ui.graph_edge_count = self.node_graph.edges.len();
        self.ui.graph_issue_count = self.node_graph.validate().len();
        self.ui.graph_node_ids = self.node_graph.nodes.keys().cloned().collect();
        self.ui.graph_selected_node = self.node_graph.selected_node.clone();
        if let Some(sid) = &self.node_graph.selected_node {
            if let Some(n) = self.node_graph.nodes.get(sid) {
                self.ui.graph_selected_title = n.title.clone();
                self.ui.graph_selected_params = n
                    .params
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
            }
        } else {
            self.ui.graph_selected_title.clear();
            self.ui.graph_selected_params.clear();
        }
        self.ui.graph_wgsl_preview = self.last_compiled_wgsl.clone().unwrap_or_default();
        self.ui.script_files = self.script_files.clone();
        self.ui.active_script_path = self.active_script_path.clone();
        self.ui.script_source_text = self.active_script_source.clone();
        self.ui.script_breakpoints = self.script_dap.breakpoints_sorted();
        self.ui.lsp_diagnostics = self
            .lsp_diags_cached
            .iter()
            .map(|d| format!("L{}:{} [{}] {}", d.line + 1, d.character + 1, d.code, d.message))
            .collect();
        if let Some(snap) = &self.dap_snapshot {
            self.ui.dap_stop_line = snap.line;
            self.ui.dap_terminated = snap.terminated;
            self.ui.dap_frames = snap
                .frames
                .iter()
                .map(|f| format!("#{} {} @ L{}", f.id, f.name, f.line))
                .collect();
            self.ui.dap_locals = snap.locals.clone();
            self.ui.dap_script3_vars = snap.script3_vars.clone();
        } else {
            self.ui.dap_stop_line = 0;
            self.ui.dap_terminated = false;
            self.ui.dap_frames.clear();
            self.ui.dap_locals.clear();
            self.ui.dap_script3_vars.clear();
        }
        let sel_name = self.ui.selected_node_name.as_deref();
        let mut exports_flat: Vec<(String, String, f32)> = Vec::new();
        if let Some(sn) = sel_name {
            if let Some(m) = self.live_debugger.script_exports.get(sn) {
                for (k, &v) in m {
                    exports_flat.push((sn.to_string(), k.clone(), v));
                }
            }
        }
        if exports_flat.is_empty() {
            for (node, m) in &self.live_debugger.script_exports {
                for (k, &v) in m {
                    exports_flat.push((node.clone(), k.clone(), v));
                }
            }
        }
        self.ui.inspector_exports = exports_flat;
        self.ui.debug_flags = DebugOverlayFlags {
            colliders: self.live_debugger.show_colliders,
            navmesh: self.live_debugger.show_navmesh,
            light_bounds: self.live_debugger.show_lights,
            gizmos: self.live_debugger.show_gizmos,
        };
        self.ui.live_draw_calls = self.live_debugger.draw_calls;
        self.ui.live_batch_savings = self.live_debugger.batch_savings_ratio;
        self.ui.live_active_chunks = self.live_debugger.active_chunks;
        self.ui.ui_node_ids = self.collect_ui_node_ids();
        self.ui.selected_ui_node = self.selected_ui_node.clone();
        self.ui.asset_summaries = self
            .assets
            .iter()
            .map(|a| format!("[{}] {}", a.kind, a.rel_path))
            .collect();
        self.ui.web_bundle_count = self.web_bundle_files.len();
        self.ui.script_diag_count = self.script_diagnostics.len();
        self.ui.script_error_count = self.script_diagnostics.iter().filter(|d| !d.ok).count();
        self.ui.script_diag_summary = self
            .script_diagnostics
            .iter()
            .map(|d| format!("{}: {}", d.path, if d.ok { "OK" } else { &d.message }))
            .collect();
        self.ui.reload_count = self.reload_count;
        self.ui.layer_visibility = self
            .map_editor
            .map
            .layers()
            .iter()
            .map(|l| (l.name.clone(), l.visible))
            .collect();
        self.ui.prefab_count = self.prefab_count;
        self.ui.foliage_instance_count = self.foliage_instances.len();
        self.ui.atmosphere_lut = self.atmosphere_lut.clone();
        self.ui.atmosphere_fog = self.atmosphere_fog;
        self.ui.audio_mixer_buses = self.audio_mixer_buses.clone();
        let (hb, hu, gb) = self.combat_box_counts();
        self.ui.combat_hitbox_count = hb;
        self.ui.combat_hurtbox_count = hu;
        self.ui.combat_guardbox_count = gb;
        self.ui.sprite_socket_names = self.sprite_editor.doc.sockets.keys().cloned().collect();
        self.ui.dialogue_graph_nodes = self.dialogue_graphs.values().map(|g| g.nodes.len()).sum();
        self.ui.dialogue_validation_issues = self.dialogue_validation_issues.len();
        self.ui.ai_dialogue_suggestions = self.ai_dialogue_suggestions;
        self.ui.quest_dag_count = self.quest_dags.len();
        self.ui.skill_timeline_count = self.skill_timelines.len();
        self.ui.pbr2d_generated_count = self.pbr2d_generated_files.len();
        self.ui.balance_curve_count = self.balance_curves.len();
        self.ui.balance_table_rows = self.balance_table_rows;
        self.ui.balance_schema_errors = self.balance_schema_errors.len();
        if let Some(cs) = &self.last_combat_sim {
            self.ui.combat_sim_win_rate = cs.win_rate;
            self.ui.combat_sim_avg_ttk = cs.avg_ttk_sec;
        }
        if let Some(es) = &self.last_economy_sim {
            self.ui.economy_sim_final_gold = es.final_gold;
            self.ui.economy_sim_alerts = es.alerts.len();
        }
        if let Some(t) = self.ts_editor.tileset.tile(self.ui.selected_tile_id) {
            self.ui.selected_solid = t.solid;
            self.ui.bump_locked = t.bump_locked;
        }
        let issues = self.collect_validation_issues();
        self.ui.doc_tabs = self.tab_manager.summary_rows();
        self.ui.multi_selected_names = self.scene_editor.selected_names();
        self.ui.snap_enabled = self.scene_editor.snap_grid > 1e-4
            || self.scene_editor.gizmo_snap_rot_deg > 1e-4
            || self.scene_editor.gizmo_snap_scale > 1e-4;
        self.ui.autotile_preview_count = self.autotile_preview_cells.len();
        self.ui.history_cursor = self.history_log.cursor();
        self.ui.history_rows = self.history_log.display_rows();
        self.ui.thumbnail_cache_hits = self.thumb_cache.cache_hits;
        self.ui.thumbnail_cache_misses = self.thumb_cache.cache_misses;
        self.ui.asset_thumb_rows = self
            .thumb_cache
            .entries
            .values()
            .map(|t| (t.rel_path.clone(), t.kind.clone(), t.width, t.height, t.cache_hit))
            .collect();
        self.ui.hot_reload_changed_count = self.last_hot_reload.total_changed;
        let rig_sample = self.rig_editor.current_sample();
        self.ui.rig_bones = self
            .rig_editor
            .active_skeleton()
            .map(|s| {
                s.bones
                    .iter()
                    .enumerate()
                    .map(|(i, b)| (i, b.name.clone()))
                    .collect()
            })
            .unwrap_or_default();
        self.ui.rig_focus_bone = self.rig_editor.focus_bone_idx;
        self.ui.rig_mesh_verts = self
            .rig_editor
            .active_mesh()
            .map_or(0, |m| m.vertices.len());
        self.ui.rig_ik_count = self.rig_editor.total_ik_constraints();
        self.ui.rig_ik_err = self.rig_editor.last_ik_err;
        self.ui.action_clip_id = self
            .rig_editor
            .active_clip()
            .map(|c| c.id.clone())
            .unwrap_or_else(|| "none".into());
        self.ui.action_scrub_frame = self.rig_editor.scrub_frame;
        self.ui.action_total_frames = self
            .rig_editor
            .active_clip()
            .map_or(12, |c| c.total_frames);
        self.ui.action_active_boxes = rig_sample.boxes.len();
        self.ui.action_root_motion_pos = rig_sample.root_motion_pos;
        self.ui.action_vfx_ids = rig_sample.active_vfx_ids;
        self.ui.validation_issues = issues.len();
        if self.ui.view_mode == StudioViewMode::Environment {
            // Keep environment save conflicts and tool feedback visible.
            return;
        }
        if !issues.is_empty() {
            self.ui.status_line = issues.join("; ");
        } else if self.ui.status_line == "Ready" {
            self.ui.status_line = "Valid".into();
        }
    }

    /// Loads `project.json` + referenced TileSetV2, TileMapV2, atlases, and Scene2D into the live workbench.
    pub fn open_project(&mut self) -> Result<(), String> {
        let proj_path = resolve_safe_relative(&self.work_dir, "project.json")?;
        let bytes = fs::read(&proj_path)
            .map_err(|e| format!("studio2d.open {}: {e}", proj_path.display()))?;
        let doc: Game2dProjectDoc =
            serde_json::from_slice(&bytes).map_err(|e| format!("studio2d.open format: {e}"))?;

        let map = TileMapV2::load(&self.work_dir, &doc.tilemap)?;
        let ts = map.tileset().clone();
        self.atlas_images.clear();
        for atlas in ts.atlases() {
            let _ = self.load_atlas_image(&atlas.id, &atlas.path);
        }
        for (aid, arel) in &doc.extra_atlases {
            let _ = self.load_atlas_image(aid, arel);
        }
        self.dialogue_graphs = doc.dialogue_graphs.clone();
        self.quest_dags = doc
            .quest_dags
            .iter()
            .map(|q| (q.id.clone(), q.clone()))
            .collect();
        self.skill_timelines = doc
            .skills
            .iter()
            .map(|s| (s.id.clone(), s.clone()))
            .collect();
        self.balance_curves = doc.balance_curves.clone();
        self.combat_sim_presets = doc.combat_sim_presets.clone();
        self.economy_sim_presets = doc.economy_sim_presets.clone();
        self.ui.item_defs = doc.items.clone();
        if self.ui.selected_item_id.is_none() {
            if let Some(first_id) = self.ui.item_defs.first().map(|d| d.id.clone()) {
                self.ui.load_item_into_editor(&first_id);
            }
        }
        self.recompute_dialogue_issues();
        self.rig_editor.load_from_project_doc(&doc);
        let proj = map.projection().clone();
        let mut me = TileMapEditor::new(proj, ts.clone())?;
        me.map = map;
        me.spawn = doc.player.spawn;
        me.props = doc.props.clone();
        me.warps = doc.warps.clone();
        self.ts_editor = TileSetEditor::new(ts);
        self.map_editor = me;
        self.camera = [
            doc.camera.left,
            doc.camera.top,
            doc.camera.width,
            doc.camera.height,
        ];
        self.player_atlas = doc.player.atlas.clone();
        self.player_rect = doc.player.rect;
        self.player_size = doc.player.size;

        self.solid_rects_debug.clear();
        for poly in self.map_editor.map.bake_physics_polygons() {
            if let (Some(min_x), Some(max_x), Some(min_y), Some(max_y)) = (
                poly.iter().map(|p| p[0]).reduce(f32::min),
                poly.iter().map(|p| p[0]).reduce(f32::max),
                poly.iter().map(|p| p[1]).reduce(f32::min),
                poly.iter().map(|p| p[1]).reduce(f32::max),
            ) {
                self.solid_rects_debug.push([min_x, min_y, max_x, max_y]);
            }
        }
        self.nav_polys_debug = self
            .map_editor
            .map
            .bake_nav_polygons()
            .into_iter()
            .map(|np| np.vertices)
            .collect();
        self.light_circles_debug = doc
            .lighting
            .as_ref()
            .map(|l| l.lights.iter().map(|pt| (pt.position, pt.radius)).collect())
            .unwrap_or_default();
        if let Some(t) = &doc.ui_tree {
            self.ui_tree = Some(t.clone());
            self.selected_ui_node = Some(t.root.id.clone());
        } else if let Some(rel) = &doc.ui_tree_file {
            let _ = self.load_ui_tree(rel);
        }
        self.scan_assets();

        let mut loaded_scene = false;
        if let Some(scene_rel) = &doc.scene2d {
            if let Ok(sp) = resolve_safe_relative(&self.work_dir, scene_rel) {
                if sp.is_file() {
                    self.scene_editor.load_scene_json(&sp)?;
                    loaded_scene = true;
                }
            }
        }
        if !loaded_scene {
            let mut se = SceneEditor2d::new()?;
            let player_id = se.add_node(
                "Player",
                None,
                doc.player.spawn,
                NodeKind2D::Sprite2D {
                    atlas: doc.player.atlas.clone(),
                    rect: doc.player.rect,
                    size: doc.player.size,
                    pivot: [0.5, 0.5],
                    flip_h: false,
                    flip_v: false,
                },
            )?;
            for npc in &doc.npcs {
                let _ = se.add_node(&npc.name, None, npc.pos, NodeKind2D::Node2D);
            }
            for prop in &doc.props {
                let _ = se.add_node(
                    &prop.id,
                    None,
                    prop.world_pos,
                    NodeKind2D::Sprite2D {
                        atlas: prop.atlas.clone(),
                        rect: prop.rect,
                        size: prop.size,
                        pivot: prop.pivot,
                        flip_h: false,
                        flip_v: false,
                    },
                );
            }
            if let Some(lighting) = &doc.lighting {
                for (i, l) in lighting.lights.iter().enumerate() {
                    let _ = se.add_node(
                        &format!("Light_{i}"),
                        None,
                        l.position,
                        NodeKind2D::Node2D,
                    );
                }
            }
            se.selected = Some(player_id);
            se.multi_selected = vec![player_id];
            self.scene_editor = se;
        }

        if let Some(first_tile) = self.ts_editor.tileset.tiles().first() {
            self.ui.selected_tile_id = first_tile.id;
        }
        self.tab_manager = DocumentTabManager::init_with_editor(
            "main",
            "Main Scene",
            doc.scene2d.clone(),
            &self.scene_editor,
        );
        self.history_log.clear();
        self.autotile_preview_cells.clear();
        self.hot_reload_watcher = Some(HotReloadWatcher::with_project_root(&self.work_dir));
        self.ui.project_title = doc.title.clone();
        self.environment_editor = None;
        self.ui.environment = Default::default();
        if self.ui.view_mode == StudioViewMode::Environment {
            self.ui.view_mode = StudioViewMode::Scene2d;
        }
        self.ui.status_line = format!("Loaded {}", doc.title);
        self.sync_ui();
        Ok(())
    }

    /// Applies a declarative [`StudioUiMsg`] from headless code to UI state + side effects.
    pub fn apply_ui_msg(&mut self, msg: StudioUiMsg) -> Result<(), String> {
        use agp::host::iced_surface::SurfaceUi;
        self.ui.update(msg.clone());
        self.apply_ui_msg_side_effects(msg)
    }

    /// Executes side effects for a [`StudioUiMsg`] already applied by [`IcedSurface::frame`].
    pub fn apply_ui_msg_side_effects(&mut self, msg: StudioUiMsg) -> Result<(), String> {
        match msg {
            StudioUiMsg::Environment(m) => return self.environment_msg(m),
            StudioUiMsg::SetViewMode(StudioViewMode::Environment) => {
                if let Err(e) = self.edit_environment(None, None, None, None, None) {
                    self.ui.view_mode = StudioViewMode::Scene2d;
                    return Err(e);
                }
            }
            StudioUiMsg::Save if self.ui.view_mode == StudioViewMode::Environment => {
                return self.environment_msg(EnvironmentMsg::Save);
            }
            StudioUiMsg::Undo => {
                if self.history_log.cursor() > 0 {
                    let target = self.history_log.cursor() - 1;
                    let _ = self.history_jump_to(target);
                } else {
                    self.scene_editor.undo();
                    self.map_editor.undo();
                    self.ts_editor.undo();
                }
                self.ui.status_line = "Undo".into();
            }
            StudioUiMsg::Redo => {
                if self.history_log.cursor() < self.history_log.total_len() {
                    let target = self.history_log.cursor() + 1;
                    let _ = self.history_jump_to(target);
                } else {
                    self.scene_editor.redo();
                    self.map_editor.redo();
                    self.ts_editor.redo();
                }
                self.ui.status_line = "Redo".into();
            }
            StudioUiMsg::DocTabNew => {
                let idx = self.tab_manager.tabs.len() + 1;
                let tid = format!("scene_{idx}");
                let ttitle = format!("Scene {idx}");
                self.tab_manager
                    .open_or_switch(&tid, &ttitle, None, None, &mut self.scene_editor)?;
                self.ui.status_line = format!("Opened tab {ttitle}");
            }
            StudioUiMsg::DocTabSwitch(id) => {
                self.tab_manager.switch_to(&id, &mut self.scene_editor)?;
                self.ui.status_line = format!("Switched tab {id}");
            }
            StudioUiMsg::DocTabClose(id) => {
                let closed = self.tab_manager.close_tab(&id, &mut self.scene_editor)?;
                self.ui.status_line = if closed {
                    format!("Closed tab {id}")
                } else {
                    "Cannot close last tab".into()
                };
            }
            StudioUiMsg::HistoryJumpTo(target_cursor) => {
                let reached = self.history_jump_to(target_cursor)?;
                self.ui.status_line = format!("History -> cursor {reached}");
            }
            StudioUiMsg::ToggleGizmoSnap => {
                if self.ui.snap_enabled {
                    self.scene_editor.set_snap_settings(0.5, 15.0, 0.25);
                    self.ui.status_line = "Gizmo Snap ON (0.5u / 15°)".into();
                } else {
                    self.scene_editor.set_snap_settings(0.0, 0.0, 0.0);
                    self.ui.status_line = "Gizmo Snap OFF".into();
                }
            }
            StudioUiMsg::ToggleAutoTilePreview => {
                if self.ui.autotile_preview_enabled {
                    if let Some(tset) = self.ts_editor.tileset.terrain_sets().first() {
                        let sid = tset.id;
                        if let Some(tdef) = tset.terrains.first() {
                            let tid = tdef.id;
                            let cx = self.ui.cursor_world[0].floor() as i32;
                            let cy = self.ui.cursor_world[1].floor() as i32;
                            if let Ok(cells) =
                                self.map_editor.preview_terrain_brush(0, cx, cy, sid, tid)
                            {
                                self.autotile_preview_cells = cells;
                            }
                        }
                    }
                } else {
                    self.autotile_preview_cells.clear();
                }
            }
            StudioUiMsg::AlignSelected(mode_str) => {
                if let Some(mode) = Self::parse_align_mode(&mode_str) {
                    let count = self.scene_editor.align_selected(mode)?;
                    let lbl = self
                        .scene_editor
                        .last_undo_label()
                        .unwrap_or("Align")
                        .to_string();
                    self.history_log.record(HistoryDomain::Scene, lbl);
                    self.tab_manager.mark_active_dirty();
                    self.ui.status_line = format!("Aligned {count} nodes ({mode_str})");
                }
            }
            StudioUiMsg::BuildThumbnails => {
                self.refresh_thumbnails();
                self.ui.status_line = format!(
                    "Thumbs: {} (hit {} / miss {})",
                    self.thumb_cache.entries.len(),
                    self.thumb_cache.cache_hits,
                    self.thumb_cache.cache_misses
                );
            }
            StudioUiMsg::HotReloadChanged => {
                let sum = self.hot_reload_changed()?;
                self.ui.status_line = format!("HotReload: {} changed", sum.total_changed);
            }
            StudioUiMsg::ZoomStep(dz) => {
                self.scene_editor.viewport_zoom =
                    (self.scene_editor.viewport_zoom + dz).clamp(0.25, 4.0);
            }
            StudioUiMsg::AddSceneNode => {
                let idx = self.scene_editor.tree.live_count();
                let pos = self.ui.cursor_world;
                let name = format!("Node_{idx}");
                self.scene_editor
                    .add_node(&name, None, pos, NodeKind2D::Node2D)?;
                self.ui.status_line = format!("Added {name}");
            }
            StudioUiMsg::ToggleLayout => {
                let next = match self.map_editor.map.projection().layout {
                    GridLayout::Square => GridProjection::isometric_diamond(1.0, 0.5),
                    _ => GridProjection::square(1.0),
                };
                self.map_editor.map.set_projection(next)?;
            }
            StudioUiMsg::RunAutoBump => {
                let tid = self.ui.selected_tile_id;
                if let Some((atlas_id, img)) = self.atlas_images.iter().next() {
                    let _ = atlas_id;
                    let cfg = AutoBumpConfig::top_down_default();
                    let _ = self.ts_editor.run_autobump(tid, img, &cfg);
                    self.map_editor.sync_tileset(self.ts_editor.tileset.clone());
                    self.ui.status_line = format!("AutoBump tile #{tid}");
                }
            }
            StudioUiMsg::Save => {
                let (ts_rel, map_rel, scene_rel) =
                    if let Ok(proj_path) = resolve_safe_relative(&self.work_dir, "project.json") {
                        if let Ok(bytes) = fs::read(&proj_path) {
                            if let Ok(doc) = serde_json::from_slice::<Game2dProjectDoc>(&bytes) {
                                let ts = self
                                    .map_editor
                                    .map
                                    .tileset()
                                    .atlases()
                                    .first()
                                    .map(|_| "tileset.json".to_string())
                                    .unwrap_or_else(|| "tileset.json".into());
                                (
                                    ts,
                                    doc.tilemap,
                                    doc.scene2d.unwrap_or_else(|| "scene2d.json".into()),
                                )
                            } else {
                                ("tileset.json".into(), "map.json".into(), "scene2d.json".into())
                            }
                        } else {
                            ("tileset.json".into(), "map.json".into(), "scene2d.json".into())
                        }
                    } else {
                        ("tileset.json".into(), "map.json".into(), "scene2d.json".into())
                    };
                let ts_path = resolve_safe_relative(&self.work_dir, &ts_rel)?;
                let map_path = resolve_safe_relative(&self.work_dir, &map_rel)?;
                let scene_path = resolve_safe_relative(&self.work_dir, &scene_rel)?;
                self.ts_editor.tileset.save(&ts_path)?;
                self.map_editor.map.save(&map_path, Some(&ts_rel))?;
                self.scene_editor.save_scene_json(&scene_path)?;
                self.ui.status_line = format!("Saved {map_rel} & {scene_rel}");
            }
            StudioUiMsg::ExportPck => {
                let out_dir = resolve_safe_relative(&self.work_dir, "out")?;
                fs::create_dir_all(&out_dir)
                    .map_err(|e| format!("studio2d.export_pck mkdir: {e}"))?;
                let pck_path = out_dir.join("game.pck");
                let man_path = out_dir.join("game.manifest.json");
                let manifest = PckPackager::pack_dir(
                    &self.work_dir,
                    &self.ui.project_title,
                    ExportPlatform::DesktopWin64,
                    "project.json",
                    &pck_path,
                    &man_path,
                )?;
                let verified = PckPackager::verify_pck(&pck_path, &man_path)?;
                self.ui.last_pck_path = Some(pck_path.to_string_lossy().into_owned());
                self.ui.status_line = format!(
                    "Exported {} ({} files)",
                    manifest.pck_sha256.get(..8).unwrap_or("pck"),
                    verified
                );
            }
            StudioUiMsg::PlayPreview => {
                let exe_name = if cfg!(windows) {
                    "age-2d-window.exe"
                } else {
                    "age-2d-window"
                };
                let bin = std::env::current_exe()
                    .ok()
                    .and_then(|p| p.parent().map(|d| d.join(exe_name)))
                    .filter(|p| p.is_file())
                    .unwrap_or_else(|| PathBuf::from(exe_name));
                match std::process::Command::new(&bin)
                    .arg("--project")
                    .arg(&self.work_dir)
                    .arg("--window")
                    .spawn()
                {
                    Ok(_) => {
                        self.ui.status_line = format!("Launched {}", exe_name);
                    }
                    Err(e) => {
                        self.ui.status_line = format!("Play failed ({}): {e}", bin.display());
                    }
                }
            }
            StudioUiMsg::SelectNode(name) => {
                if let Some(id) = self
                    .scene_editor
                    .tree
                    .iter_preorder()
                    .into_iter()
                    .find(|&nid| self.scene_editor.tree.get(nid).is_some_and(|n| n.name == name))
                {
                    self.scene_editor.selected = Some(id);
                    self.ui.status_line = format!("Selected {name}");
                }
            }
            StudioUiMsg::ToggleDebugFlag(flag) => {
                match flag.as_str() {
                    "colliders" => {
                        self.live_debugger.show_colliders = !self.live_debugger.show_colliders;
                    }
                    "navmesh" => {
                        self.live_debugger.show_navmesh = !self.live_debugger.show_navmesh;
                    }
                    "lights" => {
                        self.live_debugger.show_lights = !self.live_debugger.show_lights;
                    }
                    "gizmos" => {
                        self.live_debugger.show_gizmos = !self.live_debugger.show_gizmos;
                    }
                    _ => {}
                }
            }
            StudioUiMsg::AddTimelineKey => {
                let target = self
                    .ui
                    .selected_node_name
                    .clone()
                    .unwrap_or_else(|| "Root".into());
                let t = self.timeline.playhead;
                self.timeline.add_keyframe(&target, "x", t, t * 2.0);
                self.ui.status_line = format!("Key added {target}.x @ {t:.2}s");
            }
            StudioUiMsg::ScrubTimeline(t) => {
                self.timeline.scrub(t);
                self.timeline_applied_samples =
                    self.timeline.apply_to_scene_editor(&mut self.scene_editor);
                self.sync_selected_node_fields_to_ui();
            }
            StudioUiMsg::StepExport { node, key, delta } => {
                self.live_debugger.step_export(&node, &key, delta);
                self.ui.status_line = format!("{node}.{key} adjusted");
            }
            StudioUiMsg::AddPolygonVertex => {
                if let Some(poly) = self.polygons.last_mut() {
                    poly.add_vertex(self.ui.cursor_world);
                }
            }
            StudioUiMsg::SelectUiNode(id) => {
                self.selected_ui_node = Some(id.clone());
                self.ui.status_line = format!("UI node: {id}");
            }
            StudioUiMsg::AddUiChild => {
                let parent = self
                    .selected_ui_node
                    .clone()
                    .unwrap_or_else(|| "root".into());
                let idx = self.collect_ui_node_ids().len();
                let cid = format!("ui_label_{idx}");
                let _ = self.add_ui_child(&parent, &cid, "label", &format!("Label {idx}"));
            }
            StudioUiMsg::SaveUiTree => {
                let rel = self
                    .ui_tree_path
                    .clone()
                    .unwrap_or_else(|| "ui/hud.json".into());
                self.save_ui_tree(&rel)?;
            }
            StudioUiMsg::ScanAssets => {
                self.scan_assets();
                self.ui.status_line = format!("Scanned {} assets", self.assets.len());
            }
            StudioUiMsg::ExportWebBundle => {
                let files = self.export_web_bundle("out_web")?;
                self.ui.status_line = format!("Exported web bundle ({} files)", files.len());
            }
            StudioUiMsg::ValidateScripts => {
                self.validate_scripts();
            }
            StudioUiMsg::ReloadProject => {
                self.reload_project()?;
            }
            StudioUiMsg::ToggleLayerVisible(layer_idx) => {
                let cur = self
                    .map_editor
                    .map
                    .layers()
                    .get(layer_idx)
                    .map(|l| l.visible)
                    .unwrap_or(true);
                let _ = self.set_layer_visible(layer_idx, !cur);
            }
            StudioUiMsg::ScatterFoliage => {
                let added = scatter_foliage_grid([1.0, 1.0], [9.0, 5.0], 120, 42, 0.14);
                self.foliage_instances.extend(added);
                self.ui.status_line = format!("Scattered {} foliage instances", self.foliage_instances.len());
            }
            StudioUiMsg::CycleAtmosphereLut => {
                let next = match self.atmosphere_lut.as_str() {
                    "None" => ("WarmGolden", 0.12),
                    "WarmGolden" => ("MistyJade", 0.20),
                    "MistyJade" => ("TwilightCinema", 0.25),
                    "TwilightCinema" => ("VintagePixel", 0.08),
                    _ => ("None", 0.0),
                };
                self.atmosphere_lut = next.0.into();
                self.atmosphere_fog = next.1;
                self.ui.status_line = format!("Atmosphere: {} (fog {:.2})", next.0, next.1);
            }
            StudioUiMsg::AdjustAudioBus { bus, delta } => {
                let cur = self.audio_mixer_buses.get(&bus).copied().unwrap_or(1.0);
                let nv = (cur + delta).clamp(0.0, 1.5);
                self.audio_mixer_buses.insert(bus, nv);
                self.ui.status_line = format!("Audio bus updated to {nv:.2}");
            }
            StudioUiMsg::SaveFoliageJson => {
                let p = self.save_foliage_json(None)?;
                self.ui.status_line = format!("Saved foliage to {p}");
            }
            StudioUiMsg::AddHitbox => {
                let entry = self.combat_boxes.entry("slash_1".into()).or_default();
                let idx = entry.len() + 1;
                entry.push(CombatBox2d {
                    id: format!("hitbox_{idx}"),
                    kind: CombatBoxKind::Hitbox,
                    offset: [0.9, 0.0],
                    size: [1.4, 1.2],
                    start_frame: 1,
                    end_frame: 4,
                    damage: 24,
                    knockback: 0.45,
                    hitstop_sec: 0.06,
                    posture_damage: 18.0,
                });
                self.ui.status_line = format!("Added Hitbox hitbox_{idx}");
            }
            StudioUiMsg::AddHurtbox => {
                let entry = self.combat_boxes.entry("body".into()).or_default();
                let idx = entry.len() + 1;
                entry.push(CombatBox2d {
                    id: format!("hurtbox_{idx}"),
                    kind: CombatBoxKind::Hurtbox,
                    offset: [0.0, -0.35],
                    size: [0.85, 1.1],
                    start_frame: 0,
                    end_frame: 8,
                    damage: 0,
                    knockback: 0.0,
                    hitstop_sec: 0.0,
                    posture_damage: 0.0,
                });
                self.ui.status_line = format!("Added Hurtbox hurtbox_{idx}");
            }
            StudioUiMsg::AddSocket => {
                self.sprite_editor
                    .doc
                    .sockets
                    .insert("weapon_tip".into(), [0.75, -0.35]);
                self.ui.status_line = "Added weapon_tip socket".into();
            }
            StudioUiMsg::SaveCombatBoxesJson => {
                let p = self.save_combat_boxes_json(None)?;
                self.ui.status_line = format!("Saved combat boxes to {p}");
            }
            StudioUiMsg::AddDialogueNode => {
                let g = self
                    .dialogue_graphs
                    .entry("main_dialogue".into())
                    .or_insert_with(|| DialogueGraph2d {
                        id: "main_dialogue".into(),
                        entry_node: "node_1".into(),
                        nodes: BTreeMap::new(),
                    });
                let idx = g.nodes.len() + 1;
                let nid = format!("node_{idx}");
                g.nodes.insert(
                    nid.clone(),
                    DialogueGraphNode {
                        id: nid.clone(),
                        speaker: "Elder".into(),
                        portrait_atlas: None,
                        portrait_rect: None,
                        emotion: PortraitEmotion::Neutral,
                        text: format!("Dialogue line {idx}"),
                        voice_clip: None,
                        camera_focus: None,
                        camera_zoom: None,
                        choices: Vec::new(),
                        next_node: None,
                        pos_hint: [2.0 + (idx as f32) * 1.4, 2.5],
                    },
                );
                self.recompute_dialogue_issues();
                self.ui.status_line = format!("Added dialogue node {nid}");
            }
            StudioUiMsg::AiAssistDialogue => {
                if let Some(gid) = self.dialogue_graphs.keys().next().cloned() {
                    if let Some(nid) = self
                        .dialogue_graphs
                        .get(&gid)
                        .and_then(|g| g.nodes.keys().next().cloned())
                    {
                        self.apply_ai_assist_dialogue(&gid, &nid, "warm_elder");
                        self.ui.status_line = format!("AI assisted {gid}:{nid}");
                    }
                }
            }
            StudioUiMsg::AddQuestDag => {
                let idx = self.quest_dags.len() + 1;
                let qid = format!("quest_dag_{idx}");
                let mut stages = BTreeMap::new();
                stages.insert(
                    "s1".into(),
                    QuestStageDef {
                        id: "s1".into(),
                        title: format!("Stage {idx}"),
                        description: "Studio authored quest stage".into(),
                        objectives: Vec::new(),
                        next_stage: None,
                        branches: Vec::new(),
                        is_terminal: true,
                        reward_gold: 100,
                        reward_items: Vec::new(),
                        waypoint_zone: None,
                        waypoint_pos: Some([self.map_editor.spawn[0] + 1.5, self.map_editor.spawn[1]]),
                    },
                );
                self.quest_dags.insert(
                    qid.clone(),
                    QuestDagDef {
                        id: qid.clone(),
                        title: format!("Quest {idx}"),
                        entry_stage: "s1".into(),
                        stages,
                    },
                );
                self.ui.status_line = format!("Added Quest DAG {qid}");
            }
            StudioUiMsg::AddSkillTimeline => {
                let idx = self.skill_timelines.len() + 1;
                let sid = format!("skill_{idx}");
                self.skill_timelines.insert(
                    sid.clone(),
                    SkillTimelineDef {
                        id: sid.clone(),
                        name: format!("Skill {idx}"),
                        cooldown_sec: 1.5,
                        mana_cost: 20.0,
                        stamina_cost: 0.0,
                        duration_sec: 0.45,
                        events: Vec::new(),
                    },
                );
                self.ui.status_line = format!("Added Skill Timeline {sid}");
            }
            StudioUiMsg::GeneratePbr2dPack => {
                if let Some(aid) = self.atlas_images.keys().next().cloned() {
                    let files = self.generate_and_save_pbr2d_pack(&aid, 1.4, 0.72, None)?;
                    self.ui.status_line = format!("Generated {} PBR2D maps", files.len());
                }
            }
            StudioUiMsg::RunSim1k => {
                if let Some(cfg) = self.combat_sim_presets.values().next().cloned() {
                    let rep = run_combat_monte_carlo(&cfg);
                    self.ui.status_line = format!("Sim {}x win={:.0}%", rep.trials, rep.win_rate * 100.0);
                    self.last_combat_sim = Some(rep);
                }
            }
            StudioUiMsg::RunEcon30d => {
                if let Some(cfg) = self.economy_sim_presets.values().next().cloned() {
                    let rep = run_economy_sim(&cfg, &self.balance_curves);
                    self.ui.status_line = format!("Econ {}d final={:.0}g", rep.days, rep.final_gold);
                    self.last_economy_sim = Some(rep);
                }
            }
            StudioUiMsg::SyncCsvJson => {
                self.ui.status_line = "Use SyncBalanceCsvJson action for typed CSV<>JSON".into();
            }
            StudioUiMsg::SetViewMode(m) => {
                self.ui.view_mode = m;
                if m == StudioViewMode::NodeGraph && self.node_graph.nodes.is_empty() {
                    self.open_node_graph(self.node_graph.domain, None);
                } else if m == StudioViewMode::RigAction {
                    self.rig_editor.ensure_default_rig(self.map_editor.spawn);
                } else if m == StudioViewMode::ScriptIde {
                    self.scan_script_files();
                    if self.active_script_path.is_none() {
                        if let Some(first) = self.script_files.first().cloned() {
                            let _ = self.open_script_ide(&first);
                        }
                    }
                }
            }
            StudioUiMsg::SelectTab(StudioUiTab::NodeGraph) => {
                if self.node_graph.nodes.is_empty() {
                    self.open_node_graph(self.node_graph.domain, None);
                }
            }
            StudioUiMsg::SelectTab(StudioUiTab::ScriptIde) => {
                self.scan_script_files();
                if self.active_script_path.is_none() {
                    if let Some(first) = self.script_files.first().cloned() {
                        let _ = self.open_script_ide(&first);
                    }
                }
            }
            StudioUiMsg::ToggleNodeVisible(v) => {
                let _ = self
                    .scene_editor
                    .apply_inspector(InspectorPropPatch::Visible { value: v });
            }
            StudioUiMsg::CommitNodeTransform => {
                if let (Ok(x), Ok(y)) = (
                    self.ui.selected_node_pos_x_text.trim().parse::<f32>(),
                    self.ui.selected_node_pos_y_text.trim().parse::<f32>(),
                ) {
                    let _ = self
                        .scene_editor
                        .apply_inspector(InspectorPropPatch::Position { value: [x, y] });
                    self.ui.status_line = format!("Set node pos ({x:.2}, {y:.2})");
                }
            }
            StudioUiMsg::SetNodeColorChannel { channel, value } => {
                if channel < 4 {
                    self.ui.selected_node_color[channel] = value.clamp(0.0, 1.0);
                    self.ui.selected_node_color_hex = rgba_to_hex(self.ui.selected_node_color);
                    let _ = self.scene_editor.apply_inspector(InspectorPropPatch::Modulate {
                        value: self.ui.selected_node_color,
                    });
                }
            }
            StudioUiMsg::SetNodeColorHex(hex) => {
                if let Some(rgba) = parse_hex_rgba(&hex) {
                    self.ui.selected_node_color = rgba;
                    let _ = self
                        .scene_editor
                        .apply_inspector(InspectorPropPatch::Modulate { value: rgba });
                }
            }
            StudioUiMsg::SetViewportZoom(z) => {
                self.scene_editor.viewport_zoom = z.clamp(0.25, 4.0);
            }
            StudioUiMsg::SetExportSlider { node, key, value } => {
                self.live_debugger.set_export(&node, &key, value);
            }
            StudioUiMsg::SelectLut(lut) => {
                self.atmosphere_lut = lut;
            }
            StudioUiMsg::SetFogDensity(f) => {
                self.atmosphere_fog = f.clamp(0.0, 1.0);
            }
            StudioUiMsg::SetAudioBusSlider { bus, value } => {
                self.audio_mixer_buses.insert(bus, value.clamp(0.0, 1.5));
            }
            StudioUiMsg::SelectGraphDomain(d) => {
                self.open_node_graph(d, None);
            }
            StudioUiMsg::GraphAddNode => {
                let idx = self.node_graph.nodes.len() + 1;
                let nid = format!("node_{idx}");
                let (kind, title, inputs, outputs, params) = match self.node_graph.domain {
                    NodeGraphDomain::Dialogue => (
                        "dialogue_line",
                        format!("NPC Line {idx}"),
                        vec![GraphPort {
                            id: "in".into(),
                            label: "In".into(),
                            direction: PortDirection::Input,
                            data_type: PortDataType::Flow,
                        }],
                        vec![GraphPort {
                            id: "next".into(),
                            label: "Next".into(),
                            direction: PortDirection::Output,
                            data_type: PortDataType::Flow,
                        }],
                        BTreeMap::from([
                            ("speaker".into(), "Villager".into()),
                            ("text".into(), format!("Branch line {idx}")),
                        ]),
                    ),
                    NodeGraphDomain::QuestDag => (
                        "quest_stage",
                        format!("Stage {idx}"),
                        vec![GraphPort {
                            id: "in".into(),
                            label: "Prereq".into(),
                            direction: PortDirection::Input,
                            data_type: PortDataType::Flow,
                        }],
                        vec![GraphPort {
                            id: "next".into(),
                            label: "Next".into(),
                            direction: PortDirection::Output,
                            data_type: PortDataType::Flow,
                        }],
                        BTreeMap::from([("reward_gold".into(), "50".into())]),
                    ),
                    NodeGraphDomain::AnimStateMachine => (
                        "anim_state",
                        format!("State_{idx}"),
                        vec![GraphPort {
                            id: "enter".into(),
                            label: "Enter".into(),
                            direction: PortDirection::Input,
                            data_type: PortDataType::Flow,
                        }],
                        vec![GraphPort {
                            id: "exit".into(),
                            label: "Exit".into(),
                            direction: PortDirection::Output,
                            data_type: PortDataType::Flow,
                        }],
                        BTreeMap::from([("clip".into(), format!("clip_{idx}"))]),
                    ),
                    NodeGraphDomain::VisualShader => (
                        "FloatConst",
                        format!("Float_{idx}"),
                        Vec::new(),
                        vec![GraphPort {
                            id: "out".into(),
                            label: "out".into(),
                            direction: PortDirection::Output,
                            data_type: PortDataType::Float,
                        }],
                        BTreeMap::from([("value".into(), "1.0".into())]),
                    ),
                };
                self.node_graph.add_node(GraphNode2d {
                    id: nid.clone(),
                    kind: kind.into(),
                    title,
                    pos: [1.5 + (idx % 4) as f32 * 2.8, 1.2 + (idx / 4) as f32 * 1.9],
                    size: [2.4, 1.35],
                    color: [0.0; 4],
                    inputs,
                    outputs,
                    params,
                });
                self.ui.status_line = format!("Added graph node {nid}");
            }
            StudioUiMsg::GraphAutoLayout => {
                self.node_graph.auto_layout();
                self.ui.status_line = "Node graph auto-laid out".into();
            }
            StudioUiMsg::GraphCompileOrSync => {
                match self.node_graph.domain {
                    NodeGraphDomain::Dialogue => {
                        let g = self
                            .dialogue_graphs
                            .entry(self.node_graph.id.clone())
                            .or_default();
                        g.id = self.node_graph.id.clone();
                        self.node_graph.apply_to_dialogue_graph(g);
                        self.recompute_dialogue_issues();
                        self.ui.status_line = "Synced DialogueGraph".into();
                    }
                    NodeGraphDomain::QuestDag => {
                        let q = self
                            .quest_dags
                            .entry(self.node_graph.id.clone())
                            .or_default();
                        q.id = self.node_graph.id.clone();
                        self.node_graph.apply_to_quest_dag(q);
                        self.ui.status_line = "Synced QuestDag".into();
                    }
                    NodeGraphDomain::AnimStateMachine => {
                        if let Ok(js) = self.node_graph.to_anim_state_machine_json() {
                            self.anim_state_machine_json = Some(js);
                            self.ui.status_line = "Exported AnimStateMachine JSON".into();
                        }
                    }
                    NodeGraphDomain::VisualShader => match self.node_graph.compile_visual_shader_wgsl() {
                        Ok(wgsl) => {
                            self.last_compiled_wgsl = Some(wgsl);
                            self.ui.status_line = "Compiled VisualShader WGSL".into();
                        }
                        Err(errs) => {
                            self.ui.status_line = errs.join("; ");
                        }
                    },
                }
            }
            StudioUiMsg::SelectGraphNode(id) => {
                self.node_graph.selected_node = Some(id);
            }
            StudioUiMsg::SetGraphNodeTitle(t) => {
                if let Some(id) = self.node_graph.selected_node.clone() {
                    let _ = self.node_graph.set_param(&id, "title", &t);
                }
            }
            StudioUiMsg::SetGraphParamValue { key, value } => {
                if let Some(id) = self.node_graph.selected_node.clone() {
                    let _ = self.node_graph.set_param(&id, &key, &value);
                }
            }
            StudioUiMsg::GraphDeleteSelected => {
                if let Some(id) = self.node_graph.selected_node.clone() {
                    self.node_graph.remove_node(&id);
                }
            }
            StudioUiMsg::ToggleTimelinePlay => {
                self.timeline.playing = !self.timeline.playing;
            }
            StudioUiMsg::ToggleTimelineLoop(v) => {
                self.timeline.looping = v;
            }
            StudioUiMsg::ToggleTimelineCurveOverlay => {
                self.timeline.show_curve_overlay = !self.timeline.show_curve_overlay;
            }
            StudioUiMsg::SelectTimelineKey(ti, ki) => {
                self.timeline.selected_key = Some((ti, ki));
                let info = self.timeline.tracks.get(ti).and_then(|tr| {
                    tr.keyframes
                        .get(ki)
                        .map(|&(kt, kv)| (kt, kv, tr.easing_at(ki)))
                });
                if let Some((kt, kv, easing)) = info {
                    self.timeline.scrub(kt);
                    self.timeline_applied_samples =
                        self.timeline.apply_to_scene_editor(&mut self.scene_editor);
                    self.ui.timeline_selected_easing = easing;
                    self.ui.timeline_key_t_text = format!("{kt:.2}");
                    self.ui.timeline_key_v_text = format!("{kv:.2}");
                }
            }
            StudioUiMsg::SetTimelineEasing(easing) => {
                if let Some((ti, ki)) = self.timeline.selected_key {
                    let _ = self.timeline.set_keyframe_easing(ti, ki, easing);
                }
            }
            StudioUiMsg::CommitTimelineKeyEdit => {
                if let (Some((ti, ki)), Ok(nt), Ok(nv)) = (
                    self.timeline.selected_key,
                    self.ui.timeline_key_t_text.trim().parse::<f32>(),
                    self.ui.timeline_key_v_text.trim().parse::<f32>(),
                ) {
                    let _ = self.timeline.move_keyframe(ti, ki, nt, nv);
                }
            }
            StudioUiMsg::DeleteSelectedKey => {
                if let Some((ti, ki)) = self.timeline.selected_key {
                    if let Some(tr) = self.timeline.tracks.get(ti) {
                        if let Some(&(kt, _)) = tr.keyframes.get(ki) {
                            let target = tr.target.clone();
                            let prop = tr.prop.clone();
                            self.timeline.remove_keyframe(&target, &prop, kt);
                        }
                    }
                }
            }
            StudioUiMsg::ToggleTrackMute(ti) => {
                self.timeline.toggle_track_mute(ti);
            }
            StudioUiMsg::SaveTimelineAnim => {
                let path = resolve_safe_relative(&self.work_dir, "out/timeline.anim.json")?;
                self.timeline.save_anim_json(&path)?;
                self.ui.status_line = "Saved out/timeline.anim.json".into();
            }
            StudioUiMsg::SelectScriptFile(sp) => {
                let _ = self.open_script_ide(&sp);
                self.ui.status_line = format!("Opened {sp}");
            }
            StudioUiMsg::SetScriptSourceText(src) => {
                self.active_script_source = src;
            }
            StudioUiMsg::ToggleScriptBreakpoint(ln) => {
                if !self.script_dap.breakpoints.remove(&ln) {
                    self.script_dap.breakpoints.insert(ln);
                }
            }
            StudioUiMsg::ScriptLspCheck => {
                let uri = self
                    .active_script_path
                    .clone()
                    .unwrap_or_else(|| "script.at".into());
                self.lsp_diags_cached = self
                    .script_lsp
                    .check_source(&uri, &self.active_script_source);
                self.ui.status_line = format!("LSP checked {} diag(s)", self.lsp_diags_cached.len());
            }
            StudioUiMsg::ScriptDapLaunch => {
                let sp = self
                    .active_script_path
                    .clone()
                    .unwrap_or_else(|| "script.at".into());
                if !self.active_script_source.is_empty() {
                    let _ = self.script_dap.launch_source(
                        &sp,
                        &self.active_script_source,
                        "on_update",
                        self.script_dap.breakpoints.is_empty(),
                    );
                    let snap = if self.script_dap.breakpoints.is_empty() {
                        self.script_dap.snapshot()
                    } else {
                        self.script_dap.continue_run()
                    };
                    self.dap_snapshot = Some(snap);
                }
            }
            StudioUiMsg::ScriptDapStep => {
                let snap = self.script_dap.step_next_line();
                self.dap_snapshot = Some(snap);
            }
            StudioUiMsg::ScriptDapContinue => {
                let snap = self.script_dap.continue_run();
                self.dap_snapshot = Some(snap);
            }
            StudioUiMsg::ScriptDapReset => {
                self.dap_snapshot = None;
                self.script_dap.terminated = false;
                self.ui.status_line = "DAP reset".into();
            }
            StudioUiMsg::RigSelectBone(bi) => {
                self.rig_editor.focus_bone_idx = bi;
                self.ui.status_line = format!("Focus bone #{bi}");
            }
            StudioUiMsg::RigBuildAutoMesh => {
                self.rig_editor.ensure_default_rig(self.map_editor.spawn);
                if let Some(sid) = self.rig_editor.active_skeleton_id.clone() {
                    let sp = self
                        .rig_editor
                        .active_skeleton()
                        .map_or(self.map_editor.spawn, |s| s.root_pos);
                    let _ = self.rig_editor.build_auto_mesh(
                        "auto_skin4",
                        &sid,
                        [sp[0], sp[1] - 0.5],
                        [2.0, 1.0],
                        4,
                        2,
                        2.0,
                    );
                }
            }
            StudioUiMsg::RigAddDemoIk => {
                self.rig_editor.ensure_default_rig(self.map_editor.spawn);
                self.rig_editor.quick_add_demo_ik();
            }
            StudioUiMsg::ActionScrubFrame(fr) => {
                self.rig_editor.scrub_frame(None, fr);
            }
            StudioUiMsg::ActionSaveClip => {
                if let Ok(()) = self
                    .rig_editor
                    .save_clip_json(&self.work_dir, "actions/studio_clip.action.json")
                {
                    self.ui.status_line = "Saved actions/studio_clip.action.json".into();
                }
            }
            StudioUiMsg::ExportExe => {
                let tpl = PckPackager::find_runtime_template_exe()?;
                let safe_stem: String = self
                    .ui
                    .project_title
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                    .collect();
                let exe_name = if safe_stem.is_empty() {
                    "Game.exe".to_string()
                } else {
                    format!("{safe_stem}.exe")
                };
                let out_exe = self.work_dir.join(&exe_name);
                let man = PckPackager::export_standalone_exe(
                    &self.work_dir,
                    &self.ui.project_title,
                    &tpl,
                    &out_exe,
                )?;
                self.ui.status_line = format!(
                    "Exported {} ({} files)",
                    exe_name,
                    man.entries.len()
                );
            }
            StudioUiMsg::SelectItemDef(id) => {
                self.ui.load_item_into_editor(&id);
            }
            StudioUiMsg::SetItemFilter(f) => {
                self.ui.item_filter_category = f;
            }
            StudioUiMsg::NewItemDef => {
                let idx = self.ui.item_defs.len() + 1;
                let id = format!("item_{idx}");
                let def = ItemDef {
                    id: id.clone(),
                    name: format!("New Item {idx}"),
                    max_stack: 99,
                    sell_price: 25,
                    edible: true,
                    tool_kind: None,
                    category: agp::gameplay2d::ItemCategory::Fruit,
                    description: "Freshly created consumable.".into(),
                    buy_price: 0,
                    consumable: Some(agp::gameplay2d::ConsumableEffect2d::default()),
                };
                self.ui.item_defs.push(def);
                self.ui.load_item_into_editor(&id);
                self.ui.status_line = format!("Created item {id}");
            }
            StudioUiMsg::DeleteSelectedItem => {
                if let Some(id) = self.ui.selected_item_id.take() {
                    self.ui.item_defs.retain(|d| d.id != id);
                    if let Some(first) = self.ui.item_defs.first().map(|d| d.id.clone()) {
                        self.ui.load_item_into_editor(&first);
                    }
                    self.ui.status_line = format!("Deleted item {id}");
                }
            }
            StudioUiMsg::SetItemName(s) => self.ui.item_name_text = s,
            StudioUiMsg::SetItemDesc(s) => self.ui.item_desc_text = s,
            StudioUiMsg::SetItemSellPrice(s) => self.ui.item_sell_price_text = s,
            StudioUiMsg::SetItemMaxStack(s) => self.ui.item_max_stack_text = s,
            StudioUiMsg::ToggleItemEdible(v) => self.ui.item_edible = v,
            StudioUiMsg::SetItemStaminaRestore(v) => self.ui.item_stamina_restore = v,
            StudioUiMsg::SetItemHpRestore(v) => self.ui.item_hp_restore = v,
            StudioUiMsg::ToggleItemQualityScales(v) => self.ui.item_quality_scales = v,
            StudioUiMsg::SetItemBuffKind(s) => self.ui.item_buff_kind = s,
            StudioUiMsg::SetItemBuffMag(v) => self.ui.item_buff_mag = v,
            StudioUiMsg::SetItemBuffDur(v) => self.ui.item_buff_dur = v,
            StudioUiMsg::SelectItemPreviewTheme(t) => self.ui.item_theme_preset = t,
            StudioUiMsg::SetItemCategory(c) => {
                if let Some(id) = self.ui.selected_item_id.as_deref() {
                    if let Some(def) = self.ui.item_defs.iter_mut().find(|d| d.id == id) {
                        def.category = agp::gameplay2d::ItemCategory::from_key(&c);
                    }
                }
            }
            StudioUiMsg::SaveItemDefs => {
                if let Some(edited) = self.ui.build_edited_item_def() {
                    if let Some(slot) = self.ui.item_defs.iter_mut().find(|d| d.id == edited.id) {
                        *slot = edited;
                    } else {
                        self.ui.item_defs.push(edited);
                    }
                }
                self.persist_items_to_project_json()?;
                self.ui.status_line = format!("Saved {} items to project.json", self.ui.item_defs.len());
            }
            _ => {}
        }
        self.sync_ui();
        Ok(())
    }

    pub fn save_foliage_json(&self, rel_path: Option<&str>) -> Result<String, String> {
        let rel = rel_path.unwrap_or("foliage.json");
        let target = resolve_safe_relative(&self.work_dir, rel)?;
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("foliage mkdir: {e}"))?;
        }
        let bytes = serde_json::to_vec_pretty(&self.foliage_instances)
            .map_err(|e| format!("foliage json: {e}"))?;
        fs::write(&target, bytes).map_err(|e| format!("foliage write: {e}"))?;

        let proj_path = self.work_dir.join("project.json");
        if proj_path.is_file() {
            if let Ok(raw) = fs::read_to_string(&proj_path) {
                if let Ok(mut doc_val) = serde_json::from_str::<serde_json::Value>(&raw) {
                    if let Some(obj) = doc_val.as_object_mut() {
                        if let Ok(inst_val) = serde_json::to_value(&self.foliage_instances) {
                            obj.insert("multimesh_instances".into(), inst_val);
                        }
                        if self.atmosphere_lut != "None" || self.atmosphere_fog > 0.001 {
                            let lut_snake = match self.atmosphere_lut.to_ascii_lowercase().as_str() {
                                "warm_golden" | "warmgolden" | "warm" => "warm_golden",
                                "misty_jade" | "mistyjade" | "misty" => "misty_jade",
                                "twilight_cinema" | "twilightcinema" | "twilight" => "twilight_cinema",
                                "vintage_pixel" | "vintagepixel" | "vintage" => "vintage_pixel",
                                _ => "none",
                            };
                            let pfx = obj
                                .entry("postfx")
                                .or_insert_with(|| serde_json::json!({"enabled": true}));
                            if let Some(po) = pfx.as_object_mut() {
                                po.insert("enabled".into(), serde_json::Value::Bool(true));
                                po.insert("lut_preset".into(), serde_json::Value::String(lut_snake.into()));
                                po.insert(
                                    "fog_density".into(),
                                    serde_json::json!(self.atmosphere_fog.clamp(0.0, 1.0)),
                                );
                            }
                        }
                        if let Ok(updated) = serde_json::to_vec_pretty(&doc_val) {
                            let _ = fs::write(&proj_path, updated);
                        }
                    }
                }
            }
        }
        Ok(rel.to_string())
    }

    pub fn combat_box_counts(&self) -> (usize, usize, usize) {
        let mut hb = 0usize;
        let mut hu = 0usize;
        let mut gb = 0usize;
        for boxes in self.combat_boxes.values() {
            for b in boxes {
                match b.kind {
                    CombatBoxKind::Hitbox => hb += 1,
                    CombatBoxKind::Hurtbox => hu += 1,
                    CombatBoxKind::Guardbox => gb += 1,
                }
            }
        }
        (hb, hu, gb)
    }

    pub fn save_combat_boxes_json(&self, rel_path: Option<&str>) -> Result<String, String> {
        let rel = rel_path.unwrap_or("combat_boxes.json");
        let target = resolve_safe_relative(&self.work_dir, rel)?;
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("combat_boxes mkdir: {e}"))?;
        }
        let bytes = serde_json::to_vec_pretty(&self.combat_boxes)
            .map_err(|e| format!("combat_boxes json: {e}"))?;
        fs::write(&target, bytes).map_err(|e| format!("combat_boxes write: {e}"))?;

        let proj_path = self.work_dir.join("project.json");
        if proj_path.is_file() {
            if let Ok(raw) = fs::read_to_string(&proj_path) {
                if let Ok(mut doc_val) = serde_json::from_str::<serde_json::Value>(&raw) {
                    if let Some(obj) = doc_val.as_object_mut() {
                        let moves = obj
                            .entry("combat_moves")
                            .or_insert_with(|| serde_json::json!({}));
                        if let Some(mo) = moves.as_object_mut() {
                            for (mid, boxes) in &self.combat_boxes {
                                let mv = mo
                                    .entry(mid.clone())
                                    .or_insert_with(|| serde_json::json!({"id": mid}));
                                if let Some(mvo) = mv.as_object_mut() {
                                    if let Ok(bval) = serde_json::to_value(boxes) {
                                        mvo.insert("hitboxes".into(), bval);
                                    }
                                }
                            }
                        }
                        if let Ok(updated) = serde_json::to_vec_pretty(&doc_val) {
                            let _ = fs::write(&proj_path, updated);
                        }
                    }
                }
            }
        }
        Ok(rel.to_string())
    }

    pub(super) fn recompute_dialogue_issues(&mut self) {
        self.dialogue_validation_issues.clear();
        for g in self.dialogue_graphs.values() {
            self.dialogue_validation_issues.extend(g.validate());
        }
    }

    pub(super) fn apply_ai_assist_dialogue(&mut self, graph_id: &str, node_id: &str, persona: &str) {
        if let Some(g) = self.dialogue_graphs.get_mut(graph_id) {
            if let Some(n) = g.nodes.get_mut(node_id) {
                n.text = AiDialogueAssistant::expand_persona(&n.speaker, persona, n.emotion, &n.text);
                self.ai_dialogue_suggestions += 1;
            }
        }
        self.recompute_dialogue_issues();
    }

    fn write_rpg_asset_and_project<T: Serialize>(
        &self,
        rel_path: &str,
        asset_value: &T,
        project_key: &str,
        project_value: &T,
    ) -> Result<String, String> {
        let target = resolve_safe_relative(&self.work_dir, rel_path)?;
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{project_key} mkdir: {e}"))?;
        }
        let bytes =
            serde_json::to_vec_pretty(asset_value).map_err(|e| format!("{project_key} json: {e}"))?;
        fs::write(&target, bytes).map_err(|e| format!("{project_key} write: {e}"))?;

        let proj_path = self.work_dir.join("project.json");
        if proj_path.is_file() {
            if let Ok(raw) = fs::read_to_string(&proj_path) {
                if let Ok(mut doc_val) = serde_json::from_str::<serde_json::Value>(&raw) {
                    if let Some(obj) = doc_val.as_object_mut() {
                        if let Ok(pval) = serde_json::to_value(project_value) {
                            obj.insert(project_key.into(), pval);
                        }
                        if let Ok(updated) = serde_json::to_vec_pretty(&doc_val) {
                            let _ = fs::write(&proj_path, updated);
                        }
                    }
                }
            }
        }
        Ok(rel_path.to_string())
    }

    pub fn save_dialogue_graphs_json(&self, rel_path: Option<&str>) -> Result<String, String> {
        let rel = rel_path.unwrap_or("dialogue_graphs.json");
        self.write_rpg_asset_and_project(
            rel,
            &self.dialogue_graphs,
            "dialogue_graphs",
            &self.dialogue_graphs,
        )
    }

    pub fn save_quest_dags_json(&self, rel_path: Option<&str>) -> Result<String, String> {
        let rel = rel_path.unwrap_or("quest_dags.json");
        let list: Vec<QuestDagDef> = self.quest_dags.values().cloned().collect();
        self.write_rpg_asset_and_project(rel, &list, "quest_dags", &list)
    }

    pub fn save_skills_json(&self, rel_path: Option<&str>) -> Result<String, String> {
        let rel = rel_path.unwrap_or("skills.json");
        let list: Vec<SkillTimelineDef> = self.skill_timelines.values().cloned().collect();
        self.write_rpg_asset_and_project(rel, &list, "skills", &list)
    }

    pub fn generate_and_save_pbr2d_pack(
        &mut self,
        atlas_id: &str,
        bump_strength: f32,
        emissive_threshold: f32,
        out_prefix: Option<&str>,
    ) -> Result<Vec<String>, String> {
        let img = self
            .atlas_images
            .get(atlas_id)
            .ok_or_else(|| format!("generate_pbr2d_pack unknown atlas '{atlas_id}'"))?
            .clone();
        let pack = generate_pbr2d_pack(&img, bump_strength, emissive_threshold);
        let prefix = out_prefix.unwrap_or(atlas_id);
        let entries = [
            (format!("{prefix}_normal.png"), &pack.normal),
            (format!("{prefix}_height.png"), &pack.height),
            (format!("{prefix}_roughness.png"), &pack.roughness),
            (format!("{prefix}_emissive.png"), &pack.emissive),
        ];
        let mut created = Vec::with_capacity(4);
        for (rel, tex) in entries {
            let target = resolve_safe_relative(&self.work_dir, &rel)?;
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("pbr2d mkdir: {e}"))?;
            }
            let png = encode_png_rgba(tex.width, tex.height, &tex.rgba)?;
            fs::write(&target, png).map_err(|e| format!("pbr2d write {}: {e}", target.display()))?;
            if !self.pbr2d_generated_files.contains(&rel) {
                self.pbr2d_generated_files.push(rel.clone());
            }
            created.push(rel);
        }
        Ok(created)
    }

    pub fn scan_assets(&mut self) {
        self.assets.clear();
        let mut stack = vec![self.work_dir.clone()];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let p = entry.path();
                let name = p
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("");
                if name.starts_with('.') || matches!(name, "target" | "out" | "out_web") {
                    continue;
                }
                if p.is_dir() {
                    stack.push(p);
                    continue;
                }
                let Ok(rel) = p.strip_prefix(&self.work_dir) else {
                    continue;
                };
                let rel_s = rel.to_string_lossy().replace('\\', "/");
                let ext = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let kind = match ext.as_str() {
                    "png" | "jpg" | "jpeg" => "texture",
                    "at" => "script",
                    "wav" | "ogg" => "audio",
                    "json" => "data",
                    "pck" => "bundle",
                    _ => "other",
                };
                let bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
                self.assets.push(StudioAssetEntry {
                    rel_path: rel_s,
                    kind: kind.to_string(),
                    bytes,
                });
            }
        }
        self.assets.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    }

    pub fn validate_scripts(&mut self) {
        self.scan_assets();
        self.script_diagnostics.clear();
        let src = DirAssetSource::new(&self.work_dir);
        let mut checked_paths: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();

        if let Ok(proj_path) = resolve_safe_relative(&self.work_dir, "project.json") {
            if let Ok(bytes) = fs::read(&proj_path) {
                if let Ok(doc) = serde_json::from_slice::<Game2dProjectDoc>(&bytes) {
                    if let Some(cfg) = doc.auto_scripts {
                        let fallback = cfg.modules.first().map(|m| m.path.clone());
                        for m in &cfg.modules {
                            if !checked_paths.insert(m.path.clone()) {
                                continue;
                            }
                            let sub = AutoScript2dConfig {
                                modules: vec![AutoScriptModuleDoc {
                                    id: m.id.clone(),
                                    path: m.path.clone(),
                                }],
                                entry_module: cfg.entry_module.clone(),
                                extra_entries: Vec::new(),
                                initial_state: BTreeMap::new(),
                                interact_replace_tile: None,
                                node_scripts: Vec::new(),
                            };
                            match AutoScript2dHost::compile_from_source(&src, &sub) {
                                Ok(_) => self.script_diagnostics.push(StudioScriptDiag {
                                    path: m.path.clone(),
                                    ok: true,
                                    message: "OK".into(),
                                }),
                                Err(e) => self.script_diagnostics.push(StudioScriptDiag {
                                    path: m.path.clone(),
                                    ok: false,
                                    message: e,
                                }),
                            }
                        }
                        for ns in &cfg.node_scripts {
                            let Some(spath) = ns.script.as_ref().or(fallback.as_ref()).cloned()
                            else {
                                continue;
                            };
                            if !checked_paths.insert(spath.clone()) {
                                continue;
                            }
                            let mut sub_ns = ns.clone();
                            sub_ns.script = Some(spath.clone());
                            let sub = AutoScript2dConfig {
                                modules: Vec::new(),
                                entry_module: cfg.entry_module.clone(),
                                extra_entries: Vec::new(),
                                initial_state: BTreeMap::new(),
                                interact_replace_tile: None,
                                node_scripts: vec![sub_ns],
                            };
                            match AutoScript2dHost::compile_from_source(&src, &sub) {
                                Ok(_) => self.script_diagnostics.push(StudioScriptDiag {
                                    path: spath,
                                    ok: true,
                                    message: "OK".into(),
                                }),
                                Err(e) => self.script_diagnostics.push(StudioScriptDiag {
                                    path: spath,
                                    ok: false,
                                    message: e,
                                }),
                            }
                        }
                    }
                }
            }
        }

        for asset in &self.assets {
            if asset.kind != "script" || !checked_paths.insert(asset.rel_path.clone()) {
                continue;
            }
            let sub = AutoScript2dConfig {
                modules: vec![AutoScriptModuleDoc {
                    id: "check".into(),
                    path: asset.rel_path.clone(),
                }],
                entry_module: "check::main".into(),
                extra_entries: Vec::new(),
                initial_state: BTreeMap::new(),
                interact_replace_tile: None,
                node_scripts: Vec::new(),
            };
            match AutoScript2dHost::compile_from_source(&src, &sub) {
                Ok(_) => self.script_diagnostics.push(StudioScriptDiag {
                    path: asset.rel_path.clone(),
                    ok: true,
                    message: "OK".into(),
                }),
                Err(e) => self.script_diagnostics.push(StudioScriptDiag {
                    path: asset.rel_path.clone(),
                    ok: false,
                    message: e,
                }),
            }
        }

        let err_count = self.script_diagnostics.iter().filter(|d| !d.ok).count();
        if err_count == 0 {
            self.ui.status_line = format!("Scripts OK ({})", self.script_diagnostics.len());
        } else {
            let first = self
                .script_diagnostics
                .iter()
                .find(|d| !d.ok)
                .map(|d| format!("{}: {}", d.path, d.message))
                .unwrap_or_default();
            self.ui.status_line = format!("Script errors ({err_count}): {first}");
        }
    }

    pub fn reload_project(&mut self) -> Result<(), String> {
        self.open_project()?;
        self.validate_scripts();
        self.reload_count += 1;
        let err_count = self.script_diagnostics.iter().filter(|d| !d.ok).count();
        if err_count == 0 {
            self.ui.status_line = format!("Reloaded #{} (Scripts OK)", self.reload_count);
        }
        self.sync_ui();
        Ok(())
    }

    fn parse_align_mode(s: &str) -> Option<AlignMode2d> {
        match s.trim().to_ascii_lowercase().as_str() {
            "left" => Some(AlignMode2d::Left),
            "right" => Some(AlignMode2d::Right),
            "top" => Some(AlignMode2d::Top),
            "bottom" => Some(AlignMode2d::Bottom),
            "center_x" => Some(AlignMode2d::CenterX),
            "center_y" => Some(AlignMode2d::CenterY),
            "distribute_x" => Some(AlignMode2d::DistributeX),
            "distribute_y" => Some(AlignMode2d::DistributeY),
            _ => None,
        }
    }

    pub fn history_jump_to(&mut self, target_cursor: usize) -> Result<usize, String> {
        let clamped = target_cursor.min(self.history_log.total_len());
        while self.history_log.cursor() > clamped {
            let Some(rec) = self.history_log.pop_undo() else {
                break;
            };
            match rec.domain {
                HistoryDomain::Scene | HistoryDomain::Inspector => {
                    let _ = self.scene_editor.undo();
                }
                HistoryDomain::TileMap => {
                    let _ = self.map_editor.undo();
                }
            }
        }
        while self.history_log.cursor() < clamped {
            let Some(rec) = self.history_log.pop_redo() else {
                break;
            };
            match rec.domain {
                HistoryDomain::Scene | HistoryDomain::Inspector => {
                    let _ = self.scene_editor.redo();
                }
                HistoryDomain::TileMap => {
                    let _ = self.map_editor.redo();
                }
            }
        }
        self.sync_ui();
        Ok(self.history_log.cursor())
    }

    pub fn refresh_thumbnails(&mut self) {
        self.scan_assets();
        self.thumb_cache.refresh_from_dir(&self.work_dir, &self.assets);
        self.sync_ui();
    }

    fn rel_to_work_dir(&self, path: &Path) -> String {
        path.strip_prefix(&self.work_dir)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/")
    }

    pub fn hot_reload_changed(&mut self) -> Result<HotReloadSummary, String> {
        if self.hot_reload_watcher.is_none() {
            self.hot_reload_watcher = Some(HotReloadWatcher::with_project_root(&self.work_dir));
        }
        let delta = self
            .hot_reload_watcher
            .as_mut()
            .expect("initialized")
            .poll()?;

        let changed_scripts: Vec<String> = delta
            .changed_scripts
            .iter()
            .map(|p| self.rel_to_work_dir(p))
            .collect();
        let changed_textures: Vec<String> = delta
            .changed_textures
            .iter()
            .map(|p| self.rel_to_work_dir(p))
            .collect();
        let changed_json: Vec<String> = delta
            .changed_json
            .iter()
            .map(|p| self.rel_to_work_dir(p))
            .collect();
        let total_changed =
            changed_scripts.len() + changed_textures.len() + changed_json.len();

        let summary = HotReloadSummary {
            changed_scripts: changed_scripts.clone(),
            changed_textures: changed_textures.clone(),
            changed_json: changed_json.clone(),
            total_changed,
        };

        if total_changed > 0 {
            self.hot_reload_count += 1;
            self.reload_count += 1;
            let mut invalidate = changed_scripts.clone();
            invalidate.extend(changed_textures.clone());
            invalidate.extend(changed_json.clone());
            self.thumb_cache.invalidate_paths(&invalidate);

            if !changed_scripts.is_empty() {
                if let Some(active) = self.active_script_path.clone() {
                    let norm_active = active.replace('\\', "/");
                    if changed_scripts.iter().any(|s| s == &norm_active) {
                        if let Ok(sp) = resolve_safe_relative(&self.work_dir, &norm_active) {
                            if let Ok(src) = fs::read_to_string(&sp) {
                                self.active_script_source = src;
                                self.lsp_diags_cached = self
                                    .script_lsp
                                    .check_source(&norm_active, &self.active_script_source);
                            }
                        }
                    }
                }
                self.validate_scripts();
            }

            if !changed_textures.is_empty() {
                let atlases: Vec<(String, String)> = self
                    .ts_editor
                    .tileset
                    .atlases()
                    .iter()
                    .map(|a| (a.id.clone(), a.path.clone()))
                    .collect();
                for (id, rel) in atlases {
                    let norm = rel.replace('\\', "/");
                    if changed_textures.iter().any(|t| t == &norm) {
                        let _ = self.load_atlas_image(&id, &rel);
                    }
                }
            }

            self.scan_assets();
            self.thumb_cache.refresh_from_dir(&self.work_dir, &self.assets);
        }

        self.last_hot_reload = summary.clone();
        self.ui.status_line = format!(
            "HotReload #{}: {} changed ({} .at, {} .png, {} .json)",
            self.hot_reload_count,
            total_changed,
            changed_scripts.len(),
            changed_textures.len(),
            changed_json.len()
        );
        self.sync_ui();
        Ok(summary)
    }

    pub fn set_layer_visible(&mut self, layer: usize, visible: bool) -> Result<(), String> {
        self.map_editor.map.set_layer_visible(layer, visible)?;
        let lname = self
            .map_editor
            .map
            .layers()
            .get(layer)
            .map(|l| l.name.clone())
            .unwrap_or_else(|| format!("layer_{layer}"));
        self.ui.status_line = format!(
            "Layer {lname} {}",
            if visible { "shown" } else { "hidden" }
        );
        Ok(())
    }

    pub fn save_prefab(&mut self, node_name: &str, rel_path: &str) -> Result<String, String> {
        let target_id = if node_name.trim().is_empty() {
            self.scene_editor
                .selected
                .unwrap_or(self.scene_editor.root_id)
        } else {
            self.scene_editor
                .tree
                .iter_preorder()
                .into_iter()
                .find(|&nid| {
                    self.scene_editor
                        .tree
                        .get(nid)
                        .is_some_and(|n| n.name == node_name)
                })
                .ok_or_else(|| format!("studio2d.save_prefab: unknown node `{node_name}`"))?
        };
        let mut included = std::collections::BTreeSet::new();
        included.insert(target_id);
        let mut nodes = Vec::new();
        for nid in self.scene_editor.tree.iter_preorder() {
            let Some(n) = self.scene_editor.tree.get(nid) else {
                continue;
            };
            let is_root = nid == target_id;
            let parent_in = n.parent.is_some_and(|pid| included.contains(&pid));
            if !is_root && !parent_in {
                continue;
            }
            included.insert(nid);
            let parent_name = if is_root {
                None
            } else {
                n.parent
                    .and_then(|pid| self.scene_editor.tree.get(pid).map(|pn| pn.name.clone()))
            };
            nodes.push(SceneNodeDoc {
                name: n.name.clone(),
                parent: parent_name,
                transform: n.local,
                z_index: n.z_index,
                y_sort_enabled: n.y_sort_enabled,
                visible: n.visible,
                modulate: n.modulate,
                elevation: n.elevation,
                groups: n.groups.iter().cloned().collect(),
                kind: n.kind.clone(),
                custom_props: n.custom_props.clone(),
            });
        }
        let prefab = Prefab2D {
            schema: PREFAB2D_SCHEMA.into(),
            nodes,
            connections: Vec::new(),
        };
        let dst = resolve_safe_relative(&self.work_dir, rel_path)?;
        if let Some(p) = dst.parent() {
            fs::create_dir_all(p).map_err(|e| format!("studio2d.save_prefab mkdir: {e}"))?;
        }
        let bytes =
            serde_json::to_vec_pretty(&prefab).map_err(|e| format!("studio2d.save_prefab ser: {e}"))?;
        fs::write(&dst, bytes).map_err(|e| format!("studio2d.save_prefab write: {e}"))?;
        self.prefab_count += 1;
        self.ui.status_line = format!("Saved prefab {rel_path}");
        Ok(dst.to_string_lossy().into_owned())
    }

    pub fn instantiate_prefab(
        &mut self,
        rel_path: &str,
        instance_name: &str,
        offset: [f32; 2],
    ) -> Result<(), String> {
        let src = resolve_safe_relative(&self.work_dir, rel_path)?;
        let pf = Prefab2D::load_file(&src)?;
        let ov = NodeOverride {
            target_path: String::new(),
            position: Some(offset),
            ..Default::default()
        };
        let nid = self.scene_editor.tree.instantiate_prefab(
            &pf,
            Some(instance_name),
            Some(self.scene_editor.root_id),
            &[ov],
            &mut self.scene_editor.signal_bus,
        )?;
        self.scene_editor.selected = Some(nid);
        self.prefab_count += 1;
        self.ui.status_line = format!("Instantiated prefab {instance_name}");
        Ok(())
    }

    pub fn collect_ui_node_ids(&self) -> Vec<String> {
        fn walk(n: &ControlNode2d, out: &mut Vec<String>) {
            out.push(n.id.clone());
            for c in &n.children {
                walk(c, out);
            }
        }
        let mut ids = Vec::new();
        if let Some(tree) = &self.ui_tree {
            walk(&tree.root, &mut ids);
        }
        ids
    }

    fn find_ui_mut<'a>(node: &'a mut ControlNode2d, id: &str) -> Option<&'a mut ControlNode2d> {
        if node.id == id {
            return Some(node);
        }
        for c in &mut node.children {
            if let Some(f) = Self::find_ui_mut(c, id) {
                return Some(f);
            }
        }
        None
    }

    pub fn load_ui_tree(&mut self, rel_path: &str) -> Result<(), String> {
        let p = resolve_safe_relative(&self.work_dir, rel_path)?;
        let bytes = fs::read(&p).map_err(|e| format!("studio2d.load_ui {}: {e}", p.display()))?;
        let tree: UiTree2d =
            serde_json::from_slice(&bytes).map_err(|e| format!("studio2d.load_ui parse: {e}"))?;
        self.selected_ui_node = Some(tree.root.id.clone());
        self.ui_tree = Some(tree);
        self.ui_tree_path = Some(rel_path.to_string());
        Ok(())
    }

    pub fn save_ui_tree(&self, rel_path: &str) -> Result<String, String> {
        let tree = self
            .ui_tree
            .as_ref()
            .ok_or_else(|| "studio2d.save_ui: no ui_tree loaded".to_string())?;
        let p = resolve_safe_relative(&self.work_dir, rel_path)?;
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let pretty = serde_json::to_string_pretty(tree)
            .map_err(|e| format!("studio2d.save_ui serialize: {e}"))?;
        fs::write(&p, pretty).map_err(|e| format!("studio2d.save_ui write: {e}"))?;
        Ok(p.to_string_lossy().into_owned())
    }

    pub fn move_ui_node(&mut self, id: &str, dx: f32, dy: f32) -> Result<(), String> {
        let tree = self
            .ui_tree
            .as_mut()
            .ok_or_else(|| "studio2d.move_ui: no ui_tree loaded".to_string())?;
        let node = Self::find_ui_mut(&mut tree.root, id)
            .ok_or_else(|| format!("studio2d.move_ui: missing node {id:?}"))?;
        node.offset[0] += dx;
        node.offset[1] += dy;
        node.offset[2] += dx;
        node.offset[3] += dy;
        Ok(())
    }

    pub fn resize_ui_node(&mut self, id: &str, w: f32, h: f32) -> Result<(), String> {
        let tree = self
            .ui_tree
            .as_mut()
            .ok_or_else(|| "studio2d.resize_ui: no ui_tree loaded".to_string())?;
        let node = Self::find_ui_mut(&mut tree.root, id)
            .ok_or_else(|| format!("studio2d.resize_ui: missing node {id:?}"))?;
        node.min_size = [w.max(16.0), h.max(16.0)];
        node.offset[2] = node.offset[0] + w.max(16.0);
        node.offset[3] = node.offset[1] + h.max(16.0);
        Ok(())
    }

    pub fn add_ui_child(
        &mut self,
        parent_id: &str,
        id: &str,
        kind_str: &str,
        label: &str,
    ) -> Result<(), String> {
        let tree = self.ui_tree.get_or_insert_with(|| {
            UiTree2d::new(
                ControlNode2d::new("root", ControlKind2d::Spacer).with_anchor(AnchorPreset::FullRect),
                UiTheme2d::cozy_wood(),
            )
        });
        let child_kind = match kind_str.to_ascii_lowercase().as_str() {
            "button" => ControlKind2d::Button {
                label: if label.is_empty() { id.to_string() } else { label.to_string() },
                action_id: id.to_string(),
                disabled: false,
            },
            "panel" => ControlKind2d::Panel { style: None },
            "slider" => ControlKind2d::Slider {
                value: 50.0,
                min: 0.0,
                max: 100.0,
                step: 5.0,
                action_id: id.to_string(),
            },
            "checkbox" => ControlKind2d::CheckBox {
                label: if label.is_empty() { id.to_string() } else { label.to_string() },
                checked: true,
                action_id: id.to_string(),
            },
            "line_edit" => ControlKind2d::LineEdit {
                text: label.to_string(),
                placeholder: "Enter...".into(),
                max_len: 32,
                action_id: id.to_string(),
            },
            "spacer" => ControlKind2d::Spacer,
            _ => ControlKind2d::Label {
                text: if label.is_empty() { id.to_string() } else { label.to_string() },
                align: TextAlign2d::Left,
                line_height: Some(24.0),
            },
        };
        let child = ControlNode2d::new(id.to_string(), child_kind);
        if let Some(parent) = Self::find_ui_mut(&mut tree.root, parent_id) {
            parent.children.push(child);
        } else {
            tree.root.children.push(child);
        }
        self.selected_ui_node = Some(id.to_string());
        Ok(())
    }

    pub fn export_web_bundle(&mut self, out_dir_rel: &str) -> Result<Vec<String>, String> {
        let out_dir = resolve_safe_relative(&self.work_dir, out_dir_rel)?;
        fs::create_dir_all(&out_dir)
            .map_err(|e| format!("studio2d.web_bundle mkdir: {e}"))?;
        let pck_path = out_dir.join("game.pck");
        let man_path = out_dir.join("game.manifest.json");
        let manifest = PckPackager::pack_dir(
            &self.work_dir,
            &self.ui.project_title,
            ExportPlatform::WebWasm,
            "project.json",
            &pck_path,
            &man_path,
        )?;
        let _verified = PckPackager::verify_pck(&pck_path, &man_path)?;
        self.scan_assets();
        let web_manifest = serde_json::json!({
            "schema": "age.web_bundle/1",
            "title": self.ui.project_title,
            "entry": "project.json",
            "pck": "game.pck",
            "pck_sha256": manifest.pck_sha256,
            "assets": self.assets,
        });
        let web_manifest_path = out_dir.join("manifest.json");
        fs::write(
            &web_manifest_path,
            serde_json::to_string_pretty(&web_manifest).unwrap_or_default(),
        )
        .map_err(|e| format!("studio2d.web_bundle manifest: {e}"))?;

        let index_html = format!(
            "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\"/>\n<title>{} — AGE 2D WebGPU</title>\n<style>html,body{{margin:0;background:#11161d;color:#eee;font-family:sans-serif}}canvas{{width:100vw;height:100vh;display:block}}</style>\n</head>\n<body>\n<canvas id=\"age-canvas\" width=\"1280\" height=\"720\"></canvas>\n<script type=\"module\">\nconst manifest = await (await fetch('./manifest.json')).json();\nconsole.log('AGE WebGPU bundle ready:', manifest.title, manifest.pck_sha256);\n</script>\n</body>\n</html>\n",
            self.ui.project_title
        );
        let html_path = out_dir.join("index.html");
        fs::write(&html_path, index_html).map_err(|e| format!("studio2d.web_bundle html: {e}"))?;
        let files = vec![
            pck_path.to_string_lossy().into_owned(),
            web_manifest_path.to_string_lossy().into_owned(),
            html_path.to_string_lossy().into_owned(),
        ];
        self.web_bundle_files = files.clone();
        self.ui.last_pck_path = Some(files[0].clone());
        Ok(files)
    }

    fn export_project_files(
        &self,
        tileset_file: &str,
        tilemap_file: &str,
        project_file: &str,
        title: &str,
    ) -> Result<Vec<String>, String> {
        let ts_path = resolve_safe_relative(&self.work_dir, tileset_file)?;
        let map_path = resolve_safe_relative(&self.work_dir, tilemap_file)?;
        let proj_path = resolve_safe_relative(&self.work_dir, project_file)?;
        self.ts_editor.tileset.save(&ts_path)?;
        self.map_editor.map.save(&map_path, Some(tileset_file))?;

        let props_json: Vec<serde_json::Value> = self
            .map_editor
            .props
            .iter()
            .map(|p| {
                serde_json::json!({
                    "id": p.id,
                    "atlas": p.atlas,
                    "rect": p.rect,
                    "world_pos": p.world_pos,
                    "size": p.size,
                    "foot_y": p.foot_y,
                    "autobump": p.autobump,
                    "foot_ratio": p.foot_ratio,
                    "collider_height": p.collider_height,
                })
            })
            .collect();

        let proj_doc = serde_json::json!({
            "schema": "age.game2d/1",
            "title": title,
            "tilemap": tilemap_file,
            "viewport": [640, 360],
            "camera": {
                "left": self.camera[0],
                "top": self.camera[1],
                "width": self.camera[2],
                "height": self.camera[3],
                "clear_color": [0.10, 0.14, 0.16, 1.0]
            },
            "player": {
                "atlas": self.player_atlas,
                "rect": self.player_rect,
                "spawn": self.map_editor.spawn,
                "size": self.player_size,
                "radius": 0.28,
                "speed": 4.2,
                "jump_impulse": 8.5
            },
            "props": props_json,
            "warps": self.map_editor.warps,
            "nav_enabled": true
        });
        let proj_bytes =
            serde_json::to_vec_pretty(&proj_doc).map_err(|e| format!("studio2d.proj: {e}"))?;
        fs::write(&proj_path, proj_bytes).map_err(|e| format!("studio2d.write proj: {e}"))?;
        Ok(vec![
            ts_path.to_string_lossy().into_owned(),
            map_path.to_string_lossy().into_owned(),
            proj_path.to_string_lossy().into_owned(),
        ])
    }

    pub fn run_script(
        &mut self,
        gpu: &GpuDevice,
        actions: &[Studio2dAction],
        out_dir: &Path,
    ) -> Result<Studio2dReport, String> {
        fs::create_dir_all(out_dir)
            .map_err(|e| format!("studio2d.out {}: {e}", out_dir.display()))?;
        let mut saved_files = Vec::new();
        let mut viewport_captures = Vec::new();
        let mut ui_captures = Vec::new();
        let mut play_preview_captures = Vec::new();
        let mut onion_skin_captures = Vec::new();
        let mut debug_overlay_captures = Vec::new();
        let mut pck_exports = Vec::new();
        let mut exe_exports = Vec::new();
        let mut workbench_captures = Vec::new();
        let mut pck_verified_entries = 0usize;
        let mut frame_counter = 0u64;
        let mut renderer: Option<TileMapV2Renderer> = None;
        let mut workbench: Option<Studio2dWorkbench> = None;

        for action in actions {
            match action {
                Studio2dAction::AddAtlas {
                    id,
                    path,
                    width,
                    height,
                } => {
                    self.load_atlas_image(id, path)?;
                    self.ts_editor.add_atlas(TileSetAtlas {
                        id: id.clone(),
                        path: path.clone(),
                        sha256: None,
                        width: *width,
                        height: *height,
                    })?;
                    self.map_editor.sync_tileset(self.ts_editor.tileset.clone());
                }
                Studio2dAction::SliceGrid {
                    atlas_id,
                    cell_w,
                    cell_h,
                    start_id,
                } => {
                    self.ts_editor
                        .slice_grid(atlas_id, *cell_w, *cell_h, *start_id)?;
                    self.map_editor.sync_tileset(self.ts_editor.tileset.clone());
                }
                Studio2dAction::ConfigureTerrainSet {
                    id,
                    name,
                    mode,
                    terrains,
                    rules,
                } => {
                    self.ts_editor.configure_terrain_set(
                        *id,
                        name.clone(),
                        *mode,
                        terrains.clone(),
                        rules.clone(),
                    );
                    self.ui.autotile_mode = *mode;
                    self.map_editor.sync_tileset(self.ts_editor.tileset.clone());
                }
                Studio2dAction::SetTileCollision {
                    tile_id,
                    solid,
                    collider_height,
                } => {
                    self.ts_editor
                        .set_tile_collision(*tile_id, *solid, *collider_height)?;
                    self.ui.selected_tile_id = *tile_id;
                    self.map_editor.sync_tileset(self.ts_editor.tileset.clone());
                }
                Studio2dAction::SetTileProp {
                    tile_id,
                    key,
                    value,
                } => {
                    self.ts_editor
                        .set_tile_prop(*tile_id, key.clone(), value.clone())?;
                    self.map_editor.sync_tileset(self.ts_editor.tileset.clone());
                }
                Studio2dAction::RunAutoBump {
                    tile_id,
                    atlas_id,
                    mode,
                    foot_ratio,
                } => {
                    let img = self
                        .atlas_images
                        .get(atlas_id)
                        .ok_or_else(|| format!("studio2d.autobump: unknown atlas {atlas_id:?}"))?
                        .clone();
                    let cfg = match mode.as_deref() {
                        Some("silhouette") => AutoBumpConfig::silhouette_default(),
                        _ => AutoBumpConfig {
                            mode: AutoBumpMode::TopDownFootprint {
                                foot_ratio: foot_ratio.unwrap_or(0.30),
                            },
                            alpha_threshold: 16,
                            padding_px: 0.0,
                        },
                    };
                    self.ts_editor.run_autobump(*tile_id, &img, &cfg)?;
                    self.map_editor.sync_tileset(self.ts_editor.tileset.clone());
                }
                Studio2dAction::SetManualBumpPolygon {
                    tile_id,
                    vertices,
                    lock,
                } => {
                    self.ts_editor
                        .set_manual_bump_polygon(*tile_id, vertices.clone(), *lock)?;
                    self.ui.selected_tile_id = *tile_id;
                    self.map_editor.sync_tileset(self.ts_editor.tileset.clone());
                }
                Studio2dAction::TilesetUndo => {
                    self.ts_editor.undo();
                    self.map_editor.sync_tileset(self.ts_editor.tileset.clone());
                }
                Studio2dAction::TilesetRedo => {
                    self.ts_editor.redo();
                    self.map_editor.sync_tileset(self.ts_editor.tileset.clone());
                }
                Studio2dAction::SetProjection {
                    layout,
                    tile_w,
                    tile_h,
                } => {
                    let proj = match layout {
                        GridLayout::Square => GridProjection::square(*tile_w),
                        GridLayout::IsometricDiamond => GridProjection::isometric_diamond(*tile_w, *tile_h),
                        GridLayout::IsometricStaggered => {
                            GridProjection::isometric_staggered(*tile_w, *tile_h)
                        }
                    };
                    self.map_editor.set_projection(proj)?;
                }
                Studio2dAction::EnsureLayer {
                    name,
                    pass,
                    order,
                    elevation,
                } => {
                    self.map_editor
                        .ensure_layer(name, *pass, *order, *elevation);
                }
                Studio2dAction::PaintTile {
                    layer,
                    x,
                    y,
                    tile_id,
                } => {
                    self.map_editor
                        .paint_tile(*layer, *x, *y, TileCellV2::new(*tile_id))?;
                }
                Studio2dAction::EraseTile { layer, x, y } => {
                    self.map_editor.erase_tile(*layer, *x, *y)?;
                }
                Studio2dAction::PaintTerrain {
                    layer,
                    x,
                    y,
                    terrain_set,
                    terrain_id,
                } => {
                    self.map_editor.paint_terrain_brush(
                        *layer,
                        *x,
                        *y,
                        *terrain_set,
                        *terrain_id,
                    )?;
                    self.history_log.record(
                        HistoryDomain::TileMap,
                        format!("AutoTile ({x},{y})"),
                    );
                }
                Studio2dAction::TilemapUndo => {
                    self.map_editor.undo();
                }
                Studio2dAction::TilemapRedo => {
                    self.map_editor.redo();
                }
                Studio2dAction::PlaceSpawn { pos } => {
                    self.map_editor.place_spawn(*pos);
                }
                Studio2dAction::PlaceProp { prop } => {
                    self.map_editor.place_prop(prop.clone());
                }
                Studio2dAction::PlaceWarp { warp } => {
                    self.map_editor.place_warp(warp.clone());
                }
                Studio2dAction::SetPlayerDoc { atlas, rect, size } => {
                    self.player_atlas = atlas.clone();
                    self.player_rect = *rect;
                    self.player_size = *size;
                }
                Studio2dAction::SetCamera {
                    left,
                    top,
                    width,
                    height,
                } => {
                    self.camera = [*left, *top, *width, *height];
                }
                Studio2dAction::SwitchTab { tab } => {
                    let msg = match tab.as_str() {
                        "tilemap" => StudioUiMsg::SelectTab(StudioUiTab::TileMap),
                        "sprite_anim" | "sprite" => StudioUiMsg::SelectTab(StudioUiTab::SpriteAnim),
                        "scene2d" | "scene" => StudioUiMsg::SelectTab(StudioUiTab::Scene2d),
                        "ui_layout" | "ui" => StudioUiMsg::SelectTab(StudioUiTab::UiLayout),
                        "assets" => StudioUiMsg::SelectTab(StudioUiTab::Assets),
                        "profiler" => StudioUiMsg::SelectTab(StudioUiTab::Profiler),
                        _ => StudioUiMsg::SelectTab(StudioUiTab::TileSet),
                    };
                    use agp::host::iced_surface::SurfaceUi;
                    self.ui.update(msg);
                }
                Studio2dAction::SaveProject {
                    tileset_file,
                    tilemap_file,
                    project_file,
                    title,
                } => {
                    saved_files = self.export_project_files(
                        tileset_file,
                        tilemap_file,
                        project_file,
                        title,
                    )?;
                }
                Studio2dAction::CaptureViewport { label } => {
                    if !is_safe_relative(&format!("{label}.png")) {
                        return Err(format!("studio2d.capture: unsafe label {label:?}"));
                    }
                    let target = OffscreenTarget::new(gpu, 640, 360)
                        .map_err(|e| format!("OffscreenTarget: {e}"))?;
                    let mut r = if let Some(existing) = renderer.take() {
                        existing
                    } else {
                        let mut nr = TileMapV2Renderer::new(
                            gpu,
                            OffscreenTarget::FORMAT,
                            DEFAULT_TILEMAP_V2_CAPACITY,
                        )?;
                        nr.register_tileset_atlases(gpu, &self.work_dir, &self.ts_editor.tileset)?;
                        nr
                    };
                    let cam = TileMapV2Camera {
                        left: self.camera[0],
                        top: self.camera[1],
                        width: self.camera[2],
                        height: self.camera[3],
                        clear_color: iced_wgpu::wgpu::Color {
                            r: 0.10,
                            g: 0.14,
                            b: 0.18,
                            a: 1.0,
                        },
                    };
                    let before = r.rebuilt_chunks;
                    r.sync_and_render(gpu, target.view(), &mut self.map_editor.map, &cam, 0.0, &[])?;
                    let delta = r.rebuilt_chunks - before;
                    let drawn = r.total_quads_drawn;
                    renderer = Some(r);

                    let (png, _) = capture_png(gpu, &target).map_err(|e| format!("capture: {e}"))?;
                    let sha = sha256_hex(&png);
                    let path = resolve_safe_relative(out_dir, &format!("{label}.png"))?;
                    fs::write(&path, &png).map_err(|e| format!("write png: {e}"))?;
                    viewport_captures.push(CaptureRecord {
                        label: label.clone(),
                        path: path.to_string_lossy().into_owned(),
                        sha256: sha,
                        rebuilt_chunks_delta: delta,
                        total_quads_drawn: drawn,
                    });
                }
                Studio2dAction::CaptureStudioUi { label } => {
                    if !is_safe_relative(&format!("{label}.png")) {
                        return Err(format!("studio2d.ui_capture: unsafe label {label:?}"));
                    }
                    self.sync_ui();
                    let mut surf = IcedSurface::new(gpu, Size::new(720.0, 220.0), 1.0)
                        .map_err(|e| format!("IcedSurface: {e}"))?;
                    surf.frame(&mut self.ui, &[], mouse::Cursor::Unavailable);
                    let (png, _) = capture_png(gpu, surf.target())
                        .map_err(|e| format!("ui capture: {e}"))?;
                    let path = resolve_safe_relative(out_dir, &format!("{label}.png"))?;
                    fs::write(&path, &png).map_err(|e| format!("write ui png: {e}"))?;
                    ui_captures.push(path.to_string_lossy().into_owned());
                }
                Studio2dAction::PlayPreview { label, actions } => {
                    if !is_safe_relative(label) {
                        return Err(format!("studio2d.play: unsafe label {label:?}"));
                    }
                    let play_out = resolve_safe_relative(out_dir, label)?;
                    let mut play = Window2dSession::load(&self.work_dir)?;
                    let rep = play.run_script(gpu, actions, &play_out)?;
                    play_preview_captures.extend(rep.captures);
                }
                Studio2dAction::GeneratePromptAnim {
                    name,
                    prompt,
                    frame_w,
                    frame_h,
                    frames_per_dir,
                    directions,
                    fps,
                    provider,
                    seed,
                    atlas_rel_path,
                    palette_ref_atlas,
                    chroma_key,
                    palette_size,
                } => {
                    let req = PromptAnimRequest {
                        name: name.clone(),
                        prompt: prompt.clone(),
                        frame_w: *frame_w,
                        frame_h: *frame_h,
                        frames_per_dir: *frames_per_dir,
                        directions: *directions,
                        fps: *fps,
                        provider: provider.clone(),
                        seed: *seed,
                        atlas_rel_path: atlas_rel_path.clone(),
                        palette_ref_atlas: palette_ref_atlas.clone(),
                        chroma_key: *chroma_key,
                        palette_size: *palette_size,
                        allow_offline_fallback: true,
                    };
                    let cloud_cfg = CloudProviderConfig::from_env();
                    let out = PromptToAnimPipeline::run(&req, &self.atlas_images, &cloud_cfg)?;
                    self.sprite_editor.set_doc(out.doc);
                    self.sprite_image = Some(out.sheet_image);
                    use agp::host::iced_surface::SurfaceUi;
                    self.ui.update(StudioUiMsg::SelectTab(StudioUiTab::SpriteAnim));
                }
                Studio2dAction::EditSpriteNotify { clip, frame, event } => {
                    self.sprite_editor.add_notify(clip, *frame, event.clone())?;
                }
                Studio2dAction::SetSpriteAnchor { name, offset } => {
                    self.sprite_editor.set_anchor(name.clone(), *offset);
                }
                Studio2dAction::SetSpriteSocket { name, offset } => {
                    self.sprite_editor.set_socket(name.clone(), *offset);
                }
                Studio2dAction::SaveSpriteSheet { json_file } => {
                    let img_ref = self.sprite_image.as_ref();
                    let files = self
                        .sprite_editor
                        .save(&self.work_dir, json_file, img_ref)?;
                    saved_files.extend(files);
                }
                Studio2dAction::CaptureOnionSkin { label, clip, frame } => {
                    if !is_safe_relative(&format!("{label}.png")) {
                        return Err(format!("studio2d.onion: unsafe label {label:?}"));
                    }
                    let img = self
                        .sprite_image
                        .as_ref()
                        .ok_or_else(|| "studio2d.onion: no sprite sheet loaded/generated".to_string())?;
                    let preview = self
                        .sprite_editor
                        .render_onion_skin_preview(img, clip, *frame)?;
                    let png = agp::assets::encode_png_rgba(preview.width, preview.height, &preview.rgba)?;
                    let path = resolve_safe_relative(out_dir, &format!("{label}.png"))?;
                    fs::write(&path, &png).map_err(|e| format!("write onion png: {e}"))?;
                    onion_skin_captures.push(path.to_string_lossy().into_owned());
                }
                Studio2dAction::SceneAddNode {
                    name,
                    parent,
                    pos,
                    kind,
                } => {
                    self.scene_editor
                        .add_node(name, parent.as_deref(), *pos, kind.clone())?;
                }
                Studio2dAction::SceneSelectNode { path } => {
                    self.scene_editor.select_by_path(path)?;
                }
                Studio2dAction::SceneSetGizmo { mode } => {
                    self.scene_editor.set_gizmo_mode(*mode);
                }
                Studio2dAction::SceneGizmoTransform {
                    delta_pos,
                    delta_rot,
                    scale_mul,
                } => {
                    self.scene_editor
                        .apply_gizmo_transform(*delta_pos, *delta_rot, *scale_mul)?;
                    self.history_log.record(
                        HistoryDomain::Scene,
                        self.scene_editor
                            .last_undo_label()
                            .unwrap_or("Transform")
                            .to_string(),
                    );
                    self.tab_manager.mark_active_dirty();
                }
                Studio2dAction::SceneUndo => {
                    if self.history_log.cursor() > 0 {
                        let target = self.history_log.cursor() - 1;
                        let _ = self.history_jump_to(target)?;
                    } else {
                        self.scene_editor.undo();
                    }
                }
                Studio2dAction::SceneRedo => {
                    if self.history_log.cursor() < self.history_log.total_len() {
                        let target = self.history_log.cursor() + 1;
                        let _ = self.history_jump_to(target)?;
                    } else {
                        self.scene_editor.redo();
                    }
                }
                Studio2dAction::SceneInspectorSet { patch } => {
                    self.scene_editor.apply_inspector(patch.clone())?;
                }
                Studio2dAction::SceneAddSignal {
                    source,
                    signal,
                    target,
                    method,
                } => {
                    self.scene_editor
                        .add_signal_binding(source, signal, target, method)?;
                }
                Studio2dAction::SceneAddAnimKey {
                    clip,
                    node_path,
                    property,
                    duration,
                    time,
                    value,
                } => {
                    self.scene_editor.add_anim_keyframe(
                        clip,
                        node_path,
                        property,
                        *duration,
                        *time,
                        value.clone(),
                    )?;
                }
                Studio2dAction::AddDebugShapes {
                    solid_rects,
                    nav_polys,
                    light_circles,
                } => {
                    self.solid_rects_debug.extend_from_slice(solid_rects);
                    self.nav_polys_debug.extend_from_slice(nav_polys);
                    self.light_circles_debug.extend_from_slice(light_circles);
                }
                Studio2dAction::CaptureDebugOverlay { label, flags } => {
                    if !is_safe_relative(&format!("{label}.png")) {
                        return Err(format!("studio2d.debug_overlay: unsafe label {label:?}"));
                    }
                    let nodes = self.scene_editor.node_world_positions();
                    let scene = DebugOverlayScene {
                        width: 640,
                        height: 360,
                        cam: self.camera,
                        solid_rects: self.solid_rects_debug.clone(),
                        nav_polys: self.nav_polys_debug.clone(),
                        light_circles: self.light_circles_debug.clone(),
                        nodes,
                        gizmo_mode: self.scene_editor.gizmo_mode,
                    };
                    let png = DebugOverlay2d::render_png(&scene, *flags)?;
                    let path = resolve_safe_relative(out_dir, &format!("{label}.png"))?;
                    fs::write(&path, &png).map_err(|e| format!("write debug png: {e}"))?;
                    debug_overlay_captures.push(path.to_string_lossy().into_owned());
                }
                Studio2dAction::RecordProfileFrame {
                    frame_ms,
                    draw_calls,
                    pass_ms,
                } => {
                    frame_counter += 1;
                    self.profiler.record(ProfileFrameSample {
                        frame_index: frame_counter,
                        frame_ms: *frame_ms,
                        draw_calls: *draw_calls,
                        pass_ms: pass_ms.clone(),
                    });
                }
                Studio2dAction::ExportPck {
                    title,
                    platform,
                    entry_point,
                    out_pck,
                    out_manifest,
                } => {
                    let pck_path = resolve_safe_relative(out_dir, out_pck)?;
                    let man_path = resolve_safe_relative(out_dir, out_manifest)?;
                    let manifest = PckPackager::pack_dir(
                        &self.work_dir,
                        title,
                        *platform,
                        entry_point,
                        &pck_path,
                        &man_path,
                    )?;
                    pck_verified_entries = PckPackager::verify_pck(&pck_path, &man_path)?;
                    pck_exports.push(manifest);
                }
                Studio2dAction::ViewportPanZoom {
                    pan,
                    zoom,
                    snap_grid,
                } => {
                    self.scene_editor.set_viewport(*pan, *zoom, *snap_grid);
                }
                Studio2dAction::ViewportPick {
                    screen_px,
                    px_per_unit,
                    pick_radius,
                } => {
                    let wp = self.scene_editor.screen_to_world(*screen_px, *px_per_unit);
                    self.scene_editor.pick_node_at(wp, *pick_radius);
                }
                Studio2dAction::DragGizmo {
                    start_world,
                    end_world,
                } => {
                    self.scene_editor.begin_gizmo_drag(*start_world)?;
                    self.scene_editor.update_gizmo_drag(*end_world)?;
                    self.scene_editor.end_gizmo_drag()?;
                }
                Studio2dAction::DragPolygonVertex {
                    points,
                    vertex_idx,
                    new_pos,
                } => {
                    let mut tmp = points.clone();
                    let _ = SceneEditor2d::drag_polygon_vertex(
                        &mut tmp,
                        *vertex_idx,
                        *new_pos,
                        self.scene_editor.snap_grid,
                    )?;
                }
                Studio2dAction::DragKeyframe {
                    clip,
                    track_idx,
                    key_idx,
                    new_time,
                    value,
                } => {
                    self.scene_editor.drag_keyframe(
                        clip,
                        *track_idx,
                        *key_idx,
                        *new_time,
                        value.clone(),
                    )?;
                }
                Studio2dAction::SaveScene2d { scene_file } => {
                    let p = resolve_safe_relative(&self.work_dir, scene_file)?;
                    self.scene_editor.save_scene_json(&p)?;
                    saved_files.push(p.to_string_lossy().into_owned());
                }
                Studio2dAction::LoadScene2d { scene_file } => {
                    let p = resolve_safe_relative(&self.work_dir, scene_file)?;
                    self.scene_editor.load_scene_json(&p)?;
                }
                Studio2dAction::OpenProject => {
                    self.open_project()?;
                    if let Some(wb) = workbench.as_mut() {
                        wb.invalidate_atlases();
                    }
                }
                Studio2dAction::EditEnvironment { zone, environment, camera, time, hour } => {
                    self.edit_environment(zone.as_deref(), environment.clone(), *camera, *time, *hour)?;
                }
                Studio2dAction::FoliageStroke { patch } => {
                    self.add_patch(patch.clone())?;
                }
                Studio2dAction::SaveEnvironment => {
                    self.environment_msg(EnvironmentMsg::Save)?;
                    saved_files.push("project.json".into());
                }
                Studio2dAction::CaptureWorkbench {
                    label,
                    width,
                    height,
                } => {
                    if !is_safe_relative(&format!("{label}.png")) {
                        return Err(format!("studio2d.workbench: unsafe label {label:?}"));
                    }
                    let wb = workbench.get_or_insert_with(Studio2dWorkbench::new);
                    if let Some([lw, rw, bh]) = self.dock_override {
                        wb.dock.left_w = lw;
                        wb.dock.right_w = rw;
                        wb.dock.bottom_h = bh;
                    }
                    let png = wb.capture_png(gpu, self, *width, *height)?;
                    let path = resolve_safe_relative(out_dir, &format!("{label}.png"))?;
                    fs::write(&path, &png).map_err(|e| format!("write workbench png: {e}"))?;
                    workbench_captures.push(path.to_string_lossy().into_owned());
                }
                Studio2dAction::WorkbenchClick { px, middle } => {
                    let wb = workbench.get_or_insert_with(Studio2dWorkbench::new);
                    wb.on_cursor_moved(self, px[0], px[1]);
                    wb.on_mouse_button(self, !*middle, *middle, true);
                    wb.on_mouse_button(self, !*middle, *middle, false);
                }
                Studio2dAction::WorkbenchDrag {
                    start_px,
                    end_px,
                    middle,
                } => {
                    let wb = workbench.get_or_insert_with(Studio2dWorkbench::new);
                    wb.on_cursor_moved(self, start_px[0], start_px[1]);
                    wb.on_mouse_button(self, !*middle, *middle, true);
                    let steps = 4u32;
                    for s in 1..=steps {
                        let t = s as f32 / steps as f32;
                        let x = start_px[0] + (end_px[0] - start_px[0]) * t;
                        let y = start_px[1] + (end_px[1] - start_px[1]) * t;
                        wb.on_cursor_moved(self, x, y);
                    }
                    wb.on_mouse_button(self, !*middle, *middle, false);
                }
                Studio2dAction::WorkbenchWheel { delta_y } => {
                    let wb = workbench.get_or_insert_with(Studio2dWorkbench::new);
                    wb.on_mouse_wheel(self, *delta_y);
                }
                Studio2dAction::WorkbenchTool {
                    tool,
                    tile_id,
                    gizmo,
                } => {
                    self.ui.tool = *tool;
                    if let Some(tid) = tile_id {
                        self.ui.selected_tile_id = *tid;
                    }
                    if let Some(g) = gizmo {
                        self.scene_editor.set_gizmo_mode(*g);
                    }
                    self.sync_ui();
                }
                Studio2dAction::AddPolygon { id, kind, vertices } => {
                    self.polygons
                        .push(EditablePolygon2d::new(id, *kind, vertices.clone()));
                }
                Studio2dAction::MovePolygonVertex { id, index, pos } => {
                    if let Some(poly) = self.polygons.iter_mut().find(|p| p.id == *id) {
                        poly.move_vertex(*index, *pos)?;
                    }
                }
                Studio2dAction::AddPath2d { id, points, closed } => {
                    let pts = points
                        .iter()
                        .map(|&p| Curve2DPoint {
                            pos: p,
                            in_ctrl: [-0.4, 0.0],
                            out_ctrl: [0.4, 0.0],
                        })
                        .collect();
                    self.paths.push(EditablePath2d::new(id, pts, *closed));
                }
                Studio2dAction::MovePathPoint { id, index, pos } => {
                    if let Some(path) = self.paths.iter_mut().find(|p| p.id == *id) {
                        path.move_point(*index, *pos)?;
                    }
                }
                Studio2dAction::AddTimelineKeyframe {
                    target,
                    prop,
                    time,
                    value,
                } => {
                    self.timeline.add_keyframe(target, prop, *time, *value);
                }
                Studio2dAction::ScrubTimeline { time } => {
                    self.timeline.scrub(*time);
                }
                Studio2dAction::SetInspectorExport { node, key, value } => {
                    self.live_debugger.set_export(node, key, *value);
                }
                Studio2dAction::SetLiveDebugger {
                    colliders,
                    navmesh,
                    lights,
                    gizmos,
                    draw_calls,
                    batch_savings,
                    active_chunks,
                } => {
                    self.live_debugger.show_colliders = *colliders;
                    self.live_debugger.show_navmesh = *navmesh;
                    self.live_debugger.show_lights = *lights;
                    self.live_debugger.show_gizmos = *gizmos;
                    self.live_debugger.draw_calls = *draw_calls;
                    self.live_debugger.batch_savings_ratio = *batch_savings;
                    self.live_debugger.active_chunks = *active_chunks;
                }
                Studio2dAction::LoadUiTree { rel_path } => {
                    self.load_ui_tree(rel_path)?;
                }
                Studio2dAction::SelectUiNode { id } => {
                    self.selected_ui_node = Some(id.clone());
                }
                Studio2dAction::MoveUiNode { id, dx, dy } => {
                    self.move_ui_node(id, *dx, *dy)?;
                }
                Studio2dAction::ResizeUiNode { id, w, h } => {
                    self.resize_ui_node(id, *w, *h)?;
                }
                Studio2dAction::AddUiChild {
                    parent_id,
                    id,
                    kind,
                    label,
                } => {
                    self.add_ui_child(parent_id, id, kind, label)?;
                }
                Studio2dAction::SaveUiTree { rel_path } => {
                    let saved = self.save_ui_tree(rel_path)?;
                    saved_files.push(saved);
                }
                Studio2dAction::ScanAssets => {
                    self.scan_assets();
                }
                Studio2dAction::ExportWebBundle { out_dir } => {
                    let files = self.export_web_bundle(out_dir)?;
                    saved_files.extend(files);
                }
                Studio2dAction::ValidateScripts => {
                    self.validate_scripts();
                }
                Studio2dAction::ReloadProject => {
                    self.reload_project()?;
                }
                Studio2dAction::SetLayerVisible { layer, visible } => {
                    self.set_layer_visible(*layer, *visible)?;
                }
                Studio2dAction::SavePrefab {
                    node_name,
                    rel_path,
                } => {
                    let saved = self.save_prefab(node_name, rel_path)?;
                    saved_files.push(saved);
                }
                Studio2dAction::InstantiatePrefab {
                    rel_path,
                    instance_name,
                    offset,
                } => {
                    self.instantiate_prefab(rel_path, instance_name, *offset)?;
                }
                Studio2dAction::ScatterFoliage {
                    min,
                    max,
                    count,
                    seed,
                } => {
                    let added = scatter_foliage_grid(*min, *max, *count, *seed, 0.14);
                    self.foliage_instances.extend(added);
                }
                Studio2dAction::SetAtmospherePreview { lut, fog_density } => {
                    self.atmosphere_lut = lut.clone();
                    self.atmosphere_fog = fog_density.clamp(0.0, 1.0);
                }
                Studio2dAction::SetAudioBusVolume { bus, volume } => {
                    let key = bus.trim().to_ascii_lowercase();
                    self.audio_mixer_buses.insert(key, volume.clamp(0.0, 1.5));
                }
                Studio2dAction::SaveFoliageJson { rel_path } => {
                    let saved = self.save_foliage_json(rel_path.as_deref())?;
                    saved_files.push(saved);
                }
                Studio2dAction::AddCombatBox {
                    move_id,
                    combat_box,
                } => {
                    self.combat_boxes
                        .entry(move_id.clone())
                        .or_default()
                        .push(combat_box.clone());
                }
                Studio2dAction::SaveCombatBoxesJson { rel_path } => {
                    let saved = self.save_combat_boxes_json(rel_path.as_deref())?;
                    saved_files.push(saved);
                }
                Studio2dAction::AddDialogueNode {
                    graph_id,
                    node,
                    entry_node,
                } => {
                    let ent = entry_node.clone().unwrap_or_else(|| node.id.clone());
                    let g = self
                        .dialogue_graphs
                        .entry(graph_id.clone())
                        .or_insert_with(|| DialogueGraph2d {
                            id: graph_id.clone(),
                            entry_node: ent,
                            nodes: BTreeMap::new(),
                        });
                    if let Some(explicit_entry) = entry_node {
                        g.entry_node = explicit_entry.clone();
                    }
                    g.nodes.insert(node.id.clone(), node.clone());
                    self.recompute_dialogue_issues();
                }
                Studio2dAction::ValidateDialogueGraph { graph_id } => {
                    if let Some(g) = self.dialogue_graphs.get(graph_id) {
                        self.dialogue_validation_issues = g.validate();
                    } else {
                        self.dialogue_validation_issues = vec![format!("missing dialogue graph '{graph_id}'")];
                    }
                }
                Studio2dAction::AiAssistDialogue {
                    graph_id,
                    node_id,
                    persona,
                } => {
                    self.apply_ai_assist_dialogue(graph_id, node_id, persona);
                }
                Studio2dAction::SaveDialogueGraphJson { rel_path } => {
                    let saved = self.save_dialogue_graphs_json(rel_path.as_deref())?;
                    saved_files.push(saved);
                }
                Studio2dAction::AddQuestDag { quest } => {
                    self.quest_dags.insert(quest.id.clone(), quest.clone());
                }
                Studio2dAction::SaveQuestDagJson { rel_path } => {
                    let saved = self.save_quest_dags_json(rel_path.as_deref())?;
                    saved_files.push(saved);
                }
                Studio2dAction::AddSkillTimeline { skill } => {
                    self.skill_timelines.insert(skill.id.clone(), skill.clone());
                }
                Studio2dAction::SaveSkillsJson { rel_path } => {
                    let saved = self.save_skills_json(rel_path.as_deref())?;
                    saved_files.push(saved);
                }
                Studio2dAction::GeneratePbr2dPack {
                    atlas_id,
                    bump_strength,
                    emissive_threshold,
                    out_prefix,
                } => {
                    let files = self.generate_and_save_pbr2d_pack(
                        atlas_id,
                        *bump_strength,
                        *emissive_threshold,
                        out_prefix.as_deref(),
                    )?;
                    saved_files.extend(files);
                }
                Studio2dAction::SetBalanceCurve { curve } => {
                    self.balance_schema_errors = curve.validate();
                    self.balance_curves.insert(curve.id.clone(), curve.clone());
                }
                Studio2dAction::SyncBalanceCsvJson {
                    table_id,
                    csv_rel_path,
                    json_rel_path,
                    schema,
                    direction,
                } => {
                    let csv_path = resolve_safe_relative(&self.work_dir, csv_rel_path)?;
                    let json_path = resolve_safe_relative(&self.work_dir, json_rel_path)?;
                    match direction.trim().to_ascii_lowercase().as_str() {
                        "csv_to_json" => {
                            let raw = fs::read_to_string(&csv_path)
                                .map_err(|e| format!("read csv {}: {e}", csv_path.display()))?;
                            let tbl = BalanceTable2d::from_csv(table_id, &raw)?;
                            self.balance_schema_errors = tbl.validate(schema);
                            self.balance_table_rows = tbl.rows.len();
                            if self.balance_schema_errors.is_empty() {
                                if let Some(parent) = json_path.parent() {
                                    fs::create_dir_all(parent).map_err(|e| format!("json mkdir: {e}"))?;
                                }
                                let recs = tbl.to_json_records(schema);
                                let bytes = serde_json::to_vec_pretty(&recs)
                                    .map_err(|e| format!("balance json: {e}"))?;
                                fs::write(&json_path, bytes)
                                    .map_err(|e| format!("write json {}: {e}", json_path.display()))?;
                                saved_files.push(json_rel_path.clone());
                            }
                        }
                        "json_to_csv" => {
                            let raw = fs::read_to_string(&json_path)
                                .map_err(|e| format!("read json {}: {e}", json_path.display()))?;
                            let recs: Vec<serde_json::Value> = serde_json::from_str(&raw)
                                .map_err(|e| format!("parse balance json: {e}"))?;
                            let headers: Vec<String> = if !schema.columns.is_empty() {
                                schema.columns.iter().map(|c| c.name.clone()).collect()
                            } else if let Some(obj) = recs.first().and_then(|v| v.as_object()) {
                                obj.keys().cloned().collect()
                            } else {
                                return Err("json_to_csv needs non-empty schema or records".into());
                            };
                            let tbl = BalanceTable2d::from_json_records(table_id, &recs, headers)?;
                            self.balance_schema_errors = tbl.validate(schema);
                            self.balance_table_rows = tbl.rows.len();
                            if self.balance_schema_errors.is_empty() {
                                if let Some(parent) = csv_path.parent() {
                                    fs::create_dir_all(parent).map_err(|e| format!("csv mkdir: {e}"))?;
                                }
                                fs::write(&csv_path, tbl.to_csv())
                                    .map_err(|e| format!("write csv {}: {e}", csv_path.display()))?;
                                saved_files.push(csv_rel_path.clone());
                            }
                        }
                        other => return Err(format!("unknown sync direction '{other}'")),
                    }
                }
                Studio2dAction::RunCombatMonteCarlo {
                    config,
                    save_report_rel,
                } => {
                    let rep = run_combat_monte_carlo(config);
                    if let Some(rel) = save_report_rel {
                        let target = resolve_safe_relative(&self.work_dir, rel)?;
                        if let Some(parent) = target.parent() {
                            fs::create_dir_all(parent).map_err(|e| format!("sim mkdir: {e}"))?;
                        }
                        let bytes = serde_json::to_vec_pretty(&rep)
                            .map_err(|e| format!("sim json: {e}"))?;
                        fs::write(&target, bytes).map_err(|e| format!("sim write: {e}"))?;
                        saved_files.push(rel.clone());
                    }
                    self.combat_sim_presets.insert(config.id.clone(), config.clone());
                    self.last_combat_sim = Some(rep);
                }
                Studio2dAction::RunEconomySim {
                    config,
                    save_report_rel,
                } => {
                    let rep = run_economy_sim(config, &self.balance_curves);
                    if let Some(rel) = save_report_rel {
                        let target = resolve_safe_relative(&self.work_dir, rel)?;
                        if let Some(parent) = target.parent() {
                            fs::create_dir_all(parent).map_err(|e| format!("econ mkdir: {e}"))?;
                        }
                        let bytes = serde_json::to_vec_pretty(&rep)
                            .map_err(|e| format!("econ json: {e}"))?;
                        fs::write(&target, bytes).map_err(|e| format!("econ write: {e}"))?;
                        saved_files.push(rel.clone());
                    }
                    self.economy_sim_presets.insert(config.id.clone(), config.clone());
                    self.last_economy_sim = Some(rep);
                }
                Studio2dAction::SetViewMode { mode } => {
                    if *mode == StudioViewMode::Environment {
                        self.edit_environment(None, None, None, None, None)?;
                    }
                    self.ui.view_mode = *mode;
                    if *mode == StudioViewMode::NodeGraph {
                        self.ui.tab = StudioUiTab::NodeGraph;
                        if self.node_graph.nodes.is_empty() {
                            self.open_node_graph(self.node_graph.domain, None);
                        }
                    } else if *mode == StudioViewMode::ScriptIde {
                        self.ui.tab = StudioUiTab::ScriptIde;
                        self.scan_script_files();
                        if self.active_script_path.is_none() {
                            if let Some(first) = self.script_files.first().cloned() {
                                let _ = self.open_script_ide(&first);
                            }
                        }
                    } else if matches!(self.ui.tab, StudioUiTab::NodeGraph | StudioUiTab::ScriptIde) {
                        self.ui.tab = StudioUiTab::Scene2d;
                    }
                }
                Studio2dAction::SetDockSizes {
                    left_w,
                    right_w,
                    bottom_h,
                } => {
                    let mut cur = self.dock_override.unwrap_or([220, 252, 152]);
                    if let Some(v) = left_w {
                        cur[0] = (*v).clamp(140, 420);
                    }
                    if let Some(v) = right_w {
                        cur[1] = (*v).clamp(160, 420);
                    }
                    if let Some(v) = bottom_h {
                        cur[2] = (*v).clamp(96, 300);
                    }
                    self.dock_override = Some(cur);
                    if let Some(wb) = workbench.as_mut() {
                        wb.dock.left_w = cur[0];
                        wb.dock.right_w = cur[1];
                        wb.dock.bottom_h = cur[2];
                    }
                }
                Studio2dAction::SetInspectorFilter { filter } => {
                    self.ui.inspector_filter = filter.clone();
                }
                Studio2dAction::InspectorEditNode {
                    visible,
                    position,
                    scale,
                    z_index,
                    modulate,
                    color_hex,
                } => {
                    if let Some(v) = visible {
                        self.scene_editor
                            .apply_inspector(InspectorPropPatch::Visible { value: *v })?;
                    }
                    if let Some(p) = position {
                        self.scene_editor
                            .apply_inspector(InspectorPropPatch::Position { value: *p })?;
                    }
                    if let Some(s) = scale {
                        self.scene_editor
                            .apply_inspector(InspectorPropPatch::Scale { value: *s })?;
                    }
                    if let Some(z) = z_index {
                        self.scene_editor
                            .apply_inspector(InspectorPropPatch::ZIndex { value: *z })?;
                    }
                    if let Some(m) = modulate {
                        self.scene_editor
                            .apply_inspector(InspectorPropPatch::Modulate { value: *m })?;
                    } else if let Some(hex) = color_hex {
                        let rgba = parse_hex_rgba(hex)
                            .ok_or_else(|| format!("studio2d.inspector: invalid hex '{hex}'"))?;
                        self.scene_editor
                            .apply_inspector(InspectorPropPatch::Modulate { value: rgba })?;
                    }
                    self.sync_selected_node_fields_to_ui();
                }
                Studio2dAction::TimelineAddKeyframeEased {
                    target,
                    prop,
                    time,
                    value,
                    easing,
                } => {
                    self.timeline
                        .add_keyframe_eased(target, prop, *time, *value, *easing);
                }
                Studio2dAction::TimelineMoveKeyframe {
                    track_idx,
                    key_idx,
                    time,
                    value,
                } => {
                    self.timeline
                        .move_keyframe(*track_idx, *key_idx, *time, *value)?;
                }
                Studio2dAction::TimelineSetEasing {
                    track_idx,
                    key_idx,
                    easing,
                } => {
                    self.timeline
                        .set_keyframe_easing(*track_idx, *key_idx, *easing)?;
                }
                Studio2dAction::TimelineApplyPlayhead => {
                    self.timeline_applied_samples =
                        self.timeline.apply_to_scene_editor(&mut self.scene_editor);
                    self.sync_selected_node_fields_to_ui();
                }
                Studio2dAction::SaveTimelineAnim { rel_path } => {
                    let target = resolve_safe_relative(&self.work_dir, rel_path)?;
                    self.timeline.save_anim_json(&target)?;
                    saved_files.push(rel_path.clone());
                }
                Studio2dAction::OpenNodeGraph { domain, source_id } => {
                    self.open_node_graph(*domain, source_id.as_deref());
                }
                Studio2dAction::GraphAddNode {
                    id,
                    kind,
                    title,
                    pos,
                    params,
                } => {
                    let (inputs, outputs) = match self.node_graph.domain {
                        NodeGraphDomain::VisualShader => match kind.as_str() {
                            "UV" => (
                                vec![],
                                vec![GraphPort {
                                    id: "out".into(),
                                    label: "out".into(),
                                    direction: PortDirection::Output,
                                    data_type: PortDataType::Vec2,
                                }],
                            ),
                            "Time" | "FloatConst" => (
                                vec![],
                                vec![GraphPort {
                                    id: "out".into(),
                                    label: "out".into(),
                                    direction: PortDirection::Output,
                                    data_type: PortDataType::Float,
                                }],
                            ),
                            "ColorConst" => (
                                vec![],
                                vec![GraphPort {
                                    id: "rgba".into(),
                                    label: "rgba".into(),
                                    direction: PortDirection::Output,
                                    data_type: PortDataType::Color,
                                }],
                            ),
                            "SinWave" => (
                                vec![GraphPort {
                                    id: "x".into(),
                                    label: "x".into(),
                                    direction: PortDirection::Input,
                                    data_type: PortDataType::Float,
                                }],
                                vec![GraphPort {
                                    id: "out".into(),
                                    label: "out".into(),
                                    direction: PortDirection::Output,
                                    data_type: PortDataType::Float,
                                }],
                            ),
                            "Multiply" | "Add" => (
                                vec![
                                    GraphPort {
                                        id: "a".into(),
                                        label: "a".into(),
                                        direction: PortDirection::Input,
                                        data_type: PortDataType::Color,
                                    },
                                    GraphPort {
                                        id: "b".into(),
                                        label: "b".into(),
                                        direction: PortDirection::Input,
                                        data_type: PortDataType::Float,
                                    },
                                ],
                                vec![GraphPort {
                                    id: "out".into(),
                                    label: "out".into(),
                                    direction: PortDirection::Output,
                                    data_type: PortDataType::Color,
                                }],
                            ),
                            "OutputFragment" => (
                                vec![GraphPort {
                                    id: "color".into(),
                                    label: "color".into(),
                                    direction: PortDirection::Input,
                                    data_type: PortDataType::Color,
                                }],
                                vec![],
                            ),
                            _ => (
                                vec![GraphPort {
                                    id: "in".into(),
                                    label: "in".into(),
                                    direction: PortDirection::Input,
                                    data_type: PortDataType::Flow,
                                }],
                                vec![GraphPort {
                                    id: "out".into(),
                                    label: "out".into(),
                                    direction: PortDirection::Output,
                                    data_type: PortDataType::Flow,
                                }],
                            ),
                        },
                        NodeGraphDomain::AnimStateMachine => (
                            vec![GraphPort {
                                id: "enter".into(),
                                label: "Enter".into(),
                                direction: PortDirection::Input,
                                data_type: PortDataType::Flow,
                            }],
                            vec![GraphPort {
                                id: "exit".into(),
                                label: "Exit".into(),
                                direction: PortDirection::Output,
                                data_type: PortDataType::Flow,
                            }],
                        ),
                        _ => (
                            vec![GraphPort {
                                id: "in".into(),
                                label: "In".into(),
                                direction: PortDirection::Input,
                                data_type: PortDataType::Flow,
                            }],
                            vec![GraphPort {
                                id: "next".into(),
                                label: "Next".into(),
                                direction: PortDirection::Output,
                                data_type: PortDataType::Flow,
                            }],
                        ),
                    };
                    self.node_graph.add_node(GraphNode2d {
                        id: id.clone(),
                        kind: kind.clone(),
                        title: title.clone(),
                        pos: *pos,
                        size: [2.4, 1.35],
                        color: [0.0; 4],
                        inputs,
                        outputs,
                        params: params.clone(),
                    });
                }
                Studio2dAction::GraphMoveNode { id, pos } => {
                    self.node_graph.move_node(id, *pos)?;
                }
                Studio2dAction::GraphConnect {
                    from_node,
                    from_port,
                    to_node,
                    to_port,
                    label,
                } => {
                    self.node_graph
                        .connect(from_node, from_port, to_node, to_port, label)?;
                }
                Studio2dAction::GraphSetParam {
                    node_id,
                    key,
                    value,
                } => {
                    self.node_graph.set_param(node_id, key, value)?;
                }
                Studio2dAction::GraphAutoLayout => {
                    self.node_graph.auto_layout();
                }
                Studio2dAction::GraphSyncOrExport { out_rel_path } => {
                    match self.node_graph.domain {
                        NodeGraphDomain::Dialogue => {
                            let bytes_opt = {
                                let g = self
                                    .dialogue_graphs
                                    .entry(self.node_graph.id.clone())
                                    .or_default();
                                g.id = self.node_graph.id.clone();
                                self.node_graph.apply_to_dialogue_graph(g);
                                if out_rel_path.is_some() {
                                    Some(
                                        serde_json::to_vec_pretty(g)
                                            .map_err(|e| format!("dlg json: {e}"))?,
                                    )
                                } else {
                                    None
                                }
                            };
                            self.recompute_dialogue_issues();
                            if let (Some(rel), Some(bytes)) = (out_rel_path, bytes_opt) {
                                let p = resolve_safe_relative(&self.work_dir, rel)?;
                                if let Some(parent) = p.parent() {
                                    fs::create_dir_all(parent).map_err(|e| format!("dlg mkdir: {e}"))?;
                                }
                                fs::write(&p, bytes).map_err(|e| format!("dlg write: {e}"))?;
                                saved_files.push(rel.clone());
                            }
                        }
                        NodeGraphDomain::QuestDag => {
                            let q = self
                                .quest_dags
                                .entry(self.node_graph.id.clone())
                                .or_default();
                            q.id = self.node_graph.id.clone();
                            self.node_graph.apply_to_quest_dag(q);
                            if let Some(rel) = out_rel_path {
                                let p = resolve_safe_relative(&self.work_dir, rel)?;
                                if let Some(parent) = p.parent() {
                                    fs::create_dir_all(parent).map_err(|e| format!("qst mkdir: {e}"))?;
                                }
                                let bytes = serde_json::to_vec_pretty(q)
                                    .map_err(|e| format!("qst json: {e}"))?;
                                fs::write(&p, bytes).map_err(|e| format!("qst write: {e}"))?;
                                saved_files.push(rel.clone());
                            }
                        }
                        NodeGraphDomain::AnimStateMachine => {
                            let js = self.node_graph.to_anim_state_machine_json()?;
                            self.anim_state_machine_json = Some(js.clone());
                            if let Some(rel) = out_rel_path {
                                let p = resolve_safe_relative(&self.work_dir, rel)?;
                                if let Some(parent) = p.parent() {
                                    fs::create_dir_all(parent).map_err(|e| format!("sm mkdir: {e}"))?;
                                }
                                fs::write(&p, js).map_err(|e| format!("sm write: {e}"))?;
                                saved_files.push(rel.clone());
                            }
                        }
                        NodeGraphDomain::VisualShader => {
                            let wgsl = self
                                .node_graph
                                .compile_visual_shader_wgsl()
                                .map_err(|e| e.join("; "))?;
                            self.last_compiled_wgsl = Some(wgsl.clone());
                            if let Some(rel) = out_rel_path {
                                let p = resolve_safe_relative(&self.work_dir, rel)?;
                                if let Some(parent) = p.parent() {
                                    fs::create_dir_all(parent).map_err(|e| format!("wgsl mkdir: {e}"))?;
                                }
                                fs::write(&p, wgsl).map_err(|e| format!("wgsl write: {e}"))?;
                                saved_files.push(rel.clone());
                            }
                        }
                    }
                }
                Studio2dAction::OpenScriptIde { script_path } => {
                    self.open_script_ide(script_path)?;
                }
                Studio2dAction::ScriptLspCheck { script_path } => {
                    if self.active_script_path.as_deref() != Some(script_path.as_str()) {
                        self.open_script_ide(script_path)?;
                    } else {
                        self.lsp_diags_cached = self
                            .script_lsp
                            .check_source(script_path, &self.active_script_source);
                    }
                }
                Studio2dAction::ScriptDapStart {
                    script_path,
                    entry_fn,
                    breakpoints,
                    stop_on_entry,
                } => {
                    self.open_script_ide(script_path)?;
                    self.script_dap.breakpoints = breakpoints.iter().copied().collect();
                    let entry = entry_fn.as_deref().unwrap_or("on_update");
                    self.script_dap.launch_source(
                        script_path,
                        &self.active_script_source,
                        entry,
                        *stop_on_entry,
                    )?;
                    let snap = if *stop_on_entry || breakpoints.is_empty() {
                        self.script_dap.snapshot()
                    } else {
                        self.script_dap.continue_run()
                    };
                    self.dap_snapshot = Some(snap);
                }
                Studio2dAction::ScriptDapStep => {
                    self.dap_snapshot = Some(self.script_dap.step_next_line());
                }
                Studio2dAction::ScriptDapContinue => {
                    self.dap_snapshot = Some(self.script_dap.continue_run());
                }
                Studio2dAction::SceneSelectMulti { paths } => {
                    self.scene_editor.select_multi(paths)?;
                }
                Studio2dAction::SceneMarqueeSelect { min, max, additive } => {
                    self.scene_editor.select_in_rect(*min, *max, *additive);
                }
                Studio2dAction::SetGizmoSnap {
                    grid,
                    rot_deg,
                    scale_step,
                } => {
                    self.scene_editor
                        .set_snap_settings(*grid, *rot_deg, *scale_step);
                }
                Studio2dAction::SceneMultiTransform {
                    delta_pos,
                    delta_rot_deg,
                    scale_mul,
                } => {
                    self.scene_editor.apply_multi_gizmo_transform(
                        *delta_pos,
                        *delta_rot_deg,
                        *scale_mul,
                        None,
                    )?;
                    self.history_log.record(
                        HistoryDomain::Scene,
                        self.scene_editor
                            .last_undo_label()
                            .unwrap_or("MultiTransform")
                            .to_string(),
                    );
                    self.tab_manager.mark_active_dirty();
                }
                Studio2dAction::SceneAlignSelected { mode } => {
                    self.scene_editor.align_selected(*mode)?;
                    self.history_log.record(
                        HistoryDomain::Scene,
                        self.scene_editor
                            .last_undo_label()
                            .unwrap_or("Align")
                            .to_string(),
                    );
                    self.tab_manager.mark_active_dirty();
                }
                Studio2dAction::DocTabNew { id, title } => {
                    self.tab_manager
                        .open_or_switch(id, title, None, None, &mut self.scene_editor)?;
                }
                Studio2dAction::DocTabOpen {
                    id,
                    title,
                    rel_path,
                } => {
                    let abs = resolve_safe_relative(&self.work_dir, rel_path)?;
                    let doc = SceneDoc2D::load_file(&abs)?;
                    self.tab_manager.open_or_switch(
                        id,
                        title,
                        Some(rel_path.clone()),
                        Some(doc),
                        &mut self.scene_editor,
                    )?;
                }
                Studio2dAction::DocTabSwitch { id } => {
                    self.tab_manager.switch_to(id, &mut self.scene_editor)?;
                }
                Studio2dAction::DocTabClose { id } => {
                    self.tab_manager.close_tab(id, &mut self.scene_editor)?;
                }
                Studio2dAction::HistoryJumpTo { target_cursor } => {
                    self.history_jump_to(*target_cursor)?;
                }
                Studio2dAction::BuildAssetThumbnails { open_assets_tab } => {
                    self.refresh_thumbnails();
                    if *open_assets_tab {
                        use agp::host::iced_surface::SurfaceUi;
                        self.ui.update(StudioUiMsg::SelectTab(StudioUiTab::Assets));
                    }
                }
                Studio2dAction::PreviewAutoTileBrush {
                    layer,
                    x,
                    y,
                    terrain_set,
                    terrain_id,
                } => {
                    self.autotile_preview_cells = self.map_editor.preview_terrain_brush(
                        *layer,
                        *x,
                        *y,
                        *terrain_set,
                        *terrain_id,
                    )?;
                    self.ui.autotile_preview_enabled = true;
                }
                Studio2dAction::PaintAutoTileBrush {
                    layer,
                    x,
                    y,
                    terrain_set,
                    terrain_id,
                } => {
                    self.map_editor.paint_terrain_brush(
                        *layer,
                        *x,
                        *y,
                        *terrain_set,
                        *terrain_id,
                    )?;
                    self.autotile_preview_cells.clear();
                    self.history_log.record(
                        HistoryDomain::TileMap,
                        format!("AutoTile ({x},{y})"),
                    );
                }
                Studio2dAction::SaveScriptFile {
                    script_path,
                    content,
                } => {
                    if self.hot_reload_watcher.is_none() {
                        self.hot_reload_watcher =
                            Some(HotReloadWatcher::with_project_root(&self.work_dir));
                    }
                    let abs = resolve_safe_relative(&self.work_dir, script_path)?;
                    if let Some(parent) = abs.parent() {
                        fs::create_dir_all(parent)
                            .map_err(|e| format!("save script mkdir: {e}"))?;
                    }
                    fs::write(&abs, content.as_bytes())
                        .map_err(|e| format!("save script write {}: {e}", abs.display()))?;
                    saved_files.push(abs.to_string_lossy().into_owned());
                    if self.active_script_path.as_deref() == Some(script_path.as_str()) {
                        self.active_script_source = content.clone();
                    }
                }
                Studio2dAction::HotReloadCheck => {
                    self.hot_reload_changed()?;
                }
                Studio2dAction::OpenRigActionEditor => {
                    self.rig_editor.ensure_default_rig(self.map_editor.spawn);
                    self.ui.view_mode = StudioViewMode::RigAction;
                }
                Studio2dAction::RigBuildAutoMesh {
                    mesh_id,
                    skeleton_id,
                    origin,
                    size,
                    cols,
                    rows,
                    falloff,
                } => {
                    self.rig_editor.build_auto_mesh(
                        mesh_id,
                        skeleton_id,
                        *origin,
                        *size,
                        *cols,
                        *rows,
                        *falloff,
                    )?;
                }
                Studio2dAction::RigPaintWeight {
                    mesh_id,
                    vert_idx,
                    bone_idx,
                    target_weight,
                } => {
                    self.rig_editor.paint_weight(
                        mesh_id.as_deref(),
                        *vert_idx,
                        *bone_idx,
                        *target_weight,
                    )?;
                }
                Studio2dAction::RigAddIkConstraint {
                    skeleton_id,
                    constraint,
                } => {
                    self.rig_editor
                        .add_ik_constraint(skeleton_id, constraint.clone());
                }
                Studio2dAction::RigSolveIk {
                    skeleton_id,
                    constraint_id,
                    target,
                    weight,
                } => {
                    self.rig_editor.solve_ik(
                        skeleton_id.as_deref(),
                        constraint_id.as_deref(),
                        *target,
                        *weight,
                    );
                }
                Studio2dAction::ActionAddBoxKey {
                    clip_id,
                    track_id,
                    kind,
                    key,
                } => {
                    self.rig_editor
                        .add_box_key(clip_id, track_id, *kind, key.clone());
                }
                Studio2dAction::ActionAddBoneKey {
                    clip_id,
                    bone_idx,
                    key,
                } => {
                    self.rig_editor.add_bone_key(clip_id, *bone_idx, *key);
                }
                Studio2dAction::ActionAddRootMotionKey { clip_id, key } => {
                    self.rig_editor.add_root_motion_key(clip_id, *key);
                }
                Studio2dAction::ActionAddVfxCue { clip_id, cue } => {
                    self.rig_editor.add_vfx_cue(clip_id, cue.clone());
                }
                Studio2dAction::ActionScrubFrame { clip_id, frame } => {
                    self.rig_editor.scrub_frame(clip_id.as_deref(), *frame);
                }
                Studio2dAction::ActionSaveClip { rel_path } => {
                    self.rig_editor.save_clip_json(&self.work_dir, rel_path)?;
                    saved_files.push(rel_path.clone());
                }
                Studio2dAction::ExportStandaloneExe {
                    out_exe,
                    title,
                    template_exe,
                } => {
                    let out_path = resolve_safe_relative(out_dir, out_exe)?;
                    let tpl = match template_exe {
                        Some(p) => std::path::PathBuf::from(p),
                        None => PckPackager::find_runtime_template_exe()?,
                    };
                    let proj_title = title
                        .clone()
                        .unwrap_or_else(|| self.ui.project_title.clone());
                    let _ = PckPackager::export_standalone_exe(
                        &self.work_dir,
                        &proj_title,
                        &tpl,
                        &out_path,
                    )?;
                    exe_exports.push(out_path.to_string_lossy().into_owned());
                }
                Studio2dAction::UpsertItemDef { item } => {
                    if let Some(slot) = self.ui.item_defs.iter_mut().find(|d| d.id == item.id) {
                        *slot = item.clone();
                    } else {
                        self.ui.item_defs.push(item.clone());
                    }
                    self.ui.load_item_into_editor(&item.id);
                    self.persist_items_to_project_json()?;
                }
                Studio2dAction::SelectItemDef { id } => {
                    self.ui.load_item_into_editor(id);
                }
                Studio2dAction::SetUiThemePreset { preset } => {
                    self.ui.item_theme_preset = preset.clone();
                }
            }
        }

        self.sync_ui();
        let validation_issues = self.collect_validation_issues();
        let sprite_notifies: usize = self
            .sprite_editor
            .doc
            .clips
            .values()
            .map(|c| c.notifies.len())
            .sum();

        let scene_selected_pos = self
            .scene_editor
            .selected
            .and_then(|id| self.scene_editor.tree.get(id).map(|n| n.local.position));

        Ok(Studio2dReport {
            tile_count: self.ts_editor.tileset.tiles().len(),
            layer_count: self.map_editor.map.layers().len(),
            layout: self.map_editor.map.projection().layout,
            spawn: self.map_editor.spawn,
            autobump_skipped_locked: self.ts_editor.autobump_skipped_locked,
            validation_issues,
            saved_files,
            viewport_captures,
            ui_captures,
            play_preview_captures,
            sprite_clips: self.sprite_editor.doc.clips.len(),
            sprite_frames: self.sprite_editor.doc.frames.len(),
            sprite_max_foot_jitter_px: self.sprite_editor.doc.max_foot_jitter_px,
            sprite_notifies,
            sprite_sockets: self.sprite_editor.doc.sockets.len(),
            onion_skin_captures,
            scene_nodes: self.scene_editor.tree.live_count(),
            scene_selected_pos,
            scene_signal_bindings: self.scene_editor.signal_bindings.len(),
            scene_anim_clips: self.scene_editor.anim_clips.len(),
            debug_overlay_captures,
            profiler_summary: self.profiler.summary(),
            pck_exports,
            pck_verified_entries,
            workbench_captures,
            polygon_count: self.polygons.len(),
            path_count: self.paths.len(),
            timeline_key_count: self.timeline.keyframe_count(),
            timeline_playhead: self.timeline.playhead,
            inspector_exports: self.live_debugger.script_exports.clone(),
            ui_nodes_count: self.collect_ui_node_ids().len(),
            selected_ui_node: self.selected_ui_node.clone(),
            assets_scanned: self.assets.len(),
            web_bundle_files: self.web_bundle_files.clone(),
            script_diagnostics: self.script_diagnostics.clone(),
            script_error_count: self.script_diagnostics.iter().filter(|d| !d.ok).count(),
            reload_count: self.reload_count,
            hidden_layer_count: self
                .map_editor
                .map
                .layers()
                .iter()
                .filter(|l| !l.visible)
                .count(),
            prefab_count: self.prefab_count,
            foliage_instance_count: self.foliage_instances.len(),
            atmosphere_lut: self.atmosphere_lut.clone(),
            atmosphere_fog: self.atmosphere_fog,
            audio_mixer_buses: self.audio_mixer_buses.clone(),
            combat_hitbox_count: self.combat_box_counts().0,
            combat_hurtbox_count: self.combat_box_counts().1,
            combat_guardbox_count: self.combat_box_counts().2,
            sprite_socket_names: self.sprite_editor.doc.sockets.keys().cloned().collect(),
            dialogue_graph_nodes: self.dialogue_graphs.values().map(|g| g.nodes.len()).sum(),
            dialogue_validation_issues: self.dialogue_validation_issues.clone(),
            ai_dialogue_suggestions: self.ai_dialogue_suggestions,
            quest_dag_count: self.quest_dags.len(),
            skill_timeline_count: self.skill_timelines.len(),
            pbr2d_generated_files: self.pbr2d_generated_files.clone(),
            balance_curve_count: self.balance_curves.len(),
            balance_table_rows: self.balance_table_rows,
            balance_schema_errors: self.balance_schema_errors.clone(),
            combat_sim_trials: self.last_combat_sim.as_ref().map_or(0, |r| r.trials),
            combat_sim_win_rate: self.last_combat_sim.as_ref().map_or(0.0, |r| r.win_rate),
            combat_sim_avg_ttk: self.last_combat_sim.as_ref().map_or(0.0, |r| r.avg_ttk_sec),
            combat_sim_alerts: self
                .last_combat_sim
                .as_ref()
                .map(|r| r.alerts.clone())
                .unwrap_or_default(),
            economy_sim_days: self.last_economy_sim.as_ref().map_or(0, |r| r.days),
            economy_sim_final_gold: self.last_economy_sim.as_ref().map_or(0.0, |r| r.final_gold),
            economy_sim_alerts: self
                .last_economy_sim
                .as_ref()
                .map(|r| r.alerts.clone())
                .unwrap_or_default(),
            graph_domain: self.node_graph.domain,
            graph_node_count: self.node_graph.nodes.len(),
            graph_edge_count: self.node_graph.edges.len(),
            graph_validation_issues: self.node_graph.validate(),
            compiled_wgsl_bytes: self.last_compiled_wgsl.as_ref().map_or(0, |s| s.len()),
            timeline_applied_samples: self.timeline_applied_samples,
            workbench_dock_sizes: [
                self.ui.dock_top_h.round() as u32,
                self.ui.dock_bottom_h.round() as u32,
                self.ui.dock_left_w.round() as u32,
                self.ui.dock_right_w.round() as u32,
            ],
            script_ide_active: self.ui.view_mode == StudioViewMode::ScriptIde,
            lsp_diag_count: self.lsp_diags_cached.len(),
            dap_stop_line: self.dap_snapshot.as_ref().map_or(0, |s| s.line),
            dap_call_stack_len: self.dap_snapshot.as_ref().map_or(0, |s| s.frames.len()),
            dap_locals_count: self.dap_snapshot.as_ref().map_or(0, |s| s.locals.len()),
            multi_selected_count: self.scene_editor.selected_ids().len(),
            doc_tab_count: self.tab_manager.tabs.len(),
            active_doc_tab: self
                .tab_manager
                .active_tab()
                .map(|t| t.id.clone())
                .unwrap_or_else(|| "main".into()),
            history_cursor: self.history_log.cursor(),
            history_total: self.history_log.total_len(),
            thumbnail_count: self.thumb_cache.entries.len(),
            thumbnail_cache_hits: self.thumb_cache.cache_hits,
            thumbnail_cache_misses: self.thumb_cache.cache_misses,
            autotile_preview_count: self.autotile_preview_cells.len(),
            hot_reload_count: self.hot_reload_count,
            hot_reloaded_scripts: self.last_hot_reload.changed_scripts.clone(),
            rig_bone_count: self.rig_editor.active_skeleton().map_or(0, |s| s.bones.len()),
            rig_mesh_vert_count: self.rig_editor.active_mesh().map_or(0, |m| m.vertices.len()),
            rig_ik_constraint_count: self.rig_editor.total_ik_constraints(),
            rig_ik_residual_err: self.rig_editor.last_ik_err,
            action_scrub_frame: self.rig_editor.scrub_frame,
            action_active_boxes: self.rig_editor.current_sample().boxes.len(),
            action_root_motion_pos: self.rig_editor.current_sample().root_motion_pos,
            action_active_vfx: self.rig_editor.current_sample().active_vfx_ids,
            action_saved_files: self.rig_editor.saved_files.clone(),
            exe_exports,
            item_defs_count: self.ui.item_defs.len(),
        })
    }

    pub fn persist_items_to_project_json(&self) -> Result<(), String> {
        let proj_path = resolve_safe_relative(&self.work_dir, "project.json")?;
        if !proj_path.is_file() {
            return Ok(());
        }
        let bytes = fs::read(&proj_path)
            .map_err(|e| format!("studio2d.persist_items read: {e}"))?;
        let mut val: serde_json::Value = serde_json::from_slice(&bytes)
            .map_err(|e| format!("studio2d.persist_items parse: {e}"))?;
        let items_val = serde_json::to_value(&self.ui.item_defs)
            .map_err(|e| format!("studio2d.persist_items ser: {e}"))?;
        if let Some(obj) = val.as_object_mut() {
            obj.insert("items".into(), items_val);
        }
        let out = serde_json::to_vec_pretty(&val)
            .map_err(|e| format!("studio2d.persist_items encode: {e}"))?;
        fs::write(&proj_path, out)
            .map_err(|e| format!("studio2d.persist_items write: {e}"))?;
        Ok(())
    }
}
