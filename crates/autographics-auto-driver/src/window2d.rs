//! Unified 2D Game Window session (`age.game2d/1`) integrating TileMapV2,
//! AutoBump collision calibration, greedy solid-tile merging, 2.5D elevation
//! jump/bounce physics, and `rapier2d` sliding & sensor triggers.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use agp::assets::{decode_png_bytes, AssetSource, DirAssetSource, ImageData, PckAssetSource};
use agp::audio::{
    measure_lpf_attenuation_db, measure_reverb_tail_rms, AudioBus, AudioEngine, AudioListener2d,
    AudioStreamPlayer2d, BusEffectPreset, SpatialStreamHandle,
};
use agp::core::hot_reload::{HotReloadWatcher, ReloadDelta};
use agp::gameplay2d::{
    check_warp, layout_rich_text, load_verified, save_atomic, AStarGrid2d, Container,
    CraftRecipe, CraftingBook, DialogueEffect, DialogueSession, DialogueTree, I18nTable, ItemDef,
    ItemQuality, ItemRegistry, ItemStack, MachineInstance, NavPolygon2d, NavigationLink2D,
    NavigationMap2d, NavigationObstacle2D, NavigationRegion2d, NpcAgent, RichTextLabelState,
    RichTextLayoutOutput, RvoCrowd2d, SaveV2Payload, WarpPortal, WorldClock,
};
use agp::physics2d::{
    project_shadow_scale, BodyId2d, BodyKind2d, BodySpec2d, CharacterBody2d,
    CharacterBody2dConfig, ColliderShape2d, ElevationState, Joint2dSpec, MotionMode2d,
    MovingPlatform2d, OneWayPlatform2d, PhysicsArea2dSpec, PhysicsWorld2d, PlatformerBody2d,
    PlatformerConfig, SlopeSurface2d,
};
use agp::input2d::{GamepadSnapshot, InputMapDoc, InputState2D};
use agp::render2d::anim2d::{
    AnimClipDef, AnimNotifyEvent, FacingDir, PaperDollRig, PaperDollSlot, SpriteAnimGraph,
};
use agp::render2d::autobump::{
    autobump_rect, merge_solid_cells, AutoBumpConfig, AutoBumpMode, BumpShape,
};
use agp::render2d::camera2d::Camera2d;
use agp::render2d::canvas_material2d::{
    CanvasMaterial2D, CanvasMaterialCmd, CanvasMaterialPreset, CanvasMaterialSource,
};
use agp::render2d::compositor2d::{
    sort_canvas_layers, BackBufferCopy2d, CanvasGroup2dConfig, CanvasGroup2dPass, CanvasLayer2d,
    MultiMesh2dInstance, MultiMesh2dPipeline,
};
use agp::render2d::gpu_particles2d::{GpuParticles2dConfig, GpuParticles2dSystem};
use agp::render2d::lighting2d::{
    CanvasModulate, DayNightCurve2D, DirectionalLight2D, LightOccluder2D, Lighting2dPass,
    PointLight2d, ShadowFilter2D,
};
use agp::render2d::lit_sprite2d::{
    generate_normal_map_from_rgba, generate_specular_map_from_rgba, LitSprite2dCmd,
    LitSprite2dPipeline,
};
use agp::render2d::particles2d::{ParticleEmitter2d, ParticleEmitterConfig, ParticlePreset};
use agp::render2d::postfx2d::{PostFx2dConfig, PostFx2dPass};
use agp::render2d::primitives2d::{
    Line2d, NinePatchRect, ParallaxLayer2d, Polygon2d, Trail2d, Vector2dPipeline,
};
use agp::render2d::sdf2d::GpuSdf2dPass;
use agp::render2d::skeleton2d::{
    CcdIk2d, FabrikIk2d, JiggleChain2d, Skeleton2d, SkeletonMeshDeformer2d, SkinVertex2d,
    SkinnedMesh2dPipeline, SkinnedVert2d, TwoBoneIk2d,
};
use agp::render2d::sprite_fx::{SpriteBlendMode, SpriteEffect, SpriteFxCmd, SpriteFxPipeline};
use agp::render2d::text::{DynamicTextRenderer, RichTextRenderStyle};
use agp::render2d::tilemap_v2::{
    v2_chunk_of, TileMapV2, TileMapV2Camera, TileMapV2Entity, TileMapV2Renderer,
    DEFAULT_TILEMAP_V2_CAPACITY, V2_CHUNK_EDGE,
};
use agp::render2d::tileset::{is_safe_relative, resolve_safe_relative};
use agp::scene2d::{
    AnimTrackClip, AnimationPlayer2D, AnimationTree2D, DispatchedSignal, EaseType, NodeId,
    NodeKind2D, NodeOverride, Path2D, PathFollow2D, Prefab2D, SceneDoc2D, SceneTree2D,
    SignalBus2D, SignalPayload, TransitionType, TweenManager, TweenProp, TweenValue,
};
use agp::renderer::{
    capture::{capture_png, sha256_hex},
    sprite::frame_uv,
    target::OffscreenTarget,
    GpuDevice,
};
use iced_wgpu::wgpu;
use serde::{Deserialize, Serialize};

use crate::tilemap_v2::{CameraDoc, CaptureRecord};

pub const GAME2D_SCHEMA: &str = "age.game2d/1";
pub const GAME2D_V2_SCHEMA: &str = "age.game2d/2";

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayerDoc {
    pub atlas: String,
    pub rect: [u32; 4],
    pub spawn: [f32; 2],
    pub size: [f32; 2],
    pub radius: f32,
    pub speed: f32,
    pub jump_impulse: f32,
    #[serde(default)]
    pub shadow_atlas: Option<String>,
    #[serde(default)]
    pub shadow_rect: Option<[u32; 4]>,
}

fn default_pivot_center() -> [f32; 2] {
    [0.5, 0.5]
}

fn default_white3() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}
fn default_white4_arr() -> [f32; 4] {
    [1.0, 1.0, 1.0, 1.0]
}

#[derive(Clone, Debug, Deserialize)]
pub struct SkinnedMeshVertexDoc {
    pub rest_pos: [f32; 2],
    #[serde(default)]
    pub uv: [f32; 2],
    #[serde(default = "default_white4_arr")]
    pub color: [f32; 4],
    pub bone_indices: [usize; 2],
    pub weights: [f32; 2],
}

#[derive(Clone, Debug, Deserialize)]
pub struct SkinnedMesh2dDoc {
    pub id: String,
    pub skeleton_id: String,
    #[serde(default)]
    pub atlas: Option<String>,
    pub vertices: Vec<SkinnedMeshVertexDoc>,
    pub indices: Vec<u32>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PropDoc {
    pub id: String,
    pub atlas: String,
    pub rect: [u32; 4],
    pub world_pos: [f32; 2],
    pub size: [f32; 2],
    pub foot_y: f32,
    #[serde(default)]
    pub autobump: Option<String>,
    #[serde(default)]
    pub foot_ratio: Option<f32>,
    #[serde(default)]
    pub collider_height: Option<f32>,
    #[serde(default)]
    pub effect: Option<SpriteEffect>,
    #[serde(default)]
    pub blend_mode: SpriteBlendMode,
    #[serde(default)]
    pub rotation: f32,
    #[serde(default = "default_pivot_center")]
    pub pivot: [f32; 2],
    #[serde(default)]
    pub normal_atlas: Option<String>,
    #[serde(default)]
    pub specular_atlas: Option<String>,
    #[serde(default)]
    pub auto_normal_strength: Option<f32>,
    #[serde(default)]
    pub specular_strength: Option<f32>,
    #[serde(default)]
    pub shininess: Option<f32>,
    #[serde(default)]
    pub occluder_box: Option<[f32; 4]>,
    #[serde(default)]
    pub custom_material: Option<CanvasMaterialSource>,
    #[serde(default)]
    pub material_params: [[f32; 4]; 4],
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TriggerDoc {
    pub id: String,
    pub min: [f32; 2],
    pub max: [f32; 2],
    #[serde(default)]
    pub base_elevation: f32,
    #[serde(default)]
    pub height: f32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DropDoc {
    pub id: String,
    pub atlas: String,
    pub rect: [u32; 4],
    pub world_pos: [f32; 2],
    pub size: [f32; 2],
    #[serde(default)]
    pub initial_vz: f32,
    #[serde(default = "default_restitution")]
    pub restitution: f32,
}

fn default_restitution() -> f32 {
    0.55
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CameraFxDoc {
    #[serde(default)]
    pub deadzone: [f32; 2],
    #[serde(default)]
    pub smooth_speed: Option<f32>,
    #[serde(default)]
    pub bounds: Option<[f32; 4]>,
    #[serde(default)]
    pub pixels_per_unit: Option<f32>,
    #[serde(default)]
    pub integer_zoom: bool,
    #[serde(default)]
    pub zoom: Option<f32>,
    #[serde(default)]
    pub max_shake_offset: Option<f32>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LightingDoc {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub time_of_day: Option<f32>,
    #[serde(default)]
    pub ambient: Option<[f32; 3]>,
    #[serde(default)]
    pub lights: Vec<PointLight2d>,
    #[serde(default)]
    pub occluders: Vec<LightOccluder2D>,
    #[serde(default)]
    pub day_night_curve: Option<DayNightCurve2D>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParticleDoc {
    pub id: String,
    #[serde(default)]
    pub preset: Option<ParticlePreset>,
    pub atlas: String,
    pub rect: [u32; 4],
    pub origin: [f32; 2],
    #[serde(default)]
    pub box_extents: Option<[f32; 2]>,
    #[serde(default)]
    pub rate: Option<f32>,
    #[serde(default)]
    pub seed: Option<u64>,
    #[serde(default)]
    pub initial_burst: Option<usize>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Game2dProjectDoc {
    pub schema: String,
    pub title: String,
    pub tilemap: String,
    pub camera: CameraDoc,
    #[serde(default)]
    pub viewport: Option<[u32; 2]>,
    pub player: PlayerDoc,
    #[serde(default)]
    pub props: Vec<PropDoc>,
    #[serde(default)]
    pub triggers: Vec<TriggerDoc>,
    #[serde(default)]
    pub drops: Vec<DropDoc>,
    #[serde(default)]
    pub camera_fx: Option<CameraFxDoc>,
    #[serde(default)]
    pub lighting: Option<LightingDoc>,
    #[serde(default)]
    pub particles: Vec<ParticleDoc>,
    #[serde(default)]
    pub anim_clips: BTreeMap<String, AnimClipDef>,
    #[serde(default)]
    pub paper_doll: Option<PaperDollRig>,
    #[serde(default)]
    pub nav_enabled: bool,
    #[serde(default)]
    pub initial_map: Option<String>,
    #[serde(default)]
    pub items: Vec<ItemDef>,
    #[serde(default)]
    pub recipes: Vec<CraftRecipe>,
    #[serde(default)]
    pub initial_inventory: Vec<ItemStack>,
    #[serde(default)]
    pub initial_gold: u64,
    #[serde(default)]
    pub warps: Vec<WarpPortal>,
    #[serde(default)]
    pub npcs: Vec<NpcAgent>,
    #[serde(default)]
    pub dialogues: BTreeMap<String, DialogueTree>,
    #[serde(default)]
    pub clock_start: Option<WorldClock>,
    #[serde(default)]
    pub machines: Vec<MachineInstance>,
    #[serde(default)]
    pub scene2d: Option<String>,
    #[serde(default)]
    pub track_anims: BTreeMap<String, AnimTrackClip>,
    #[serde(default)]
    pub input_map: Option<String>,
    #[serde(default)]
    pub hot_reload: bool,
    #[serde(default)]
    pub parallax: Vec<ParallaxLayer2d>,
    #[serde(default)]
    pub lines: Vec<Line2d>,
    #[serde(default)]
    pub polygons: Vec<Polygon2d>,
    #[serde(default)]
    pub nine_patches: Vec<NinePatchRect>,
    #[serde(default)]
    pub postfx: Option<PostFx2dConfig>,
    #[serde(default)]
    pub gpu_particles: Vec<GpuParticles2dConfig>,
    #[serde(default)]
    pub platformer: Option<PlatformerConfig>,
    #[serde(default)]
    pub solid_boxes: Vec<[f32; 4]>,
    #[serde(default)]
    pub one_way_platforms: Vec<OneWayPlatform2d>,
    #[serde(default)]
    pub slopes: Vec<SlopeSurface2d>,
    #[serde(default)]
    pub moving_platforms: Vec<MovingPlatform2d>,
    #[serde(default)]
    pub audio_emitters: Vec<AudioStreamPlayer2d>,
    #[serde(default)]
    pub skeletons: Vec<Skeleton2d>,
    #[serde(default)]
    pub nav_region: Option<NavPolygon2d>,
    #[serde(default)]
    pub nav_regions: Vec<NavPolygon2d>,
    #[serde(default)]
    pub nav_links: Vec<NavigationLink2D>,
    #[serde(default)]
    pub nav_obstacles: Vec<NavigationObstacle2D>,
    #[serde(default)]
    pub rvo_crowd: Option<RvoCrowd2d>,
    #[serde(default)]
    pub dsp_bus_preset: Option<String>,
    #[serde(default)]
    pub continuous_audio: Vec<AudioStreamPlayer2d>,
    #[serde(default)]
    pub i18n: Option<I18nTable>,
    #[serde(default)]
    pub rich_text_key: Option<String>,
    #[serde(default)]
    pub character_body: Option<CharacterBody2dConfig>,
    #[serde(default)]
    pub physics_areas: Vec<PhysicsArea2dSpec>,
    #[serde(default)]
    pub physics_bodies: Vec<BodySpec2d>,
    #[serde(default)]
    pub physics_joints: Vec<Joint2dSceneSpec>,
    #[serde(default)]
    pub canvas_layers: Vec<CanvasLayer2d>,
    #[serde(default)]
    pub canvas_group: Option<CanvasGroup2dConfig>,
    #[serde(default)]
    pub canvas_group_props: Vec<PropDoc>,
    #[serde(default)]
    pub refraction_props: Vec<PropDoc>,
    #[serde(default)]
    pub directional_lights: Vec<DirectionalLight2D>,
    #[serde(default)]
    pub multimesh_instances: Vec<MultiMesh2dInstance>,
    #[serde(default)]
    pub multimesh_wind: [f32; 2],
    #[serde(default)]
    pub gpu_sdf_enabled: bool,
    #[serde(default)]
    pub anim_tree: Option<AnimationTree2D>,
    #[serde(default)]
    pub paths: Vec<Path2D>,
    #[serde(default)]
    pub path_followers: Vec<PathFollow2D>,
    #[serde(default)]
    pub jiggle_chains: Vec<JiggleChain2d>,
    #[serde(default)]
    pub skinned_meshes: Vec<SkinnedMesh2dDoc>,
    #[serde(default)]
    pub render_baked_tile_overlays: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Joint2dSceneSpec {
    pub body_a_index: usize,
    pub body_b_index: usize,
    pub spec: Joint2dSpec,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Game2dAction {
    Move {
        dx: f32,
        dy: f32,
        steps: u32,
        #[serde(default = "default_dt")]
        dt: f32,
    },
    Jump {
        #[serde(default)]
        impulse: Option<f32>,
    },
    Step {
        steps: u32,
        #[serde(default = "default_dt")]
        dt: f32,
    },
    Raycast {
        origin: [f32; 2],
        dir: [f32; 2],
        max_toi: f32,
    },
    SetTimeOfDay {
        t: f32,
    },
    SetDayNightCurveTime {
        t: f32,
    },
    SetLightPos {
        index: usize,
        pos: [f32; 2],
    },
    SetShadowFilter {
        index: usize,
        filter: ShadowFilter2D,
        #[serde(default)]
        smooth: Option<f32>,
    },
    TriggerAnim {
        state: String,
        #[serde(default)]
        return_state: Option<String>,
    },
    AddTrauma {
        amount: f32,
    },
    BurstParticle {
        id: String,
        count: usize,
    },
    SetPaperDollTint {
        slot: PaperDollSlot,
        color: [f32; 4],
    },
    SetPlayerHitFlash {
        amount: f32,
        #[serde(default = "default_white3")]
        color: [f32; 3],
    },
    AdvanceClock {
        minutes: u32,
    },
    StepNpcs {
        steps: u32,
        #[serde(default = "default_dt")]
        dt: f32,
    },
    PickupItem {
        item_id: String,
        count: u32,
        #[serde(default)]
        quality: ItemQuality,
    },
    Craft {
        recipe_id: String,
    },
    ShipItem {
        item_id: String,
        count: u32,
    },
    SortInventory,
    StartMachine {
        id: String,
        output_id: String,
        output_count: u32,
        duration_minutes: u32,
    },
    CollectMachine {
        id: String,
    },
    SleepAndSave {
        save_file: String,
        #[serde(default)]
        weather_seed: u64,
    },
    VerifySave {
        save_file: String,
    },
    StartDialogue {
        npc_id: String,
    },
    ChooseDialogue {
        choice: usize,
    },
    CheckWarp,
    InstantiatePrefab {
        prefab: String,
        name: String,
        #[serde(default)]
        parent: Option<String>,
        #[serde(default)]
        overrides: Vec<NodeOverride>,
    },
    TweenNode {
        target: String,
        prop: TweenProp,
        #[serde(default)]
        from: Option<TweenValue>,
        to: TweenValue,
        duration: f32,
        #[serde(default)]
        trans: TransitionType,
        #[serde(default)]
        ease: EaseType,
    },
    PlayTrackAnim {
        name: String,
        #[serde(default)]
        backwards: bool,
    },
    EmitSignal {
        source: String,
        signal: String,
        #[serde(default)]
        payload: SignalPayload,
    },
    InjectInput {
        #[serde(default)]
        keys_down: Vec<String>,
        #[serde(default)]
        keys_up: Vec<String>,
        #[serde(default)]
        wheel_dir: i8,
        #[serde(default = "default_dt")]
        dt: f32,
    },
    InjectGamepad {
        snapshot: GamepadSnapshot,
        #[serde(default = "default_dt")]
        dt: f32,
    },
    TriggerHotReload,
    SetPostFx {
        config: PostFx2dConfig,
    },
    SetPropMaterialParams {
        prop_id: String,
        params: [[f32; 4]; 4],
    },
    PushTrailPoint {
        pos: [f32; 2],
    },
    MoveCamera {
        dx: f32,
        dy: f32,
    },
    StepPlatformer {
        ix: f32,
        #[serde(default)]
        jump: bool,
        #[serde(default)]
        drop_through: bool,
        steps: u32,
        #[serde(default = "default_dt")]
        dt: f32,
    },
    TriggerSpatialAudio {
        emitter_id: String,
    },
    StepSkeletonIk {
        skeleton_id: String,
        upper_idx: usize,
        lower_idx: usize,
        target: [f32; 2],
        #[serde(default = "default_bend_sign")]
        bend_sign: f32,
    },
    StepSkeletonFabrik {
        skeleton_id: String,
        chain: Vec<usize>,
        target: [f32; 2],
        #[serde(default = "default_fabrik_iters")]
        max_iters: usize,
    },
    StepNavCrowd {
        steps: u32,
        #[serde(default = "default_dt")]
        dt: f32,
    },
    AdvanceRichText {
        #[serde(default = "default_dt")]
        dt: f32,
        #[serde(default)]
        skip: bool,
    },
    SetLocale {
        locale: String,
        #[serde(default)]
        text_key: Option<String>,
    },
    StepCharacterBody {
        #[serde(default)]
        move_x: f32,
        #[serde(default)]
        move_y: f32,
        #[serde(default)]
        jump: bool,
        #[serde(default = "default_dt")]
        dt: f32,
        steps: u32,
    },
    ClickRichText {
        screen_x: f32,
        screen_y: f32,
    },
    SetCanvasGroupAlpha {
        alpha: f32,
    },
    SetDirectionalLight {
        index: usize,
        #[serde(default)]
        direction: Option<[f32; 2]>,
        #[serde(default)]
        intensity: Option<f32>,
        #[serde(default)]
        color: Option<[f32; 3]>,
        #[serde(default)]
        shadow_enabled: Option<bool>,
    },
    StepGpuParticles {
        #[serde(default = "default_dt")]
        dt: f32,
        steps: u32,
    },
    SetAnimTreeParam {
        name: String,
        value: [f32; 2],
    },
    TravelAnimState {
        state: String,
    },
    StepAnimTree {
        #[serde(default = "default_dt")]
        dt: f32,
        steps: u32,
    },
    StepPathFollow {
        #[serde(default = "default_dt")]
        dt: f32,
        steps: u32,
    },
    StepJiggle {
        #[serde(default = "default_dt")]
        dt: f32,
        steps: u32,
        #[serde(default)]
        wind: [f32; 2],
    },
    StepSkeletonCcd {
        skeleton_id: String,
        chain: Vec<usize>,
        target: [f32; 2],
        #[serde(default = "default_fabrik_iters")]
        max_iters: usize,
    },
    StepSpatialAudio {
        listener: [f32; 2],
        #[serde(default = "default_dt")]
        dt: f32,
    },
    ToggleNavObstacle {
        id: String,
        active: bool,
    },
    QueryNavMapPath {
        start: [f32; 2],
        goal: [f32; 2],
        #[serde(default = "default_layer_mask")]
        layer_mask: u32,
    },
    Capture {
        label: String,
    },
}

fn default_dt() -> f32 {
    1.0 / 60.0
}
fn default_bend_sign() -> f32 {
    1.0
}
fn default_fabrik_iters() -> usize {
    16
}
fn default_layer_mask() -> u32 {
    1
}

#[derive(Clone, Debug, Serialize)]
pub struct RaycastHitRecord {
    pub tag: String,
    pub point: [f32; 2],
    pub toi: f32,
}

#[derive(Clone, Debug, Serialize)]
pub struct Game2dReport {
    pub title: String,
    pub raw_solid_tiles: usize,
    pub merged_collider_count: usize,
    pub autobump_footprints: BTreeMap<String, [f32; 2]>,
    pub player_pos: [f32; 2],
    pub player_z: f32,
    pub peak_player_z: f32,
    pub triggered_sensors: Vec<String>,
    pub raycast_hits: Vec<Option<RaycastHitRecord>>,
    pub captures: Vec<CaptureRecord>,
    pub anim_notifies: Vec<AnimNotifyEvent>,
    pub active_particles: usize,
    pub camera_rect: [f32; 4],
    pub ambient_rgb: [f32; 3],
    pub paper_doll_layers_drawn: usize,
    pub clock_text: String,
    pub gold: u64,
    pub current_map: String,
    pub inventory_counts: BTreeMap<String, u32>,
    pub npc_positions: BTreeMap<String, [f32; 2]>,
    pub npc_paths_len: BTreeMap<String, usize>,
    pub dialogue_flags: Vec<String>,
    pub machines_ready: Vec<String>,
    pub save_verified: bool,
    pub scene_nodes: usize,
    pub signals_dispatched: Vec<DispatchedSignal>,
    pub active_tweens: usize,
    pub anim_player_clip: Option<String>,
    pub hot_reload_count: usize,
    pub input_vector: [f32; 2],
    pub shadow_occluder_count: usize,
    pub lit_normal_sprites_drawn: usize,
    pub custom_material_sprites_drawn: usize,
    pub gpu_particle_count: u32,
    pub vector_primitives_drawn: usize,
    pub postfx_enabled: bool,
    pub platformer_on_floor: bool,
    pub platformer_on_slope: bool,
    pub platformer_carried_by: Option<String>,
    pub spatial_audio_samples: Vec<(String, f64, f64)>,
    pub ik_end_effector_err: f32,
    pub nav_path_len: usize,
    pub rvo_min_clearance: f32,
    pub rich_text_visible: usize,
    pub rich_text_rendered: String,
    pub active_locale: String,
    pub char_on_floor: bool,
    pub char_on_wall: bool,
    pub char_on_ceiling: bool,
    pub char_floor_normal: [f32; 2],
    pub char_wall_normal: [f32; 2],
    pub char_active_area_bus: Option<String>,
    pub char_effective_gravity: [f32; 2],
    pub area_enter_events: usize,
    pub rich_text_glyphs_drawn: usize,
    pub rich_text_line_count: usize,
    pub clicked_url: Option<String>,
    pub canvas_layer_count: usize,
    pub canvas_group_alpha: f32,
    pub back_buffer_copies: u64,
    pub directional_light_count: usize,
    pub sdf_grid_size: u32,
    pub multimesh_drawn: usize,
    pub anim_tree_state: Option<String>,
    pub anim_tree_blend_weights: BTreeMap<String, f32>,
    pub path_follower_positions: Vec<[f32; 2]>,
    pub visible_notifiers_on_screen: usize,
    pub skinned_meshes_drawn: usize,
    pub jiggle_tip_pos: Option<[f32; 2]>,
    pub nav_map_path_len: usize,
    pub orca_agent_count: usize,
    pub dsp_reverb_tail_rms: f32,
    pub dsp_lpf_attenuation_db: f32,
    pub spatial_stream_tracks: Vec<(String, f32, f32)>,
    pub vfs_source_kind: String,
    pub vfs_entry_count: usize,
    pub baked_physics_polys: usize,
    pub baked_nav_polys: usize,
    pub baked_occluder_polys: usize,
    pub scene_tile_instances: usize,
}

struct DropRuntime {
    atlas: String,
    rect: [u32; 4],
    world_pos: [f32; 2],
    size: [f32; 2],
    elev: ElevationState,
}

pub struct Window2dSession {
    pub root: PathBuf,
    pub title: String,
    pub map: TileMapV2,
    pub cam: TileMapV2Camera,
    pub viewport: [u32; 2],
    pub physics: PhysicsWorld2d,
    pub player_body: BodyId2d,
    pub player_elev: ElevationState,
    pub player_doc: PlayerDoc,
    pub peak_player_z: f32,
    pub elapsed_sec: f32,
    pub raw_solid_tiles: usize,
    pub merged_collider_count: usize,
    pub autobump_footprints: BTreeMap<String, [f32; 2]>,
    props: Vec<PropDoc>,
    drops: Vec<DropRuntime>,
    sensor_names: BTreeMap<BodyId2d, String>,
    triggered_sensors: BTreeSet<String>,
    raycast_hits: Vec<Option<RaycastHitRecord>>,
    camera_fx_enabled: bool,
    pub camera2d: Camera2d,
    pub lighting_enabled: bool,
    pub modulate: CanvasModulate,
    pub lights: Vec<PointLight2d>,
    pub occluders: Vec<LightOccluder2D>,
    pub day_night_curve: Option<DayNightCurve2D>,
    atlas_images: BTreeMap<String, ImageData>,
    lit_normal_sprites_drawn: usize,
    emitters: BTreeMap<String, ParticleEmitter2d>,
    pub anim_graph: Option<SpriteAnimGraph>,
    pub paper_doll: Option<PaperDollRig>,
    pub anim_notifies: Vec<AnimNotifyEvent>,
    player_hit_flash: Option<(f32, [f32; 3])>,
    paper_doll_layers_drawn: usize,
    pub current_map: String,
    pub nav_grids: BTreeMap<String, AStarGrid2d>,
    pub item_registry: ItemRegistry,
    pub crafting_book: CraftingBook,
    pub backpack: Container,
    pub shipping_bin: Container,
    pub clock: WorldClock,
    pub gold: u64,
    pub warps: Vec<WarpPortal>,
    pub npcs: Vec<NpcAgent>,
    pub dialogues: BTreeMap<String, DialogueTree>,
    pub active_dialogue: Option<DialogueSession>,
    pub dialogue_flags: BTreeSet<String>,
    pub machines: Vec<MachineInstance>,
    pub save_verified: bool,
    pub scene_tree: SceneTree2D,
    pub signal_bus: SignalBus2D,
    pub tween_mgr: TweenManager,
    pub track_anim_player: AnimationPlayer2D,
    pub input_state: InputState2D,
    input_map_rel: Option<String>,
    pub hot_watcher: Option<HotReloadWatcher>,
    pub hot_reload_count: usize,
    renderer: Option<TileMapV2Renderer>,
    fx_pipeline: Option<SpriteFxPipeline>,
    lighting_pass: Option<Lighting2dPass>,
    lit_pipeline: Option<LitSprite2dPipeline>,
    parallax_layers: Vec<ParallaxLayer2d>,
    lines: Vec<Line2d>,
    polygons: Vec<Polygon2d>,
    nine_patches: Vec<NinePatchRect>,
    trail: Trail2d,
    postfx_cfg: PostFx2dConfig,
    postfx_pass: Option<PostFx2dPass>,
    custom_mat_cache: HashMap<CanvasMaterialSource, CanvasMaterial2D>,
    vector_pipeline: Option<Vector2dPipeline>,
    gpu_particle_configs: Vec<GpuParticles2dConfig>,
    gpu_particle_systems: Vec<GpuParticles2dSystem>,
    custom_material_sprites_drawn: usize,
    vector_primitives_drawn: usize,
    pub platformer_body: Option<PlatformerBody2d>,
    pub solid_boxes: Vec<[f32; 4]>,
    pub one_way_platforms: Vec<OneWayPlatform2d>,
    pub slopes: Vec<SlopeSurface2d>,
    pub moving_platforms: Vec<MovingPlatform2d>,
    pub audio_emitters: Vec<AudioStreamPlayer2d>,
    pub audio_engine: AudioEngine,
    pub spatial_audio_samples: Vec<(String, f64, f64)>,
    pub skeletons: Vec<Skeleton2d>,
    pub nav_region: Option<NavigationRegion2d>,
    pub nav_map: Option<NavigationMap2d>,
    pub nav_polygon_holes: Vec<Vec<[f32; 2]>>,
    pub nav_obstacles: Vec<NavigationObstacle2D>,
    pub queried_nav_map_path: Vec<[f32; 2]>,
    pub rvo_crowd: Option<RvoCrowd2d>,
    pub dsp_bus_preset: Option<String>,
    pub spatial_stream_tracks: Vec<(String, f32, f32)>,
    pub i18n: I18nTable,
    pub rich_text: Option<RichTextLabelState>,
    pub rich_text_key: Option<String>,
    pub ik_end_effector_err: f32,
    pub character_body: Option<CharacterBody2d>,
    dynamic_text: Option<DynamicTextRenderer>,
    last_rich_text_layout: Option<RichTextLayoutOutput>,
    clicked_url: Option<String>,
    rich_text_glyphs_drawn: usize,
    area_enter_events: usize,
    physics_body_visuals: Vec<(BodySpec2d, BodyId2d)>,
    pub canvas_layers: Vec<CanvasLayer2d>,
    pub canvas_group: CanvasGroup2dConfig,
    pub canvas_group_props: Vec<PropDoc>,
    pub refraction_props: Vec<PropDoc>,
    pub directional_lights: Vec<DirectionalLight2D>,
    pub multimesh_instances: Vec<MultiMesh2dInstance>,
    pub multimesh_wind: [f32; 2],
    pub gpu_sdf_enabled: bool,
    canvas_group_pass: Option<CanvasGroup2dPass>,
    back_buffer_copy: Option<BackBufferCopy2d>,
    multimesh_pipeline: Option<MultiMesh2dPipeline>,
    gpu_sdf_pass: Option<GpuSdf2dPass>,
    multimesh_drawn: usize,
    sdf_grid_size: u32,
    pub anim_tree: Option<AnimationTree2D>,
    pub paths: Vec<Path2D>,
    pub path_followers: Vec<PathFollow2D>,
    pub path_follower_positions: Vec<[f32; 2]>,
    pub jiggle_chains: Vec<JiggleChain2d>,
    pub skinned_meshes: Vec<SkinnedMesh2dDoc>,
    skinned_deformers: Vec<SkeletonMeshDeformer2d>,
    skinned_pipeline: Option<SkinnedMesh2dPipeline>,
    skinned_meshes_drawn: usize,
    visible_notifiers_on_screen: usize,
    asset_source: Box<dyn AssetSource>,
    pub baked_physics_polys: Vec<Vec<[f32; 2]>>,
    pub baked_nav_polys: Vec<NavPolygon2d>,
    pub baked_occluder_polys: Vec<Vec<[f32; 2]>>,
    pub scene_tile_instances: Vec<(String, [f32; 2])>,
    pub render_baked_tile_overlays: bool,
}

impl Window2dSession {
    pub fn load(project_dir: &Path) -> Result<Self, String> {
        Self::load_from_source(Box::new(DirAssetSource::new(project_dir)))
    }

    pub fn load_pck(pck_path: &Path) -> Result<Self, String> {
        let pck = PckAssetSource::from_file(pck_path)?;
        Self::load_from_source(Box::new(pck))
    }

    pub fn read_asset_bytes(&self, rel_path: &str) -> Result<Vec<u8>, String> {
        self.asset_source.read_bytes(rel_path)
    }

    pub fn load_from_source(source: Box<dyn AssetSource>) -> Result<Self, String> {
        let root_buf = source
            .root_path()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        let project_dir = root_buf.as_path();
        let bytes = source
            .read_bytes("project.json")
            .map_err(|e| format!("game2d.project: {e}"))?;
        let doc: Game2dProjectDoc =
            serde_json::from_slice(&bytes).map_err(|e| format!("game2d.project: {e}"))?;
        if doc.schema != GAME2D_SCHEMA && doc.schema != GAME2D_V2_SCHEMA {
            return Err(format!(
                "game2d.schema: expected {GAME2D_SCHEMA} or {GAME2D_V2_SCHEMA}, got {}",
                doc.schema
            ));
        }
        if !is_safe_relative(&doc.tilemap) {
            return Err(format!("game2d.path: unsafe tilemap path {:?}", doc.tilemap));
        }

        let map = TileMapV2::load_from_source(source.as_ref(), &doc.tilemap)?;
        let baked_physics_polys = map.bake_physics_polygons();
        let baked_nav_polys = map.bake_nav_polygons();
        let baked_occluder_polys = map.bake_occluder_polygons();
        let scene_tile_instances = map.collect_scene_instances();

        let mut atlas_images: BTreeMap<String, ImageData> = BTreeMap::new();
        for atlas in map.tileset().atlases() {
            let raw = source
                .read_bytes(&atlas.path)
                .map_err(|e| format!("game2d.atlas {}: {e}", atlas.path))?;
            let sha = sha256_hex(&raw);
            if let Some(exp) = &atlas.sha256 {
                if &sha != exp {
                    return Err(format!("game2d.atlas sha256 mismatch for {}", atlas.id));
                }
            }
            let img = decode_png_bytes(&raw, &sha)?;
            atlas_images.insert(atlas.id.clone(), img);
        }

        let mut physics = PhysicsWorld2d::new([0.0, 0.0]);
        let player_body = physics.add_body(BodySpec2d {
            kind: BodyKind2d::Kinematic,
            pos: doc.player.spawn,
            shape: ColliderShape2d::Circle {
                radius: doc.player.radius,
            },
            is_sensor: false,
            base_elevation: 0.0,
            height: 1.0,
            tag: "player".into(),
        })?;
        let mut physics_body_visuals = Vec::with_capacity(doc.physics_bodies.len());
        let mut extra_body_ids = Vec::with_capacity(doc.physics_bodies.len());
        for spec in &doc.physics_bodies {
            let bid = physics.add_body(spec.clone())?;
            extra_body_ids.push(bid);
            physics_body_visuals.push((spec.clone(), bid));
        }
        for j in &doc.physics_joints {
            if let (Some(&ba), Some(&bb)) = (
                extra_body_ids.get(j.body_a_index),
                extra_body_ids.get(j.body_b_index),
            ) {
                physics.add_joint(ba, bb, j.spec.clone())?;
            }
        }
        for area in &doc.physics_areas {
            physics.add_area(area.clone())?;
        }
        let character_body = doc
            .character_body
            .map(|cfg| CharacterBody2d::new(player_body, doc.player.spawn, cfg));

        // Merge solid tile cells per (layer_elevation, collider_height) group.
        let mut groups: BTreeMap<(i32, i32), Vec<[i32; 2]>> = BTreeMap::new();
        let mut raw_solid_tiles = 0usize;
        let ([min_cx, min_cy], [max_cx, max_cy]) = find_occupied_bounds(&map);
        for (layer_idx, layer) in map.layers().iter().enumerate() {
            for cy in min_cy..=max_cy {
                for cx in min_cx..=max_cx {
                    if let Some(cell) = map.get_tile(layer_idx, cx, cy) {
                        if let Some(def) = map.tileset().tile(cell.tile_id) {
                            if def.solid {
                                raw_solid_tiles += 1;
                                let h_milli = (def.collider_height * 1000.0).round() as i32;
                                let elev = i32::from(layer.elevation) + i32::from(def.elevation);
                                groups.entry((elev, h_milli)).or_default().push([cx, cy]);
                            }
                        }
                    }
                }
            }
        }
        let mut merged_collider_count = 0usize;
        let proj = map.projection();
        for ((elev, h_milli), cells) in groups {
            let rects = merge_solid_cells(&cells);
            merged_collider_count += rects.len();
            physics.add_merged_tile_colliders(
                &rects,
                proj.tile_w,
                proj.tile_h,
                elev as f32,
                h_milli as f32 / 1000.0,
                "tile_solid",
            )?;
        }

        // AutoBump props.
        let mut autobump_footprints = BTreeMap::new();
        for prop in &doc.props {
            if let Some(mode_str) = prop.autobump.as_deref() {
                let img = atlas_images
                    .get(&prop.atlas)
                    .ok_or_else(|| format!("game2d.prop: unknown atlas {:?}", prop.atlas))?;
                let cfg = match mode_str {
                    "footprint" => AutoBumpConfig {
                        mode: AutoBumpMode::TopDownFootprint {
                            foot_ratio: prop.foot_ratio.unwrap_or(0.30),
                        },
                        alpha_threshold: 16,
                        padding_px: 0.0,
                    },
                    "silhouette" => AutoBumpConfig::silhouette_default(),
                    other => return Err(format!("game2d.prop: unknown autobump mode {other:?}")),
                };
                let res = autobump_rect(img, prop.rect, &cfg)?;
                if let BumpShape::Aabb { min, max } = &res.shape {
                    autobump_footprints.insert(
                        prop.id.clone(),
                        [max[0] - min[0], max[1] - min[1]],
                    );
                }
                physics.add_autobump_body(
                    prop.world_pos,
                    prop.size,
                    &res.shape,
                    0.0,
                    prop.collider_height.unwrap_or(0.0),
                    &prop.id,
                )?;
            }
        }

        // Sensors.
        let mut sensor_names = BTreeMap::new();
        for trig in &doc.triggers {
            let hw = ((trig.max[0] - trig.min[0]).abs() * 0.5).max(0.05);
            let hh = ((trig.max[1] - trig.min[1]).abs() * 0.5).max(0.05);
            let cx = (trig.min[0] + trig.max[0]) * 0.5;
            let cy = (trig.min[1] + trig.max[1]) * 0.5;
            let sid = physics.add_body(BodySpec2d {
                kind: BodyKind2d::Static,
                pos: [cx, cy],
                shape: ColliderShape2d::Box {
                    half_extents: [hw, hh],
                },
                is_sensor: true,
                base_elevation: trig.base_elevation,
                height: trig.height,
                tag: trig.id.clone(),
            })?;
            sensor_names.insert(sid, trig.id.clone());
        }

        let drops = doc
            .drops
            .iter()
            .map(|d| {
                let mut elev = ElevationState::new(0.0).with_restitution(d.restitution);
                if d.initial_vz > 0.0 {
                    elev.vz = d.initial_vz;
                    elev.grounded = false;
                }
                DropRuntime {
                    atlas: d.atlas.clone(),
                    rect: d.rect,
                    world_pos: d.world_pos,
                    size: d.size,
                    elev,
                }
            })
            .collect();

        let clear = doc.camera.clear_color.unwrap_or([0.08, 0.1, 0.12, 1.0]);
        let cam = TileMapV2Camera {
            left: doc.camera.left,
            top: doc.camera.top,
            width: doc.camera.width,
            height: doc.camera.height,
            clear_color: wgpu::Color {
                r: clear[0],
                g: clear[1],
                b: clear[2],
                a: clear[3],
            },
        };
        let viewport = doc.viewport.unwrap_or([640, 360]);

        let camera_fx_enabled = doc.camera_fx.is_some();
        let mut camera2d = Camera2d {
            position: [
                doc.camera.left + doc.camera.width * 0.5,
                doc.camera.top + doc.camera.height * 0.5,
            ],
            view_size: [doc.camera.width, doc.camera.height],
            ..Default::default()
        };
        if let Some(cfx) = &doc.camera_fx {
            camera2d.deadzone = cfx.deadzone;
            if let Some(sp) = cfx.smooth_speed {
                camera2d.smooth_speed = sp;
            }
            camera2d.bounds = cfx.bounds;
            camera2d.pixels_per_unit = cfx.pixels_per_unit;
            camera2d.integer_zoom = cfx.integer_zoom;
            if let Some(z) = cfx.zoom {
                camera2d.zoom = z;
            }
            if let Some(m) = cfx.max_shake_offset {
                camera2d.max_shake_offset = m;
            }
            camera2d.snap_to(doc.player.spawn);
        }

        let (lighting_enabled, modulate, lights, mut occluders, day_night_curve) =
            if let Some(ld) = &doc.lighting {
                let curve = ld.day_night_curve.clone();
                let m = if let Some(t) = ld.time_of_day {
                    let ambient = if let Some(c) = &curve {
                        c.sample(t).ambient
                    } else {
                        CanvasModulate::from_time_of_day(t).ambient
                    };
                    CanvasModulate {
                        enabled: ld.enabled,
                        ambient,
                    }
                } else {
                    CanvasModulate {
                        enabled: ld.enabled,
                        ambient: ld.ambient.unwrap_or([1.0, 1.0, 1.0]),
                    }
                };
                (ld.enabled, m, ld.lights.clone(), ld.occluders.clone(), curve)
            } else {
                (false, CanvasModulate::default(), Vec::new(), Vec::new(), None)
            };
        for prop in &doc.props {
            if let Some([min_x, min_y, max_x, max_y]) = prop.occluder_box {
                occluders.push(LightOccluder2D::rect(
                    &prop.id,
                    [min_x.min(max_x), min_y.min(max_y)],
                    [min_x.max(max_x), min_y.max(max_y)],
                ));
            }
        }

        for (idx, poly) in baked_occluder_polys.iter().enumerate() {
            occluders.push(LightOccluder2D::polygon(format!("tile_occ_{idx}"), poly.clone()));
        }

        let mut emitters = BTreeMap::new();
        for pd in &doc.particles {
            let preset = pd.preset.unwrap_or(ParticlePreset::Petals);
            let mut cfg = ParticleEmitterConfig::preset(preset, &pd.atlas, pd.rect, pd.origin);
            if let Some(ext) = pd.box_extents {
                cfg.box_extents = ext;
            }
            if let Some(rate) = pd.rate {
                cfg.rate = rate;
            }
            if let Some(seed) = pd.seed {
                cfg.seed = seed;
            }
            let mut em = ParticleEmitter2d::new(cfg);
            if let Some(b) = pd.initial_burst {
                em.burst(b);
            }
            emitters.insert(pd.id.clone(), em);
        }

        let anim_graph = if doc.anim_clips.is_empty() {
            None
        } else {
            let mut g = SpriteAnimGraph::new("idle");
            for (k, v) in doc.anim_clips {
                g.add_clip(k, v);
            }
            Some(g)
        };

        let current_map = doc.initial_map.unwrap_or_else(|| "main".to_string());
        let mut nav_grids = BTreeMap::new();
        if doc.nav_enabled || !doc.npcs.is_empty() {
            let grid_min = [min_cx.min(0), min_cy.min(0)];
            let grid_max = [max_cx.max(min_cx + 1), max_cy.max(min_cy + 1)];
            let grid = AStarGrid2d::from_tilemap_v2(&map, grid_min, grid_max, false);
            nav_grids.insert(current_map.clone(), grid);
        }
        let mut item_registry = ItemRegistry::new();
        for def in doc.items {
            item_registry.register(def);
        }
        let mut crafting_book = CraftingBook::new();
        for rec in doc.recipes {
            crafting_book.add_recipe(rec);
        }
        let mut backpack = Container::new_backpack();
        for st in doc.initial_inventory {
            backpack.add_item(&st.item_id, st.count, st.quality, &item_registry);
        }
        let clock = doc.clock_start.unwrap_or_default();

        let mut scene_tree = SceneTree2D::new();
        let mut signal_bus = SignalBus2D::new();
        if let Some(scene_rel) = &doc.scene2d {
            if !is_safe_relative(scene_rel) {
                return Err(format!("game2d.path: unsafe scene2d path {scene_rel:?}"));
            }
            let scene_bytes = source.read_bytes(scene_rel)?;
            let scene_doc = SceneDoc2D::from_json_bytes(&scene_bytes)?;
            let scene_parent = Path::new(scene_rel)
                .parent()
                .and_then(|p| p.to_str())
                .unwrap_or("");
            scene_tree.load_scene_doc(
                &scene_doc,
                |prefab_rel| {
                    if !is_safe_relative(prefab_rel) {
                        return Err(format!("unsafe prefab path {prefab_rel:?}"));
                    }
                    let joined = if scene_parent.is_empty() || source.exists(prefab_rel) {
                        prefab_rel.to_string()
                    } else {
                        format!("{scene_parent}/{prefab_rel}")
                    };
                    let pb = source.read_bytes(&joined)?;
                    Prefab2D::from_json_bytes(&pb)
                },
                &mut signal_bus,
            )?;
        }
        for (idx, (sc_path, sc_pos)) in scene_tile_instances.iter().enumerate() {
            if let Ok(pb) = source.read_bytes(sc_path) {
                if let Ok(pf) = Prefab2D::from_json_bytes(&pb) {
                    let _ = scene_tree.instantiate_prefab(
                        &pf,
                        Some(&format!("tile_scene_{idx}")),
                        None,
                        &[],
                        &mut signal_bus,
                    );
                } else {
                    let _ = scene_tree.spawn(
                        format!("tile_scene_{idx}"),
                        None,
                        agp::scene2d::Transform2D::from_pos(sc_pos[0], sc_pos[1]),
                        NodeKind2D::Node2D,
                    );
                }
            }
        }
        let scene_owner = scene_tree.roots().first().copied().unwrap_or(NodeId::INVALID);
        let mut track_anim_player = AnimationPlayer2D::new(scene_owner);
        for (k, clip) in doc.track_anims {
            track_anim_player.add_clip(k, clip);
        }

        let input_map_doc = if let Some(im_rel) = &doc.input_map {
            if !is_safe_relative(im_rel) {
                return Err(format!("game2d.path: unsafe input_map path {im_rel:?}"));
            }
            let im_bytes = source.read_bytes(im_rel)?;
            InputMapDoc::from_json_bytes(&im_bytes)?
        } else {
            InputMapDoc::default_rpg_and_platform()
        };
        let input_state = InputState2D::new(input_map_doc);
        let hot_watcher = if doc.hot_reload && source.root_path().is_some() {
            Some(HotReloadWatcher::with_project_root(project_dir))
        } else {
            None
        };

        let mut nav_polygon_holes = Vec::new();
        if let Some(poly) = &doc.nav_region {
            nav_polygon_holes.extend(poly.holes.clone());
        }
        for poly in &doc.nav_regions {
            nav_polygon_holes.extend(poly.holes.clone());
        }
        let nav_map = if !doc.nav_regions.is_empty() {
            Some(NavigationMap2d::from_docs(
                &doc.nav_regions,
                doc.nav_links,
                doc.nav_obstacles.clone(),
            )?)
        } else {
            None
        };
        let nav_region = match doc.nav_region {
            Some(poly) => Some(NavigationRegion2d::from_nav_polygon(&poly)?),
            None => nav_map.as_ref().and_then(|m| m.first_region().cloned()),
        };
        let mut audio_engine = AudioEngine::new_mock(44100);
        if let Some(preset_name) = &doc.dsp_bus_preset {
            let eff = match preset_name.as_str() {
                "cave_reverb" => BusEffectPreset::CaveReverb,
                "water_damp" | "underwater" => BusEffectPreset::UnderwaterLowpass,
                _ => BusEffectPreset::Dry,
            };
            audio_engine.set_bus_effect(AudioBus::Sfx, eff);
            audio_engine.set_bus_effect(AudioBus::Ambience, eff);
            audio_engine.dsp_graph.set_bus_effect(AudioBus::Sfx, eff);
            audio_engine.dsp_graph.set_bus_effect(AudioBus::Ambience, eff);
        }
        for em in &doc.continuous_audio {
            audio_engine
                .spatial_streams
                .insert(em.id.clone(), SpatialStreamHandle::new(em.clone(), true));
        }
        let i18n = doc.i18n.unwrap_or_default();
        let rich_text = doc.rich_text_key.as_deref().map(|k| {
            let txt = i18n.tr(k);
            RichTextLabelState::new(txt, [0.95, 0.96, 1.0, 1.0], 24.0)
        });
        let player_spawn = doc.player.spawn;
        Ok(Self {
            root: project_dir.to_path_buf(),
            title: doc.title,
            map,
            cam,
            viewport,
            physics,
            player_body,
            player_elev: ElevationState::new(0.0),
            player_doc: doc.player,
            peak_player_z: 0.0,
            elapsed_sec: 0.0,
            raw_solid_tiles,
            merged_collider_count,
            autobump_footprints,
            props: doc.props,
            drops,
            sensor_names,
            triggered_sensors: BTreeSet::new(),
            raycast_hits: Vec::new(),
            camera_fx_enabled,
            camera2d,
            lighting_enabled,
            modulate,
            lights,
            occluders,
            day_night_curve,
            atlas_images,
            lit_normal_sprites_drawn: 0,
            emitters,
            anim_graph,
            paper_doll: doc.paper_doll,
            anim_notifies: Vec::new(),
            player_hit_flash: None,
            paper_doll_layers_drawn: 0,
            current_map,
            nav_grids,
            item_registry,
            crafting_book,
            backpack,
            shipping_bin: Container::new_shipping_bin(),
            clock,
            gold: doc.initial_gold,
            warps: doc.warps,
            npcs: doc.npcs,
            dialogues: doc.dialogues,
            active_dialogue: None,
            dialogue_flags: BTreeSet::new(),
            machines: doc.machines,
            save_verified: false,
            scene_tree,
            signal_bus,
            tween_mgr: TweenManager::new(),
            track_anim_player,
            input_state,
            input_map_rel: doc.input_map,
            hot_watcher,
            hot_reload_count: 0,
            renderer: None,
            fx_pipeline: None,
            lighting_pass: None,
            lit_pipeline: None,
            parallax_layers: doc.parallax,
            lines: doc.lines,
            polygons: doc.polygons,
            nine_patches: doc.nine_patches,
            trail: Trail2d::new(
                24,
                0.85,
                0.28,
                0.02,
                [0.45, 0.92, 1.0, 0.95],
                [0.45, 0.92, 1.0, 0.0],
            ),
            postfx_cfg: doc.postfx.unwrap_or_default(),
            postfx_pass: None,
            custom_mat_cache: HashMap::new(),
            vector_pipeline: None,
            gpu_particle_configs: doc.gpu_particles,
            gpu_particle_systems: Vec::new(),
            custom_material_sprites_drawn: 0,
            vector_primitives_drawn: 0,
            platformer_body: doc
                .platformer
                .map(|cfg| PlatformerBody2d::new(player_spawn, cfg)),
            solid_boxes: doc.solid_boxes,
            one_way_platforms: doc.one_way_platforms,
            slopes: doc.slopes,
            moving_platforms: doc.moving_platforms,
            audio_emitters: doc.audio_emitters,
            audio_engine,
            spatial_audio_samples: Vec::new(),
            skinned_deformers: doc
                .skinned_meshes
                .iter()
                .map(|m| {
                    let bind = doc
                        .skeletons
                        .iter()
                        .find(|s| s.id == m.skeleton_id)
                        .map_or_else(Vec::new, |s| s.world_poses());
                    SkeletonMeshDeformer2d {
                        vertices: m
                            .vertices
                            .iter()
                            .map(|v| SkinVertex2d {
                                rest_pos: v.rest_pos,
                                bone_indices: v.bone_indices,
                                weights: v.weights,
                            })
                            .collect(),
                        bind_poses: bind,
                    }
                })
                .collect(),
            skeletons: doc.skeletons,
            nav_region,
            nav_map,
            nav_polygon_holes,
            nav_obstacles: doc.nav_obstacles,
            queried_nav_map_path: Vec::new(),
            rvo_crowd: doc.rvo_crowd,
            dsp_bus_preset: doc.dsp_bus_preset,
            spatial_stream_tracks: Vec::new(),
            i18n,
            rich_text,
            rich_text_key: doc.rich_text_key,
            ik_end_effector_err: 0.0,
            character_body,
            dynamic_text: None,
            last_rich_text_layout: None,
            clicked_url: None,
            rich_text_glyphs_drawn: 0,
            area_enter_events: 0,
            physics_body_visuals,
            canvas_layers: {
                let mut l = doc.canvas_layers;
                sort_canvas_layers(&mut l);
                l
            },
            canvas_group: doc.canvas_group.unwrap_or_default(),
            canvas_group_props: doc.canvas_group_props,
            refraction_props: doc.refraction_props,
            directional_lights: doc.directional_lights,
            multimesh_instances: doc.multimesh_instances,
            multimesh_wind: doc.multimesh_wind,
            gpu_sdf_enabled: doc.gpu_sdf_enabled,
            canvas_group_pass: None,
            back_buffer_copy: None,
            multimesh_pipeline: None,
            gpu_sdf_pass: None,
            multimesh_drawn: 0,
            sdf_grid_size: 0,
            anim_tree: doc.anim_tree,
            paths: {
                let mut ps = doc.paths;
                for p in &mut ps {
                    p.curve.bake(16);
                }
                ps
            },
            path_followers: doc.path_followers,
            path_follower_positions: Vec::new(),
            jiggle_chains: doc.jiggle_chains,
            skinned_meshes: doc.skinned_meshes,
            skinned_pipeline: None,
            skinned_meshes_drawn: 0,
            visible_notifiers_on_screen: 0,
            asset_source: source,
            baked_physics_polys,
            baked_nav_polys,
            baked_occluder_polys,
            scene_tile_instances,
            render_baked_tile_overlays: doc.render_baked_tile_overlays,
        })
    }

    pub fn jump(&mut self, impulse: Option<f32>) -> bool {
        self.player_elev
            .jump(impulse.unwrap_or(self.player_doc.jump_impulse))
    }

    pub fn hot_reload(&mut self) -> Result<ReloadDelta, String> {
        if self.asset_source.root_path().is_none() {
            return Ok(ReloadDelta::default());
        }
        let watcher = self
            .hot_watcher
            .get_or_insert_with(|| HotReloadWatcher::with_project_root(&self.root));
        let delta = watcher.poll()?;
        if let Some(im_rel) = &self.input_map_rel {
            if let Ok(bytes) = self.asset_source.read_bytes(im_rel) {
                if let Ok(doc) = InputMapDoc::from_json_bytes(&bytes) {
                    self.input_state.reload_map(doc);
                }
            }
        }
        if !delta.is_empty() {
            self.hot_reload_count += 1;
        }
        Ok(delta)
    }

    pub fn step_player(&mut self, input_dx: f32, input_dy: f32, dt: f32) -> Result<(), String> {
        self.elapsed_sec += dt;
        self.player_elev.step(dt, 0.0);
        self.peak_player_z = self.peak_player_z.max(self.player_elev.z);

        let len2 = input_dx * input_dx + input_dy * input_dy;
        let (ndx, ndy) = if len2 > 1e-6 {
            let inv = 1.0 / len2.sqrt();
            (input_dx * inv, input_dy * inv)
        } else {
            (0.0, 0.0)
        };
        let desired = [
            ndx * self.player_doc.speed * dt,
            ndy * self.player_doc.speed * dt,
        ];
        let mv = self
            .physics
            .move_character_2d(self.player_body, desired, self.player_elev.z, dt)?;
        for sid in mv.overlapping_sensors {
            if let Some(name) = self.sensor_names.get(&sid) {
                self.triggered_sensors.insert(name.clone());
            }
        }
        for drop in &mut self.drops {
            drop.elev.step(dt, 0.0);
        }
        if let Some(ppos) = self.physics.body_pos(self.player_body) {
            if self.camera_fx_enabled {
                self.camera2d.follow(ppos, dt);
                self.cam = self.camera2d.to_tilemap_camera(self.cam.clear_color);
            }
        }
        if let Some(g) = &mut self.anim_graph {
            if let Some(dir) = FacingDir::from_delta(ndx, ndy, true) {
                g.facing = dir;
            }
            if g.return_state.is_none() {
                if len2 > 1e-6 {
                    g.set_state("walk", None);
                } else {
                    g.set_state("idle", None);
                }
            }
            let evs = g.step(dt);
            self.anim_notifies.extend(evs);
        }
        for em in self.emitters.values_mut() {
            em.step(dt);
        }
        self.trail.step(dt);
        self.scene_tree.step(dt, &mut self.signal_bus);
        self.tween_mgr
            .step(dt, &mut self.scene_tree, &mut self.signal_bus);
        self.track_anim_player
            .step(dt, &mut self.scene_tree, &mut self.signal_bus);
        Ok(())
    }

    fn has_custom_mat_prop(p: &PropDoc) -> bool {
        p.custom_material.is_some()
    }

    fn has_lit_prop(p: &PropDoc) -> bool {
        !Self::has_custom_mat_prop(p)
            && (p.normal_atlas.is_some()
                || p.specular_atlas.is_some()
                || p.auto_normal_strength.is_some())
    }

    fn has_fx_prop(p: &PropDoc) -> bool {
        !Self::has_lit_prop(p)
            && !Self::has_custom_mat_prop(p)
            && (p.effect.is_some()
                || p.rotation.abs() > 1e-4
                || p.blend_mode != SpriteBlendMode::Alpha)
    }

    fn build_entities(&self) -> Vec<TileMapV2Entity> {
        let mut ents = Vec::new();
        let elev_scale = self.map.projection().elev_scale;
        for prop in &self.props {
            if !Self::has_fx_prop(prop) && !Self::has_lit_prop(prop) && !Self::has_custom_mat_prop(prop) {
                ents.push(TileMapV2Entity {
                    atlas: prop.atlas.clone(),
                    rect: prop.rect,
                    world_pos: prop.world_pos,
                    size: prop.size,
                    foot_y: prop.foot_y,
                    flip_x: false,
                    color: [1.0; 4],
                });
            }
        }
        if let Some(ppos) = self.physics.body_pos(self.player_body) {
            if let (Some(sa), Some(sr)) = (
                self.player_doc.shadow_atlas.as_ref(),
                self.player_doc.shadow_rect,
            ) {
                let (s_scale, s_alpha) = project_shadow_scale(self.player_elev.z, 0.0);
                ents.push(TileMapV2Entity {
                    atlas: sa.clone(),
                    rect: sr,
                    world_pos: [ppos[0], ppos[1] - 0.04],
                    size: [
                        self.player_doc.size[0] * 0.75 * s_scale,
                        self.player_doc.size[1] * 0.35 * s_scale,
                    ],
                    foot_y: ppos[1] - 0.05,
                    flip_x: false,
                    color: [1.0, 1.0, 1.0, 0.72 * s_alpha],
                });
            }
            if self.paper_doll.is_none() && self.player_hit_flash.is_none() {
                let (rect, flip_x) = if let Some(s) = self.anim_graph.as_ref().and_then(|g| g.sample()) {
                    (s.rect, s.flip_x)
                } else {
                    (self.player_doc.rect, false)
                };
                ents.push(TileMapV2Entity {
                    atlas: self.player_doc.atlas.clone(),
                    rect,
                    world_pos: [
                        ppos[0],
                        ppos[1] - self.player_doc.size[1] * 0.45 - self.player_elev.z * elev_scale,
                    ],
                    size: self.player_doc.size,
                    foot_y: ppos[1],
                    flip_x,
                    color: [1.0; 4],
                });
            }
        }
        for drop in &self.drops {
            ents.push(TileMapV2Entity {
                atlas: drop.atlas.clone(),
                rect: drop.rect,
                world_pos: [
                    drop.world_pos[0],
                    drop.world_pos[1] - drop.elev.z * elev_scale,
                ],
                size: drop.size,
                foot_y: drop.world_pos[1],
                flip_x: false,
                color: [1.0; 4],
            });
        }
        for npc in &self.npcs {
            if npc.map_id == self.current_map {
                ents.push(TileMapV2Entity {
                    atlas: npc.atlas.clone(),
                    rect: npc.rect,
                    world_pos: [npc.pos[0], npc.pos[1] - npc.size[1] * 0.45],
                    size: npc.size,
                    foot_y: npc.pos[1],
                    flip_x: false,
                    color: [1.0; 4],
                });
            }
        }
        ents
    }

    pub fn render_to_view(
        &mut self,
        gpu: &GpuDevice,
        format: wgpu::TextureFormat,
        view: &wgpu::TextureView,
    ) -> Result<(u64, usize), String> {
        let need_scene_rt = self.postfx_cfg.enabled || !self.refraction_props.is_empty();
        let mut postfx_opt = self.postfx_pass.take();
        if need_scene_rt {
            let mut p = if let Some(existing) = postfx_opt {
                existing
            } else {
                PostFx2dPass::new(gpu, format, self.viewport[0], self.viewport[1])
                    .map_err(|e| format!("PostFx2dPass: {e}"))?
            };
            p.ensure_size(gpu, self.viewport[0], self.viewport[1])
                .map_err(|e| format!("PostFx2dPass::ensure_size: {e}"))?;
            postfx_opt = Some(p);
        }
        let world_view: &wgpu::TextureView = if let Some(p) = postfx_opt.as_ref() {
            if need_scene_rt {
                p.scene_view()
            } else {
                view
            }
        } else {
            view
        };

        let ents = self.build_entities();
        let mut renderer = self.renderer.take().map(Ok).unwrap_or_else(|| {
            let mut r = TileMapV2Renderer::new(gpu, format, DEFAULT_TILEMAP_V2_CAPACITY)?;
            r.register_tileset_atlases_from_source(gpu, self.asset_source.as_ref(), self.map.tileset())?;
            Ok::<TileMapV2Renderer, String>(r)
        })?;
        let before = renderer.rebuilt_chunks;
        let res = renderer.sync_and_render(
            gpu,
            world_view,
            &mut self.map,
            &self.cam,
            self.elapsed_sec,
            &ents,
        );
        let delta = renderer.rebuilt_chunks - before;
        let mut drawn = renderer.total_quads_drawn;
        if let Err(e) = res {
            self.renderer = Some(renderer);
            self.postfx_pass = postfx_opt;
            return Err(e);
        }

        let atlas_sizes: BTreeMap<String, [u32; 2]> = renderer
            .atlas_sizes()
            .iter()
            .map(|(k, v)| (k.clone(), *v))
            .collect();
        let atlas_sizes_hm: HashMap<String, [u32; 2]> = atlas_sizes
            .iter()
            .map(|(k, v)| (k.clone(), *v))
            .collect();
        let cam_rect = [
            self.cam.left,
            self.cam.top,
            self.cam.width,
            self.cam.height,
        ];

        let mut fx_cmds: Vec<SpriteFxCmd> = Vec::new();
        for layer in &self.parallax_layers {
            fx_cmds.extend(layer.build_cmds(cam_rect, &atlas_sizes_hm)?);
        }
        for prop in &self.props {
            if Self::has_fx_prop(prop) {
                if let Some(&dims) = atlas_sizes.get(&prop.atlas) {
                    let uv = frame_uv(prop.rect, dims[0], dims[1], false)?;
                    fx_cmds.push(SpriteFxCmd {
                        center: prop.world_pos,
                        size: prop.size,
                        pivot: prop.pivot,
                        rotation: prop.rotation,
                        uv,
                        color: [1.0; 4],
                        texture: prop.atlas.clone(),
                        blend_mode: prop.blend_mode,
                        effect: prop.effect.unwrap_or(SpriteEffect::None),
                    });
                }
            }
        }
        let effect = match self.player_hit_flash {
            Some((amt, color)) if amt > 0.0 => SpriteEffect::HitFlash { amount: amt, color },
            _ => SpriteEffect::None,
        };
        if let Some(ppos) = self.physics.body_pos(self.player_body) {
            if let Some(rig) = &self.paper_doll {
                let sample = self
                    .anim_graph
                    .as_ref()
                    .and_then(|g| g.sample())
                    .unwrap_or(agp::render2d::anim2d::AnimSample {
                        state: "idle".into(),
                        facing: FacingDir::South,
                        frame_index: 0,
                        rect: self.player_doc.rect,
                        flip_x: false,
                        finished: false,
                    });
                let doll_cmds = rig.compose(
                    &sample,
                    ppos,
                    self.player_doc.size,
                    self.player_elev.z,
                    self.map.projection().elev_scale,
                    effect,
                    &atlas_sizes,
                )?;
                self.paper_doll_layers_drawn = doll_cmds.len();
                fx_cmds.extend(doll_cmds);
            } else if self.player_hit_flash.is_some() {
                if let Some(&dims) = atlas_sizes.get(&self.player_doc.atlas) {
                    let uv = frame_uv(self.player_doc.rect, dims[0], dims[1], false)?;
                    fx_cmds.push(SpriteFxCmd {
                        center: [
                            ppos[0],
                            ppos[1]
                                - self.player_doc.size[1] * 0.45
                                - self.player_elev.z * self.map.projection().elev_scale,
                        ],
                        size: self.player_doc.size,
                        pivot: [0.5, 0.5],
                        rotation: 0.0,
                        uv,
                        color: [1.0; 4],
                        texture: self.player_doc.atlas.clone(),
                        blend_mode: SpriteBlendMode::Alpha,
                        effect,
                    });
                }
            }
        }
        for em in self.emitters.values() {
            if let Some(&dims) = atlas_sizes.get(&em.config.atlas) {
                fx_cmds.extend(em.emit_cmds(dims)?);
            }
        }
        let mut scene_sprites: Vec<(i32, f32, SpriteFxCmd)> = Vec::new();
        let elev_scale = self.map.projection().elev_scale;
        for nid in self.scene_tree.iter_preorder() {
            let Some(node) = self.scene_tree.get(nid) else {
                continue;
            };
            if !node.world_visible || node.queued_for_free {
                continue;
            }
            if let NodeKind2D::Sprite2D {
                atlas,
                rect,
                size,
                pivot,
                flip_h,
                flip_v,
            } = &node.kind
            {
                if let Some(&dims) = atlas_sizes.get(atlas) {
                    let mut uv = frame_uv(*rect, dims[0], dims[1], *flip_h)?;
                    if *flip_v {
                        uv.swap(1, 3);
                    }
                    let y_sort_val = if node.y_sort_enabled {
                        node.world.position[1]
                    } else {
                        0.0
                    };
                    scene_sprites.push((
                        node.z_index,
                        y_sort_val,
                        SpriteFxCmd {
                            center: [
                                node.world.position[0],
                                node.world.position[1] - node.elevation * elev_scale,
                            ],
                            size: [
                                size[0] * node.world.scale[0],
                                size[1] * node.world.scale[1],
                            ],
                            pivot: *pivot,
                            rotation: node.world.rotation,
                            uv,
                            color: node.modulate,
                            texture: atlas.clone(),
                            blend_mode: SpriteBlendMode::Alpha,
                            effect: SpriteEffect::None,
                        },
                    ));
                }
            }
        }
        scene_sprites.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
        fx_cmds.extend(scene_sprites.into_iter().map(|(_, _, cmd)| cmd));

        if !fx_cmds.is_empty() {
            let fx = if let Some(p) = self.fx_pipeline.take() {
                p
            } else {
                SpriteFxPipeline::new(gpu, format)
                    .map_err(|e| format!("SpriteFxPipeline: {e}"))?
            };
            fx.set_ortho_camera_with(
                gpu.queue(),
                self.cam.left,
                self.cam.left + self.cam.width,
                self.cam.top + self.cam.height,
                self.cam.top,
                self.elapsed_sec,
            );
            let r = fx.render_with(gpu.device(), gpu.queue(), world_view, &fx_cmds, renderer.store());
            self.fx_pipeline = Some(fx);
            r.map_err(|e| format!("fx render_with: {e}"))?;
            drawn += fx_cmds.len();
        }

        // MultiMesh2d instanced foliage / props in 1 draw call
        if !self.multimesh_instances.is_empty() {
            let mm = if let Some(p) = self.multimesh_pipeline.take() {
                p
            } else {
                MultiMesh2dPipeline::new(gpu, format)
                    .map_err(|e| format!("MultiMesh2dPipeline: {e}"))?
            };
            let tex_key = renderer.atlas_sizes().keys().next().map(String::as_str);
            let mm_drawn = mm
                .render(
                    gpu,
                    world_view,
                    cam_rect,
                    self.elapsed_sec,
                    self.multimesh_wind[0],
                    self.multimesh_wind[1].max(0.1),
                    &self.multimesh_instances,
                    Some(renderer.store()),
                    tex_key,
                )
                .map_err(|e| format!("MultiMesh2dPipeline::render: {e}"))?;
            self.multimesh_drawn = mm_drawn;
            self.multimesh_pipeline = Some(mm);
            drawn += mm_drawn;
        } else {
            self.multimesh_drawn = 0;
        }

        // CanvasGroup2d flattened subtree pass (uniform alpha without overlap seams)
        if !self.canvas_group_props.is_empty() {
            let mut cg = if let Some(g) = self.canvas_group_pass.take() {
                g
            } else {
                CanvasGroup2dPass::new(gpu, format, self.viewport[0], self.viewport[1])
                    .map_err(|e| format!("CanvasGroup2dPass: {e}"))?
            };
            let group_view = cg
                .begin_group(gpu, self.viewport[0], self.viewport[1])
                .map_err(|e| format!("CanvasGroup2dPass::begin_group: {e}"))?;
            let mut grp_cmds = Vec::with_capacity(self.canvas_group_props.len());
            for prop in &self.canvas_group_props {
                if let Some(&dims) = atlas_sizes.get(&prop.atlas) {
                    let uv = frame_uv(prop.rect, dims[0], dims[1], false)?;
                    grp_cmds.push(SpriteFxCmd {
                        center: prop.world_pos,
                        size: prop.size,
                        pivot: prop.pivot,
                        rotation: prop.rotation,
                        uv,
                        color: [1.0; 4],
                        texture: prop.atlas.clone(),
                        blend_mode: prop.blend_mode,
                        effect: prop.effect.unwrap_or(SpriteEffect::None),
                    });
                }
            }
            if !grp_cmds.is_empty() {
                let fx = if let Some(p) = self.fx_pipeline.take() {
                    p
                } else {
                    SpriteFxPipeline::new(gpu, format)
                        .map_err(|e| format!("SpriteFxPipeline: {e}"))?
                };
                fx.set_ortho_camera_with(
                    gpu.queue(),
                    self.cam.left,
                    self.cam.left + self.cam.width,
                    self.cam.top + self.cam.height,
                    self.cam.top,
                    self.elapsed_sec,
                );
                let r = fx.render_with(gpu.device(), gpu.queue(), group_view, &grp_cmds, renderer.store());
                self.fx_pipeline = Some(fx);
                r.map_err(|e| format!("canvas_group fx render_with: {e}"))?;
                drawn += grp_cmds.len();
            }
            let modulate = if self.canvas_group.enabled {
                self.canvas_group.modulate
            } else {
                [1.0, 1.0, 1.0, 1.0]
            };
            cg.composite_to(gpu, world_view, modulate);
            self.canvas_group_pass = Some(cg);
        }

        self.renderer = Some(renderer);

        if self.lighting_enabled || !self.directional_lights.is_empty() || self.camera2d.fade_alpha > 0.001 {
            let mut lp = if let Some(p) = self.lighting_pass.take() {
                p
            } else {
                Lighting2dPass::new(gpu, format, self.viewport[0], self.viewport[1])
                    .map_err(|e| format!("Lighting2dPass: {e}"))?
            };
            lp.ensure_size(gpu, self.viewport[0], self.viewport[1]);
            let fade = if self.camera2d.fade_alpha > 0.001 {
                Some((self.camera2d.fade_color, self.camera2d.fade_alpha))
            } else {
                None
            };
            let r = lp.apply_full(
                gpu,
                world_view,
                [self.cam.left, self.cam.top, self.cam.width, self.cam.height],
                &self.modulate,
                &self.lights,
                &self.directional_lights,
                &self.occluders,
                fade,
            );
            self.lighting_pass = Some(lp);
            r.map_err(|e| format!("Lighting2dPass::apply_full: {e}"))?;
        }

        // Draw normal/specular-mapped props AFTER Lighting2dPass so they receive
        // directional lighting + shadows without double-darkening from the lightmap multiply.
        self.lit_normal_sprites_drawn = 0;
        let lit_props: Vec<&PropDoc> = self
            .props
            .iter()
            .filter(|p| Self::has_lit_prop(p))
            .collect();
        if !lit_props.is_empty() {
            let mut lit_pipe = if let Some(p) = self.lit_pipeline.take() {
                p
            } else {
                LitSprite2dPipeline::new(gpu, format)
                    .map_err(|e| format!("LitSprite2dPipeline: {e}"))?
            };
            let mut lit_cmds = Vec::with_capacity(lit_props.len());
            for prop in lit_props {
                let Some(&dims) = atlas_sizes.get(&prop.atlas) else {
                    continue;
                };
                let uv = frame_uv(prop.rect, dims[0], dims[1], false)?;
                let mut normal_key = prop.normal_atlas.clone();
                if let Some(nk) = &normal_key {
                    if !lit_pipe.has_linear_texture(nk) {
                        if let Some(img) = self.atlas_images.get(nk) {
                            lit_pipe
                                .register_linear_texture(gpu, nk, img)
                                .map_err(|e| format!("lit normal register {nk}: {e}"))?;
                        }
                    }
                } else if let Some(strength) = prop.auto_normal_strength {
                    let nk = format!("__auto_norm_{}", prop.atlas);
                    if !lit_pipe.has_linear_texture(&nk) {
                        if let Some(img) = self.atlas_images.get(&prop.atlas) {
                            let norm_img = generate_normal_map_from_rgba(img, strength);
                            lit_pipe
                                .register_linear_texture(gpu, &nk, &norm_img)
                                .map_err(|e| format!("lit auto normal register {nk}: {e}"))?;
                        }
                    }
                    normal_key = Some(nk);
                }

                let mut spec_key = prop.specular_atlas.clone();
                if let Some(sk) = &spec_key {
                    if !lit_pipe.has_linear_texture(sk) {
                        if let Some(img) = self.atlas_images.get(sk) {
                            lit_pipe
                                .register_linear_texture(gpu, sk, img)
                                .map_err(|e| format!("lit specular register {sk}: {e}"))?;
                        }
                    }
                } else if prop.auto_normal_strength.is_some() || prop.specular_strength.is_some() {
                    let sk = format!("__auto_spec_{}", prop.atlas);
                    if !lit_pipe.has_linear_texture(&sk) {
                        if let Some(img) = self.atlas_images.get(&prop.atlas) {
                            let spec_img = generate_specular_map_from_rgba(img, 0.35);
                            lit_pipe
                                .register_linear_texture(gpu, &sk, &spec_img)
                                .map_err(|e| format!("lit auto spec register {sk}: {e}"))?;
                        }
                    }
                    spec_key = Some(sk);
                }

                let mut cmd = LitSprite2dCmd::new(prop.world_pos, prop.size, uv, &prop.atlas);
                cmd.pivot = prop.pivot;
                cmd.rotation = prop.rotation;
                cmd.normal_texture = normal_key;
                cmd.specular_texture = spec_key;
                cmd.normal_strength = prop.auto_normal_strength.unwrap_or(1.0);
                cmd.specular_strength = prop.specular_strength.unwrap_or(0.65);
                cmd.shininess = prop.shininess.unwrap_or(24.0);
                lit_cmds.push(cmd);
            }
            if !lit_cmds.is_empty() {
                lit_pipe.set_ortho_camera(
                    self.cam.left,
                    self.cam.left + self.cam.width,
                    self.cam.top + self.cam.height,
                    self.cam.top,
                );
                let ambient = if self.lighting_enabled {
                    self.modulate.ambient
                } else {
                    [1.0, 1.0, 1.0]
                };
                let renderer_ref = self
                    .renderer
                    .as_ref()
                    .ok_or_else(|| "window2d: renderer missing before lit_pipe".to_string())?;
                let lr = lit_pipe.render_with(
                    gpu,
                    world_view,
                    &lit_cmds,
                    ambient,
                    &self.lights,
                    &self.occluders,
                    renderer_ref.store(),
                );
                self.lit_normal_sprites_drawn = lit_cmds.len();
                drawn += lit_cmds.len();
                self.lit_pipeline = Some(lit_pipe);
                lr.map_err(|e| format!("LitSprite2dPipeline::render_with: {e}"))?;
            } else {
                self.lit_pipeline = Some(lit_pipe);
            }
        }

        // Custom WGSL material props
        self.custom_material_sprites_drawn = 0;
        let mat_props: Vec<PropDoc> = self
            .props
            .iter()
            .filter(|p| Self::has_custom_mat_prop(p))
            .cloned()
            .collect();
        if !mat_props.is_empty() {
            let store_opt = self.renderer.as_ref().map(|r| r.store());
            if let Some(store) = store_opt {
                for prop in &mat_props {
                    let Some(src) = &prop.custom_material else {
                        continue;
                    };
                    let Some(&dims) = atlas_sizes.get(&prop.atlas) else {
                        continue;
                    };
                    if !self.custom_mat_cache.contains_key(src) {
                        let mat = CanvasMaterial2D::from_source(gpu, format, src, prop.blend_mode)
                            .map_err(|e| format!("CanvasMaterial2D: {e}"))?;
                        self.custom_mat_cache.insert(src.clone(), mat);
                    }
                    let mat = self.custom_mat_cache.get(src).unwrap();
                    let uv = frame_uv(prop.rect, dims[0], dims[1], false)?;
                    let mut cmd = CanvasMaterialCmd::new(prop.world_pos, prop.size, uv, &prop.atlas);
                    cmd.pivot = prop.pivot;
                    cmd.rotation = prop.rotation;
                    cmd.params = prop.material_params;
                    mat.render_with(
                        gpu,
                        world_view,
                        cam_rect,
                        self.elapsed_sec,
                        &[cmd],
                        store,
                        None,
                    )
                    .map_err(|e| format!("CanvasMaterial2D::render_with: {e}"))?;
                    self.custom_material_sprites_drawn += 1;
                    drawn += 1;
                }
            }
        }

        // BackBufferCopy2d snapshot + ScreenRefraction props
        if !self.refraction_props.is_empty() {
            if let Some(p) = postfx_opt.as_ref() {
                let mut bbc = self.back_buffer_copy.take().unwrap_or_else(|| {
                    BackBufferCopy2d::new(gpu, format, self.viewport[0], self.viewport[1])
                });
                bbc.copy_from_texture(gpu, p.scene_texture(), self.viewport[0], self.viewport[1], None)
                    .map_err(|e| format!("BackBufferCopy2d: {e}"))?;
                if let Some(store) = self.renderer.as_ref().map(|r| r.store()) {
                    for prop in &self.refraction_props {
                        let Some(&dims) = atlas_sizes.get(&prop.atlas) else {
                            continue;
                        };
                        let src = prop
                            .custom_material
                            .clone()
                            .unwrap_or(CanvasMaterialSource::Preset {
                                preset: CanvasMaterialPreset::ScreenRefraction,
                            });
                        if !self.custom_mat_cache.contains_key(&src) {
                            let mat = CanvasMaterial2D::from_source(gpu, format, &src, prop.blend_mode)
                                .map_err(|e| format!("CanvasMaterial2D refraction: {e}"))?;
                            self.custom_mat_cache.insert(src.clone(), mat);
                        }
                        let mat = self.custom_mat_cache.get(&src).unwrap();
                        let uv = frame_uv(prop.rect, dims[0], dims[1], false)?;
                        let mut cmd =
                            CanvasMaterialCmd::new(prop.world_pos, prop.size, uv, &prop.atlas);
                        cmd.pivot = prop.pivot;
                        cmd.rotation = prop.rotation;
                        cmd.params = prop.material_params;
                        mat.render_with(
                            gpu,
                            world_view,
                            cam_rect,
                            self.elapsed_sec,
                            &[cmd],
                            store,
                            Some(bbc.view()),
                        )
                        .map_err(|e| format!("ScreenRefraction::render_with: {e}"))?;
                        self.custom_material_sprites_drawn += 1;
                        drawn += 1;
                    }
                }
                self.back_buffer_copy = Some(bbc);
            }
        }

        // Update SceneTree2D visibility notifiers against current camera
        let _ = self.scene_tree.update_visibility_notifiers(cam_rect, &mut self.signal_bus);
        self.scene_tree.sync_remote_transforms();
        self.visible_notifiers_on_screen = self
            .scene_tree
            .iter_preorder()
            .into_iter()
            .filter(|id| {
                self.scene_tree.get(*id).is_some_and(|n| match n.kind {
                    NodeKind2D::VisibleOnScreenNotifier2D { on_screen, .. }
                    | NodeKind2D::VisibleOnScreenEnabler2D { on_screen, .. } => on_screen,
                    _ => false,
                })
            })
            .count();

        // SkinnedMesh2d GPU textured triangles driven by Skeleton2d + AnimationTree
        self.skinned_meshes_drawn = 0;
        if !self.skinned_meshes.is_empty() {
            let sp = if let Some(p) = self.skinned_pipeline.take() {
                p
            } else {
                SkinnedMesh2dPipeline::new(gpu, format)
                    .map_err(|e| format!("SkinnedMesh2dPipeline: {e}"))?
            };
            let store_opt = self.renderer.as_ref().map(|r| r.store());
            for (idx, mesh) in self.skinned_meshes.iter().enumerate() {
                if let (Some(skel), Some(deformer)) = (
                    self.skeletons.iter().find(|s| s.id == mesh.skeleton_id),
                    self.skinned_deformers.get(idx),
                ) {
                    let poses = skel.world_poses();
                    let deformed = deformer.deform(&poses);
                    let verts: Vec<SkinnedVert2d> = deformed
                        .into_iter()
                        .zip(mesh.vertices.iter())
                        .map(|(p, v)| SkinnedVert2d {
                            pos: p,
                            uv: v.uv,
                            col: v.color,
                        })
                        .collect();
                    sp.render_triangles(
                        gpu,
                        world_view,
                        cam_rect,
                        &verts,
                        &mesh.indices,
                        store_opt,
                        mesh.atlas.as_deref(),
                    );
                    self.skinned_meshes_drawn += 1;
                    drawn += 1;
                }
            }
            self.skinned_pipeline = Some(sp);
        }

        // Vector2d primitives (Polygon2d, Line2d, Trail2d + platformer shapes)
        let trails: Vec<&Trail2d> = if self.trail.is_empty() {
            Vec::new()
        } else {
            vec![&self.trail]
        };
        let mut draw_polys = self.polygons.clone();
        let mut draw_lines = self.lines.clone();
        if self.platformer_body.is_some()
            || !self.solid_boxes.is_empty()
            || !self.one_way_platforms.is_empty()
            || !self.slopes.is_empty()
            || !self.moving_platforms.is_empty()
        {
            for b in &self.solid_boxes {
                draw_polys.push(Polygon2d {
                    points: vec![[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]],
                    fill_color: [0.22, 0.28, 0.38, 1.0],
                    outline_width: 0.05,
                    outline_color: [0.48, 0.62, 0.80, 1.0],
                });
            }
            for ow in &self.one_way_platforms {
                draw_lines.push(Line2d {
                    points: vec![[ow.min_x, ow.top_y], [ow.max_x, ow.top_y]],
                    width: 0.14,
                    color_start: [0.98, 0.82, 0.28, 1.0],
                    color_end: [0.98, 0.82, 0.28, 1.0],
                    closed: false,
                });
            }
            for sl in &self.slopes {
                draw_polys.push(Polygon2d {
                    points: vec![sl.a, sl.b, [sl.b[0], sl.a[1].max(sl.b[1]) + 0.35], [sl.a[0], sl.a[1].max(sl.b[1]) + 0.35]],
                    fill_color: [0.25, 0.56, 0.38, 1.0],
                    outline_width: 0.06,
                    outline_color: [0.62, 0.95, 0.68, 1.0],
                });
            }
            for mp in &self.moving_platforms {
                let a = mp.aabb();
                draw_polys.push(Polygon2d {
                    points: vec![[a[0], a[1]], [a[2], a[1]], [a[2], a[3]], [a[0], a[3]]],
                    fill_color: [0.24, 0.78, 0.92, 1.0],
                    outline_width: 0.05,
                    outline_color: [0.85, 0.98, 1.0, 1.0],
                });
            }
        }
        if let Some(nmap) = &self.nav_map {
            for (ri, (_, reg)) in nmap.regions.iter().enumerate() {
                let fill = if ri % 2 == 0 {
                    [0.14, 0.44, 0.48, 0.35]
                } else {
                    [0.16, 0.38, 0.56, 0.35]
                };
                for tri in &reg.triangles {
                    draw_polys.push(Polygon2d {
                        points: tri.vertices.to_vec(),
                        fill_color: fill,
                        outline_width: 0.04,
                        outline_color: [0.35, 0.85, 0.88, 0.75],
                    });
                }
            }
            for link in &nmap.links {
                draw_lines.push(Line2d {
                    points: vec![link.start, link.end],
                    width: 0.14,
                    color_start: [0.98, 0.82, 0.22, 0.95],
                    color_end: [0.32, 0.96, 0.65, 0.95],
                    closed: false,
                });
            }
        } else if let Some(nav) = &self.nav_region {
            for tri in &nav.triangles {
                draw_polys.push(Polygon2d {
                    points: tri.vertices.to_vec(),
                    fill_color: [0.14, 0.44, 0.48, 0.35],
                    outline_width: 0.04,
                    outline_color: [0.35, 0.85, 0.88, 0.75],
                });
            }
            if let Some(crowd) = &self.rvo_crowd {
                if let Some(first_ag) = crowd.agents.first() {
                    let path = nav.find_path(first_ag.pos, first_ag.goal);
                    if path.len() >= 2 {
                        draw_lines.push(Line2d {
                            points: path,
                            width: 0.08,
                            color_start: [1.0, 0.86, 0.25, 0.95],
                            color_end: [1.0, 0.55, 0.18, 0.95],
                            closed: false,
                        });
                    }
                }
            }
        }
        for hole in &self.nav_polygon_holes {
            if hole.len() >= 3 {
                draw_polys.push(Polygon2d {
                    points: hole.clone(),
                    fill_color: [0.58, 0.14, 0.18, 0.72],
                    outline_width: 0.07,
                    outline_color: [1.0, 0.32, 0.26, 0.95],
                });
            }
        }
        for obs in &self.nav_obstacles {
            if !obs.active {
                continue;
            }
            let pts = if obs.vertices.len() >= 3 {
                obs.vertices.clone()
            } else {
                (0..10)
                    .map(|s| {
                        let a = std::f32::consts::TAU * (s as f32 / 10.0);
                        [obs.pos[0] + obs.radius * a.cos(), obs.pos[1] + obs.radius * a.sin()]
                    })
                    .collect()
            };
            draw_polys.push(Polygon2d {
                points: pts,
                fill_color: [0.85, 0.26, 0.18, 0.75],
                outline_width: 0.06,
                outline_color: [1.0, 0.82, 0.32, 0.98],
            });
        }
        if self.render_baked_tile_overlays {
            for poly in &self.baked_physics_polys {
                draw_polys.push(Polygon2d {
                    points: poly.clone(),
                    fill_color: [0.95, 0.42, 0.18, 0.35],
                    outline_width: 0.05,
                    outline_color: [1.0, 0.65, 0.22, 0.95],
                });
            }
            for np in &self.baked_nav_polys {
                draw_polys.push(Polygon2d {
                    points: np.vertices.clone(),
                    fill_color: [0.16, 0.72, 0.78, 0.32],
                    outline_width: 0.05,
                    outline_color: [0.35, 0.95, 0.92, 0.95],
                });
            }
            for poly in &self.baked_occluder_polys {
                draw_polys.push(Polygon2d {
                    points: poly.clone(),
                    fill_color: [0.58, 0.24, 0.82, 0.38],
                    outline_width: 0.05,
                    outline_color: [0.85, 0.52, 1.0, 0.95],
                });
            }
            for (_, pos) in &self.scene_tile_instances {
                draw_polys.push(Polygon2d {
                    points: vec![
                        [pos[0], pos[1] - 0.28],
                        [pos[0] + 0.28, pos[1]],
                        [pos[0], pos[1] + 0.28],
                        [pos[0] - 0.28, pos[1]],
                    ],
                    fill_color: [1.0, 0.86, 0.25, 0.85],
                    outline_width: 0.05,
                    outline_color: [1.0, 1.0, 1.0, 0.95],
                });
            }
        }
        if self.queried_nav_map_path.len() >= 2 {
            draw_lines.push(Line2d {
                points: self.queried_nav_map_path.clone(),
                width: 0.12,
                color_start: [1.0, 0.90, 0.24, 0.98],
                color_end: [1.0, 0.42, 0.14, 0.98],
                closed: false,
            });
        }
        if let Some(crowd) = &self.rvo_crowd {
            for (idx, ag) in crowd.agents.iter().enumerate() {
                let mut ring = Vec::with_capacity(8);
                for s in 0..8 {
                    let ang = std::f32::consts::TAU * (s as f32 / 8.0);
                    ring.push([
                        ag.pos[0] + ag.radius * ang.cos(),
                        ag.pos[1] + ag.radius * ang.sin(),
                    ]);
                }
                let hue = if idx % 2 == 0 {
                    [0.32, 0.86, 0.98, 0.95]
                } else {
                    [0.98, 0.54, 0.32, 0.95]
                };
                draw_polys.push(Polygon2d {
                    points: ring,
                    fill_color: hue,
                    outline_width: 0.04,
                    outline_color: [1.0, 1.0, 1.0, 0.95],
                });
            }
        }
        for jc in &self.jiggle_chains {
            let pts = jc.points_with_anchor();
            if pts.len() >= 2 {
                draw_lines.push(Line2d {
                    points: pts,
                    width: jc.width,
                    color_start: jc.color,
                    color_end: [jc.color[0], jc.color[1] * 0.7, jc.color[2] * 0.7, jc.color[3]],
                    closed: false,
                });
            }
        }
        for path in &mut self.paths {
            let pts = path.curve.baked_points().to_vec();
            if pts.len() >= 2 {
                draw_lines.push(Line2d {
                    points: pts,
                    width: 0.05,
                    color_start: [0.42, 0.90, 0.98, 0.78],
                    color_end: [0.42, 0.90, 0.98, 0.78],
                    closed: false,
                });
            }
        }
        for pos in &self.path_follower_positions {
            let r = 0.22;
            draw_polys.push(Polygon2d {
                points: vec![
                    [pos[0], pos[1] - r],
                    [pos[0] + r, pos[1]],
                    [pos[0], pos[1] + r],
                    [pos[0] - r, pos[1]],
                ],
                fill_color: [1.0, 0.88, 0.28, 1.0],
                outline_width: 0.04,
                outline_color: [0.18, 0.14, 0.08, 1.0],
            });
        }
        for skel in &self.skeletons {
            for pose in skel.world_poses() {
                draw_lines.push(Line2d {
                    points: vec![pose.origin, pose.tip],
                    width: 0.14,
                    color_start: [0.98, 0.82, 0.28, 1.0],
                    color_end: [0.96, 0.42, 0.22, 1.0],
                    closed: false,
                });
                let r = 0.11;
                draw_polys.push(Polygon2d {
                    points: vec![
                        [pose.origin[0], pose.origin[1] - r],
                        [pose.origin[0] + r, pose.origin[1]],
                        [pose.origin[0], pose.origin[1] + r],
                        [pose.origin[0] - r, pose.origin[1]],
                    ],
                    fill_color: [1.0, 0.95, 0.82, 1.0],
                    outline_width: 0.03,
                    outline_color: [0.18, 0.16, 0.24, 1.0],
                });
            }
        }
        if !self.physics_body_visuals.is_empty()
            || self.physics.area_count() > 0
            || self.character_body.is_some()
        {
            for area in self.physics.area_specs() {
                if let Some(pts) = shape_outline_polygon(area.pos, &area.shape) {
                    draw_polys.push(Polygon2d {
                        points: pts,
                        fill_color: [0.16, 0.58, 0.86, 0.28],
                        outline_width: 0.06,
                        outline_color: [0.42, 0.90, 1.0, 0.88],
                    });
                }
            }
            for (spec, bid) in &self.physics_body_visuals {
                let pos = self.physics.body_pos(*bid).unwrap_or(spec.pos);
                if let Some(pts) = shape_outline_polygon(pos, &spec.shape) {
                    draw_polys.push(Polygon2d {
                        points: pts,
                        fill_color: [0.24, 0.30, 0.42, 1.0],
                        outline_width: 0.06,
                        outline_color: [0.58, 0.76, 0.96, 1.0],
                    });
                }
            }
            if let Some(cb) = &self.character_body {
                if let Some(pts) = shape_outline_polygon(
                    cb.pos,
                    &ColliderShape2d::Circle {
                        radius: self.player_doc.radius.max(0.24),
                    },
                ) {
                    draw_polys.push(Polygon2d {
                        points: pts,
                        fill_color: [0.98, 0.76, 0.26, 1.0],
                        outline_width: 0.06,
                        outline_color: [1.0, 0.96, 0.82, 1.0],
                    });
                }
            }
        }
        if self.rich_text.is_some() {
            let vw = self.viewport[0].max(320) as f32;
            let vh = self.viewport[1].max(240) as f32;
            let left_px = 40.0f32;
            let box_h_px = 108.0f32;
            let box_top_frac = (vh - box_h_px - 16.0) / vh;
            let box_bot_frac = (vh - 16.0) / vh;
            let box_l = self.cam.left + self.cam.width * (left_px / vw);
            let box_r = self.cam.left + self.cam.width * (1.0 - left_px / vw);
            let box_t = self.cam.top + self.cam.height * box_top_frac;
            let box_b = self.cam.top + self.cam.height * box_bot_frac;
            draw_polys.push(Polygon2d {
                points: vec![[box_l, box_t], [box_r, box_t], [box_r, box_b], [box_l, box_b]],
                fill_color: [0.05, 0.08, 0.15, 0.90],
                outline_width: 0.05,
                outline_color: [0.45, 0.78, 0.96, 0.95],
            });
        }
        if !draw_lines.is_empty() || !draw_polys.is_empty() || !trails.is_empty() {
            let vp = if let Some(p) = self.vector_pipeline.take() {
                p
            } else {
                Vector2dPipeline::new(gpu, format).map_err(|e| format!("Vector2dPipeline: {e}"))?
            };
            self.vector_primitives_drawn =
                vp.render(gpu, world_view, cam_rect, &draw_lines, &draw_polys, &trails);
            self.vector_pipeline = Some(vp);
        } else {
            self.vector_primitives_drawn = 0;
        }

        // GPU SDF Rebuild + Compute Particle systems
        if self.gpu_sdf_enabled && self.gpu_sdf_pass.is_none() {
            let sdf = GpuSdf2dPass::new(gpu, 128).map_err(|e| format!("GpuSdf2dPass: {e}"))?;
            self.sdf_grid_size = sdf.grid_size();
            self.gpu_sdf_pass = Some(sdf);
        }
        if let Some(sdf) = &mut self.gpu_sdf_pass {
            sdf.rebuild(gpu, cam_rect, &self.occluders);
        }
        if !self.gpu_particle_configs.is_empty() && self.gpu_particle_systems.is_empty() {
            for cfg in &self.gpu_particle_configs {
                let mut sys = GpuParticles2dSystem::new(gpu, format, cfg.clone())
                    .map_err(|e| format!("GpuParticles2dSystem: {e}"))?;
                sys.step_with_sdf(gpu, 0.016, self.gpu_sdf_pass.as_ref());
                sys.step_with_sdf(gpu, 0.016, self.gpu_sdf_pass.as_ref());
                self.gpu_particle_systems.push(sys);
            }
        }
        for sys in &mut self.gpu_particle_systems {
            sys.step_with_sdf(gpu, 0.016, self.gpu_sdf_pass.as_ref());
            sys.render(gpu, world_view, cam_rect);
        }

        // Final PostFX composite (WaterReflection + Bloom + Vignette + Grading)
        if need_scene_rt {
            if let Some(p) = postfx_opt.as_ref() {
                let cfg = if self.postfx_cfg.enabled {
                    self.postfx_cfg.clone()
                } else {
                    PostFx2dConfig {
                        enabled: true,
                        bloom_enabled: false,
                        vignette_strength: 0.0,
                        saturation: 1.0,
                        contrast: 1.0,
                        temperature: 0.0,
                        ..Default::default()
                    }
                };
                p.composite_to(gpu, view, cam_rect, self.elapsed_sec, &cfg)
                    .map_err(|e| format!("PostFx2dPass::composite_to: {e}"))?;
            }
        }
        self.postfx_pass = postfx_opt;

        // Crisp NinePatchRect UI overlays rendered on top after PostFX
        if !self.nine_patches.is_empty() {
            let mut ui_cmds = Vec::new();
            for np in &self.nine_patches {
                if let Some(&dims) = atlas_sizes.get(&np.atlas) {
                    ui_cmds.extend(np.build_cmds(dims)?);
                }
            }
            if !ui_cmds.is_empty() {
                if let Some(store) = self.renderer.as_ref().map(|r| r.store()) {
                    let fx = if let Some(p) = self.fx_pipeline.take() {
                        p
                    } else {
                        SpriteFxPipeline::new(gpu, format)
                            .map_err(|e| format!("SpriteFxPipeline: {e}"))?
                    };
                    fx.set_ortho_camera_with(
                        gpu.queue(),
                        self.cam.left,
                        self.cam.left + self.cam.width,
                        self.cam.top + self.cam.height,
                        self.cam.top,
                        self.elapsed_sec,
                    );
                    let r = fx.render_with(gpu.device(), gpu.queue(), view, &ui_cmds, store);
                    self.fx_pipeline = Some(fx);
                    r.map_err(|e| format!("nine_patch render_with: {e}"))?;
                    drawn += ui_cmds.len();
                }
            }
        }

        // Real GPU CJK+Latin RichText glyph overlay rendered post-PostFX in pixel coordinates
        if let Some(rt) = &self.rich_text {
            let vw = self.viewport[0].max(320) as f32;
            let vh = self.viewport[1].max(240) as f32;
            let mut dyn_txt = if let Some(dt) = self.dynamic_text.take() {
                dt
            } else {
                DynamicTextRenderer::load_default_with_cjk(gpu, format, 22.0)
                    .map_err(|e| format!("DynamicTextRenderer: {e}"))?
            };
            let origin = [58.0f32, vh - 106.0f32];
            let max_w = (vw - 116.0).max(160.0);
            let spans = rt.visible_spans();
            let layout = layout_rich_text(&spans, origin, max_w, 28.0, self.elapsed_sec, |ch| {
                dyn_txt.measure_char(ch)
            });
            let quads = dyn_txt.build_rich_quads(gpu, &layout, &RichTextRenderStyle::default());
            dyn_txt.set_ortho_camera(gpu, 0.0, vw, vh, 0.0);
            dyn_txt.render(gpu, view, &quads);
            self.rich_text_glyphs_drawn = quads.len();
            self.last_rich_text_layout = Some(layout);
            self.dynamic_text = Some(dyn_txt);
            drawn += quads.len();
        } else {
            self.rich_text_glyphs_drawn = 0;
        }

        Ok((delta, drawn))
    }

    pub fn run_script(
        &mut self,
        gpu: &GpuDevice,
        actions: &[Game2dAction],
        out_dir: &Path,
    ) -> Result<Game2dReport, String> {
        fs::create_dir_all(out_dir)
            .map_err(|e| format!("game2d.out: {}: {e}", out_dir.display()))?;
        let target = OffscreenTarget::new(gpu, self.viewport[0], self.viewport[1])
            .map_err(|e| format!("OffscreenTarget: {e}"))?;
        let mut captures = Vec::new();

        for action in actions {
            match action {
                Game2dAction::Move { dx, dy, steps, dt } => {
                    for _ in 0..*steps {
                        self.step_player(*dx, *dy, *dt)?;
                    }
                }
                Game2dAction::Jump { impulse } => {
                    self.jump(*impulse);
                }
                Game2dAction::Step { steps, dt } => {
                    for _ in 0..*steps {
                        self.step_player(0.0, 0.0, *dt)?;
                    }
                }
                Game2dAction::Raycast {
                    origin,
                    dir,
                    max_toi,
                } => {
                    let hit = self.physics.raycast(
                        *origin,
                        *dir,
                        *max_toi,
                        self.player_elev.z,
                        Some(self.player_body),
                    );
                    let rec = hit.map(|h| RaycastHitRecord {
                        tag: self.physics.body_tag(h.body_id).unwrap_or("").to_string(),
                        point: h.point,
                        toi: h.toi,
                    });
                    self.raycast_hits.push(rec);
                }
                Game2dAction::SetTimeOfDay { t } => {
                    self.modulate = CanvasModulate::from_time_of_day(*t);
                    self.modulate.enabled = self.lighting_enabled;
                }
                Game2dAction::SetDayNightCurveTime { t } => {
                    let sample = self
                        .day_night_curve
                        .as_ref()
                        .unwrap_or(&DayNightCurve2D::stardew_default())
                        .sample(*t);
                    self.modulate.ambient = sample.ambient;
                    self.modulate.enabled = self.lighting_enabled;
                }
                Game2dAction::SetLightPos { index, pos } => {
                    if let Some(l) = self.lights.get_mut(*index) {
                        l.position = *pos;
                    }
                }
                Game2dAction::SetShadowFilter {
                    index,
                    filter,
                    smooth,
                } => {
                    if let Some(l) = self.lights.get_mut(*index) {
                        l.shadow_filter = *filter;
                        if let Some(sm) = smooth {
                            l.shadow_smooth = *sm;
                        }
                    }
                }
                Game2dAction::TriggerAnim {
                    state,
                    return_state,
                } => {
                    if let Some(g) = &mut self.anim_graph {
                        g.set_state(state, return_state.clone());
                    }
                }
                Game2dAction::AddTrauma { amount } => {
                    self.camera2d.add_trauma(*amount);
                }
                Game2dAction::BurstParticle { id, count } => {
                    if let Some(em) = self.emitters.get_mut(id) {
                        em.burst(*count);
                    }
                }
                Game2dAction::SetPaperDollTint { slot, color } => {
                    if let Some(rig) = &mut self.paper_doll {
                        rig.set_slot_tint(*slot, *color);
                    }
                }
                Game2dAction::SetPlayerHitFlash { amount, color } => {
                    if *amount > 0.0 {
                        self.player_hit_flash = Some((*amount, *color));
                    } else {
                        self.player_hit_flash = None;
                    }
                }
                Game2dAction::AdvanceClock { minutes } => {
                    self.clock.advance_minutes(*minutes);
                    for m in &mut self.machines {
                        m.tick_minutes(*minutes);
                    }
                    if self.lighting_enabled {
                        let mut cm = CanvasModulate::from_time_of_day(self.clock.time_of_day_01());
                        cm.enabled = true;
                        self.modulate = cm;
                    }
                }
                Game2dAction::StepNpcs { steps, dt } => {
                    for _ in 0..*steps {
                        for npc in &mut self.npcs {
                            npc.step_schedule(&self.clock, &self.nav_grids, *dt);
                        }
                    }
                }
                Game2dAction::PickupItem {
                    item_id,
                    count,
                    quality,
                } => {
                    self.backpack
                        .add_item(item_id, *count, *quality, &self.item_registry);
                }
                Game2dAction::Craft { recipe_id } => {
                    self.crafting_book
                        .craft(recipe_id, &mut self.backpack, &self.item_registry)?;
                }
                Game2dAction::ShipItem { item_id, count } => {
                    let removed = self.backpack.remove_item(item_id, *count);
                    if removed > 0 {
                        self.shipping_bin.add_item(
                            item_id,
                            removed,
                            ItemQuality::Normal,
                            &self.item_registry,
                        );
                    }
                }
                Game2dAction::SortInventory => {
                    self.backpack.sort(&self.item_registry);
                }
                Game2dAction::StartMachine {
                    id,
                    output_id,
                    output_count,
                    duration_minutes,
                } => {
                    if let Some(m) = self.machines.iter_mut().find(|m| m.id == *id) {
                        m.start_processing(output_id.clone(), *output_count, *duration_minutes);
                    }
                }
                Game2dAction::CollectMachine { id } => {
                    if let Some(m) = self.machines.iter_mut().find(|m| m.id == *id) {
                        m.collect_ready(&mut self.backpack, &self.item_registry)?;
                    }
                }
                Game2dAction::SleepAndSave {
                    save_file,
                    weather_seed,
                } => {
                    if !is_safe_relative(save_file) {
                        return Err(format!("game2d.save: unsafe path {save_file:?}"));
                    }
                    self.gold += self.shipping_bin.settle_shipping_bin(&self.item_registry);
                    let slept = self.clock.sleep_to_next_day(*weather_seed);
                    for m in &mut self.machines {
                        m.tick_minutes(slept);
                    }
                    let ppos = self.physics.body_pos(self.player_body).unwrap_or([0.0, 0.0]);
                    let payload = SaveV2Payload {
                        clock: self.clock.clone(),
                        gold: self.gold,
                        current_map: self.current_map.clone(),
                        player_pos: ppos,
                        backpack: self.backpack.clone(),
                        shipping_bin: self.shipping_bin.clone(),
                        machines: self.machines.clone(),
                        dialogue_flags: self.dialogue_flags.clone(),
                        npc_friendship: self
                            .npcs
                            .iter()
                            .map(|n| (n.id.clone(), n.friendship))
                            .collect(),
                        npc_positions: self
                            .npcs
                            .iter()
                            .map(|n| (n.id.clone(), n.pos))
                            .collect(),
                    };
                    let save_path = resolve_safe_relative(out_dir, save_file)?;
                    save_atomic(&save_path, &payload)?;
                }
                Game2dAction::VerifySave { save_file } => {
                    if !is_safe_relative(save_file) {
                        return Err(format!("game2d.save: unsafe path {save_file:?}"));
                    }
                    let save_path = resolve_safe_relative(out_dir, save_file)?;
                    let loaded = load_verified(&save_path)?;
                    self.save_verified = loaded.gold == self.gold;
                }
                Game2dAction::StartDialogue { npc_id } => {
                    let tree = self
                        .dialogues
                        .get(npc_id)
                        .cloned()
                        .ok_or_else(|| format!("game2d.dialogue: unknown npc {npc_id:?}"))?;
                    self.active_dialogue = Some(DialogueSession::start(npc_id.clone(), tree));
                }
                Game2dAction::ChooseDialogue { choice } => {
                    let Some(mut sess) = self.active_dialogue.take() else {
                        return Err("game2d.dialogue: no active dialogue".into());
                    };
                    let effects = sess.choose(*choice, &mut self.dialogue_flags)?;
                    for eff in effects {
                        match eff {
                            DialogueEffect::SetFlag { flag } => {
                                self.dialogue_flags.insert(flag);
                            }
                            DialogueEffect::FriendshipDelta { delta } => {
                                if let Some(npc) = self.npcs.iter_mut().find(|n| n.id == sess.npc_id)
                                {
                                    npc.friendship += delta;
                                }
                            }
                            DialogueEffect::GiveItem { item_id, count } => {
                                self.backpack.add_item(
                                    &item_id,
                                    count,
                                    ItemQuality::Normal,
                                    &self.item_registry,
                                );
                            }
                        }
                    }
                    if sess.active {
                        self.active_dialogue = Some(sess);
                    }
                }
                Game2dAction::CheckWarp => {
                    if let Some(ppos) = self.physics.body_pos(self.player_body) {
                        if let Some(w) = check_warp(&self.warps, &self.current_map, ppos).cloned() {
                            self.current_map = w.to_map;
                            self.physics.set_body_pos(self.player_body, w.target_pos)?;
                            if self.camera_fx_enabled {
                                self.camera2d.snap_to(w.target_pos);
                                self.cam = self.camera2d.to_tilemap_camera(self.cam.clear_color);
                            }
                        }
                    }
                }
                Game2dAction::InstantiatePrefab {
                    prefab,
                    name,
                    parent,
                    overrides,
                } => {
                    if !is_safe_relative(prefab) {
                        return Err(format!("game2d.prefab: unsafe path {prefab:?}"));
                    }
                    let pb = self.asset_source.read_bytes(prefab)?;
                    let pf = Prefab2D::from_json_bytes(&pb)?;
                    let pid = match parent {
                        None => None,
                        Some(ppath) => Some(
                            self.scene_tree
                                .find_by_path(ppath)
                                .ok_or_else(|| format!("game2d.prefab: parent {ppath:?} missing"))?,
                        ),
                    };
                    self.scene_tree.instantiate_prefab(
                        &pf,
                        Some(name),
                        pid,
                        overrides,
                        &mut self.signal_bus,
                    )?;
                }
                Game2dAction::TweenNode {
                    target,
                    prop,
                    from,
                    to,
                    duration,
                    trans,
                    ease,
                } => {
                    let tid = self
                        .scene_tree
                        .find_by_path(target)
                        .ok_or_else(|| format!("game2d.tween: target {target:?} missing"))?;
                    self.tween_mgr.create_tween(tid).tween_property(
                        tid,
                        prop.clone(),
                        from.clone(),
                        to.clone(),
                        *duration,
                        *trans,
                        *ease,
                    );
                }
                Game2dAction::PlayTrackAnim { name, backwards } => {
                    if *backwards {
                        self.track_anim_player.play_backwards(name)?;
                    } else {
                        self.track_anim_player.play(name)?;
                    }
                }
                Game2dAction::EmitSignal {
                    source,
                    signal,
                    payload,
                } => {
                    let sid = if source == "." {
                        NodeId::INVALID
                    } else {
                        self.scene_tree
                            .find_by_path(source)
                            .ok_or_else(|| format!("game2d.signal: source {source:?} missing"))?
                    };
                    self.signal_bus.emit(sid, signal, payload.clone());
                }
                Game2dAction::InjectInput {
                    keys_down,
                    keys_up,
                    wheel_dir,
                    dt,
                } => {
                    for k in keys_down {
                        self.input_state.set_key(k, true);
                    }
                    for k in keys_up {
                        self.input_state.set_key(k, false);
                    }
                    if *wheel_dir != 0 {
                        self.input_state.push_wheel_step(*wheel_dir);
                    }
                    self.input_state.step(*dt);
                    if self.input_state.consume_buffered("jump") {
                        self.jump(None);
                    }
                    let v = self.input_state.get_vector("move_left", "move_right", "move_up", "move_down");
                    self.step_player(v[0], v[1], *dt)?;
                }
                Game2dAction::InjectGamepad { snapshot, dt } => {
                    self.input_state.set_gamepad(snapshot.clone());
                    self.input_state.step(*dt);
                    if self.input_state.consume_buffered("jump") {
                        self.jump(None);
                    }
                    let v = self.input_state.get_vector("move_left", "move_right", "move_up", "move_down");
                    self.step_player(v[0], v[1], *dt)?;
                }
                Game2dAction::TriggerHotReload => {
                    let _ = self.hot_reload()?;
                }
                Game2dAction::SetPostFx { config } => {
                    self.postfx_cfg = config.clone();
                }
                Game2dAction::SetPropMaterialParams { prop_id, params } => {
                    if let Some(p) = self.props.iter_mut().find(|p| p.id == *prop_id) {
                        p.material_params = *params;
                    }
                }
                Game2dAction::PushTrailPoint { pos } => {
                    self.trail.push_point(*pos);
                }
                Game2dAction::MoveCamera { dx, dy } => {
                    self.cam.left += *dx;
                    self.cam.top += *dy;
                }
                Game2dAction::StepPlatformer {
                    ix,
                    jump,
                    drop_through,
                    steps,
                    dt,
                } => {
                    for i in 0..*steps {
                        self.elapsed_sec += *dt;
                        for mp in &mut self.moving_platforms {
                            mp.step(*dt);
                        }
                        if let Some(pb) = &mut self.platformer_body {
                            pb.step(
                                *dt,
                                *ix,
                                *jump && i == 0,
                                *drop_through && i == 0,
                                &self.solid_boxes,
                                &self.one_way_platforms,
                                &self.slopes,
                                &self.moving_platforms,
                            );
                            let ppos = pb.pos;
                            self.physics.set_body_pos(self.player_body, ppos)?;
                            if self.camera_fx_enabled {
                                self.camera2d.follow(ppos, *dt);
                                self.cam = self.camera2d.to_tilemap_camera(self.cam.clear_color);
                            }
                        }
                    }
                }
                Game2dAction::TriggerSpatialAudio { emitter_id } => {
                    if let Some(em) = self
                        .audio_emitters
                        .iter()
                        .find(|e| e.id == *emitter_id)
                        .cloned()
                    {
                        if !self.audio_engine.has_sound(&em.sound_key) {
                            let wav = build_dummy_wav_bytes(22050, 880);
                            self.audio_engine.load_bytes(&em.sound_key, wav)?;
                        }
                        let lpos = self
                            .platformer_body
                            .as_ref()
                            .map(|p| p.pos)
                            .or_else(|| self.physics.body_pos(self.player_body))
                            .unwrap_or([0.0, 0.0]);
                        let listener = AudioListener2d {
                            position: lpos,
                            pan_range: 6.0,
                        };
                        let sample = self.audio_engine.play_sfx_spatial(&em, listener, 1.0)?;
                        self.spatial_audio_samples.push((
                            em.id,
                            sample.volume,
                            sample.pan,
                        ));
                    }
                }
                Game2dAction::StepSkeletonIk {
                    skeleton_id,
                    upper_idx,
                    lower_idx,
                    target,
                    bend_sign,
                } => {
                    if let Some(sk) = self.skeletons.iter_mut().find(|s| s.id == *skeleton_id) {
                        TwoBoneIk2d::apply_to_skeleton(sk, *upper_idx, *lower_idx, *target, *bend_sign);
                        if let Some(tip) = sk.end_effector(*lower_idx) {
                            self.ik_end_effector_err =
                                (tip[0] - target[0]).hypot(tip[1] - target[1]);
                        }
                    }
                }
                Game2dAction::StepSkeletonFabrik {
                    skeleton_id,
                    chain,
                    target,
                    max_iters,
                } => {
                    if let Some(sk) = self.skeletons.iter_mut().find(|s| s.id == *skeleton_id) {
                        self.ik_end_effector_err =
                            FabrikIk2d::apply_to_chain(sk, chain, *target, *max_iters);
                    }
                }
                Game2dAction::StepNavCrowd { steps, dt } => {
                    let nav_ref = self.nav_region.as_ref();
                    let obs = &self.nav_obstacles;
                    if let Some(crowd) = &mut self.rvo_crowd {
                        for _ in 0..*steps {
                            self.elapsed_sec += *dt;
                            crowd.step_with_obstacles(*dt, nav_ref, obs);
                        }
                    }
                }
                Game2dAction::AdvanceRichText { dt, skip } => {
                    self.elapsed_sec += *dt;
                    if let Some(rt) = &mut self.rich_text {
                        if *skip {
                            rt.skip();
                        } else {
                            rt.step(*dt);
                        }
                    }
                }
                Game2dAction::SetLocale { locale, text_key } => {
                    self.i18n.set_locale(locale)?;
                    let k = text_key
                        .clone()
                        .or_else(|| self.rich_text_key.clone());
                    if let Some(key) = k {
                        let txt = self.i18n.tr(&key);
                        self.rich_text_key = Some(key);
                        self.rich_text =
                            Some(RichTextLabelState::new(txt, [0.95, 0.96, 1.0, 1.0], 24.0));
                    }
                }
                Game2dAction::StepCharacterBody {
                    move_x,
                    move_y,
                    jump,
                    dt,
                    steps,
                } => {
                    for i in 0..*steps {
                        self.elapsed_sec += *dt;
                        self.physics.step(*dt);
                        if let Some(cb) = &mut self.character_body {
                            cb.velocity[0] = *move_x;
                            if cb.config.motion_mode == MotionMode2d::Floating {
                                cb.velocity[1] = *move_y;
                            }
                            if *jump && i == 0 {
                                cb.queue_jump();
                            }
                            cb.move_and_slide(&mut self.physics, *dt)?;
                            let events = self.physics.step_area_overlaps();
                            self.area_enter_events +=
                                events.into_iter().filter(|e| e.entered).count();
                            if self.camera_fx_enabled {
                                self.camera2d.follow(cb.pos, *dt);
                                self.cam = self.camera2d.to_tilemap_camera(self.cam.clear_color);
                            }
                        }
                    }
                }
                Game2dAction::ClickRichText { screen_x, screen_y } => {
                    if let Some(hit) = self
                        .last_rich_text_layout
                        .as_ref()
                        .and_then(|l| l.hit_test_url([*screen_x, *screen_y]))
                    {
                        self.clicked_url = Some(hit.to_string());
                    }
                }
                Game2dAction::SetCanvasGroupAlpha { alpha } => {
                    self.canvas_group.enabled = true;
                    self.canvas_group.modulate[3] = alpha.clamp(0.0, 1.0);
                }
                Game2dAction::SetDirectionalLight {
                    index,
                    direction,
                    intensity,
                    color,
                    shadow_enabled,
                } => {
                    if let Some(dl) = self.directional_lights.get_mut(*index) {
                        if let Some(d) = direction {
                            dl.direction = *d;
                        }
                        if let Some(inten) = intensity {
                            dl.intensity = *inten;
                        }
                        if let Some(c) = color {
                            dl.color = *c;
                        }
                        if let Some(se) = shadow_enabled {
                            dl.shadow_enabled = *se;
                        }
                    }
                }
                Game2dAction::StepGpuParticles { dt, steps } => {
                    if !self.gpu_particle_configs.is_empty() && self.gpu_particle_systems.is_empty() {
                        for cfg in &self.gpu_particle_configs {
                            let sys = GpuParticles2dSystem::new(gpu, target.format, cfg.clone())
                                .map_err(|e| format!("GpuParticles2dSystem: {e}"))?;
                            self.gpu_particle_systems.push(sys);
                        }
                    }
                    if self.gpu_sdf_enabled && self.gpu_sdf_pass.is_none() {
                        let mut sdf =
                            GpuSdf2dPass::new(gpu, 128).map_err(|e| format!("GpuSdf2dPass: {e}"))?;
                        let cam_rect = [
                            self.cam.left,
                            self.cam.top,
                            self.cam.width,
                            self.cam.height,
                        ];
                        sdf.rebuild(gpu, cam_rect, &self.occluders);
                        self.sdf_grid_size = sdf.grid_size();
                        self.gpu_sdf_pass = Some(sdf);
                    }
                    for _ in 0..*steps {
                        self.elapsed_sec += *dt;
                        for sys in &mut self.gpu_particle_systems {
                            sys.step_with_sdf(gpu, *dt, self.gpu_sdf_pass.as_ref());
                        }
                    }
                }
                Game2dAction::SetAnimTreeParam { name, value } => {
                    if let Some(tree) = &mut self.anim_tree {
                        tree.set_param(name, *value);
                    }
                }
                Game2dAction::TravelAnimState { state } => {
                    if let Some(tree) = &mut self.anim_tree {
                        tree.travel(state);
                    }
                }
                Game2dAction::StepAnimTree { dt, steps } => {
                    if let Some(tree) = &mut self.anim_tree {
                        let mut last_pose = None;
                        for _ in 0..*steps {
                            self.elapsed_sec += *dt;
                            last_pose = Some(tree.step(*dt));
                        }
                        if let Some(pose) = last_pose {
                            if let Some(skel) = self.skeletons.first_mut() {
                                for (bi, rot) in pose.bone_rotations {
                                    if let Some(b) = skel.bones.get_mut(bi) {
                                        b.local_angle_rad = rot;
                                        b.clamp_local_rot();
                                    }
                                }
                            }
                        }
                    }
                }
                Game2dAction::StepPathFollow { dt, steps } => {
                    let mut next_positions = Vec::with_capacity(self.path_followers.len());
                    for _ in 0..*steps {
                        self.elapsed_sec += *dt;
                        next_positions.clear();
                        for pf in &mut self.path_followers {
                            if let Some(path) = self.paths.iter_mut().find(|p| p.id == pf.path_id) {
                                let (pos, _) = pf.advance(*dt, &mut path.curve);
                                next_positions.push(pos);
                            }
                        }
                    }
                    if !next_positions.is_empty() {
                        self.path_follower_positions = next_positions;
                    }
                }
                Game2dAction::StepJiggle { dt, steps, wind } => {
                    for _ in 0..*steps {
                        self.elapsed_sec += *dt;
                        for jc in &mut self.jiggle_chains {
                            jc.step(*dt, *wind);
                        }
                    }
                }
                Game2dAction::StepSkeletonCcd {
                    skeleton_id,
                    chain,
                    target,
                    max_iters,
                } => {
                    if let Some(sk) = self.skeletons.iter_mut().find(|s| s.id == *skeleton_id) {
                        self.ik_end_effector_err =
                            CcdIk2d::apply_to_chain(sk, chain, *target, *max_iters);
                    }
                }
                Game2dAction::StepSpatialAudio { listener, dt } => {
                    self.elapsed_sec += *dt;
                    self.spatial_stream_tracks = self.audio_engine.step_spatial_streams(
                        AudioListener2d {
                            position: *listener,
                            pan_range: 6.0,
                        },
                        *dt,
                    );
                }
                Game2dAction::ToggleNavObstacle { id, active } => {
                    for o in &mut self.nav_obstacles {
                        if o.id == *id {
                            o.active = *active;
                        }
                    }
                    if let Some(map) = &mut self.nav_map {
                        for o in &mut map.obstacles {
                            if o.id == *id {
                                o.active = *active;
                            }
                        }
                    }
                }
                Game2dAction::QueryNavMapPath {
                    start,
                    goal,
                    layer_mask,
                } => {
                    if let Some(map) = &self.nav_map {
                        self.queried_nav_map_path = map.find_path(*start, *goal, *layer_mask);
                    } else if let Some(reg) = &self.nav_region {
                        self.queried_nav_map_path = reg.find_path(*start, *goal);
                    }
                }
                Game2dAction::Capture { label } => {
                    if !is_safe_relative(&format!("{label}.png")) {
                        return Err(format!("game2d.capture: unsafe label {label:?}"));
                    }
                    let (delta, drawn) =
                        self.render_to_view(gpu, target.format, target.view())?;
                    let (png, _) = capture_png(gpu, &target)
                        .map_err(|e| format!("capture_png: {e}"))?;
                    let sha = sha256_hex(&png);
                    let png_path = resolve_safe_relative(out_dir, &format!("{label}.png"))?;
                    fs::write(&png_path, &png)
                        .map_err(|e| format!("write {}: {e}", png_path.display()))?;
                    captures.push(CaptureRecord {
                        label: label.clone(),
                        path: png_path.to_string_lossy().into_owned(),
                        sha256: sha,
                        rebuilt_chunks_delta: delta,
                        total_quads_drawn: drawn,
                    });
                }
            }
        }

        let player_pos = self.physics.body_pos(self.player_body).unwrap_or([0.0, 0.0]);
        let active_particles: usize = self.emitters.values().map(|e| e.active_count()).sum();
        let camera_rect = [
            self.cam.left,
            self.cam.top,
            self.cam.width,
            self.cam.height,
        ];
        let npc_positions: BTreeMap<String, [f32; 2]> =
            self.npcs.iter().map(|n| (n.id.clone(), n.pos)).collect();
        let npc_paths_len: BTreeMap<String, usize> = self
            .npcs
            .iter()
            .map(|n| (n.id.clone(), n.current_path.len()))
            .collect();
        let machines_ready: Vec<String> = self
            .machines
            .iter()
            .filter(|m| m.ready)
            .map(|m| m.id.clone())
            .collect();
        Ok(Game2dReport {
            title: self.title.clone(),
            raw_solid_tiles: self.raw_solid_tiles,
            merged_collider_count: self.merged_collider_count,
            autobump_footprints: self.autobump_footprints.clone(),
            player_pos,
            player_z: self.player_elev.z,
            peak_player_z: self.peak_player_z,
            triggered_sensors: self.triggered_sensors.iter().cloned().collect(),
            raycast_hits: self.raycast_hits.clone(),
            captures,
            anim_notifies: self.anim_notifies.clone(),
            active_particles,
            camera_rect,
            ambient_rgb: self.modulate.ambient,
            paper_doll_layers_drawn: self.paper_doll_layers_drawn,
            clock_text: self.clock.formatted_time(),
            gold: self.gold,
            current_map: self.current_map.clone(),
            inventory_counts: self.backpack.item_totals(),
            npc_positions,
            npc_paths_len,
            dialogue_flags: self.dialogue_flags.iter().cloned().collect(),
            machines_ready,
            save_verified: self.save_verified,
            scene_nodes: self.scene_tree.live_count(),
            signals_dispatched: self.signal_bus.history().to_vec(),
            active_tweens: self.tween_mgr.active_count(),
            anim_player_clip: self.track_anim_player.current_clip().map(str::to_string),
            hot_reload_count: self.hot_reload_count,
            input_vector: self.input_state.get_vector("move_left", "move_right", "move_up", "move_down"),
            shadow_occluder_count: self.occluders.len(),
            lit_normal_sprites_drawn: self.lit_normal_sprites_drawn,
            custom_material_sprites_drawn: self.custom_material_sprites_drawn,
            gpu_particle_count: self
                .gpu_particle_systems
                .iter()
                .map(|s| s.active_count())
                .sum(),
            vector_primitives_drawn: self.vector_primitives_drawn,
            postfx_enabled: self.postfx_cfg.enabled,
            platformer_on_floor: self.platformer_body.as_ref().is_some_and(|p| p.on_floor),
            platformer_on_slope: self.platformer_body.as_ref().is_some_and(|p| p.on_slope),
            platformer_carried_by: self
                .platformer_body
                .as_ref()
                .and_then(|p| p.carried_by.clone()),
            spatial_audio_samples: self.spatial_audio_samples.clone(),
            ik_end_effector_err: self.ik_end_effector_err,
            nav_path_len: self
                .nav_region
                .as_ref()
                .zip(self.rvo_crowd.as_ref())
                .and_then(|(nav, cr)| cr.agents.first().map(|ag| nav.find_path(ag.pos, ag.goal).len()))
                .unwrap_or(0),
            rvo_min_clearance: self
                .rvo_crowd
                .as_ref()
                .map(|cr| cr.min_pairwise_clearance())
                .unwrap_or(0.0),
            rich_text_visible: self
                .rich_text
                .as_ref()
                .map(|rt| rt.visible_count())
                .unwrap_or(0),
            rich_text_rendered: self
                .rich_text
                .as_ref()
                .map(|rt| rt.visible_text())
                .unwrap_or_default(),
            active_locale: self.i18n.active_locale.clone(),
            char_on_floor: self.character_body.as_ref().is_some_and(|c| c.on_floor),
            char_on_wall: self.character_body.as_ref().is_some_and(|c| c.on_wall),
            char_on_ceiling: self.character_body.as_ref().is_some_and(|c| c.on_ceiling),
            char_floor_normal: self
                .character_body
                .as_ref()
                .map(|c| c.floor_normal)
                .unwrap_or([0.0, 0.0]),
            char_wall_normal: self
                .character_body
                .as_ref()
                .map(|c| c.wall_normal)
                .unwrap_or([0.0, 0.0]),
            char_active_area_bus: self
                .character_body
                .as_ref()
                .and_then(|c| c.active_space.audio_bus.clone()),
            char_effective_gravity: self
                .character_body
                .as_ref()
                .map(|c| c.active_space.gravity)
                .unwrap_or([0.0, 0.0]),
            area_enter_events: self.area_enter_events,
            rich_text_glyphs_drawn: self.rich_text_glyphs_drawn,
            rich_text_line_count: self
                .last_rich_text_layout
                .as_ref()
                .map(|l| l.line_count)
                .unwrap_or(0),
            clicked_url: self.clicked_url.clone(),
            canvas_layer_count: self.canvas_layers.len(),
            canvas_group_alpha: self.canvas_group.modulate[3],
            back_buffer_copies: self
                .back_buffer_copy
                .as_ref()
                .map_or(0, |b| b.copy_count()),
            directional_light_count: self.directional_lights.len(),
            sdf_grid_size: self.sdf_grid_size,
            multimesh_drawn: self.multimesh_drawn,
            anim_tree_state: self
                .anim_tree
                .as_ref()
                .and_then(|t| t.active_state_name()),
            anim_tree_blend_weights: self
                .anim_tree
                .as_ref()
                .map(|t| t.last_weights.clone())
                .unwrap_or_default(),
            path_follower_positions: self.path_follower_positions.clone(),
            visible_notifiers_on_screen: self.visible_notifiers_on_screen,
            skinned_meshes_drawn: self.skinned_meshes_drawn,
            jiggle_tip_pos: self
                .jiggle_chains
                .first()
                .and_then(|j| j.nodes.last().map(|n| n.pos)),
            nav_map_path_len: self.queried_nav_map_path.len(),
            orca_agent_count: self.rvo_crowd.as_ref().map_or(0, |c| c.agents.len()),
            dsp_reverb_tail_rms: if self.dsp_bus_preset.is_some() {
                measure_reverb_tail_rms(44100)
            } else {
                0.0
            },
            dsp_lpf_attenuation_db: if self.dsp_bus_preset.is_some() {
                (-measure_lpf_attenuation_db(44100, 700.0, 5500.0)).max(0.0)
            } else {
                0.0
            },
            spatial_stream_tracks: self.spatial_stream_tracks.clone(),
            vfs_source_kind: self.asset_source.source_kind().to_string(),
            vfs_entry_count: self.asset_source.entry_count(),
            baked_physics_polys: self.baked_physics_polys.len(),
            baked_nav_polys: self.baked_nav_polys.len(),
            baked_occluder_polys: self.baked_occluder_polys.len(),
            scene_tile_instances: self.scene_tile_instances.len(),
        })
    }
}

fn shape_outline_polygon(pos: [f32; 2], shape: &ColliderShape2d) -> Option<Vec<[f32; 2]>> {
    match shape {
        ColliderShape2d::Box { half_extents } => {
            let [hx, hy] = *half_extents;
            Some(vec![
                [pos[0] - hx, pos[1] - hy],
                [pos[0] + hx, pos[1] - hy],
                [pos[0] + hx, pos[1] + hy],
                [pos[0] - hx, pos[1] + hy],
            ])
        }
        ColliderShape2d::Circle { radius } => {
            let mut pts = Vec::with_capacity(12);
            for i in 0..12 {
                let ang = std::f32::consts::TAU * (i as f32 / 12.0);
                pts.push([pos[0] + radius * ang.cos(), pos[1] + radius * ang.sin()]);
            }
            Some(pts)
        }
        ColliderShape2d::CapsuleY {
            half_height,
            radius,
        } => {
            let hy = half_height + radius;
            let hx = *radius;
            Some(vec![
                [pos[0] - hx, pos[1] - hy],
                [pos[0] + hx, pos[1] - hy],
                [pos[0] + hx, pos[1] + hy],
                [pos[0] - hx, pos[1] + hy],
            ])
        }
        ColliderShape2d::ConvexPolygon { points } | ColliderShape2d::ConcavePolygon { points } => {
            if points.len() < 3 {
                None
            } else {
                Some(points.iter().map(|p| [pos[0] + p[0], pos[1] + p[1]]).collect())
            }
        }
    }
}

fn build_dummy_wav_bytes(sample_rate: u32, num_samples: usize) -> Vec<u8> {
    let data_bytes = (num_samples * 2) as u32;
    let riff_size = 36 + data_bytes;
    let byte_rate = sample_rate * 2;
    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for i in 0..num_samples {
        let phase = (i as f32) * 440.0 * std::f32::consts::TAU / (sample_rate as f32);
        let s = (phase.sin() * 4000.0) as i16;
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

fn find_occupied_bounds(map: &TileMapV2) -> ([i32; 2], [i32; 2]) {
    let mut min_x = i32::MAX;
    let mut min_y = i32::MAX;
    let mut max_x = i32::MIN;
    let mut max_y = i32::MIN;
    // Sample conservatively using camera/origin scan across sparse chunks up to [-64..128]
    for cy in -64..128 {
        for cx in -64..128 {
            let mut any = false;
            for l in 0..map.layers().len() {
                if map.get_tile(l, cx, cy).is_some() {
                    any = true;
                    break;
                }
            }
            if any {
                let _ = v2_chunk_of([cx, cy]);
                let _ = V2_CHUNK_EDGE;
                min_x = min_x.min(cx);
                min_y = min_y.min(cy);
                max_x = max_x.max(cx);
                max_y = max_y.max(cy);
            }
        }
    }
    if min_x == i32::MAX {
        ([0, 0], [-1, -1])
    } else {
        ([min_x, min_y], [max_x, max_y])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn window2d_loads_merges_colliders_and_jumps_fence() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("age_win2d_{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        let mut rgba = vec![0u8; 32 * 32 * 4];
        for p in rgba.chunks_exact_mut(4) {
            p.copy_from_slice(&[80, 160, 80, 255]);
        }
        let png = agp::assets::encode_png_rgba(32, 32, &rgba).unwrap();
        fs::write(dir.join("atlas.png"), png).unwrap();

        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{"id": "a", "path": "atlas.png", "width": 32, "height": 32}],
                "tiles": [
                    {"id": 1, "name": "grass", "atlas": "a", "rect": [0, 0, 16, 16]},
                    {"id": 2, "name": "fence", "atlas": "a", "rect": [16, 0, 16, 16], "solid": true, "collider_height": 0.5}
                ]
            }))
            .unwrap(),
        )
        .unwrap();
        let mut cells = Vec::new();
        for y in 0..5 {
            cells.push(serde_json::json!({"x": 3, "y": y, "tile_id": 2}));
        }
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ysort", "pass": "y_sort", "cells": cells}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/1",
                "title": "win2d_test",
                "tilemap": "map.json",
                "camera": {"left": 0.0, "top": 0.0, "width": 8.0, "height": 5.0},
                "player": {"atlas": "a", "rect": [0, 0, 16, 16], "spawn": [1.5, 2.5], "size": [1.0, 1.0], "radius": 0.3, "speed": 5.0, "jump_impulse": 9.5},
                "triggers": [{"id": "east_zone", "min": [4.2, 1.5], "max": [5.5, 3.5], "base_elevation": 0.0, "height": 2.0}]
            }))
            .unwrap(),
        )
        .unwrap();

        let mut session = Window2dSession::load(&dir).unwrap();
        assert_eq!(session.raw_solid_tiles, 5);
        assert_eq!(session.merged_collider_count, 1);

        session.jump(None);
        for _ in 0..36 {
            session.step_player(1.0, 0.0, 1.0 / 60.0).unwrap();
        }
        assert!(session.triggered_sensors.contains("east_zone"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn window2d_runs_lighting_particles_paperdoll_and_anim_notify() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("age_win2d_2a_{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        let mut rgba = vec![0u8; 64 * 32 * 4];
        for p in rgba.chunks_exact_mut(4) {
            p.copy_from_slice(&[200, 200, 200, 255]);
        }
        let png = agp::assets::encode_png_rgba(64, 32, &rgba).unwrap();
        fs::write(dir.join("atlas.png"), png).unwrap();

        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{"id": "a", "path": "atlas.png", "width": 64, "height": 32}],
                "tiles": [{"id": 1, "name": "ground", "atlas": "a", "rect": [0, 0, 16, 16]}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": [{"x": 2, "y": 2, "tile_id": 1}]}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/1",
                "title": "win2d_2a_test",
                "tilemap": "map.json",
                "viewport": [128, 96],
                "camera": {"left": 0.0, "top": 0.0, "width": 8.0, "height": 6.0},
                "player": {"atlas": "a", "rect": [0, 0, 16, 16], "spawn": [2.5, 2.5], "size": [1.0, 1.0], "radius": 0.3, "speed": 4.0, "jump_impulse": 8.0},
                "lighting": {"enabled": true, "time_of_day": 0.78, "lights": [{"position": [2.5, 2.5], "radius": 2.5, "color": [1.0, 0.85, 0.5], "intensity": 1.0}]},
                "particles": [{"id": "dust", "preset": "soil_burst", "atlas": "a", "rect": [16, 0, 8, 8], "origin": [2.5, 2.5], "initial_burst": 4}],
                "anim_clips": {
                    "idle:south": {"fps": 4.0, "looping": true, "frames": [[0, 0, 16, 16]]},
                    "tool_use:south": {"fps": 10.0, "looping": false, "frames": [[0, 0, 16, 16], [16, 0, 16, 16]], "notifies": [{"frame": 1, "event": "hoe_strike"}]}
                },
                "paper_doll": {
                    "layers": [
                        {"slot": "body", "atlas": "a", "z_order": 0},
                        {"slot": "shirt", "atlas": "a", "z_order": 1, "tint": [0.9, 0.3, 0.2, 1.0]}
                    ]
                }
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Window2dSession::load(&dir).unwrap();
        let report = session
            .run_script(
                &gpu,
                &[
                    Game2dAction::TriggerAnim {
                        state: "tool_use".into(),
                        return_state: Some("idle".into()),
                    },
                    Game2dAction::Step {
                        steps: 15,
                        dt: 1.0 / 60.0,
                    },
                    Game2dAction::Capture {
                        label: "frame".into(),
                    },
                ],
                &dir.join("out"),
            )
            .unwrap();
        assert_eq!(report.paper_doll_layers_drawn, 2);
        assert!(report.anim_notifies.iter().any(|e| e.event == "hoe_strike"));
        assert!(report.active_particles > 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn window2d_runs_astar_npcs_craft_ship_sleep_and_save_v2() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("age_win2d_2b_{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        let mut rgba = vec![0u8; 32 * 32 * 4];
        for p in rgba.chunks_exact_mut(4) {
            p.copy_from_slice(&[180, 180, 180, 255]);
        }
        let png = agp::assets::encode_png_rgba(32, 32, &rgba).unwrap();
        fs::write(dir.join("atlas.png"), png).unwrap();

        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{"id": "a", "path": "atlas.png", "width": 32, "height": 32}],
                "tiles": [
                    {"id": 1, "name": "grass", "atlas": "a", "rect": [0, 0, 16, 16], "props": {"nav_cost": 1.0}},
                    {"id": 2, "name": "wall", "atlas": "a", "rect": [16, 0, 16, 16], "solid": true}
                ]
            }))
            .unwrap(),
        )
        .unwrap();
        let mut cells = Vec::new();
        for y in 0..5 {
            for x in 0..7 {
                let tid = if x == 3 && y >= 2 { 2 } else { 1 };
                cells.push(serde_json::json!({"x": x, "y": y, "tile_id": tid}));
            }
        }
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": cells}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/1",
                "title": "win2d_2b_test",
                "tilemap": "map.json",
                "viewport": [128, 96],
                "camera": {"left": 0.0, "top": 0.0, "width": 7.0, "height": 5.0},
                "player": {"atlas": "a", "rect": [0, 0, 16, 16], "spawn": [1.5, 1.5], "size": [1.0, 1.0], "radius": 0.3, "speed": 4.0, "jump_impulse": 8.0},
                "nav_enabled": true,
                "initial_gold": 50,
                "items": [
                    {"id": "rice", "name": "Rice", "max_stack": 99, "sell_price": 40},
                    {"id": "onigiri", "name": "Onigiri", "max_stack": 99, "sell_price": 120}
                ],
                "recipes": [
                    {"id": "make_onigiri", "output_id": "onigiri", "output_count": 1, "ingredients": [{"item_id": "rice", "count": 2}]}
                ],
                "npcs": [
                    {"id": "elder", "name": "Elder", "atlas": "a", "rect": [0, 0, 16, 16], "map_id": "main", "pos": [1.5, 3.5], "speed": 4.0, "schedule": [{"start_minute": 360, "map_id": "main", "target_cell": [5, 3]}]}
                ],
                "machines": [
                    {"id": "mill", "map_id": "cottage", "pos": [2.0, 2.0]}
                ]
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Window2dSession::load(&dir).unwrap();
        let report = session
            .run_script(
                &gpu,
                &[
                    Game2dAction::StepNpcs { steps: 60, dt: 0.05 },
                    Game2dAction::PickupItem { item_id: "rice".into(), count: 3, quality: ItemQuality::Normal },
                    Game2dAction::Craft { recipe_id: "make_onigiri".into() },
                    Game2dAction::ShipItem { item_id: "onigiri".into(), count: 1 },
                    Game2dAction::StartMachine { id: "mill".into(), output_id: "rice".into(), output_count: 2, duration_minutes: 120 },
                    Game2dAction::SleepAndSave { save_file: "save_slot1.json".into(), weather_seed: 2 },
                    Game2dAction::VerifySave { save_file: "save_slot1.json".into() },
                    Game2dAction::Capture { label: "frame".into() },
                ],
                &dir.join("out"),
            )
            .unwrap();
        assert_eq!(report.gold, 170);
        assert!(report.save_verified);
        assert!(report.machines_ready.contains(&"mill".to_string()));
        assert!(report.npc_positions["elder"][0] > 5.0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn window2d_runs_scene2d_prefab_signals_tween_and_anim_player() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("age_win2d_5a_{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        let mut rgba = vec![0u8; 32 * 32 * 4];
        for p in rgba.chunks_exact_mut(4) {
            p.copy_from_slice(&[240, 190, 90, 255]);
        }
        let png = agp::assets::encode_png_rgba(32, 32, &rgba).unwrap();
        fs::write(dir.join("atlas.png"), png).unwrap();
        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{"id": "a", "path": "atlas.png", "width": 32, "height": 32}],
                "tiles": [{"id": 1, "name": "floor", "atlas": "a", "rect": [0, 0, 16, 16]}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": [{"x": 2, "y": 2, "tile_id": 1}]}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("orb.prefab2d.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.prefab2d/1",
                "nodes": [{
                    "name": "orb",
                    "kind": "sprite2d",
                    "atlas": "a",
                    "rect": [0, 0, 16, 16],
                    "size": [1.0, 1.0],
                    "groups": ["orbs"]
                }]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("scene.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.scene2d/1",
                "nodes": [
                    {"name": "stage", "kind": "node2d", "transform": {"position": [2.0, 2.0]}},
                    {"name": "hero_node", "parent": "stage", "kind": "sprite2d", "atlas": "a", "rect": [0, 0, 16, 16], "size": [1.0, 1.0]}
                ]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "win2d_5a_test",
                "tilemap": "map.json",
                "scene2d": "scene.json",
                "viewport": [128, 96],
                "camera": {"left": 0.0, "top": 0.0, "width": 6.0, "height": 4.5},
                "player": {"atlas": "a", "rect": [0, 0, 16, 16], "spawn": [1.0, 1.0], "size": [1.0, 1.0], "radius": 0.3, "speed": 4.0, "jump_impulse": 8.0},
                "track_anims": {
                    "pulse": {
                        "duration": 0.2,
                        "looping": false,
                        "tracks": [
                            {"node_path": "stage/hero_node", "property": "position_x", "interpolation": "linear", "keyframes": [{"time": 0.0, "value": {"type": "float", "value": 0.0}}, {"time": 0.2, "value": {"type": "float", "value": 2.0}}]}
                        ]
                    }
                }
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Window2dSession::load(&dir).unwrap();
        let report = session
            .run_script(
                &gpu,
                &[
                    Game2dAction::InstantiatePrefab {
                        prefab: "orb.prefab2d.json".into(),
                        name: "orb_a".into(),
                        parent: Some("stage".into()),
                        overrides: vec![NodeOverride {
                            target_path: ".".into(),
                            position: Some([1.5, 0.5]),
                            ..Default::default()
                        }],
                    },
                    Game2dAction::TweenNode {
                        target: "stage/orb_a".into(),
                        prop: TweenProp::Scale,
                        from: None,
                        to: TweenValue::Vec2([1.8, 1.8]),
                        duration: 0.2,
                        trans: TransitionType::Back,
                        ease: EaseType::Out,
                    },
                    Game2dAction::PlayTrackAnim {
                        name: "pulse".into(),
                        backwards: false,
                    },
                    Game2dAction::Step {
                        steps: 15,
                        dt: 1.0 / 60.0,
                    },
                    Game2dAction::Capture {
                        label: "frame".into(),
                    },
                ],
                &dir.join("out"),
            )
            .unwrap();
        assert_eq!(report.scene_nodes, 3);
        assert_eq!(report.active_tweens, 0);
        assert!(report.signals_dispatched.iter().any(|s| s.signal == "tween_finished"));
        assert!(report.signals_dispatched.iter().any(|s| s.signal == "animation_finished"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn window2d_handles_inputmap_gamepad_and_hot_reload() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("age_win2d_5b_{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        let mut rgba = vec![0u8; 32 * 32 * 4];
        for p in rgba.chunks_exact_mut(4) {
            p.copy_from_slice(&[120, 210, 140, 255]);
        }
        let png = agp::assets::encode_png_rgba(32, 32, &rgba).unwrap();
        fs::write(dir.join("atlas.png"), png).unwrap();
        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{"id": "a", "path": "atlas.png", "width": 32, "height": 32}],
                "tiles": [{"id": 1, "name": "grass", "atlas": "a", "rect": [0, 0, 16, 16]}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": [{"x": 1, "y": 1, "tile_id": 1}]}]
            }))
            .unwrap(),
        )
        .unwrap();
        InputMapDoc::default()
            .save_file(&dir.join("input_map.json"))
            .unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "win2d_5b_test",
                "tilemap": "map.json",
                "input_map": "input_map.json",
                "hot_reload": true,
                "viewport": [128, 96],
                "camera": {"left": 0.0, "top": 0.0, "width": 6.0, "height": 4.5},
                "player": {"atlas": "a", "rect": [0, 0, 16, 16], "spawn": [1.0, 1.0], "size": [1.0, 1.0], "radius": 0.3, "speed": 4.0, "jump_impulse": 8.0}
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Window2dSession::load(&dir).unwrap();
        let mut gp = GamepadSnapshot {
            connected: true,
            ..Default::default()
        };
        gp.buttons.insert(agp::input2d::GamepadBtn::South);
        gp.axes[agp::input2d::GamepadAxis::LeftX.index()] = 1.0;

        let mut im_doc = InputMapDoc::default();
        im_doc.buffer_secs = 0.25;
        im_doc.save_file(&dir.join("input_map.json")).unwrap();

        let report = session
            .run_script(
                &gpu,
                &[
                    Game2dAction::InjectGamepad {
                        snapshot: gp,
                        dt: 0.05,
                    },
                    Game2dAction::TriggerHotReload,
                    Game2dAction::Capture {
                        label: "frame".into(),
                    },
                ],
                &dir.join("out"),
            )
            .unwrap();
        assert!(report.player_pos[0] > 1.05);
        assert!(report.peak_player_z > 0.0);
        assert_eq!(report.hot_reload_count, 1);
        assert!((session.input_state.map.buffer_secs - 0.25).abs() < 1e-4);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn window2d_renders_occluder_shadows_and_normal_lit_sprites() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("age_win2d_w2d6_{stamp}"));
        fs::create_dir_all(&dir).unwrap();

        let mut rgba = vec![0u8; 32 * 32 * 4];
        for y in 0..32 {
            for x in 0..32 {
                let idx = (y * 32 + x) * 4;
                if y < 16 {
                    // Top tile: light neutral courtyard floor
                    rgba[idx..idx + 4].copy_from_slice(&[210, 210, 210, 255]);
                } else {
                    // Bottom tile: bright beveled crystal pillar
                    let c = if x < 16 { 90u8 } else { 230u8 };
                    rgba[idx..idx + 4].copy_from_slice(&[c, 220, 240, 255]);
                }
            }
        }
        let png = agp::assets::encode_png_rgba(32, 32, &rgba).unwrap();
        fs::write(dir.join("atlas.png"), png).unwrap();

        // Explicit linear normal map for bottom tile: left half tilts -X, right half tilts +X
        let mut nrgba = vec![128u8; 32 * 32 * 4];
        for y in 0..32 {
            for x in 0..32 {
                let idx = (y * 32 + x) * 4;
                let nx = if x < 16 { 30u8 } else { 226u8 };
                nrgba[idx..idx + 4].copy_from_slice(&[nx, 128, 220, 255]);
            }
        }
        let npng = agp::assets::encode_png_rgba(32, 32, &nrgba).unwrap();
        fs::write(dir.join("atlas_n.png"), npng).unwrap();

        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [
                    {"id": "a", "path": "atlas.png", "width": 32, "height": 32},
                    {"id": "a_n", "path": "atlas_n.png", "width": 32, "height": 32}
                ],
                "tiles": [{"id": 1, "name": "floor", "atlas": "a", "rect": [0, 0, 16, 16]}]
            }))
            .unwrap(),
        )
        .unwrap();

        let mut cells = Vec::new();
        for y in 0..6 {
            for x in 0..8 {
                cells.push(serde_json::json!({"x": x, "y": y, "tile_id": 1}));
            }
        }
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": cells}]
            }))
            .unwrap(),
        )
        .unwrap();

        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "win2d_w2d6_test",
                "tilemap": "map.json",
                "viewport": [160, 120],
                "camera": {"left": 0.0, "top": 0.0, "width": 8.0, "height": 6.0},
                "player": {"atlas": "a", "rect": [0, 0, 16, 16], "spawn": [0.5, 0.5], "size": [0.5, 0.5], "radius": 0.2, "speed": 2.0, "jump_impulse": 6.0},
                "props": [{
                    "id": "pillar",
                    "atlas": "a",
                    "rect": [0, 16, 16, 16],
                    "world_pos": [4.0, 3.0],
                    "size": [1.0, 1.0],
                    "foot_y": 3.5,
                    "normal_atlas": "a_n",
                    "specular_strength": 0.7,
                    "shininess": 24.0,
                    "occluder_box": [3.5, 2.5, 4.5, 3.5]
                }],
                "lighting": {
                    "enabled": true,
                    "ambient": [0.1, 0.1, 0.15],
                    "lights": [{
                        "position": [1.8, 3.0],
                        "radius": 7.0,
                        "color": [1.0, 0.9, 0.75],
                        "intensity": 1.5,
                        "falloff": 1.4,
                        "height": 0.3,
                        "shadow_enabled": true,
                        "shadow_filter": "none",
                        "shadow_smooth": 0.0
                    }]
                }
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Window2dSession::load(&dir).unwrap();
        let report = session
            .run_script(
                &gpu,
                &[
                    Game2dAction::Capture {
                        label: "left_light".into(),
                    },
                    Game2dAction::SetLightPos {
                        index: 0,
                        pos: [6.2, 3.0],
                    },
                    Game2dAction::SetShadowFilter {
                        index: 0,
                        filter: ShadowFilter2D::Pcf13,
                        smooth: Some(0.25),
                    },
                    Game2dAction::SetDayNightCurveTime { t: 0.78 },
                    Game2dAction::Capture {
                        label: "right_light_dusk".into(),
                    },
                ],
                &dir.join("out"),
            )
            .unwrap();

        assert_eq!(report.shadow_occluder_count, 1);
        assert_eq!(report.lit_normal_sprites_drawn, 1);
        assert_eq!(report.captures.len(), 2);
        assert_ne!(report.captures[0].sha256, report.captures[1].sha256);

        // Verify shadow cast to the right of pillar when light is on left, vs lit floor on left.
        let png_bytes = fs::read(&report.captures[0].path).unwrap();
        let im = decode_png_bytes(&png_bytes, &report.captures[0].sha256).unwrap();
        let px = |x: u32, y: u32| -> u32 {
            let idx = ((y * im.width + x) * 4) as usize;
            u32::from(im.rgba[idx])
        };
        let lit_floor_lum = px(52, 60);
        let shadow_floor_lum = px(112, 60);
        assert!(
            lit_floor_lum > shadow_floor_lum + 40,
            "expected lit floor ({lit_floor_lum}) brighter than shadowed behind pillar ({shadow_floor_lum})"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn window2d_renders_custom_material_postfx_primitives_and_gpu_particles() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("age_win2d_w2d7_{stamp}"));
        fs::create_dir_all(&dir).unwrap();

        let mut rgba = vec![0u8; 32 * 32 * 4];
        for y in 0..32 {
            for x in 0..32 {
                let idx = (y * 32 + x) * 4;
                if y < 16 && x < 16 {
                    // Ground floor tile
                    rgba[idx..idx + 4].copy_from_slice(&[30, 38, 54, 255]);
                } else {
                    // Bright rune/panel sprite
                    let border = x == 16 || x == 31 || y == 16 || y == 31;
                    rgba[idx..idx + 4].copy_from_slice(if border {
                        &[210, 175, 90, 255]
                    } else {
                        &[70, 210, 240, 255]
                    });
                }
            }
        }
        let png = agp::assets::encode_png_rgba(32, 32, &rgba).unwrap();
        fs::write(dir.join("atlas.png"), png).unwrap();
        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{"id": "a", "path": "atlas.png", "width": 32, "height": 32}],
                "tiles": [{"id": 1, "name": "floor", "atlas": "a", "rect": [0, 0, 16, 16]}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": [
                    {"x": 0, "y": 0, "tile_id": 1},
                    {"x": 1, "y": 0, "tile_id": 1}
                ]}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "win2d_w2d7_test",
                "tilemap": "map.json",
                "viewport": [160, 120],
                "camera": {"left": 0.0, "top": 0.0, "width": 8.0, "height": 6.0},
                "player": {"atlas": "a", "rect": [16, 16, 16, 16], "spawn": [1.0, 2.0], "size": [0.8, 0.8], "radius": 0.2, "speed": 2.0, "jump_impulse": 6.0},
                "parallax": [{
                    "atlas": "a",
                    "rect": [0, 0, 16, 16],
                    "world_size": [4.0, 2.0],
                    "scroll_scale": [0.5, 1.0],
                    "repeat_x": true,
                    "repeat_y": false,
                    "origin": [0.0, 0.0]
                }],
                "props": [{
                    "id": "shrine",
                    "atlas": "a",
                    "rect": [16, 16, 16, 16],
                    "world_pos": [4.0, 2.2],
                    "size": [1.4, 1.4],
                    "foot_y": 2.8,
                    "custom_material": {"kind": "preset", "preset": "outline_glow"},
                    "material_params": [[1.5, 4.0, 0.15, 0.0], [1.0, 0.85, 0.25, 1.0], [0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.0]]
                }],
                "lines": [{
                    "points": [[1.5, 1.5], [6.5, 1.5]],
                    "width": 0.12,
                    "color_start": [0.4, 0.9, 1.0, 1.0],
                    "color_end": [1.0, 0.5, 0.9, 1.0]
                }],
                "polygons": [{
                    "points": [[5.5, 1.2], [6.5, 1.2], [6.5, 2.2], [5.5, 2.2]],
                    "fill_color": [0.2, 0.85, 0.4, 1.0]
                }],
                "nine_patches": [{
                    "atlas": "a",
                    "rect": [16, 16, 16, 16],
                    "margins": [4, 4, 4, 4],
                    "center": [1.5, 5.2],
                    "size": [2.2, 0.8],
                    "border_world": [0.18, 0.18, 0.18, 0.18]
                }],
                "gpu_particles": [{
                    "count": 512,
                    "origin": [4.0, 2.5],
                    "box_extents": [3.0, 2.0],
                    "vel_min": [-0.3, 0.2],
                    "vel_max": [0.3, 0.8],
                    "gravity": [0.0, 0.1],
                    "wind": [0.1, 0.0],
                    "turbulence": 1.0,
                    "lifetime_range": [1.0, 2.0],
                    "size_range": [0.08, 0.16],
                    "color_start": [1.0, 0.8, 0.9, 0.9],
                    "color_end": [1.0, 0.9, 1.0, 0.0],
                    "additive": false,
                    "seed": 42,
                    "shape": 1
                }],
                "postfx": {
                    "enabled": true,
                    "bloom_enabled": true,
                    "bloom_threshold": 0.55,
                    "bloom_intensity": 0.85,
                    "vignette_strength": 0.25,
                    "vignette_radius": 0.85,
                    "water_regions": [{
                        "min": [0.0, 3.4],
                        "max": [8.0, 6.0]
                    }]
                }
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Window2dSession::load(&dir).unwrap();
        let report = session
            .run_script(
                &gpu,
                &[
                    Game2dAction::PushTrailPoint { pos: [2.0, 2.0] },
                    Game2dAction::PushTrailPoint { pos: [3.2, 2.6] },
                    Game2dAction::Capture { label: "base".into() },
                    Game2dAction::MoveCamera { dx: 1.0, dy: 0.0 },
                    Game2dAction::Capture { label: "scrolled".into() },
                ],
                &dir.join("out"),
            )
            .unwrap();

        assert_eq!(report.custom_material_sprites_drawn, 1);
        assert_eq!(report.gpu_particle_count, 512);
        assert_eq!(report.vector_primitives_drawn, 3);
        assert!(report.postfx_enabled);
        assert_ne!(report.captures[0].sha256, report.captures[1].sha256);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn window2d_runs_platformer_slopes_oneway_moving_and_spatial_audio() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("age_win2d_w2d8_{stamp}"));
        fs::create_dir_all(&dir).unwrap();

        let rgba = [120u8, 200, 240, 255].repeat(16 * 16);
        let png = agp::assets::encode_png_rgba(16, 16, &rgba).unwrap();
        fs::write(dir.join("atlas.png"), png).unwrap();
        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{"id": "a", "path": "atlas.png", "width": 16, "height": 16}],
                "tiles": []
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": []}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "win2d_w2d8_test",
                "tilemap": "map.json",
                "viewport": [160, 120],
                "camera": {"left": 0.0, "top": 0.0, "width": 10.0, "height": 7.5},
                "player": {"atlas": "a", "rect": [0, 0, 16, 16], "spawn": [1.5, 5.4], "size": [0.7, 0.9], "radius": 0.25, "speed": 4.0, "jump_impulse": 6.0},
                "platformer": {},
                "solid_boxes": [[0.0, 5.9, 3.0, 7.0]],
                "one_way_platforms": [{"id": "deck", "min_x": 6.0, "max_x": 9.0, "top_y": 4.0}],
                "slopes": [{"id": "ramp", "a": [2.8, 5.9], "b": [6.2, 4.0]}],
                "moving_platforms": [{"id": "ferry", "half_extents": [0.9, 0.2], "start": [7.5, 4.2], "end": [9.5, 4.2], "speed": 2.0}],
                "audio_emitters": [
                    {"id": "left_bell", "sound_key": "bell", "position": [0.5, 5.0]},
                    {"id": "right_bell", "sound_key": "bell", "position": [9.5, 5.0]}
                ]
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Window2dSession::load(&dir).unwrap();
        let report = session
            .run_script(
                &gpu,
                &[
                    Game2dAction::StepPlatformer {
                        ix: 1.0,
                        jump: false,
                        drop_through: false,
                        steps: 35,
                        dt: 0.02,
                    },
                    Game2dAction::TriggerSpatialAudio {
                        emitter_id: "left_bell".into(),
                    },
                    Game2dAction::TriggerSpatialAudio {
                        emitter_id: "right_bell".into(),
                    },
                    Game2dAction::Capture {
                        label: "slope".into(),
                    },
                ],
                &dir.join("out"),
            )
            .unwrap();

        assert!(report.platformer_on_floor);
        assert!(report.platformer_on_slope);
        assert_eq!(report.spatial_audio_samples.len(), 2);
        assert!(report.spatial_audio_samples[0].2 < -0.3);
        assert!(report.spatial_audio_samples[1].2 > 0.3);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn window2d_runs_skeleton_ik_navmesh_rvo_and_richtext_i18n() {
        let mut dir = std::env::temp_dir();
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        dir.push(format!("age_win2d_w2d9_{unique}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let rgba = [90u8, 120, 160, 255].repeat(16 * 16);
        fs::write(dir.join("atlas.png"), agp::assets::encode_png_rgba(16, 16, &rgba).unwrap()).unwrap();
        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{"id": "a", "path": "atlas.png", "width": 16, "height": 16}],
                "tiles": []
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": []}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "win2d_w2d9_test",
                "tilemap": "map.json",
                "viewport": [320, 240],
                "camera": {"left": 0.0, "top": 0.0, "width": 10.0, "height": 7.5},
                "player": {"atlas": "a", "rect": [0, 0, 16, 16], "spawn": [1.0, 1.0], "size": [0.6, 0.6], "radius": 0.25, "speed": 3.0, "jump_impulse": 6.0},
                "skeletons": [{
                    "id": "crane",
                    "root_pos": [2.0, 2.0],
                    "bones": [
                        {"name": "b0", "parent": null, "local_pos": [0.0, 0.0], "local_angle_rad": 0.0, "length": 1.5},
                        {"name": "b1", "parent": 0, "local_pos": [1.5, 0.0], "local_angle_rad": 0.0, "length": 1.2}
                    ]
                }],
                "nav_region": {"vertices": [[0.5, 0.5], [9.0, 0.5], [9.0, 3.0], [3.0, 3.0], [3.0, 6.5], [0.5, 6.5]]},
                "rvo_crowd": {
                    "agents": [
                        {"id": "n1", "pos": [8.0, 1.8], "goal": [1.8, 5.5], "radius": 0.35, "max_speed": 2.6},
                        {"id": "n2", "pos": [1.8, 5.5], "goal": [8.0, 1.8], "radius": 0.35, "max_speed": 2.6}
                    ]
                },
                "i18n": {
                    "default_locale": "en",
                    "active_locale": "en",
                    "tables": {
                        "en": {"hello": "[b]Welcome[/b] to [wave]WindRest[/wave]!"},
                        "zh_CN": {"hello": "[b][color=#FFCC44]欢迎来到风栖桃源[/color][/b]！"}
                    }
                },
                "rich_text_key": "hello"
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Window2dSession::load(&dir).unwrap();
        let report = session
            .run_script(
                &gpu,
                &[
                    Game2dAction::StepSkeletonIk {
                        skeleton_id: "crane".into(),
                        upper_idx: 0,
                        lower_idx: 1,
                        target: [3.6, 3.1],
                        bend_sign: 1.0,
                    },
                    Game2dAction::StepNavCrowd { steps: 30, dt: 0.03 },
                    Game2dAction::SetLocale {
                        locale: "zh_CN".into(),
                        text_key: Some("hello".into()),
                    },
                    Game2dAction::AdvanceRichText { dt: 0.05, skip: true },
                    Game2dAction::Capture { label: "w2d9".into() },
                ],
                &dir.join("out"),
            )
            .unwrap();

        assert!(report.ik_end_effector_err < 1e-3);
        assert!(report.nav_path_len >= 2);
        assert!(report.rvo_min_clearance >= -0.02);
        assert_eq!(report.active_locale, "zh_CN");
        assert!(report.rich_text_rendered.contains("风栖桃源"));
        assert!(report.rich_text_visible >= 6);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_w2d11_character_area_and_gpu_richtext() {
        let dir = std::env::temp_dir().join("age_win2d_w2d11_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let rgba = [64u8, 88, 128, 255].repeat(16 * 16);
        fs::write(dir.join("atlas.png"), agp::assets::encode_png_rgba(16, 16, &rgba).unwrap()).unwrap();
        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{"id": "a", "path": "atlas.png", "width": 16, "height": 16}],
                "tiles": []
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": []}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "win2d_w2d11_test",
                "tilemap": "map.json",
                "viewport": [640, 360],
                "camera": {"left": 0.0, "top": 0.0, "width": 16.0, "height": 9.0},
                "player": {"atlas": "a", "rect": [0, 0, 16, 16], "spawn": [2.0, 3.0], "size": [0.6, 0.8], "radius": 0.3, "speed": 4.0, "jump_impulse": 9.0},
                "character_body": {"motion_mode": "grounded", "gravity": 22.0},
                "physics_bodies": [
                    {
                        "kind": "static",
                        "pos": [8.0, 5.8],
                        "shape": {"shape_type": "box", "half_extents": [8.0, 0.4]},
                        "tag": "floor"
                    },
                    {
                        "kind": "static",
                        "pos": [0.0, 0.0],
                        "shape": {"shape_type": "concave_polygon", "points": [[4.0, 5.4], [8.0, 4.0], [8.0, 5.4]]},
                        "tag": "ramp"
                    }
                ],
                "physics_areas": [
                    {
                        "name": "spirit_zone",
                        "pos": [6.5, 4.2],
                        "shape": {"shape_type": "box", "half_extents": [2.5, 2.0]},
                        "priority": 1,
                        "space_override": "replace",
                        "gravity_override": [0.0, 6.0],
                        "linear_damp_override": 0.4,
                        "audio_bus_override": "CaveReverb"
                    }
                ],
                "i18n": {
                    "default_locale": "zh_CN",
                    "active_locale": "zh_CN",
                    "tables": {
                        "zh_CN": {
                            "msg": "[b][color=#FFD966]风栖桃源[/color][/b]：前往[url=quest:elder]灵泉洞窟[/url]探索古代遗迹与四季物产。"
                        }
                    }
                },
                "rich_text_key": "msg"
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Window2dSession::load(&dir).unwrap();
        let report = session
            .run_script(
                &gpu,
                &[
                    Game2dAction::StepCharacterBody {
                        move_x: 3.5,
                        move_y: 0.0,
                        jump: false,
                        dt: 1.0 / 60.0,
                        steps: 80,
                    },
                    Game2dAction::AdvanceRichText { dt: 0.1, skip: true },
                    Game2dAction::Capture { label: "w2d11".into() },
                ],
                &dir.join("out"),
            )
            .unwrap();

        assert!(report.char_on_floor, "expected CharacterBody2d on floor/ramp");
        assert_eq!(report.char_active_area_bus.as_deref(), Some("CaveReverb"));
        assert!(report.area_enter_events >= 1);
        assert!(report.rich_text_glyphs_drawn >= 40, "expected real GPU glyphs drawn, got {}", report.rich_text_glyphs_drawn);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_w2d12_compositor_sdf_multimesh_and_particles() {
        let dir = std::env::temp_dir().join(format!("age_win2d_w2d12_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let mut atlas_rgba = vec![240u8; 32 * 32 * 4];
        for px in atlas_rgba.chunks_exact_mut(4) {
            px[0] = 64;
            px[1] = 210;
            px[2] = 180;
            px[3] = 255;
        }
        let png = agp::assets::encode_png_rgba(32, 32, &atlas_rgba).unwrap();
        fs::write(dir.join("atlas.png"), png).unwrap();
        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{"id": "a", "path": "atlas.png", "width": 32, "height": 32}],
                "tiles": [
                    {"id": 1, "name": "grass", "atlas": "a", "rect": [0, 0, 16, 16]}
                ]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": [
                    {"x": 1, "y": 1, "tile_id": 1},
                    {"x": 2, "y": 1, "tile_id": 1},
                    {"x": 3, "y": 1, "tile_id": 1}
                ]}]
            }))
            .unwrap(),
        )
        .unwrap();
        let blades: Vec<serde_json::Value> = (0..128)
            .map(|i| {
                serde_json::json!({
                    "pos": [1.5 + (i % 16) as f32 * 0.5, 1.5 + (i / 16) as f32 * 0.45],
                    "size": [0.16, 0.36],
                    "rotation": 0.0,
                    "wind_phase": 0.85 + i as f32 * 0.07,
                    "color": [0.28, 0.82, 0.36, 1.0],
                    "uv_rect": [0.0, 0.0, 1.0, 1.0]
                })
            })
            .collect();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "win2d_w2d12_test",
                "tilemap": "map.json",
                "viewport": [640, 360],
                "camera": {"left": 0.0, "top": 0.0, "width": 12.0, "height": 6.75},
                "player": {"atlas": "a", "rect": [0, 0, 16, 16], "spawn": [2.0, 3.0], "size": [0.7, 0.9], "radius": 0.3, "speed": 4.0, "jump_impulse": 9.0},
                "canvas_layers": [
                    {"id": "bg", "layer": -1},
                    {"id": "world", "layer": 0},
                    {"id": "hud", "layer": 5}
                ],
                "canvas_group": {"enabled": true, "modulate": [1.0, 1.0, 1.0, 0.52]},
                "canvas_group_props": [
                    {"id": "canopy_a", "atlas": "a", "rect": [0, 0, 16, 16], "world_pos": [4.0, 3.0], "size": [1.6, 1.4], "foot_y": 3.5},
                    {"id": "canopy_b", "atlas": "a", "rect": [0, 0, 16, 16], "world_pos": [4.6, 3.0], "size": [1.6, 1.4], "foot_y": 3.5}
                ],
                "refraction_props": [
                    {"id": "creek_glass", "atlas": "a", "rect": [0, 0, 16, 16], "world_pos": [7.5, 4.2], "size": [3.0, 1.6], "foot_y": 5.0, "material_params": [[0.035, 16.0, 3.0, 0.0], [0.55, 0.88, 1.0, 0.25], [0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.0]]}
                ],
                "lighting": {
                    "enabled": true,
                    "ambient": [0.35, 0.38, 0.52],
                    "occluders": [
                        {"id": "wall", "polygon": [[5.2, 2.2], [6.2, 2.2], [6.2, 3.2], [5.2, 3.2]]}
                    ]
                },
                "directional_lights": [
                    {"direction": [0.8, 0.6], "color": [1.0, 0.85, 0.65], "intensity": 0.95, "shadow_enabled": true, "max_distance": 12.0}
                ],
                "multimesh_instances": blades,
                "multimesh_wind": [0.22, 2.4],
                "gpu_sdf_enabled": true,
                "gpu_particles": [{
                    "count": 256,
                    "origin": [5.7, 1.6],
                    "box_extents": [0.4, 0.2],
                    "vel_min": [-0.4, 1.2],
                    "vel_max": [0.4, 2.2],
                    "gravity": [0.0, 3.5],
                    "lifetime_range": [1.0, 2.0],
                    "size_range": [0.08, 0.14],
                    "color_start": [1.0, 0.85, 0.35, 1.0],
                    "color_end": [1.0, 0.45, 0.15, 0.0],
                    "collision_enabled": true,
                    "bounce": 0.65,
                    "trail_length": 0.18
                }]
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Window2dSession::load(&dir).unwrap();
        let report = session
            .run_script(
                &gpu,
                &[
                    Game2dAction::SetCanvasGroupAlpha { alpha: 0.48 },
                    Game2dAction::SetDirectionalLight {
                        index: 0,
                        direction: Some([0.9, 0.45]),
                        intensity: Some(1.05),
                        color: None,
                        shadow_enabled: Some(true),
                    },
                    Game2dAction::StepGpuParticles { dt: 0.016, steps: 6 },
                    Game2dAction::Capture { label: "w2d12".into() },
                ],
                &dir.join("out"),
            )
            .unwrap();

        assert_eq!(report.canvas_layer_count, 3);
        assert!((report.canvas_group_alpha - 0.48).abs() < 0.01);
        assert!(report.back_buffer_copies >= 1);
        assert_eq!(report.directional_light_count, 1);
        assert!(report.sdf_grid_size >= 64);
        assert_eq!(report.multimesh_drawn, 128);
        assert!(report.gpu_particle_count >= 256);
        let cap_bytes = fs::read(&report.captures[0].path).unwrap();
        let cap_img = decode_png_bytes(&cap_bytes, &report.captures[0].sha256).unwrap();
        let lit = cap_img
            .rgba
            .chunks_exact(4)
            .filter(|p| p[0] > 15 || p[1] > 15 || p[2] > 15)
            .count();
        assert!(lit > 1000, "expected rendered W2D-12 scene pixels, got {lit}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_w2d13_anim_tree_path_jiggle_and_visibility() {
        let dir = std::env::temp_dir().join(format!("age_win2d_w2d13_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let mut atlas_rgba = vec![240u8; 32 * 32 * 4];
        for px in atlas_rgba.chunks_exact_mut(4) {
            px[0] = 70;
            px[1] = 190;
            px[2] = 230;
            px[3] = 255;
        }
        let png = agp::assets::encode_png_rgba(32, 32, &atlas_rgba).unwrap();
        fs::write(dir.join("atlas.png"), png).unwrap();
        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{"id": "a", "path": "atlas.png", "width": 32, "height": 32}],
                "tiles": [{"id": 1, "name": "floor", "atlas": "a", "rect": [0, 0, 16, 16]}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": [{"x": 1, "y": 1, "tile_id": 1}]}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("scene.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.scene2d/1",
                "nodes": [
                    {
                        "name": "vis_guard",
                        "transform": {"position": [5.0, 3.0], "rotation": 0.0, "scale": [1.0, 1.0]},
                        "kind": "visible_on_screen_enabler2d",
                        "half_extents": [0.8, 0.8]
                    }
                ]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "win2d_w2d13_test",
                "tilemap": "map.json",
                "scene2d": "scene.json",
                "viewport": [640, 360],
                "camera": {"left": 0.0, "top": 0.0, "width": 12.0, "height": 6.75},
                "player": {"atlas": "a", "rect": [0, 0, 16, 16], "spawn": [2.0, 3.0], "size": [0.7, 0.9], "radius": 0.3, "speed": 4.0, "jump_impulse": 9.0},
                "skeletons": [{
                    "id": "hero_rig",
                    "root_pos": [3.0, 3.0],
                    "bones": [
                        {"name": "torso", "parent": null, "local_pos": [0.0, 0.0], "local_angle_rad": 0.0, "length": 1.4},
                        {"name": "arm", "parent": 0, "local_pos": [1.4, 0.0], "local_angle_rad": 0.2, "length": 1.1, "min_angle": -1.0, "max_angle": 1.0}
                    ]
                }],
                "skinned_meshes": [{
                    "id": "cape_mesh",
                    "skeleton_id": "hero_rig",
                    "atlas": "a",
                    "vertices": [
                        {"rest_pos": [3.0, 2.5], "uv": [0.0, 0.0], "color": [0.95, 0.35, 0.45, 1.0], "bone_indices": [0, 0], "weights": [1.0, 0.0]},
                        {"rest_pos": [5.5, 2.5], "uv": [1.0, 0.0], "color": [0.95, 0.35, 0.45, 1.0], "bone_indices": [1, 0], "weights": [1.0, 0.0]},
                        {"rest_pos": [5.5, 3.5], "uv": [1.0, 1.0], "color": [0.85, 0.25, 0.55, 1.0], "bone_indices": [1, 0], "weights": [1.0, 0.0]},
                        {"rest_pos": [3.0, 3.5], "uv": [0.0, 1.0], "color": [0.85, 0.25, 0.55, 1.0], "bone_indices": [0, 0], "weights": [1.0, 0.0]}
                    ],
                    "indices": [0, 1, 2, 0, 2, 3]
                }],
                "anim_tree": {
                    "root_node": "loco",
                    "clips": {
                        "walk_e": {"name": "walk_e", "duration_sec": 1.0, "pose": {"bone_rotations": {"0": 0.2, "1": 0.4}}},
                        "walk_s": {"name": "walk_s", "duration_sec": 1.0, "pose": {"bone_rotations": {"0": 0.5, "1": -0.2}}}
                    },
                    "nodes": {
                        "loco": {
                            "node_type": "blend_space_2d",
                            "space": {
                                "param_name": "move",
                                "points": [
                                    {"pos": [1.0, 0.0], "clip": "walk_e"},
                                    {"pos": [0.0, 1.0], "clip": "walk_s"}
                                ]
                            }
                        }
                    }
                },
                "paths": [{
                    "id": "orbit",
                    "curve": {
                        "closed": true,
                        "points": [
                            {"pos": [6.0, 2.0], "in_ctrl": [-0.8, 0.0], "out_ctrl": [0.8, 0.0]},
                            {"pos": [9.0, 4.0], "in_ctrl": [0.0, -0.8], "out_ctrl": [0.0, 0.8]}
                        ]
                    }
                }],
                "path_followers": [{"path_id": "orbit", "speed": 4.0, "loop_path": true}],
                "jiggle_chains": [{
                    "id": "scarf",
                    "anchor": [3.0, 3.0],
                    "nodes": [
                        {"pos": [3.0, 3.4], "vel": [0.0, 0.0], "rest_length": 0.4},
                        {"pos": [3.0, 3.8], "vel": [0.0, 0.0], "rest_length": 0.4}
                    ]
                }]
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Window2dSession::load(&dir).unwrap();
        let report = session
            .run_script(
                &gpu,
                &[
                    Game2dAction::SetAnimTreeParam { name: "move".into(), value: [0.6, 0.4] },
                    Game2dAction::StepAnimTree { dt: 0.05, steps: 4 },
                    Game2dAction::StepPathFollow { dt: 0.1, steps: 5 },
                    Game2dAction::StepJiggle { dt: 0.016, steps: 15, wind: [7.0, 0.0] },
                    Game2dAction::Capture { label: "w2d13".into() },
                ],
                &dir.join("out"),
            )
            .unwrap();

        assert!(report.anim_tree_blend_weights.len() >= 2);
        assert_eq!(report.path_follower_positions.len(), 1);
        assert_eq!(report.visible_notifiers_on_screen, 1);
        assert_eq!(report.skinned_meshes_drawn, 1);
        assert!(report.jiggle_tip_pos.unwrap()[0] > 3.05);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_w2d14_holes_navmap_orca_and_audio_dsp() {
        let mut dir = std::env::temp_dir();
        dir.push(format!("age_w2d14_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let atlas_rgba = vec![90u8; 32 * 32 * 4];
        let png = agp::assets::encode_png_rgba(32, 32, &atlas_rgba).unwrap();
        fs::write(dir.join("atlas.png"), png).unwrap();
        let ts = serde_json::json!({
            "schema": "age.tileset/2",
            "atlases": [{"id": "a", "path": "atlas.png", "width": 32, "height": 32}],
            "tiles": [{"id": 1, "name": "floor", "atlas": "a", "rect": [0, 0, 16, 16]}]
        });
        fs::write(dir.join("ts.json"), serde_json::to_vec(&ts).unwrap()).unwrap();
        let tm = serde_json::json!({
            "schema": "age.tilemap/2",
            "tileset": "ts.json",
            "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
            "layers": [{
                "name": "ground",
                "pass": "ground",
                "order": 0,
                "elevation": 0,
                "visible": true,
                "cells": [{"x": 0, "y": 0, "tile_id": 1}, {"x": 15, "y": 9, "tile_id": 1}]
            }]
        });
        fs::write(dir.join("map.json"), serde_json::to_vec(&tm).unwrap()).unwrap();

        let mut agents = Vec::new();
        for i in 0..8 {
            let ang = std::f32::consts::TAU * (i as f32 / 8.0);
            agents.push(serde_json::json!({
                "id": format!("npc_{i}"),
                "pos": [4.0 + 2.2 * ang.cos(), 4.0 + 2.2 * ang.sin()],
                "vel": [0.0, 0.0],
                "goal": [4.0 - 2.2 * ang.cos(), 4.0 - 2.2 * ang.sin()],
                "radius": 0.25,
                "max_speed": 2.4
            }));
        }

        fs::write(
            dir.join("project.json"),
            serde_json::to_vec_pretty(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "w2d14_gate",
                "viewport": [640, 400],
                "camera": {"left": 0.0, "top": 0.0, "width": 16.0, "height": 10.0},
                "tilemap": "map.json",
                "player": {"atlas": "a", "rect": [0, 0, 16, 16], "spawn": [1.5, 4.0], "size": [0.7, 0.9], "radius": 0.3, "speed": 4.0, "jump_impulse": 9.0},
                "nav_regions": [
                    {
                        "vertices": [[0.5, 0.5], [7.5, 0.5], [7.5, 7.5], [0.5, 7.5]],
                        "holes": [[[3.2, 2.5], [4.6, 2.5], [4.6, 5.5], [3.2, 5.5]]],
                        "navigation_layers": 1
                    },
                    {
                        "vertices": [[9.5, 0.5], [15.5, 0.5], [15.5, 7.5], [9.5, 7.5]],
                        "holes": [],
                        "navigation_layers": 1
                    }
                ],
                "nav_links": [{
                    "id": "plank_bridge",
                    "start": [7.2, 4.0],
                    "end": [9.8, 4.0],
                    "bidirectional": true,
                    "cost": 1.0,
                    "navigation_layers": 1
                }],
                "nav_obstacles": [{
                    "id": "crate",
                    "pos": [4.0, 4.0],
                    "radius": 0.55,
                    "active": true
                }],
                "rvo_crowd": {
                    "agents": agents,
                    "neighbor_dist": 4.0,
                    "time_horizon": 1.5
                },
                "dsp_bus_preset": "cave_reverb",
                "continuous_audio": [{
                    "id": "waterfall",
                    "sound_key": "waterfall_loop",
                    "position": [11.0, 4.0],
                    "max_distance": 14.0,
                    "attenuation_exp": 1.4,
                    "base_volume": 0.9,
                    "bus": "ambience"
                }]
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Window2dSession::load(&dir).unwrap();
        let report = session
            .run_script(
                &gpu,
                &[
                    Game2dAction::QueryNavMapPath {
                        start: [1.5, 4.0],
                        goal: [13.5, 4.0],
                        layer_mask: 1,
                    },
                    Game2dAction::StepNavCrowd { steps: 20, dt: 0.03 },
                    Game2dAction::ToggleNavObstacle {
                        id: "crate".into(),
                        active: false,
                    },
                    Game2dAction::StepSpatialAudio {
                        listener: [8.0, 4.0],
                        dt: 0.05,
                    },
                    Game2dAction::Capture { label: "w2d14".into() },
                ],
                &dir.join("out"),
            )
            .unwrap();

        assert!(report.nav_map_path_len >= 3, "expected cross-region bridged path");
        assert_eq!(report.orca_agent_count, 8);
        assert!(report.dsp_reverb_tail_rms > 0.01);
        assert!(report.dsp_lpf_attenuation_db > 6.0);
        assert_eq!(report.spatial_stream_tracks.len(), 1);
        assert!(report.spatial_stream_tracks[0].1 > 0.0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_w2d15_pck_vfs_and_tileset_baking() {
        use crate::studio2d::packager::{ExportPlatform, PckPackager};
        let base = std::env::temp_dir().join(format!("age_w2d15_{}", std::process::id()));
        let src_dir = base.join("src_proj");
        let pck_dir = base.join("pck_only");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&src_dir).unwrap();
        fs::create_dir_all(&pck_dir).unwrap();

        let rgba_a = vec![75u8; 32 * 32 * 4];
        let mut rgba_b = vec![200u8; 32 * 32 * 4];
        for px in rgba_b.chunks_exact_mut(4) {
            px[0] = 220;
            px[1] = 170;
            px[2] = 60;
            px[3] = 255;
        }
        fs::write(src_dir.join("a.png"), agp::assets::encode_png_rgba(32, 32, &rgba_a).unwrap()).unwrap();
        fs::write(src_dir.join("b.png"), agp::assets::encode_png_rgba(32, 32, &rgba_b).unwrap()).unwrap();
        fs::write(
            src_dir.join("torch.prefab.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.prefab2d/1",
                "nodes": [{
                    "name": "TorchLight",
                    "transform": {"position": [0.0, 0.0], "rotation": 0.0, "scale": [1.0, 1.0]},
                    "kind": "node2d"
                }]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            src_dir.join("ts.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [
                    {"id": "a", "path": "a.png", "width": 32, "height": 32},
                    {"id": "b", "path": "b.png", "width": 32, "height": 32}
                ],
                "tiles": [{
                    "id": 1,
                    "name": "stone",
                    "atlas": "a",
                    "rect": [0, 0, 16, 16],
                    "physics_polygons": [[[0.0, 0.0], [0.5, 0.0], [0.5, 1.0], [0.0, 1.0]]],
                    "nav_polygons": [[[0.5, 0.0], [1.0, 0.0], [1.0, 1.0], [0.5, 1.0]]],
                    "occluder_polygons": [[[0.1, 0.1], [0.4, 0.1], [0.4, 0.9], [0.1, 0.9]]],
                    "alternatives": [{"id": 1, "flip_h": true, "modulate": [0.9, 0.95, 1.0, 1.0]}]
                }, {
                    "id": 2,
                    "name": "gold_trim",
                    "atlas": "b",
                    "rect": [0, 0, 16, 16]
                }],
                "scene_collection": [{
                    "id": 100,
                    "name": "torch",
                    "scene_path": "torch.prefab.json",
                    "offset": [0.0, 0.0]
                }]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            src_dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "ts.json",
                "layers": [{
                    "name": "ground",
                    "pass": "ground",
                    "cells": [
                        {"x": 2, "y": 2, "tile_id": 1, "alternative_id": 0},
                        {"x": 4, "y": 2, "tile_id": 1, "alternative_id": 1},
                        {"x": 6, "y": 2, "tile_id": 2},
                        {"x": 5, "y": 4, "tile_id": 100}
                    ]
                }]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            src_dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "w2d15_pck_gate",
                "viewport": [640, 360],
                "camera": {"left": 0.0, "top": 0.0, "width": 10.0, "height": 6.0},
                "tilemap": "map.json",
                "player": {"atlas": "a", "rect": [0, 0, 16, 16], "spawn": [3.0, 3.0], "size": [0.7, 0.9], "radius": 0.3, "speed": 4.0, "jump_impulse": 9.0},
                "render_baked_tile_overlays": true
            }))
            .unwrap(),
        )
        .unwrap();

        let pck_file = pck_dir.join("game.pck");
        let man_file = pck_dir.join("manifest.json");
        PckPackager::pack_dir(&src_dir, "w2d15_pck_gate", ExportPlatform::DesktopWin64, "project.json", &pck_file, &man_file).unwrap();
        // Delete loose source files so only .pck remains on disk!
        fs::remove_dir_all(&src_dir).unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Window2dSession::load_pck(&pck_file).unwrap();
        let report = session
            .run_script(
                &gpu,
                &[Game2dAction::Capture { label: "w2d15".into() }],
                &pck_dir.join("out"),
            )
            .unwrap();

        assert_eq!(report.vfs_source_kind, "pck");
        assert!(report.vfs_entry_count >= 6);
        assert_eq!(report.baked_physics_polys, 2);
        assert_eq!(report.baked_nav_polys, 2);
        assert_eq!(report.baked_occluder_polys, 2);
        assert_eq!(report.scene_tile_instances, 1);

        let png = fs::read(&report.captures[0].path).unwrap();
        let dec = decode_png_bytes(&png, &report.captures[0].sha256).unwrap();
        assert!(dec.rgba.chunks_exact(4).any(|p| p[0] > 40 || p[1] > 40));
        let _ = fs::remove_dir_all(&base);
    }
}
