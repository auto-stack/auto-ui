//! Unified 2D Game Window session (`age.game2d/1`) integrating TileMapV2,
//! AutoBump collision calibration, greedy solid-tile merging, 2.5D elevation
//! jump/bounce physics, and `rapier2d` sliding & sensor triggers.

pub(super) use std::collections::{BTreeMap, BTreeSet, HashMap};
pub(super) use std::fs;
pub(super) use std::path::{Path, PathBuf};

pub(super) use agp::assets::{decode_png_bytes, AssetSource, DirAssetSource, ImageData, PckAssetSource};
pub(super) use agp::audio::{
    measure_lpf_attenuation_db, measure_reverb_tail_rms, AudioBus, AudioEngine, AudioListener2d,
    AudioStreamPlayer2d, BgmLayerSpec, BusEffectPreset, SfxRandomizerPool, SpatialStreamHandle,
};
pub(super) use agp::core::hot_reload::{HotReloadWatcher, ReloadDelta};
pub(super) use agp::gameplay2d::{
    aabb_overlap, check_warp, combat_box_world_aabb, layout_rich_text, load_verified,
    parse_bbcode, resolve_damage, run_combat_monte_carlo, run_economy_sim,
    step_enemy_combat_ai, AStarGrid2d, ActionCombatController, ActionMoveDef,
    ActionTimelineClip2d, ActionTimelinePlayer2d, Afterimage2d, AnimalDef, ArtisanStation,
    ArtisanWorkshop, BalanceCurve2d, ActiveBuff2d, BuffKind2d, BuffTracker2d, CombatBox2d, CombatBoxKind, CombatSimConfig,
    CombatSimReport, CombatTimeController, Container, CookingBook, CookingRecipe, CraftRecipe,
    CraftingBook, DamageRequest, DialogueEffect, DialogueGraph2d, DialogueGraphEffect,
    DialogueGraphRunner, DialogueSession, DialogueTree, EconomySimConfig, EconomySimReport,
    EnemyAiState, EnemyCombatProfile, EquipSlot, EquipmentItemDef, EquipmentLoadout2d,
    FairCategory, FairDisplaySlot, FestivalBook, FestivalDef, FishingMiniGame, FishingPhase,
    FriendshipBook, I18nTable, ItemAffix, ItemDef, ItemQuality, ItemRegistry, ItemStack,
    LivestockBook, LootRoller2d, LootTable2d, MachineInstance, NavPolygon2d, NavigationLink2D,
    NavigationMap2d, NavigationObstacle2D, NavigationRegion2d, NpcAgent, QuestDagDef,
    QuestDagTracker, QuestEntry, QuestLog, RichTextLabelState, RichTextLayoutOutput, RvoCrowd2d,
    SaveV2Payload, Season, SetBonusDef, SkillEventKind, SkillRuntimeState, SkillTimelineDef,
    SlashArc2d, StatBlock2d, StatusEffectInstance, StatusEffectKind, Telegraph2d, TelegraphShape,
    UiSpriteDraw, UiTree2d, WarpPortal, Weather, WorldClock,
};
pub(super) use agp::physics2d::{
    project_shadow_scale, BodyId2d, BodyKind2d, BodySpec2d, CharacterBody2d,
    CharacterBody2dConfig, ColliderShape2d, ElevationState, Joint2dSpec, MotionMode2d,
    MovingPlatform2d, OneWayPlatform2d, PhysicsArea2dSpec, PhysicsWorld2d, PlatformerBody2d,
    PlatformerConfig, SlopeSurface2d,
};
pub(super) use agp::input2d::{GamepadSnapshot, InputMapDoc, InputState2D};
pub(super) use agp::render2d::anim2d::{
    AnimClipDef, AnimNotifyEvent, FacingDir, PaperDollRig, PaperDollSlot, SpriteAnimGraph,
};
pub(super) use agp::render2d::autobump::{
    autobump_rect, merge_solid_cells, AutoBumpConfig, AutoBumpMode, BumpShape,
};
pub(super) use agp::render2d::camera2d::{
    compute_stretch_viewport, Camera2d, StretchAspect2d, StretchMode2d,
};
pub(super) use agp::render2d::canvas_batch::{CanvasBatchStats, CanvasBatcher2d, CanvasItem2d};
pub(super) use agp::render2d::chunk_stream::{ChunkStreamConfig, ChunkStreamer2d};
pub(super) use agp::render2d::canvas_material2d::{
    CanvasMaterial2D, CanvasMaterialCmd, CanvasMaterialPreset, CanvasMaterialSource,
};
pub(super) use agp::render2d::compositor2d::{
    scatter_foliage_grid, sort_canvas_layers, BackBufferCopy2d, CanvasGroup2dConfig,
    CanvasGroup2dPass, CanvasLayer2d, MultiMesh2dInstance, MultiMesh2dPipeline,
};
pub(super) use agp::render2d::gpu_particles2d::{GpuParticles2dConfig, GpuParticles2dSystem};
pub(super) use agp::render2d::lighting2d::{
    CanvasModulate, DayNightCurve2D, DirectionalLight2D, LightOccluder2D, Lighting2dPass,
    PointLight2d, ShadowFilter2D,
};
pub(super) use agp::render2d::lit_sprite2d::{
    generate_normal_map_from_rgba, generate_specular_map_from_rgba, LitSprite2dCmd,
    LitSprite2dPipeline,
};
pub(super) use agp::render2d::particles2d::{ParticleEmitter2d, ParticleEmitterConfig, ParticlePreset};
pub(super) use agp::render2d::postfx2d::{
    ColorGradePreset, PostFx2dConfig, PostFx2dPass, WaterReflectionRegion,
};
pub(super) use agp::render2d::primitives2d::{
    Line2d, NinePatchRect, ParallaxLayer2d, Polygon2d, Trail2d, Vector2dPipeline,
};
pub(super) use agp::render2d::sdf2d::GpuSdf2dPass;
pub(super) use agp::render2d::skeleton2d::{
    CcdIk2d, FabrikIk2d, IkConstraintStack2d, JiggleChain2d, Skeleton2d, SkinVertex4d,
    SkinnedMesh2dPipeline, SkinnedMeshAsset2d, TwoBoneIk2d,
};
pub(super) use agp::render2d::sprite_fx::{SpriteBlendMode, SpriteEffect, SpriteFxCmd, SpriteFxPipeline};
pub(super) use agp::render2d::text::{DynamicTextRenderer, RichTextRenderStyle};
pub(super) use agp::render2d::tilemap_v2::{
    v2_chunk_of, TileCellV2, TileMapV2, TileMapV2Camera, TileMapV2Entity, TileMapV2Renderer,
    DEFAULT_TILEMAP_V2_CAPACITY, V2_CHUNK_EDGE,
};
pub(super) use agp::render2d::tileset::{is_safe_relative, resolve_safe_relative};
pub(super) use agp::scene2d::{
    AnimTrackClip, AnimationPlayer2D, AnimationTree2D, DispatchedSignal, EaseType, NodeId,
    NodeKind2D, NodeOverride, Path2D, PathFollow2D, Prefab2D, SceneDoc2D, SceneTree2D,
    SignalBus2D, SignalPayload, TransitionType, TweenManager, TweenProp, TweenValue,
};
pub(super) use agp::renderer::{
    capture::{capture_png, sha256_hex},
    sprite::frame_uv,
    target::OffscreenTarget,
    GpuDevice,
};
pub(super) use iced_wgpu::wgpu;

pub(super) use crate::tilemap_v2::{CameraDoc, CaptureRecord};


mod display_strings;
mod atmosphere;
mod world_art;
mod trades;
mod trade_fx;
mod environment;
mod browse;
mod minimap;
mod shadows;
pub use environment::*;
pub use shadows::*;
mod render;
mod prepare;
pub use prepare::PreparedWindow2d;
use prepare::LoadingSource;
mod schema;
mod fixed;
mod world_display;
mod builder_hud;
pub use fixed::{BuilderConfig, BuilderHud, BuilderTool};
pub use world_display::WorldDisplayConfig;
pub use fixed::{FixedCommand, FixedRecording, FixedReport, Simulation2dConfig, WorldInputConfig, WorldPointer};
mod script;
pub(crate) mod script3_host;
mod script_cmd;
mod script_vm;
pub use script3_host::{CoroWaitState, Script3RuntimeState, Script3Val};
#[cfg(test)]
mod tests;

pub use schema::*;
pub use script_cmd::{format_node_ctx, parse_host_commands, HostScriptCmd};
pub use script_vm::AutoScript2dHost;
use script_vm::stable_hash_i32;

pub(super) struct DropRuntime {
    pub(super) atlas: String,
    pub(super) rect: [u32; 4],
    pub(super) world_pos: [f32; 2],
    pub(super) size: [f32; 2],
    pub(super) elev: ElevationState,
}

#[derive(Clone, Debug)]
pub struct NodeKinematics2d {
    pub vel: [f32; 2],
    pub ttl: Option<f32>,
    pub hit_count: usize,
}

#[derive(Clone, Debug)]
pub struct ScriptArea2d {
    pub center: [f32; 2],
    pub half_size: [f32; 2],
    pub inside: bool,
}

#[derive(Clone, Debug)]
pub struct FarmPlotRuntime {
    pub zone: String,
    pub tx: i32,
    pub ty: i32,
    pub tilled: bool,
    pub watered: bool,
    pub crop_id: Option<String>,
    pub stage: usize,
    pub days_in_stage: u32,
}

#[derive(Clone, Debug)]
pub struct FloatingText2d {
    pub pos: [f32; 2],
    pub text: String,
    pub color: [f32; 4],
    pub age: f32,
    pub max_age: f32,
}

#[derive(Clone, Debug)]
pub struct Enemy2dRuntime {
    pub doc: Enemy2dDoc,
    pub pos: [f32; 2],
    pub hp: i32,
    pub hit_flash: f32,
    pub alive: bool,
    pub stats: StatBlock2d,
    pub ai_state: EnemyAiState,
    pub ai_timer: f32,
    pub poise: f32,
    pub statuses: Vec<StatusEffectInstance>,
}

#[derive(Clone, Debug)]
pub struct LootDrop2d {
    pub pos: [f32; 2],
    pub item_id: String,
    pub gold: u64,
    pub atlas: String,
    pub rect: [u32; 4],
}

#[derive(Clone, Debug)]
pub struct SkillProjectile2d {
    pub pos: [f32; 2],
    pub vel: [f32; 2],
    pub radius: f32,
    pub damage: i32,
    pub color: [f32; 4],
    pub age: f32,
    pub ttl_sec: f32,
    pub hit: bool,
}

#[derive(Clone, Debug)]
pub struct SkillAoePulse2d {
    pub origin: [f32; 2],
    pub radius: f32,
    pub color: [f32; 4],
    pub age: f32,
    pub max_age: f32,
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
    pub(super) props: Vec<PropDoc>,
    pub(super) drops: Vec<DropRuntime>,
    pub(super) sensor_names: BTreeMap<BodyId2d, String>,
    pub(super) triggered_sensors: BTreeSet<String>,
    pub(super) raycast_hits: Vec<Option<RaycastHitRecord>>,
    pub(super) camera_fx_enabled: bool,
    pub camera2d: Camera2d,
    browse: browse::BrowseCamera,
    pub lighting_enabled: bool,
    pub modulate: CanvasModulate,
    pub lights: Vec<PointLight2d>,
    pub occluders: Vec<LightOccluder2D>,
    pub day_night_curve: Option<DayNightCurve2D>,
    pub(super) atlas_images: BTreeMap<String, ImageData>,
    pub(super) lit_normal_sprites_drawn: usize,
    pub(super) emitters: BTreeMap<String, ParticleEmitter2d>,
    pub anim_graph: Option<SpriteAnimGraph>,
    pub paper_doll: Option<PaperDollRig>,
    pub anim_notifies: Vec<AnimNotifyEvent>,
    pub(super) player_hit_flash: Option<(f32, [f32; 3])>,
    pub(super) paper_doll_layers_drawn: usize,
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
    pub(super) input_map_rel: Option<String>,
    pub hot_watcher: Option<HotReloadWatcher>,
    pub hot_reload_count: usize,
    pub(super) renderer: Option<TileMapV2Renderer>,
    pub(super) fx_pipeline: Option<SpriteFxPipeline>,
    pub(super) lighting_pass: Option<Lighting2dPass>,
    pub(super) lit_pipeline: Option<LitSprite2dPipeline>,
    pub(super) parallax_layers: Vec<ParallaxLayer2d>,
    pub(super) lines: Vec<Line2d>,
    pub(super) polygons: Vec<Polygon2d>,
    pub(super) nine_patches: Vec<NinePatchRect>,
    pub(super) trail: Trail2d,
    pub(super) postfx_cfg: PostFx2dConfig,
    pub(super) default_water_regions: Vec<WaterReflectionRegion>,
    pub(super) postfx_pass: Option<PostFx2dPass>,
    pub(super) custom_mat_cache: HashMap<CanvasMaterialSource, CanvasMaterial2D>,
    pub(super) vector_pipeline: Option<Vector2dPipeline>,
    pub(super) gpu_particle_configs: Vec<GpuParticles2dConfig>,
    pub(super) gpu_particle_systems: Vec<GpuParticles2dSystem>,
    pub(super) custom_material_sprites_drawn: usize,
    pub(super) vector_primitives_drawn: usize,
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
    pub(super) dynamic_text: Option<DynamicTextRenderer>,
    pub(super) last_rich_text_layout: Option<RichTextLayoutOutput>,
    pub(super) clicked_url: Option<String>,
    pub(super) rich_text_glyphs_drawn: usize,
    pub(super) area_enter_events: usize,
    pub(super) physics_body_visuals: Vec<(BodySpec2d, BodyId2d)>,
    pub canvas_layers: Vec<CanvasLayer2d>,
    pub canvas_group: CanvasGroup2dConfig,
    pub canvas_group_props: Vec<PropDoc>,
    pub refraction_props: Vec<PropDoc>,
    pub directional_lights: Vec<DirectionalLight2D>,
    pub multimesh_instances: Vec<MultiMesh2dInstance>,
    // Scripted meadow patches belong to the map on which they were scattered.
    zone_foliage: BTreeMap<String, Vec<MultiMesh2dInstance>>,
    pub environment: Environment2d,
    pub(super) default_environment: Environment2d,
    meadow: Meadow2d,
    environment_preview: bool,
    pub multimesh_wind: [f32; 2],
    pub gpu_sdf_enabled: bool,
    pub(super) canvas_group_pass: Option<CanvasGroup2dPass>,
    pub(super) back_buffer_copy: Option<BackBufferCopy2d>,
    pub(super) multimesh_pipeline: Option<MultiMesh2dPipeline>,
    pub(super) gpu_sdf_pass: Option<GpuSdf2dPass>,
    pub(super) multimesh_drawn: usize,
    pub(super) sdf_grid_size: u32,
    pub anim_tree: Option<AnimationTree2D>,
    pub paths: Vec<Path2D>,
    pub path_followers: Vec<PathFollow2D>,
    pub path_follower_positions: Vec<[f32; 2]>,
    pub jiggle_chains: Vec<JiggleChain2d>,
    pub skinned_meshes: Vec<SkinnedMesh2dDoc>,
    pub(super) skinned_assets: Vec<SkinnedMeshAsset2d>,
    pub(super) skinned_pipeline: Option<SkinnedMesh2dPipeline>,
    pub(super) skinned_meshes_drawn: usize,
    pub ik_stacks: Vec<IkConstraintStack2d>,
    pub action_clips: Vec<ActionTimelineClip2d>,
    pub action_player: ActionTimelinePlayer2d,
    pub weapon_trails: Vec<(Vec<[f32; 2]>, f32, [f32; 4])>,
    pub ik_stacks_solved: usize,
    pub ik_max_err: f32,
    pub action_clips_played: usize,
    pub root_motion_distance: f32,
    pub action_vfx_cues_fired: usize,
    pub action_hitbox_hits: usize,
    pub(super) visible_notifiers_on_screen: usize,
    pub(super) asset_source: Box<dyn AssetSource>,
    pub baked_physics_polys: Vec<Vec<[f32; 2]>>,
    pub baked_nav_polys: Vec<NavPolygon2d>,
    pub baked_occluder_polys: Vec<Vec<[f32; 2]>>,
    pub scene_tile_instances: Vec<(String, [f32; 2])>,
    pub render_baked_tile_overlays: bool,
    pub(super) auto_script_cfg: Option<AutoScript2dConfig>,
    pub(super) auto_script: Option<AutoScript2dHost>,
    pub script_state: BTreeMap<String, f32>,
    pub script_ticks: u64,
    pub script_commands_executed: usize,
    pub script_call_results: BTreeMap<String, f32>,
    pub(super) script_fired_sensors: BTreeSet<String>,
    pub ui_tree: Option<UiTree2d>,
    pub ui_actions_triggered: Vec<String>,
    pub node_script_exports: BTreeMap<String, BTreeMap<String, f32>>,
    pub(super) node_script_ready_fired: bool,
    pub node_script_commands_executed: usize,
    pub node_script_sfx_played: Vec<String>,
    pub node_script_banner: String,
    pub stretch_mode: StretchMode2d,
    pub stretch_aspect: StretchAspect2d,
    pub base_viewport: [u32; 2],
    pub chunk_streamer: Option<ChunkStreamer2d>,
    pub last_batch_stats: CanvasBatchStats,
    pub(super) benchmark_stats_locked: bool,
    pub zone_docs: BTreeMap<String, Zone2dDoc>,
    pub zone_maps: BTreeMap<String, TileMapV2>,
    pub zone_props: BTreeMap<String, Vec<PropDoc>>,
    pub visited_zones: BTreeSet<String>,
    pub(super) zone_default_ambient: [f32; 3],
    pub livestock: LivestockBook,
    pub artisan_workshop: ArtisanWorkshop,
    pub cooking_book: CookingBook,
    pub buff_tracker: BuffTracker2d,
    pub festival_book: FestivalBook,
    pub item_categories: BTreeMap<String, FairCategory>,
    pub stamina: f32,
    pub max_stamina: f32,
    pub player_hp: i32,
    pub selected_bag_slot: usize,
    pub items_consumed: usize,
    pub pass_outs: usize,
    pub last_consumed_summary: String,
    pub season: String,
    pub living_world: bool,
    pub world_art: world_art::WorldArt,
    trades: Option<trades::Catalog>,
    trade_state: trades::Progress,
    trade_feedback: String,
    trade_cooldown: f32,
    trade_impact: Option<String>,
    trade_preview: Option<trades::Preview>,
    actor_motion: BTreeMap<String, world_art::ActorMotion>,
    pub day: u32,
    pub is_dusk: bool,
    pub livestock_collected: usize,
    pub artisan_collected: usize,
    pub cooked_dishes_count: usize,
    pub last_fair_score: u32,
    pub last_fair_rank: String,
    pub save_slots_mem: BTreeMap<String, String>,
    pub sound_assets: BTreeMap<String, String>,
    pub sounds_loaded: usize,
    pub item_icons: BTreeMap<String, ItemIconDoc>,
    pub animal_icons: BTreeMap<String, ItemIconDoc>,
    pub crop_defs: BTreeMap<String, CropDefDoc>,
    pub farm_plots: Vec<FarmPlotRuntime>,
    pub farm_harvested_count: usize,
    pub hotbar_slot: usize,
    pub floating_texts: Vec<FloatingText2d>,
    pub floating_texts_spawned: usize,
    pub facing_dir: FacingDir,
    pub clock_accum_sec: f32,
    pub fade_alpha: f32,
    pub fade_dir: f32,
    pub pending_fade_warp: Option<(String, Option<[f32; 2]>)>,
    pub save_dir: Option<PathBuf>,
    pub disk_save_path: Option<String>,
    pub friendship_book: FriendshipBook,
    pub quest_log: QuestLog,
    pub shop_catalog: BTreeMap<String, ShopItemDoc>,
    pub npc_portraits: BTreeMap<String, (String, [u32; 4])>,
    pub quests_claimed: usize,
    pub shop_transactions: usize,
    pub dialogue_lines_shown: usize,
    pub fishing: FishingMiniGame,
    pub fishing_hold_reel: bool,
    pub fish_caught_count: usize,
    pub enemies: Vec<Enemy2dRuntime>,
    pub loot_drops: Vec<LootDrop2d>,
    pub enemies_defeated: usize,
    pub loot_collected_count: usize,
    pub mine_floor: u32,
    pub script_kv: BTreeMap<String, String>,
    pub sandbox_scripts: bool,
    pub last_script_error: Option<String>,
    pub script_error_count: usize,
    pub minimap_cfg: Option<Minimap2dConfig>,
    pub minimap_rendered: bool,
    pub unified_ysort_items: usize,
    pub ui_drag_swaps: usize,
    pub fixed_accum_sec: f32,
    pub fixed_ticks: u64,
    fixed: Option<fixed::FixedSimulation>,
    pub pending_platformer_jump: bool,
    pub node_kinematics: BTreeMap<String, NodeKinematics2d>,
    pub script_timers: BTreeMap<String, f32>,
    pub script_areas: BTreeMap<String, ScriptArea2d>,
    pub dynamic_lights: BTreeMap<String, PointLight2d>,
    pub timers_fired: usize,
    pub node_kinematics_hits: usize,
    pub signals_bridged_to_scripts: usize,
    pub spatial_sfx_played: usize,
    pub last_nav_path_str: String,
    pub water_ripples: Vec<[f32; 4]>,
    pub water_ripple_cooldown: f32,
    pub multimesh_atlas: Option<String>,
    pub sfx_pools: BTreeMap<String, SfxRandomizerPool>,
    pub surface_audio: BTreeMap<String, String>,
    pub sun_shadow_dir: [f32; 2],
    pub foliage_culled_drawn: usize,
    pub occluded_props_count: usize,
    pub randomized_sfx_played: usize,
    pub surface_sfx_played: usize,
    pub combat_ctrl: ActionCombatController,
    pub combat_time: CombatTimeController,
    pub player_stats: StatBlock2d,
    pub player_statuses: Vec<StatusEffectInstance>,
    pub slash_arcs: Vec<SlashArc2d>,
    pub afterimages: Vec<Afterimage2d>,
    pub telegraphs: Vec<Telegraph2d>,
    pub crit_hits: usize,
    pub telegraphs_shown: usize,
    pub afterimages_spawned: usize,
    pub slash_arcs_spawned: usize,
    pub dialogue_graphs: BTreeMap<String, DialogueGraph2d>,
    pub dialogue_runner: DialogueGraphRunner,
    pub quest_dag_defs: BTreeMap<String, QuestDagDef>,
    pub quest_dag_tracker: QuestDagTracker,
    pub skill_defs: BTreeMap<String, SkillTimelineDef>,
    pub skill_runtime: SkillRuntimeState,
    pub skill_projectiles: Vec<SkillProjectile2d>,
    pub skill_aoe_pulses: Vec<SkillAoePulse2d>,
    pub equipment_catalog: BTreeMap<String, EquipmentItemDef>,
    pub equipment_sets: Vec<SetBonusDef>,
    pub equipment_loadout: EquipmentLoadout2d,
    pub loot_tables: BTreeMap<String, LootTable2d>,
    pub affix_pool: Vec<ItemAffix>,
    pub loot_roller: LootRoller2d,
    pub loot_dropped_items: Vec<String>,
    pub skill_projectiles_hit: usize,
    pub quest_dag_waypoints_rendered: usize,
    pub balance_curves: BTreeMap<String, BalanceCurve2d>,
    pub combat_sim_presets: BTreeMap<String, CombatSimConfig>,
    pub economy_sim_presets: BTreeMap<String, EconomySimConfig>,
    pub balance_curves_evaluated: usize,
    pub last_combat_sim: Option<CombatSimReport>,
    pub last_economy_sim: Option<EconomySimReport>,
    pub script3_state: Script3RuntimeState,
    pub script3_calls_executed: usize,
}

impl Window2dSession {
    pub fn load(project_dir: &Path) -> Result<Self, String> {
        Self::load_from_source(Box::new(DirAssetSource::new(project_dir)))
    }

    pub fn load_pck(pck_path: &Path) -> Result<Self, String> {
        let pck = PckAssetSource::from_file(pck_path)?;
        Self::load_from_source(Box::new(pck))
    }

    pub fn load_embedded_pck(source: PckAssetSource) -> Result<Self, String> {
        Self::load_from_source(Box::new(source))
    }

    pub fn read_asset_bytes(&self, rel_path: &str) -> Result<Vec<u8>, String> {
        self.asset_source.read_bytes(rel_path)
    }

    pub fn load_from_source(source: Box<dyn AssetSource>) -> Result<Self, String> {
        Self::prepare(LoadingSource::new(source, None))?.finish()
    }

    fn prepare(mut source: LoadingSource<'_>) -> Result<PreparedWindow2d, String> {
        source.check()?;
        let root_buf = source
            .root_path()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        let project_dir = root_buf.as_path();
        let bytes = source
            .read_bytes("project.json")
            .map_err(|e| format!("game2d.project: {e}"))?;
        let doc: Game2dProjectDoc =
            serde_json::from_slice(&bytes)
                .map_err(|e| source.context("project.json", format!("game2d.project: {e}")))?;
        if doc.schema != GAME2D_SCHEMA && doc.schema != GAME2D_V2_SCHEMA {
            return Err(format!(
                "game2d.schema: expected {GAME2D_SCHEMA} or {GAME2D_V2_SCHEMA}, got {}",
                doc.schema
            ));
        }
        let fixed = fixed::FixedSimulation::load(&source, &doc, &bytes)?;
        source.advance()?;
        source.start("map", 1)?;
        let current_map = doc.initial_map.clone().unwrap_or_else(|| "main".to_string());
        let initial_zone_doc = doc.zones.get(&current_map).cloned();
        let default_environment = doc.environment.unwrap_or_else(|| {
            Environment2d::from_legacy(doc.sun_shadow_dir, doc.multimesh_wind)
        });
        let environment = initial_zone_doc.as_ref().and_then(|z| z.environment.clone())
            .unwrap_or_else(|| default_environment.clone());
        let initial_map_rel = initial_zone_doc
            .as_ref()
            .map(|z| z.tilemap.clone())
            .unwrap_or_else(|| doc.tilemap.clone());
        if !is_safe_relative(&initial_map_rel) {
            return Err(format!("game2d.path: unsafe tilemap path {:?}", initial_map_rel));
        }

        let map = TileMapV2::load_from_source(&source, &initial_map_rel)
            .map_err(|e| source.context(&initial_map_rel, e))?;
        let baked_physics_polys = map.bake_physics_polygons();
        let baked_nav_polys = map.bake_nav_polygons();
        let baked_occluder_polys = map.bake_occluder_polygons();
        let scene_tile_instances = map.collect_scene_instances();
        source.advance()?;

        source.start("atlases", map.tileset().atlases().len() + doc.extra_atlases.len())?;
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
            let img = decode_png_bytes(&raw, &sha).map_err(|e| source.context(&atlas.path, e))?;
            atlas_images.insert(atlas.id.clone(), img);
            source.advance()?;
        }
        for (atlas_id, rel_path) in &doc.extra_atlases {
            if !is_safe_relative(rel_path) {
                return Err(format!("game2d.extra_atlases: unsafe path {rel_path:?}"));
            }
            if !atlas_images.contains_key(atlas_id) {
                let raw = source
                    .read_bytes(rel_path)
                    .map_err(|e| format!("game2d.extra_atlas {rel_path}: {e}"))?;
                let sha = sha256_hex(&raw);
                let img = decode_png_bytes(&raw, &sha).map_err(|e| source.context(rel_path, e))?;
                atlas_images.insert(atlas_id.clone(), img);
            }
            source.advance()?;
        }
        source.start("zones", doc.zones.len() + 1)?;
        let mut zone_maps: BTreeMap<String, TileMapV2> = BTreeMap::new();
        let mut zone_props: BTreeMap<String, Vec<PropDoc>> = BTreeMap::new();
        for (z_id, z_doc) in &doc.zones {
            if !is_safe_relative(&z_doc.tilemap) {
                return Err(format!("game2d.zone `{z_id}`: unsafe tilemap {:?}", z_doc.tilemap));
            }
            if z_doc.browse_camera {
                let valid_bounds = z_doc.camera_bounds.is_some_and(|[l, t, r, b]| {
                    [r - l, b - t].into_iter().all(|n| n.is_finite() && n > 0.0)
                });
                let valid_size = [doc.camera.width, doc.camera.height]
                    .into_iter().all(|n| n.is_finite() && n > 0.0);
                let spawn = z_doc.spawn.unwrap_or(doc.player.spawn);
                if !valid_bounds || !valid_size || !spawn.into_iter().all(f32::is_finite)
                    || doc.camera_fx.is_some() || fixed.is_some()
                {
                    return Err(format!(
                        "game2d.zone {z_id:?}: browse_camera requires finite bounds, camera and spawn without camera_fx or fixed_v1"
                    ));
                }
            }
            if z_id != &current_map {
                let z_map = if z_doc.optional {
                    let Some(map) = optional_zone_map(&source, &z_doc.tilemap)
                        .map_err(|e| source.context(&z_doc.tilemap, e))?
                    else {
                        source.advance()?;
                        continue;
                    };
                    map
                } else {
                    TileMapV2::load_from_source(&source, &z_doc.tilemap)
                        .map_err(|e| source.context(&z_doc.tilemap, e))?
                };
                for atlas in z_map.tileset().atlases() {
                    if !atlas_images.contains_key(&atlas.id) {
                        let raw = source
                            .read_bytes(&atlas.path)
                            .map_err(|e| format!("game2d.zone `{z_id}` atlas {}: {e}", atlas.path))?;
                        let sha = sha256_hex(&raw);
                        let img = decode_png_bytes(&raw, &sha)
                            .map_err(|e| source.context(&atlas.path, e))?;
                        atlas_images.insert(atlas.id.clone(), img);
                    }
                }
                zone_maps.insert(z_id.clone(), z_map);
                zone_props.insert(z_id.clone(), z_doc.props.clone());
            }
            source.advance()?;
        }
        let active_props = if doc.props.is_empty() {
            initial_zone_doc
                .as_ref()
                .map(|z| z.props.clone())
                .unwrap_or_default()
        } else {
            doc.props
        };
        let effective_spawn = initial_zone_doc
            .as_ref()
            .and_then(|z| z.spawn)
            .unwrap_or(doc.player.spawn);

        let mut physics = PhysicsWorld2d::new([0.0, 0.0]);
        let player_body = physics.add_body(BodySpec2d {
            kind: BodyKind2d::Kinematic,
            pos: effective_spawn,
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
            .map(|cfg| CharacterBody2d::new(player_body, effective_spawn, cfg));

        let ([min_cx, min_cy], [max_cx, max_cy]) = find_occupied_bounds(&map);
        let (raw_solid_tiles, merged_collider_count, autobump_footprints) =
            add_map_and_prop_colliders(&mut physics, &map, &active_props, &atlas_images)?;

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

        let clear = initial_zone_doc
            .as_ref()
            .and_then(|z| z.clear_color)
            .or(doc.camera.clear_color)
            .unwrap_or([0.08, 0.1, 0.12, 1.0]);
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
            camera2d.bounds = initial_zone_doc
                .as_ref()
                .and_then(|z| z.camera_bounds)
                .or(cfx.bounds);
            camera2d.pixels_per_unit = cfx.pixels_per_unit;
            camera2d.integer_zoom = cfx.integer_zoom;
            if let Some(z) = initial_zone_doc
                .as_ref()
                .and_then(|z| z.camera_zoom)
                .or(cfx.zoom)
            {
                camera2d.zoom = z;
            }
            if let Some(m) = cfx.max_shake_offset {
                camera2d.max_shake_offset = m;
            }
            camera2d.snap_to(effective_spawn);
        }

        let (lighting_enabled, mut modulate, mut lights, mut occluders, day_night_curve) =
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
        if let Some(z) = &initial_zone_doc {
            if !z.lights.is_empty() {
                lights = z.lights.clone();
            }
            if let Some(amb) = z.ambient {
                modulate.ambient = amb;
            }
        }
        let zone_default_ambient = modulate.ambient;
        for prop in &active_props {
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

        if let Some(data) = &doc.trades {
            data.validate(&doc.world_art.clips)?;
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

        let mut nav_grids = BTreeMap::new();
        if doc.nav_enabled || !doc.npcs.is_empty() {
            let grid_min = [min_cx.min(0), min_cy.min(0)];
            let grid_max = [max_cx.max(min_cx + 1), max_cy.max(min_cy + 1)];
            let grid = AStarGrid2d::from_tilemap_v2(&map, grid_min, grid_max, false);
            nav_grids.insert(current_map.clone(), grid);
            for (z_id, z_map) in &zone_maps {
                source.check()?;
                let ([zmin_x, zmin_y], [zmax_x, zmax_y]) = find_occupied_bounds(z_map);
                let zgrid = AStarGrid2d::from_tilemap_v2(
                    z_map,
                    [zmin_x.min(0), zmin_y.min(0)],
                    [zmax_x.max(zmin_x + 1), zmax_y.max(zmin_y + 1)],
                    false,
                );
                nav_grids.insert(z_id.clone(), zgrid);
            }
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
            let scene_doc = SceneDoc2D::from_json_bytes(&scene_bytes)
                .map_err(|e| source.context(scene_rel, e))?;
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
                    Prefab2D::from_json_bytes(&pb).map_err(|e| source.context(&joined, e))
                },
                &mut signal_bus,
            )?;
        }
        for (idx, (sc_path, sc_pos)) in scene_tile_instances.iter().enumerate() {
            source.check()?;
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
            InputMapDoc::from_json_bytes(&im_bytes).map_err(|e| source.context(im_rel, e))?
        } else {
            InputMapDoc::default_rpg_and_platform()
        };
        let input_state = InputState2D::new(input_map_doc);
        source.check()?;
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
        let mut sounds_loaded = 0usize;
        for (skey, srel) in &doc.sound_assets {
            source.check()?;
            if is_safe_relative(srel) {
                if let Ok(raw) = source.read_bytes(srel) {
                    if audio_engine.load_bytes(skey, raw).is_ok() {
                        sounds_loaded += 1;
                    }
                }
            }
        }
        for spec in &doc.layered_bgm {
            audio_engine
                .layered_bgm
                .add_layer(&spec.name, &spec.sound_key, spec.initial_weight);
        }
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
        let mut ui_tree = if let Some(t) = doc.ui_tree {
            Some(t)
        } else if let Some(rel) = doc.ui_tree_file.as_deref() {
            let bytes = source.read_bytes(rel)?;
            let parsed: UiTree2d = serde_json::from_slice(&bytes)
                .map_err(|e| format!("ui_tree_file {rel}: {e}"))?;
            Some(parsed)
        } else {
            None
        };
        if let Some(tree) = ui_tree.as_mut() {
            let layout = tree.compute_layout([viewport[0].max(1) as f32, viewport[1].max(1) as f32]);
            tree.ensure_focus(&layout);
        }
        let player_spawn = effective_spawn;
        let mut livestock = LivestockBook::new();
        for def in doc.animal_defs {
            livestock.register_def(def);
        }
        for init in doc.livestock {
            livestock.add_animal(init.id, init.def_id, init.name, init.zone, init.pos)?;
        }
        let mut artisan_workshop = ArtisanWorkshop::new();
        for st in doc.artisan_stations {
            artisan_workshop.add_station(ArtisanStation {
                id: st.id.clone(),
                label: st.label,
                zone: st.zone.clone(),
                pos: st.pos,
                input_item: st.input_item,
                output_item: st.output_item,
                process_hours: st.process_hours,
                machine: MachineInstance {
                    id: st.id,
                    map_id: st.zone,
                    pos: st.pos,
                    output_id: None,
                    output_count: 1,
                    remaining_minutes: 0,
                    active: false,
                    ready: false,
                },
                queued_quality: ItemQuality::Normal,
            });
        }
        let mut cooking_book = CookingBook::new();
        for rec in doc.cooking_recipes {
            cooking_book.add_recipe(rec);
        }
        let mut festival_book = FestivalBook::new();
        for fest in doc.festivals {
            festival_book.register_festival(fest);
        }
        let mut visited_zones = BTreeSet::new();
        visited_zones.insert(current_map.clone());
        let season_enum = doc.initial_season.as_deref()
            .and_then(world_art::parse_season)
            .unwrap_or(clock.season);
        let mut clock = clock;
        clock.season = season_enum;
        if let Some(d) = doc.initial_day {
            clock.day = d.max(1);
        }
        let max_stamina = doc.initial_stamina.unwrap_or(100.0).max(1.0);
        let player_stats = doc.player_stats.unwrap_or_default();
        let initial_max_hp = player_stats.max_hp.max(1);
        let player_hp = doc
            .initial_hp
            .unwrap_or(initial_max_hp)
            .clamp(1, initial_max_hp);
        let season = clock.season.label().to_string();
        let day = clock.day;
        let crop_defs_map: BTreeMap<String, CropDefDoc> = doc
            .crop_defs
            .into_iter()
            .map(|c| (c.id.clone(), c))
            .collect();
        let farm_plots: Vec<FarmPlotRuntime> = doc
            .initial_plots
            .into_iter()
            .map(|p| FarmPlotRuntime {
                zone: p.zone,
                tx: p.tx,
                ty: p.ty,
                tilled: true,
                watered: p.watered,
                crop_id: p.crop_id,
                stage: p.stage,
                days_in_stage: 0,
            })
            .collect();
        let save_dir = doc.save_dir.as_deref().and_then(|rel| {
            if is_safe_relative(rel) {
                if source.root_path().is_some() {
                    Some(project_dir.join(rel))
                } else {
                    Some(PathBuf::from(rel))
                }
            } else {
                None
            }
        });
        let mut friendship_book = FriendshipBook::default();
        let mut npc_portraits = BTreeMap::new();
        for nf in doc.npc_friendships {
            let loved_refs: Vec<&str> = nf.loved.iter().map(String::as_str).collect();
            let liked_refs: Vec<&str> = nf.liked.iter().map(String::as_str).collect();
            let dis_refs: Vec<&str> = nf.disliked.iter().map(String::as_str).collect();
            friendship_book.register_npc(
                nf.npc_id.clone(),
                nf.display_name,
                &loved_refs,
                &liked_refs,
                &dis_refs,
            );
            if let (Some(pa), Some(pr)) = (nf.portrait_atlas, nf.portrait_rect) {
                npc_portraits.insert(nf.npc_id, (pa, pr));
            }
        }
        let mut quest_log = QuestLog::default();
        for q in doc.quests {
            quest_log.add(q);
        }
        let shop_catalog: BTreeMap<String, ShopItemDoc> = doc
            .shop_catalog
            .into_iter()
            .map(|s| (s.item_id.clone(), s))
            .collect();
        let enemies: Vec<Enemy2dRuntime> = doc
            .enemies
            .into_iter()
            .map(|ed| {
                let st = ed.stats.clone().unwrap_or_default();
                let poise = st.poise_max;
                Enemy2dRuntime {
                    pos: ed.pos,
                    hp: ed.max_hp.max(1),
                    hit_flash: 0.0,
                    alive: true,
                    stats: st,
                    ai_state: if ed.combat_profile.is_some() {
                        EnemyAiState::Chase
                    } else {
                        EnemyAiState::Idle
                    },
                    ai_timer: 0.0,
                    poise,
                    statuses: Vec::new(),
                    doc: ed,
                }
            })
            .collect();
        let auto_script = match &doc.auto_scripts {
            _ if fixed.is_some() => None,
            Some(cfg) => Some(AutoScript2dHost::compile_from_source(&source, cfg)?),
            None => None,
        };
        let mut script_state = doc
            .auto_scripts
            .as_ref()
            .map(|c| c.initial_state.clone())
            .unwrap_or_default();
        if auto_script.is_some() {
            script_state.entry("state0".into()).or_insert(0.0);
            script_state.entry("score".into()).or_insert(0.0);
        }
        let mut node_script_exports: BTreeMap<String, BTreeMap<String, f32>> = BTreeMap::new();
        if let Some(cfg) = &doc.auto_scripts {
            for binding in &cfg.node_scripts {
                node_script_exports.insert(binding.node_name.clone(), binding.exports.clone());
            }
        }
        let stretch_mode = doc.stretch_mode.unwrap_or(StretchMode2d::Disabled);
        let stretch_aspect = doc.stretch_aspect.unwrap_or(StretchAspect2d::Keep);
        let base_viewport = doc.base_viewport.unwrap_or(viewport);
        let mut chunk_streamer = doc.chunk_stream.map(ChunkStreamer2d::new);
        if let Some(cs) = chunk_streamer.as_mut() {
            let _ = cs.update(doc.player.spawn);
        }
        let mut postfx_cfg = doc.postfx.unwrap_or_default();
        let default_water_regions = postfx_cfg.water_regions.clone();
        postfx_cfg.water_regions =
            Self::resolve_zone_water_regions(&doc.zones, &current_map, &default_water_regions);
        source.advance()?;
        let mut session = Self {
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
            props: active_props,
            drops,
            sensor_names,
            triggered_sensors: BTreeSet::new(),
            raycast_hits: Vec::new(),
            camera_fx_enabled,
            camera2d,
            browse: browse::BrowseCamera::new([doc.camera.width, doc.camera.height]),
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
            postfx_cfg,
            default_water_regions,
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
            skinned_assets: doc
                .skinned_meshes
                .iter()
                .map(|m| {
                    let skel_opt = doc.skeletons.iter().find(|s| s.id == m.skeleton_id);
                    if let (Some(grid), Some(skel)) = (&m.auto_grid, skel_opt) {
                        SkinnedMeshAsset2d::from_subdivided_quad(
                            &m.id,
                            &m.skeleton_id,
                            m.atlas.clone(),
                            grid.origin,
                            grid.size,
                            grid.cols,
                            grid.rows,
                            grid.uv_rect,
                            skel,
                            grid.falloff,
                        )
                    } else if let (Some(poly), Some(skel)) = (&m.auto_polygon, skel_opt) {
                        SkinnedMeshAsset2d::from_polygon_auto(
                            &m.id,
                            &m.skeleton_id,
                            m.atlas.clone(),
                            &poly.outline,
                            poly.uv_bounds,
                            skel,
                            poly.falloff,
                        )
                    } else {
                        let bind = skel_opt.map_or_else(Vec::new, |s| s.world_poses());
                        SkinnedMeshAsset2d {
                            id: m.id.clone(),
                            skeleton_id: m.skeleton_id.clone(),
                            atlas: m.atlas.clone(),
                            vertices: m
                                .vertices
                                .iter()
                                .map(|v| {
                                    SkinVertex4d::from_slices(
                                        v.rest_pos,
                                        v.uv,
                                        v.color,
                                        &v.bone_indices,
                                        &v.weights,
                                    )
                                })
                                .collect(),
                            indices: m.indices.clone(),
                            bind_poses: bind,
                        }
                    }
                })
                .collect(),
            skeletons: doc.skeletons,
            ik_stacks: doc.ik_stacks,
            action_clips: doc.action_clips,
            action_player: ActionTimelinePlayer2d::default(),
            weapon_trails: Vec::new(),
            ik_stacks_solved: 0,
            ik_max_err: 0.0,
            action_clips_played: 0,
            root_motion_distance: 0.0,
            action_vfx_cues_fired: 0,
            action_hitbox_hits: 0,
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
            zone_foliage: BTreeMap::new(),
            environment,
            default_environment,
            meadow: Meadow2d::default(),
            environment_preview: false,
            multimesh_wind: doc.multimesh_wind.unwrap_or(if doc.multimesh_atlas.is_none() {
                [0.045, 1.85]
            } else {
                [0.0; 2]
            }),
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
            asset_source: source.inner,
            baked_physics_polys,
            baked_nav_polys,
            baked_occluder_polys,
            scene_tile_instances,
            render_baked_tile_overlays: doc.render_baked_tile_overlays,
            auto_script_cfg: doc.auto_scripts,
            auto_script,
            script_state,
            script_ticks: 0,
            script_commands_executed: 0,
            script_call_results: BTreeMap::new(),
            script_fired_sensors: BTreeSet::new(),
            ui_tree,
            ui_actions_triggered: Vec::new(),
            node_script_exports,
            node_script_ready_fired: false,
            node_script_commands_executed: 0,
            node_script_sfx_played: Vec::new(),
            node_script_banner: String::new(),
            stretch_mode,
            stretch_aspect,
            base_viewport,
            chunk_streamer,
            last_batch_stats: CanvasBatchStats::default(),
            benchmark_stats_locked: false,
            zone_docs: doc.zones,
            zone_maps,
            zone_props,
            visited_zones,
            zone_default_ambient,
            livestock,
            artisan_workshop,
            cooking_book,
            buff_tracker: BuffTracker2d::new(),
            festival_book,
            item_categories: doc.item_categories,
            stamina: max_stamina,
            max_stamina,
            player_hp,
            selected_bag_slot: 0,
            items_consumed: 0,
            pass_outs: 0,
            last_consumed_summary: String::new(),
            season,
            day,
            is_dusk: false,
            livestock_collected: 0,
            artisan_collected: 0,
            cooked_dishes_count: 0,
            last_fair_score: 0,
            last_fair_rank: "None".to_string(),
            save_slots_mem: BTreeMap::new(),
            sound_assets: doc.sound_assets,
            sounds_loaded,
            item_icons: doc.item_icons,
            animal_icons: doc.animal_icons,
            living_world: doc.living_world,
            world_art: doc.world_art,
            trades: doc.trades,
            trade_state: trades::Progress::default(),
            trade_feedback: String::new(),
            trade_cooldown: 0.,
            trade_impact: None,
            trade_preview: None,
            actor_motion: BTreeMap::new(),
            crop_defs: crop_defs_map,
            farm_plots,
            farm_harvested_count: 0,
            hotbar_slot: 0,
            floating_texts: Vec::new(),
            floating_texts_spawned: 0,
            facing_dir: FacingDir::South,
            clock_accum_sec: 0.0,
            fade_alpha: 0.0,
            fade_dir: 0.0,
            pending_fade_warp: None,
            save_dir,
            disk_save_path: None,
            friendship_book,
            quest_log,
            shop_catalog,
            npc_portraits,
            quests_claimed: 0,
            shop_transactions: 0,
            dialogue_lines_shown: 0,
            fishing: FishingMiniGame::new(),
            fishing_hold_reel: false,
            fish_caught_count: 0,
            enemies,
            loot_drops: Vec::new(),
            enemies_defeated: 0,
            loot_collected_count: 0,
            mine_floor: 1,
            script_kv: doc.initial_kv,
            sandbox_scripts: doc.sandbox_scripts,
            last_script_error: None,
            script_error_count: 0,
            minimap_cfg: doc.minimap,
            minimap_rendered: false,
            unified_ysort_items: 0,
            ui_drag_swaps: 0,
            fixed_accum_sec: 0.0,
            fixed_ticks: 0,
            fixed,
            pending_platformer_jump: false,
            node_kinematics: BTreeMap::new(),
            script_timers: BTreeMap::new(),
            script_areas: BTreeMap::new(),
            dynamic_lights: BTreeMap::new(),
            timers_fired: 0,
            node_kinematics_hits: 0,
            signals_bridged_to_scripts: 0,
            spatial_sfx_played: 0,
            last_nav_path_str: String::new(),
            water_ripples: Vec::new(),
            water_ripple_cooldown: 0.0,
            multimesh_atlas: doc.multimesh_atlas,
            sfx_pools: doc.sfx_pools,
            surface_audio: doc.surface_audio,
            sun_shadow_dir: doc.sun_shadow_dir,
            foliage_culled_drawn: 0,
            occluded_props_count: 0,
            randomized_sfx_played: 0,
            surface_sfx_played: 0,
            combat_ctrl: ActionCombatController::new(doc.combat_moves),
            combat_time: CombatTimeController::default(),
            player_stats,
            player_statuses: Vec::new(),
            slash_arcs: Vec::new(),
            afterimages: Vec::new(),
            telegraphs: Vec::new(),
            crit_hits: 0,
            telegraphs_shown: 0,
            afterimages_spawned: 0,
            slash_arcs_spawned: 0,
            dialogue_graphs: doc.dialogue_graphs,
            dialogue_runner: DialogueGraphRunner::default(),
            quest_dag_defs: doc
                .quest_dags
                .into_iter()
                .map(|q| (q.id.clone(), q))
                .collect(),
            quest_dag_tracker: QuestDagTracker::default(),
            skill_defs: doc
                .skills
                .into_iter()
                .map(|s| (s.id.clone(), s))
                .collect(),
            skill_runtime: SkillRuntimeState::default(),
            skill_projectiles: Vec::new(),
            skill_aoe_pulses: Vec::new(),
            equipment_catalog: doc
                .equipment_catalog
                .into_iter()
                .map(|it| (it.id.clone(), it))
                .collect(),
            equipment_sets: doc.equipment_sets,
            equipment_loadout: EquipmentLoadout2d::default(),
            loot_tables: doc
                .loot_tables
                .into_iter()
                .map(|lt| (lt.id.clone(), lt))
                .collect(),
            affix_pool: doc.affix_pool,
            loot_roller: LootRoller2d::default(),
            loot_dropped_items: Vec::new(),
            skill_projectiles_hit: 0,
            quest_dag_waypoints_rendered: 0,
            balance_curves: doc.balance_curves,
            combat_sim_presets: doc.combat_sim_presets,
            economy_sim_presets: doc.economy_sim_presets,
            balance_curves_evaluated: 0,
            last_combat_sim: None,
            last_economy_sim: None,
            script3_state: Script3RuntimeState::default(),
            script3_calls_executed: 0,
        };
        session.reset_browse_camera(effective_spawn);
        Ok(PreparedWindow2d::new(session))
    }

    fn activate(mut session: Self) -> Result<Self, String> {
        session.sync_inventory_slots();
        if let Some(host) = &session.auto_script {
            if host.has_entry("on_ready") {
                match host.call_i32("on_ready", &[]) {
                    Ok(code) => session.apply_script_command(code, None)?,
                    Err(e) if session.sandbox_scripts => {
                        session.last_script_error = Some(e);
                        session.script_error_count += 1;
                    }
                    Err(e) => return Err(e),
                }
            }
        }
        session.node_script_ready_fired = true;
        session.dispatch_node_scripts("ready", "", 0)?;
        session.refresh_trades();
        session.rebuild_meadow();
        session.init_world_input()?;
        Ok(session)
    }

    pub(super) fn active_player_pos(&self) -> Option<[f32; 2]> {
        self.character_body
            .as_ref()
            .map(|cb| cb.pos)
            .or_else(|| self.platformer_body.as_ref().map(|pb| pb.pos))
            .or_else(|| self.physics.body_pos(self.player_body))
    }

    pub(super) fn has_node_hook(&self, event: &str) -> bool {
        let Some(cfg) = &self.auto_script_cfg else {
            return false;
        };
        cfg.node_scripts.iter().any(|b| match event {
            "ready" => b.on_ready.is_some(),
            "update" => b.on_update.is_some(),
            "signal" => b.on_signal.is_some(),
            "ui_action" => b.on_ui_action.is_some(),
            "tile_click" => b.on_tile_click.is_some(),
            "fixed_command" => b.on_fixed_command.is_some(),
            "fixed_tick" => b.on_fixed_tick.is_some(),
            "interact" => b.on_interact.is_some(),
            "timer" => b.on_timer.is_some(),
            "area_enter" => b.on_area_enter.is_some(),
            "area_exit" => b.on_area_exit.is_some(),
            _ => false,
        })
    }

    pub fn jump(&mut self, impulse: Option<f32>) -> bool {
        if let Some(cb) = &mut self.character_body {
            if let Some(imp) = impulse {
                if imp > 0.0 {
                    cb.config.jump_speed = imp;
                }
            }
            cb.queue_jump();
            return true;
        }
        if self.platformer_body.is_some() {
            self.pending_platformer_jump = true;
            return true;
        }
        self.player_elev
            .jump(impulse.unwrap_or(self.player_doc.jump_impulse))
    }

    pub fn hot_reload(&mut self) -> Result<ReloadDelta, String> {
        if self.is_fixed() {
            return Err("fixed_v1: reload requires a new session".into());
        }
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
            if let Some(cfg) = &self.auto_script_cfg {
                self.auto_script =
                    Some(AutoScript2dHost::compile_from_source(self.asset_source.as_ref(), cfg)?);
                // Preserve live @export values across hot-reload; only seed new keys.
                for binding in &cfg.node_scripts {
                    let map = self
                        .node_script_exports
                        .entry(binding.node_name.clone())
                        .or_default();
                    for (k, v) in &binding.exports {
                        map.entry(k.clone()).or_insert(*v);
                    }
                }
            }
            self.hot_reload_count += 1;
        }
        Ok(delta)
    }

    pub fn has_auto_scripts(&self) -> bool {
        self.auto_script.is_some()
    }

    pub(super) fn apply_script_command(
        &mut self,
        code: i32,
        tile_ctx: Option<[i32; 2]>,
    ) -> Result<(), String> {
        let root_id = self
            .scene_tree
            .roots()
            .first()
            .copied()
            .unwrap_or(NodeId::INVALID);
        match code {
            0 => return Ok(()),
            1 => {
                *self.script_state.entry("score".into()).or_insert(0.0) += 10.0;
                *self.script_state.entry("coins".into()).or_insert(0.0) += 1.0;
                self.signal_bus
                    .emit(root_id, "script_scored", SignalPayload::Int(10));
            }
            2 => {
                let rep_tile = self
                    .auto_script_cfg
                    .as_ref()
                    .and_then(|c| c.interact_replace_tile)
                    .unwrap_or(1);
                if let Some([tx, ty]) = tile_ctx {
                    let layer_idx = (0..self.map.layers().len())
                        .rev()
                        .find(|&li| self.map.get_tile(li, tx, ty).is_some())
                        .unwrap_or(0);
                    let _ = self.map.set_tile(layer_idx, tx, ty, TileCellV2::new(rep_tile));
                }
                *self.script_state.entry("score".into()).or_insert(0.0) += 10.0;
                *self.script_state.entry("coins".into()).or_insert(0.0) += 1.0;
                if let Some(em) = self.emitters.values_mut().next() {
                    em.burst(12);
                }
                if let Some(rt) = &mut self.rich_text {
                    *rt = RichTextLabelState::new(
                        "[color=#ffd166][b]Chest Opened![/b][/color] +10 Score".to_string(),
                        [0.95, 0.96, 1.0, 1.0],
                        24.0,
                    );
                    rt.skip();
                }
                self.signal_bus
                    .emit(root_id, "script_scored", SignalPayload::Int(10));
            }
            3 => {
                *self.script_state.entry("state0".into()).or_insert(0.0) += 1.0;
                if let Some(rt) = &mut self.rich_text {
                    *rt = RichTextLabelState::new(
                        "[color=#ffd166][b]Shrine Unlocked![/b][/color] Press E at chest."
                            .to_string(),
                        [0.95, 0.96, 1.0, 1.0],
                        24.0,
                    );
                    rt.skip();
                }
                self.signal_bus
                    .emit(root_id, "script_unlocked", SignalPayload::Int(1));
            }
            4 => {
                let _ = self.jump(None);
                self.camera2d.add_trauma(0.35);
            }
            c if c >= 100 => {
                self.script_state.insert("state0".into(), (c - 100) as f32);
            }
            _ => {}
        }
        self.script_commands_executed += 1;
        Ok(())
    }

    pub fn step_fixed(
        &mut self,
        dt: f32,
        move_dir: [f32; 2],
        jump: bool,
    ) -> Result<(), String> {
        if self.fixed.is_some() {
            let elapsed = std::time::Duration::try_from_secs_f32(dt)
                .map_err(|_| "fixed_v1: invalid elapsed time")?;
            return self.feed_fixed(elapsed);
        }
        const FIXED_DT: f32 = 1.0 / 60.0;
        if jump {
            self.jump(None);
        }
        self.fixed_accum_sec += dt.clamp(0.0, 0.1);
        let mut substeps = 0u32;
        while self.fixed_accum_sec + 1e-6 >= FIXED_DT && substeps < 4 {
            self.fixed_accum_sec -= FIXED_DT;
            if self.has_auto_scripts() {
                self.step_scripted(move_dir[0], move_dir[1], FIXED_DT)?;
            } else {
                self.step_player(move_dir[0], move_dir[1], FIXED_DT)?;
            }
            self.fixed_ticks += 1;
            substeps += 1;
        }
        Ok(())
    }

    pub(super) fn trap_script_result<T>(&mut self, res: Result<T, String>) -> Result<Option<T>, String> {
        match res {
            Ok(v) => Ok(Some(v)),
            Err(e) if self.sandbox_scripts => {
                self.last_script_error = Some(e);
                self.script_error_count += 1;
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }

    pub fn step_scripted(&mut self, ix: f32, iy: f32, dt: f32) -> Result<(), String> {
        use ace_av_core::contract::Value;
        let ppos = self.physics.body_pos(self.player_body).unwrap_or([0.0, 0.0]);
        let state0 = self.script_state.get("state0").copied().unwrap_or(0.0) as i32;

        let (ndx, ndy) = if self.auto_script.is_some() {
            let args = [
                Value::F32(ppos[0]),
                Value::F32(ppos[1]),
                Value::F32(ix),
                Value::F32(iy),
                Value::F32(dt),
                Value::I32(state0),
            ];
            let dx_res = self.auto_script.as_ref().map(|h| {
                if h.has_entry("on_update_dx") {
                    h.call_f32("on_update_dx", &args)
                } else {
                    Ok(ix)
                }
            });
            let dx = match dx_res {
                Some(r) => self.trap_script_result(r)?.unwrap_or(ix),
                None => ix,
            };
            let dy_res = self.auto_script.as_ref().map(|h| {
                if h.has_entry("on_update_dy") {
                    h.call_f32("on_update_dy", &args)
                } else {
                    Ok(iy)
                }
            });
            let dy = match dy_res {
                Some(r) => self.trap_script_result(r)?.unwrap_or(iy),
                None => iy,
            };
            (dx, dy)
        } else {
            (ix, iy)
        };

        self.step_player(ndx, ndy, dt)?;
        self.script_ticks += 1;

        let patrol_updates: Option<Vec<(usize, Option<f32>, Option<f32>)>> =
            if let Some(host) = &self.auto_script {
                let t_ms = (self.elapsed_sec * 1000.0).max(0.0) as i32;
                let has_px = host.has_entry("on_npc_patrol_x");
                let has_py = host.has_entry("on_npc_patrol_y");
                if has_px || has_py {
                    let mut out = Vec::with_capacity(self.npcs.len());
                    for idx in 0..self.npcs.len() {
                        let npc_args = [Value::I32(t_ms), Value::I32(idx as i32)];
                        let px = if has_px {
                            Some(host.call_f32("on_npc_patrol_x", &npc_args))
                        } else {
                            None
                        };
                        let py = if has_py {
                            Some(host.call_f32("on_npc_patrol_y", &npc_args))
                        } else {
                            None
                        };
                        out.push((idx, px.transpose().ok().flatten(), py.transpose().ok().flatten()));
                    }
                    Some(out)
                } else {
                    None
                }
            } else {
                None
            };
        if let Some(updates) = patrol_updates {
            for (idx, px, py) in updates {
                if let Some(npc) = self.npcs.get_mut(idx) {
                    if let Some(x) = px {
                        npc.pos[0] = x;
                    }
                    if let Some(y) = py {
                        npc.pos[1] = y;
                    }
                }
            }
        }

        let new_sensors: Vec<String> = self
            .triggered_sensors
            .difference(&self.script_fired_sensors)
            .cloned()
            .collect();
        for sname in new_sensors {
            self.script_fired_sensors.insert(sname.clone());
            let code_res = if let Some(host) = &self.auto_script {
                if host.has_entry("on_sensor_enter") {
                    let st0 = self.script_state.get("state0").copied().unwrap_or(0.0) as i32;
                    Some(host.call_i32(
                        "on_sensor_enter",
                        &[Value::I32(stable_hash_i32(&sname)), Value::I32(st0)],
                    ))
                } else {
                    None
                }
            } else {
                None
            };
            if let Some(res) = code_res {
                if let Some(code) = self.trap_script_result(res)? {
                    self.apply_script_command(code, None)?;
                }
            }
            self.dispatch_node_scripts("signal", &sname, 0)?;
        }

        let hud_res = if let Some(host) = &self.auto_script {
            if host.has_entry("on_hud_score") {
                let st0 = self.script_state.get("state0").copied().unwrap_or(0.0) as i32;
                let coins = self.script_state.get("coins").copied().unwrap_or(0.0) as i32;
                Some(host.call_i32("on_hud_score", &[Value::I32(st0), Value::I32(coins)]))
            } else {
                None
            }
        } else {
            None
        };
        if let Some(res) = hud_res {
            if let Some(hud_val) = self.trap_script_result(res)? {
                self.script_call_results
                    .insert("on_hud_score".into(), hud_val as f32);
            }
        }
        Ok(())
    }

    pub fn trigger_script_interact(&mut self, target_tile: Option<[i32; 2]>) -> Result<i32, String> {
        use ace_av_core::contract::Value;
        let ppos = self.physics.body_pos(self.player_body).unwrap_or([0.0, 0.0]);
        let [tx, ty] = target_tile.unwrap_or([ppos[0].floor() as i32, ppos[1].floor() as i32]);
        let tile_id = (0..self.map.layers().len())
            .rev()
            .find_map(|li| self.map.get_tile(li, tx, ty).map(|c| c.tile_id))
            .unwrap_or(0) as i32;
        let state0 = self.script_state.get("state0").copied().unwrap_or(0.0) as i32;
        let code = if let Some(host) = &self.auto_script {
            if host.has_entry("on_interact") {
                host.call_i32(
                    "on_interact",
                    &[
                        Value::F32(ppos[0]),
                        Value::F32(ppos[1]),
                        Value::I32(tx),
                        Value::I32(ty),
                        Value::I32(tile_id),
                        Value::I32(state0),
                    ],
                )?
            } else {
                0
            }
        } else {
            0
        };
        self.apply_script_command(code, Some([tx, ty]))?;
        Ok(code)
    }

    pub fn step_player(&mut self, input_dx: f32, input_dy: f32, dt: f32) -> Result<(), String> {
        self.end_trade_preview();
        let (input_dx, input_dy) = if self.trades.is_some() && self.fishing.phase != FishingPhase::Idle {
            (0., 0.)
        } else {
            (input_dx, input_dy)
        };
        let (eff_dt, hitstop_frozen) = self.combat_time.step(dt);
        let world_dt = if hitstop_frozen { 0.0 } else { eff_dt };
        self.elapsed_sec += dt;
        self.step_foliage(dt);
        self.buff_tracker.step(world_dt);
        self.script3_state.advance_coros(world_dt);
        self.livestock.step_wander(world_dt, self.elapsed_sec);
        self.player_elev.step(world_dt, 0.0);
        self.peak_player_z = self.peak_player_z.max(self.player_elev.z);

        for arc in &mut self.slash_arcs {
            arc.age += dt;
        }
        self.slash_arcs.retain(|a| a.age < a.max_age);
        for aft in &mut self.afterimages {
            aft.age += dt;
        }
        self.afterimages.retain(|a| a.age < a.max_age);
        for tele in &mut self.telegraphs {
            tele.age += world_dt;
        }
        self.telegraphs.retain(|t| t.age < t.duration && !t.executed);

        if let Some(chained) = self.combat_ctrl.step(world_dt) {
            self.spawn_move_slash_vfx(&chained);
        }
        if world_dt > 0.0 {
            self.evaluate_combat_hitboxes();
            self.step_action_timeline(world_dt);
            self.step_skill_combat(world_dt);
            self.step_combat_statuses(world_dt);
        } else {
            self.step_skill_visuals_only(dt);
        }

        self.clock_accum_sec += dt;
        if self.clock_accum_sec >= 0.8 {
            let mins = (self.clock_accum_sec / 0.8).floor() as u32;
            self.clock_accum_sec -= mins as f32 * 0.8;
            self.clock.advance_minutes(mins);
            self.day = self.clock.day;
            self.season = self.clock.season.label().to_string();
        }
        for ft in &mut self.floating_texts {
            ft.age += dt;
            ft.pos[1] -= 0.75 * dt;
        }
        self.floating_texts.retain(|ft| ft.age < ft.max_age);
        if self.fade_dir > 0.0 {
            self.fade_alpha = (self.fade_alpha + dt * 3.8).min(1.0);
            if self.fade_alpha >= 0.99 {
                if let Some((z, sp)) = self.pending_fade_warp.take() {
                    let _ = self.switch_zone(&z, sp);
                }
                self.fade_dir = -1.0;
            }
        } else if self.fade_dir < 0.0 {
            self.fade_alpha = (self.fade_alpha - dt * 3.8).max(0.0);
            if self.fade_alpha <= 0.01 {
                self.fade_alpha = 0.0;
                self.fade_dir = 0.0;
            }
        }

        let len2 = input_dx * input_dx + input_dy * input_dy;
        let (ndx, ndy) = if len2 > 1e-6 {
            let inv = 1.0 / len2.sqrt();
            (input_dx * inv, input_dy * inv)
        } else {
            (0.0, 0.0)
        };
        let speed_mult = self.buff_tracker.speed_multiplier();
        for mp in &mut self.moving_platforms {
            mp.step(dt);
        }
        let previous_foot = self.active_player_pos();
        self.trade_cooldown = (self.trade_cooldown - dt).max(0.);
        let (anim_dx, anim_dy, anim_moving) = if let Some(mut cb) = self.character_body.take() {
            self.physics.step(dt);
            cb.velocity[0] = input_dx * self.player_doc.speed * speed_mult;
            if cb.config.motion_mode == MotionMode2d::Floating {
                cb.velocity[1] = input_dy * self.player_doc.speed * speed_mult;
            }
            let _ = cb.move_and_slide(&mut self.physics, dt)?;
            let _ = self.physics.set_body_pos(self.player_body, cb.pos);
            let events = self.physics.step_area_overlaps();
            self.area_enter_events += events.into_iter().filter(|e| e.entered).count();
            let moving = cb.velocity[0].abs() > 1e-3 || cb.velocity[1].abs() > 1e-3;
            let res = (cb.velocity[0], cb.velocity[1], moving);
            self.character_body = Some(cb);
            res
        } else if let Some(mut pb) = self.platformer_body.take() {
            let jump_now = self.pending_platformer_jump;
            self.pending_platformer_jump = false;
            pb.step(
                dt,
                input_dx,
                jump_now,
                input_dy > 0.5,
                &self.solid_boxes,
                &self.one_way_platforms,
                &self.slopes,
                &self.moving_platforms,
            );
            let _ = self.physics.set_body_pos(self.player_body, pb.pos);
            let moving = pb.vel[0].abs() > 1e-3 || pb.vel[1].abs() > 1e-3;
            let res = (pb.vel[0], pb.vel[1], moving);
            self.platformer_body = Some(pb);
            res
        } else {
            let desired = [
                ndx * self.player_doc.speed * speed_mult * dt,
                ndy * self.player_doc.speed * speed_mult * dt,
            ];
            let mv = self
                .physics
                .move_character_2d(self.player_body, desired, self.player_elev.z, dt)?;
            for sid in mv.overlapping_sensors {
                if let Some(name) = self.sensor_names.get(&sid) {
                    self.triggered_sensors.insert(name.clone());
                }
            }
            (ndx, ndy, len2 > 1e-6)
        };
        for drop in &mut self.drops {
            drop.elev.step(dt, 0.0);
        }
        for rip in &mut self.water_ripples {
            rip[2] += dt;
        }
        self.water_ripples.retain(|rip| rip[2] <= 2.2);
        self.water_ripple_cooldown = (self.water_ripple_cooldown - dt).max(0.0);
        self.audio_engine.step_audio_dynamics(dt);
        if let Some(ppos) = self.active_player_pos() {
            if anim_moving && self.water_ripple_cooldown <= 0.0 {
                let in_water = self.postfx_cfg.water_regions.iter().any(|r| {
                    let x0 = r.min[0].min(r.max[0]);
                    let x1 = r.min[0].max(r.max[0]);
                    let y0 = r.min[1].min(r.max[1]);
                    let y1 = r.min[1].max(r.max[1]);
                    ppos[0] >= x0 && ppos[0] <= x1 && ppos[1] >= y0 && ppos[1] <= y1
                });
                if in_water {
                    if self.water_ripples.len() >= 16 {
                        self.water_ripples.remove(0);
                    }
                    self.water_ripples.push([ppos[0], ppos[1], 0.0, 0.55]);
                    self.water_ripple_cooldown = 0.35;
                }
            }
            if let Some(cs) = self.chunk_streamer.as_mut() {
                let _ = cs.update(ppos);
            }
            if self.camera_fx_enabled {
                self.camera2d.follow(ppos, dt);
                self.cam = self.camera2d.to_tilemap_camera(self.cam.clear_color);
            }
            if self.fade_dir == 0.0 && self.pending_fade_warp.is_none() {
                let warp_hit = self
                    .zone_docs
                    .get(&self.current_map)
                    .and_then(|z| check_warp(&z.warps, &self.current_map, ppos).cloned())
                    .or_else(|| check_warp(&self.warps, &self.current_map, ppos).cloned());
                if let Some(w) = warp_hit {
                    self.trigger_fade_warp(&w.to_map, Some(w.target_pos));
                }
            }
        }
        let travel = previous_foot.zip(self.active_player_pos())
            .map(|(a,b)| (a[0]-b[0]).hypot(a[1]-b[1])).unwrap_or(0.);
        // Keep the active tool facing its target throughout a swing.
        let working = self.trade_pose().is_some();
        if let Some(g) = &mut self.anim_graph {
            if let Some(dir) = FacingDir::from_delta(anim_dx, anim_dy, true) {
                if !working {
                    g.facing = dir;
                }
                self.facing_dir = dir;
            }
            if g.return_state.is_none() {
                if anim_moving && (!self.living_world || travel > 0.0001) {
                    g.set_state("walk", None);
                } else {
                    g.set_state("idle", None);
                }
            }
            // Keep grounded steps in phase with displacement, including speed buffs.
            let anim_dt = if self.living_world && g.state == "walk" {
                (travel / self.player_doc.speed.max(0.01)).min(dt * 2.5)
            } else { dt };
            let evs = g.step(anim_dt);
            self.anim_notifies.extend(evs);
        }
        if self.trade_impact.is_some()
            && !self.trade_pose().is_some_and(|(_, _, _, phase)| phase < 0.48)
        {
            self.trade_impact = None;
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

        if !self.node_kinematics.is_empty() {
            let names: Vec<String> = self.node_kinematics.keys().cloned().collect();
            let mut to_remove: Vec<(String, bool)> = Vec::new();
            let root_id = self
                .scene_tree
                .roots()
                .first()
                .copied()
                .unwrap_or(NodeId::INVALID);
            for name in names {
                let Some(mut kin) = self.node_kinematics.remove(&name) else {
                    continue;
                };
                let step_x = kin.vel[0] * dt;
                let step_y = kin.vel[1] * dt;
                let dist = step_x.hypot(step_y);
                let mut hit_wall = false;
                let mut expired = false;
                if let Some(nid) = script_cmd::find_scene_node_id(&self.scene_tree, &name) {
                    if let Some(cur_pos) = self.scene_tree.get(nid).map(|n| n.local.position) {
                        if dist > 1e-5
                            && self
                                .physics
                                .raycast(
                                    cur_pos,
                                    [step_x / dist, step_y / dist],
                                    dist,
                                    0.0,
                                    Some(self.player_body),
                                )
                                .is_some()
                        {
                            hit_wall = true;
                        }
                        let next_pos = [cur_pos[0] + step_x, cur_pos[1] + step_y];
                        if !hit_wall {
                            for b in &self.solid_boxes {
                                if next_pos[0] >= b[0] - 0.05
                                    && next_pos[0] <= b[2] + 0.05
                                    && next_pos[1] >= b[1] - 0.05
                                    && next_pos[1] <= b[3] + 0.05
                                {
                                    hit_wall = true;
                                    break;
                                }
                            }
                        }
                        if !hit_wall {
                            if let Some(n) = self.scene_tree.get_mut(nid) {
                                n.local.position = next_pos;
                                self.scene_tree.mark_dirty_recursive(nid);
                            }
                            self.scene_tree.propagate_transforms();
                        }
                    }
                    if let Some(ttl) = &mut kin.ttl {
                        *ttl -= dt;
                        if *ttl <= 0.0 {
                            expired = true;
                        }
                    }
                    if hit_wall || expired {
                        self.scene_tree.queue_free(nid);
                        let _ = self.scene_tree.flush_freed(&mut self.signal_bus);
                        to_remove.push((name, hit_wall));
                    } else {
                        self.node_kinematics.insert(name, kin);
                    }
                }
            }
            for (name, hit_wall) in to_remove {
                if hit_wall {
                    self.node_kinematics_hits += 1;
                    self.signal_bus.emit(
                        root_id,
                        &format!("proj_hit:{name}"),
                        SignalPayload::Str(name),
                    );
                }
            }
        }

        if !self.script_timers.is_empty() {
            let mut expired_timers = Vec::new();
            for (tid, rem) in &mut self.script_timers {
                *rem -= dt;
                if *rem <= 0.0 {
                    expired_timers.push(tid.clone());
                }
            }
            for tid in expired_timers {
                self.script_timers.remove(&tid);
                self.timers_fired += 1;
                if self.has_node_hook("timer") {
                    self.dispatch_node_scripts("timer", &tid, 0)?;
                } else {
                    self.dispatch_node_scripts("signal", &format!("timer:{tid}"), 0)?;
                }
            }
        }

        if !self.script_areas.is_empty() {
            if let Some(ppos) = self.active_player_pos() {
                let mut entered = Vec::new();
                let mut exited = Vec::new();
                for (aid, area) in &mut self.script_areas {
                    let inside = (ppos[0] - area.center[0]).abs() <= area.half_size[0]
                        && (ppos[1] - area.center[1]).abs() <= area.half_size[1];
                    if inside && !area.inside {
                        area.inside = true;
                        entered.push(aid.clone());
                    } else if !inside && area.inside {
                        area.inside = false;
                        exited.push(aid.clone());
                    }
                }
                for aid in entered {
                    self.area_enter_events += 1;
                    if self.has_node_hook("area_enter") {
                        self.dispatch_node_scripts("area_enter", &aid, 0)?;
                    } else {
                        self.dispatch_node_scripts("signal", &format!("area_enter:{aid}"), 0)?;
                    }
                }
                for aid in exited {
                    if self.has_node_hook("area_exit") {
                        self.dispatch_node_scripts("area_exit", &aid, 0)?;
                    } else {
                        self.dispatch_node_scripts("signal", &format!("area_exit:{aid}"), 0)?;
                    }
                }
            }
        }

        if self.has_node_hook("signal") {
            let dispatched = self.signal_bus.drain_dispatched();
            for sig in dispatched {
                self.signals_bridged_to_scripts += 1;
                let arg = format!("{}|seq={}", sig.signal, sig.seq);
                self.dispatch_node_scripts("signal", &arg, 0)?;
            }
        }

        self.step_villagers(dt);
        if self.fishing.phase != FishingPhase::Idle {
            self.step_fishing(dt, self.fishing_hold_reel);
        }
        if let Some(ppos) = self.active_player_pos() {
            let mut strikes_to_resolve = Vec::new();
            for enemy in &mut self.enemies {
                if enemy.hit_flash > 0.0 {
                    enemy.hit_flash = (enemy.hit_flash - dt).max(0.0);
                }
                if !enemy.alive || enemy.doc.zone != self.current_map || enemy.doc.floor != self.mine_floor {
                    continue;
                }
                if let Some(prof) = &enemy.doc.combat_profile {
                    if world_dt > 0.0 {
                        let (tele_opt, strike_now) = step_enemy_combat_ai(
                            &enemy.doc.id,
                            &mut enemy.pos,
                            ppos,
                            enemy.doc.speed,
                            enemy.doc.aggro_radius,
                            prof,
                            &mut enemy.ai_state,
                            &mut enemy.ai_timer,
                            world_dt,
                        );
                        if let Some(tele) = tele_opt {
                            self.telegraphs.push(tele);
                            self.telegraphs_shown += 1;
                        }
                        if strike_now {
                            strikes_to_resolve.push(enemy.doc.id.clone());
                        }
                    }
                } else {
                    let dx = ppos[0] - enemy.pos[0];
                    let dy = ppos[1] - enemy.pos[1];
                    let d = dx.hypot(dy);
                    if d > 0.75 && d <= enemy.doc.aggro_radius {
                        let step_d = (enemy.doc.speed * world_dt).min(d - 0.6);
                        enemy.pos[0] += dx / d * step_d;
                        enemy.pos[1] += dy / d * step_d;
                    }
                }
            }
            for eid in strikes_to_resolve {
                self.resolve_enemy_strike(&eid);
            }
            let mut collected_idx = Vec::new();
            for (idx, ld) in self.loot_drops.iter_mut().enumerate() {
                let dx = ppos[0] - ld.pos[0];
                let dy = ppos[1] - ld.pos[1];
                let d = dx.hypot(dy);
                if d <= 0.85 {
                    collected_idx.push(idx);
                } else if d <= 3.2 {
                    let pull = (5.5 * dt).min(d);
                    ld.pos[0] += dx / d * pull;
                    ld.pos[1] += dy / d * pull;
                }
            }
            for idx in collected_idx.into_iter().rev() {
                let ld = self.loot_drops.remove(idx);
                if !ld.item_id.is_empty() {
                    let _ = self.backpack.add_item(
                        &ld.item_id,
                        1,
                        ItemQuality::Gold,
                        &self.item_registry,
                    );
                }
                if ld.gold > 0 {
                    self.gold = self.gold.saturating_add(ld.gold);
                }
                self.loot_collected_count += 1;
                let name = self.display_item_name(&ld.item_id);
                self.spawn_floating_text(format!("+1 {name}"), [0.55, 0.92, 1.0, 1.0]);
                self.sync_inventory_slots();
            }
        }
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

    pub(super) fn is_prop_occluding_player(&self, prop: &PropDoc, ppos: [f32; 2]) -> bool {
        if !prop.occlusion_fade {
            return false;
        }
        let hw = prop.size[0] * 0.5;
        let top_y = prop.foot_y - prop.size[1];
        ppos[0] >= prop.world_pos[0] - hw
            && ppos[0] <= prop.world_pos[0] + hw
            && ppos[1] >= top_y
            && ppos[1] <= prop.foot_y
    }

    fn player_sprite(&self, ppos: [f32; 2]) -> TileMapV2Entity {
        let elevation = self.player_elev.z * self.map.projection().elev_scale;
        if let Some(sprite) = self.action_sprite(ppos, elevation) {
            return sprite;
        }
        let (rect, flip_x) = self.anim_graph.as_ref().and_then(|g| g.sample())
            .map(|s| (s.rect, s.flip_x))
            .unwrap_or((self.player_doc.rect, false));
        let mut size = self.player_doc.size;
        let mut lift = 0.;
        if self.living_world {
            if let Some(graph) = &self.anim_graph {
                if graph.state == "walk" {
                    lift = 0.053 * (graph.elapsed * 6.0 * std::f32::consts::PI).sin().abs();
                } else if graph.state == "idle" {
                    size[1] *= 1. + 0.009 * (self.elapsed_sec * 2.85).sin();
                }
            }
        }
        TileMapV2Entity {
            atlas: self.player_doc.atlas.clone(),
            rect,
            world_pos: [ppos[0], ppos[1] - size[1] * if self.living_world {0.48} else {0.45} - elevation - lift],
            size,
            foot_y: ppos[1],
            flip_x,
            color: [1.0; 4],
        }
    }

    fn build_entities(&self, player: Option<TileMapV2Entity>) -> Vec<TileMapV2Entity> {
        let mut ents = Vec::new();
        let elev_scale = self.map.projection().elev_scale;
        let ppos_opt = self.active_player_pos();
        for prop in &self.props {
            if !Self::has_fx_prop(prop) && !Self::has_lit_prop(prop) && !Self::has_custom_mat_prop(prop) {
                let alpha = if ppos_opt.is_some_and(|p| self.is_prop_occluding_player(prop, p)) {
                    0.38
                } else {
                    1.0
                };
                let mut sprite = self.prop_sprite(prop);
                sprite.color[3] *= alpha;
                ents.push(sprite);
            }
        }
        if let Some(ppos) = ppos_opt {
            if let (Some(sa), Some(sr)) = (
                self.player_doc.shadow_atlas.as_ref().filter(|_| !self.player_shadow_managed()),
                self.player_doc.shadow_rect,
            ) {
                let (s_scale, s_alpha) = project_shadow_scale(self.player_elev.z, 0.0);
                ents.push(TileMapV2Entity {
                    atlas: sa.clone(),
                    rect: sr,
                    world_pos: [ppos[0], ppos[1] + self.player_doc.size[1] * 0.025],
                    size: [
                        self.player_doc.size[0] * 0.75 * s_scale,
                        self.player_doc.size[1] * 0.35 * s_scale,
                    ],
                    foot_y: ppos[1] - 0.05,
                    flip_x: false,
                    color: [1.0, 1.0, 1.0, 0.72 * s_alpha],
                });
            }
            if self.player_hit_flash.is_none() {
                ents.extend(player);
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
                if let Some(sprite) = self.actor_sprite(&npc.id, npc.pos, npc.size) {
                    ents.push(sprite);
                    continue;
                }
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

    pub fn set_bgm_primary(&mut self, primary: &str, fade_sec: f32) {
        let keys: Vec<String> = self
            .audio_engine
            .layered_bgm
            .weights()
            .into_keys()
            .collect();
        if keys.is_empty() {
            return;
        }
        let mut targets = BTreeMap::new();
        for k in keys {
            targets.insert(k.clone(), if k == primary { 1.0 } else { 0.0 });
        }
        self.audio_engine
            .layered_bgm
            .transition_map(&targets, fade_sec);
        if fade_sec <= 0.01 {
            let _ = self.audio_engine.step_layered_bgm(0.05);
        }
    }

    pub fn set_dusk(&mut self, enabled: bool) {
        self.is_dusk = enabled;
        if enabled {
            self.modulate.enabled = true;
            self.modulate.ambient = [0.58, 0.45, 0.56];
        } else {
            self.modulate.ambient = self.zone_default_ambient;
        }
    }

    fn resolve_zone_water_regions(
        zone_docs: &BTreeMap<String, Zone2dDoc>,
        zone_id: &str,
        default_water_regions: &[WaterReflectionRegion],
    ) -> Vec<WaterReflectionRegion> {
        let any_zone_scoped = zone_docs.values().any(|z| z.water_regions.is_some());
        match zone_docs
            .get(zone_id)
            .and_then(|z| z.water_regions.as_ref())
        {
            Some(list) => list.clone(),
            None if any_zone_scoped => Vec::new(),
            None => default_water_regions.to_vec(),
        }
    }

    pub fn switch_zone(
        &mut self,
        zone_id: &str,
        spawn_override: Option<[f32; 2]>,
    ) -> Result<(), String> {
        let target_spawn = spawn_override
            .or_else(|| self.zone_docs.get(zone_id).and_then(|z| z.spawn))
            .unwrap_or(self.player_doc.spawn);

        if !target_spawn.into_iter().all(f32::is_finite) {
            return Err(format!("game2d.switch_zone: non-finite spawn for {zone_id:?}"));
        }
        if zone_id != self.current_map {
            // Prepare against borrowed destination data. No map, props, visit
            // history, trade state or camera may change on a collider error.
            let map = self.zone_maps.get(zone_id).ok_or_else(|| {
                if let Some(zone) = self.zone_docs.get(zone_id).filter(|z| z.optional) {
                    format!("game2d.switch_zone: unavailable map {:?} for {zone_id:?}", zone.tilemap)
                } else {
                    format!("game2d.switch_zone: unknown zone {zone_id:?}")
                }
            })?;
            let props = self.zone_props.get(zone_id)
                .or_else(|| self.zone_docs.get(zone_id).map(|z| &z.props))
                .map(Vec::as_slice)
                .unwrap_or_default();
            let mut physics = PhysicsWorld2d::new([0.0, 0.0]);
            let player_body = physics.add_body(BodySpec2d {
                kind: BodyKind2d::Kinematic,
                pos: target_spawn,
                shape: ColliderShape2d::Circle {
                    radius: self.player_doc.radius,
                },
                is_sensor: false,
                base_elevation: 0.0,
                height: 1.0,
                tag: "player".into(),
            })?;
            let (raw_solid, merged, footprints) = add_map_and_prop_colliders(
                &mut physics,
                map,
                props,
                &self.atlas_images,
            )?;

            let mut next_map = self
                .zone_maps
                .remove(zone_id)
                .ok_or_else(|| format!("game2d.switch_zone: missing map for {zone_id:?}"))?;
            std::mem::swap(&mut self.map, &mut next_map);
            self.zone_maps.insert(self.current_map.clone(), next_map);

            let prev_props = std::mem::take(&mut self.props);
            self.zone_props.insert(self.current_map.clone(), prev_props);
            self.props = self
                .zone_props
                .remove(zone_id)
                .or_else(|| self.zone_docs.get(zone_id).map(|z| z.props.clone()))
                .unwrap_or_default();

            self.current_map = zone_id.to_string();
            self.visited_zones.insert(zone_id.to_string());
            self.environment = self.zone_docs.get(zone_id).and_then(|z| z.environment.clone())
                .unwrap_or_else(|| self.default_environment.clone());
            self.rebuild_meadow();

            if let Some(zdoc) = self.zone_docs.get(zone_id).cloned() {
                self.lights = zdoc.lights;
                self.occluders.clear();
                for prop in &self.props {
                    if let Some([min_x, min_y, max_x, max_y]) = prop.occluder_box {
                        self.occluders.push(LightOccluder2D::rect(
                            &prop.id,
                            [min_x.min(max_x), min_y.min(max_y)],
                            [min_x.max(max_x), min_y.max(max_y)],
                        ));
                    }
                }
                self.baked_occluder_polys = self.map.bake_occluder_polygons();
                for (idx, poly) in self.baked_occluder_polys.iter().enumerate() {
                    self.occluders
                        .push(LightOccluder2D::polygon(format!("tile_occ_{idx}"), poly.clone()));
                }
                if let Some(amb) = zdoc.ambient {
                    self.zone_default_ambient = amb;
                } else {
                    self.zone_default_ambient = [1.0, 1.0, 1.0];
                }
                self.modulate.ambient = if self.is_dusk {
                    [0.58, 0.45, 0.56]
                } else {
                    self.zone_default_ambient
                };
                if let Some(cc) = zdoc.clear_color {
                    self.cam.clear_color = wgpu::Color {
                        r: cc[0],
                        g: cc[1],
                        b: cc[2],
                        a: cc[3],
                    };
                }
                if let Some(bounds) = zdoc.camera_bounds {
                    self.camera2d.bounds = Some(bounds);
                }
                if let Some(zoom) = zdoc.camera_zoom {
                    self.camera2d.zoom = zoom;
                }
                if let Some(layer) = zdoc.bgm_layer.as_deref() {
                    self.set_bgm_primary(layer, 0.8);
                }
            }
            self.postfx_cfg.water_regions = Self::resolve_zone_water_regions(
                &self.zone_docs,
                zone_id,
                &self.default_water_regions,
            );
            self.water_ripples.clear();
            // Floating labels are anchored in the previous map's world coordinates.
            self.floating_texts.clear();
            self.water_ripple_cooldown = 0.0;

            self.physics = physics;
            self.player_body = player_body;
            self.raw_solid_tiles = raw_solid;
            self.merged_collider_count = merged;
            self.autobump_footprints = footprints;
            // Seasonal maps share preloaded GPU atlases. Only chunks change at a doorway.
            if self.living_world {
                if let Some(renderer) = &mut self.renderer { renderer.clear_cache(); }
            } else {
                self.renderer = None;
            }
        } else {
            self.physics.set_body_pos(self.player_body, target_spawn)?;
        }
        if self.trades.is_some() && self.fishing.phase != FishingPhase::Idle {
            self.fishing.cancel();
            self.fishing_hold_reel = false;
        }
        if self.trades.is_some() {
            self.floating_texts.clear();
            self.player_hit_flash = None;
        }

        if self.camera_fx_enabled {
            self.camera2d.snap_to(target_spawn);
            self.cam = self.camera2d.to_tilemap_camera(self.cam.clear_color);
        } else {
            self.cam.left = target_spawn[0] - self.cam.width * 0.5;
            self.cam.top = target_spawn[1] - self.cam.height * 0.5;
        }
        self.reset_browse_camera(target_spawn);
        Ok(())
    }

    fn logical_ui_viewport_and_point(&self, px: [f32; 2]) -> ([f32; 2], [f32; 2]) {
        let vw = self.viewport[0].max(1) as f32;
        let vh = self.viewport[1].max(1) as f32;
        let stretch = compute_stretch_viewport(
            self.base_viewport,
            self.viewport,
            self.stretch_mode,
            self.stretch_aspect,
        );
        let use_logical =
            self.stretch_mode != StretchMode2d::Disabled && self.stretch_aspect != StretchAspect2d::Expand;
        if use_logical {
            let lx = (px[0] - stretch.render_rect_px[0]) / stretch.scale[0].max(1e-4);
            let ly = (px[1] - stretch.render_rect_px[1]) / stretch.scale[1].max(1e-4);
            (stretch.logical_size, [lx, ly])
        } else {
            ([vw, vh], px)
        }
    }

    pub fn ui_focus_move(&mut self, dir: [i32; 2]) {
        let (vp, _) = self.logical_ui_viewport_and_point([0.0, 0.0]);
        if let Some(tree) = self.ui_tree.as_mut() {
            let layout = tree.compute_layout(vp);
            tree.move_focus(&layout, dir);
        }
    }

    pub fn ui_confirm(&mut self) -> Result<Option<String>, String> {
        let (vp, _) = self.logical_ui_viewport_and_point([0.0, 0.0]);
        let triggered = if let Some(tree) = self.ui_tree.as_mut() {
            let layout = tree.compute_layout(vp);
            tree.confirm_focused(&layout)
        } else {
            None
        };
        if let Some(act) = &triggered {
            self.dispatch_ui_action(act)?;
        }
        Ok(triggered)
    }

    fn clicked_tile(&self, [x, y]: [f32; 2]) -> Option<[i32; 2]> {
        let [w, h] = self.viewport.map(|n| n as f32);
        let [left, top, width, height] = compute_stretch_viewport(
            self.base_viewport, self.viewport, self.stretch_mode, self.stretch_aspect,
        ).render_rect_px;
        // The world fills the physical target. The UI then paints letterbox
        // bars over it, so clip to the visible area without rescaling the map.
        if !(left.max(0.0)..(left + width).min(w)).contains(&x)
            || !(top.max(0.0)..(top + height).min(h)).contains(&y)
        {
            return None;
        }
        let wx = self.cam.left + x / w * self.cam.width;
        let wy = self.cam.top + y / h * self.cam.height;
        let [tx, ty] = self.map.world_to_cell(wx, wy, 0.0);
        // Sparse maps have no rectangular bounds. Only pick populated cells.
        self.map.layers().iter().enumerate()
            .any(|(i, layer)| layer.visible && self.map.get_tile(i, tx, ty).is_some())
            .then_some([tx, ty])
    }

    pub fn ui_click(&mut self, px: [f32; 2]) -> Result<Option<String>, String> {
        let blocked = self.has_browse_camera() && self.world_ui_hit(px, None);
        let triggered = self.ui_click_controls(px)?;
        if triggered.is_none() && !blocked && self.has_node_hook("tile_click")
            && !self.ui_tree.as_ref().is_some_and(|tree| tree.active_modal().is_some())
        {
            if let Some([tx, ty]) = self.clicked_tile(px) {
                self.dispatch_node_scripts("tile_click", &format!("{tx},{ty}"), 0)?;
            }
        }
        Ok(triggered)
    }

    /// Retry an item-slot click on release without sending a second map click.
    pub fn ui_click_controls(&mut self, px: [f32; 2]) -> Result<Option<String>, String> {
        let (vp, pt) = self.logical_ui_viewport_and_point(px);
        let triggered = if let Some(tree) = self.ui_tree.as_mut() {
            let layout = tree.compute_layout(vp);
            tree.click_at(&layout, pt)
        } else {
            None
        };
        if let Some(act) = &triggered {
            self.dispatch_ui_action(act)?;
        }
        Ok(triggered)
    }

    pub fn ui_scroll(&mut self, px: [f32; 2], delta_y: f32) -> bool {
        let (vp, pt) = self.logical_ui_viewport_and_point(px);
        let Some(tree) = self.ui_tree.as_mut() else {
            return false;
        };
        let layout = tree.compute_layout(vp);
        tree.scroll_wheel(&layout, pt, delta_y)
    }

    pub fn ui_hover(&mut self, px: [f32; 2]) {
        let (vp, pt) = self.logical_ui_viewport_and_point(px);
        if let Some(tree) = self.ui_tree.as_mut() {
            let layout = tree.compute_layout(vp);
            tree.update_hover(&layout, pt);
        }
    }

    pub fn has_focused_line_edit(&self) -> bool {
        self.ui_tree
            .as_ref()
            .is_some_and(UiTree2d::has_focused_line_edit)
    }

    pub fn ui_type_char(&mut self, ch: char) -> Result<bool, String> {
        let out = self
            .ui_tree
            .as_mut()
            .and_then(|tree| tree.input_char(ch));
        if let Some((act, _)) = out {
            if !act.is_empty() {
                self.dispatch_ui_action(&act)?;
            }
            return Ok(true);
        }
        Ok(false)
    }

    pub fn ui_backspace(&mut self) -> Result<bool, String> {
        let out = self
            .ui_tree
            .as_mut()
            .and_then(|tree| tree.input_backspace());
        if let Some((act, _)) = out {
            if !act.is_empty() {
                self.dispatch_ui_action(&act)?;
            }
            return Ok(true);
        }
        Ok(false)
    }

    pub fn ui_pointer_down(&mut self, px: [f32; 2]) -> bool {
        let (vp, pt) = self.logical_ui_viewport_and_point(px);
        let Some(tree) = self.ui_tree.as_mut() else {
            return false;
        };
        let layout = tree.compute_layout(vp);
        tree.pointer_down(&layout, pt).is_some()
    }

    pub fn ui_pointer_move(&mut self, px: [f32; 2]) {
        let (vp, pt) = self.logical_ui_viewport_and_point(px);
        if let Some(tree) = self.ui_tree.as_mut() {
            let layout = tree.compute_layout(vp);
            tree.pointer_move(&layout, pt);
        }
    }

    pub fn ui_pointer_up(&mut self, px: [f32; 2]) -> Result<bool, String> {
        let (vp, pt) = self.logical_ui_viewport_and_point(px);
        let swap = if let Some(tree) = self.ui_tree.as_mut() {
            let layout = tree.compute_layout(vp);
            tree.pointer_up(&layout, pt)
        } else {
            None
        };
        if let Some((src_id, dst_id)) = swap {
            if let (Some(a), Some(b)) = (parse_slot_index(&src_id), parse_slot_index(&dst_id)) {
                if a < self.backpack.slots.len() && b < self.backpack.slots.len() {
                    self.backpack.slots.swap(a, b);
                    self.sync_inventory_slots();
                }
            }
            self.ui_drag_swaps += 1;
            self.dispatch_ui_action(&format!("ui_drag_swap:{src_id}:{dst_id}"))?;
            return Ok(true);
        }
        Ok(false)
    }

    pub fn ui_drag_drop(&mut self, from_px: [f32; 2], to_px: [f32; 2]) -> Result<bool, String> {
        if !self.ui_pointer_down(from_px) {
            return Ok(false);
        }
        self.ui_pointer_move(to_px);
        self.ui_pointer_up(to_px)
    }

    pub fn dispatch_ui_action(&mut self, action: &str) -> Result<(), String> {
        if self.fixed.is_some() {
            return self.fixed_ui_action(action);
        }
        self.end_trade_preview();
        self.ui_actions_triggered.push(action.to_string());
        if self.trades.is_some() && self.trade_action(action)? {
            self.refresh_trades();
            return Ok(());
        }
        self.dispatch_node_scripts("ui_action", action, 0)?;
        if self.trades.is_some() {
            if action == "key_j" || action == "trade_lessons" || action == "toggle_locale" {
                self.trade_feedback.clear();
            }
            self.refresh_trades();
        }
        Ok(())
    }

    pub fn trigger_node_interact(&mut self, arg: &str) -> Result<(), String> {
        self.end_trade_preview();
        if self.trades.is_some() && self.trade_interact()? {
            self.refresh_trades();
            return Ok(());
        }
        self.dispatch_node_scripts("interact", arg, 0)
    }

    pub fn enable_hardware_audio(&mut self) {
        let mut engine = AudioEngine::new_default();
        for (skey, srel) in &self.sound_assets {
            if is_safe_relative(srel) {
                if let Ok(raw) = self.asset_source.read_bytes(srel) {
                    let _ = engine.load_bytes(skey, raw);
                }
            }
        }
        self.start_hardware_audio(engine);
    }

    /// Activate the worker's decoded sounds only after the first frame has been presented.
    pub fn enable_prepared_audio(&mut self) {
        let mut engine = AudioEngine::new_default();
        engine.take_sound_bank_from(&mut self.audio_engine);
        self.start_hardware_audio(engine);
    }

    fn start_hardware_audio(&mut self, mut engine: AudioEngine) {
        let weights = self.audio_engine.layered_bgm.weights();
        for (k, w) in weights {
            let snd = self
                .sound_assets
                .keys()
                .find(|sk| sk.contains("bgm"))
                .cloned()
                .unwrap_or_else(|| "bgm_village".into());
            engine.layered_bgm.add_layer(&k, &snd, w);
        }
        if let Some(bgm_key) = self
            .sound_assets
            .keys()
            .find(|k| k.contains("bgm"))
            .cloned()
        {
            let _ = engine.play_bgm(&bgm_key, 0.34);
        }
        self.audio_engine = engine;
    }

    pub fn facing_tile(&self) -> [i32; 2] {
        let ppos = self.physics.body_pos(self.player_body).unwrap_or([0.0, 0.0]);
        let (ox, oy) = match self.facing_dir {
            FacingDir::North | FacingDir::NorthWest | FacingDir::NorthEast => (0.0, -0.85),
            FacingDir::South | FacingDir::SouthWest | FacingDir::SouthEast => (0.0, 0.85),
            FacingDir::West => (-0.85, 0.0),
            FacingDir::East => (0.85, 0.0),
        };
        [(ppos[0] + ox).floor() as i32, (ppos[1] + oy).floor() as i32]
    }

    pub fn trigger_fade_warp(&mut self, zone: &str, spawn: Option<[f32; 2]>) {
        if zone == self.current_map && spawn.is_none() {
            return;
        }
        self.pending_fade_warp = Some((zone.to_string(), spawn));
        self.fade_dir = 1.0;
        if self.fade_alpha <= 0.01 {
            self.fade_alpha = 0.05;
        }
    }

    pub fn select_hotbar(&mut self, slot: usize) {
        self.hotbar_slot = slot.min(8);
        self.sync_inventory_slots();
    }

    fn display_item_name<'a>(&'a self, id: &'a str) -> &'a str {
        self.item_registry
            .get(id)
            .map(|def| display_strings::item_name(&self.i18n, def))
            .unwrap_or(id)
    }

    pub fn spawn_floating_text(&mut self, text: impl Into<String>, color: [f32; 4]) {
        let text = text.into();
        let ppos = self.physics.body_pos(self.player_body).unwrap_or([0.0, 0.0]);
        let y_stagger = 0.42 * (self.floating_texts.len().min(3) as f32);
        let offset = if self.living_world { self.player_doc.size[1] + 0.37 } else { 1.15 };
        self.floating_texts.push(FloatingText2d {
            pos: [ppos[0], ppos[1] - offset - y_stagger],
            text: display_strings::source(&self.i18n, &text).into_owned(),
            color,
            age: 0.0,
            max_age: 1.35,
        });
        self.floating_texts_spawned += 1;
    }

    pub fn set_weather(&mut self, weather: Weather) {
        self.clock.weather = weather;
        if weather == Weather::Rain && self.current_map == "farm" {
            self.water_all_farm_plots();
        }
    }

    pub fn water_all_farm_plots(&mut self) {
        let wet_tile = self.map.tileset().tile_by_name("soil_wet_0").map(|d| d.id);
        for plot in &mut self.farm_plots {
            plot.watered = true;
            if plot.zone == self.current_map {
                if let Some(tid) = wet_tile {
                    let layer = usize::from(self.map.layers().len() > 1);
                    let _ = self.map.set_tile(layer, plot.tx, plot.ty, TileCellV2::new(tid));
                }
            }
        }
    }

    pub fn shipping_bin_value(&self) -> u64 {
        let mut total = 0u64;
        for st in self.shipping_bin.slots.iter().flatten() {
            let price = self
                .item_registry
                .get(&st.item_id)
                .map(|d| d.sell_price as u64)
                .unwrap_or(20);
            total += price * st.count as u64;
        }
        total
    }

    pub fn expand_ui_template(&self, raw: &str) -> String {
        let localized = display_strings::compact(&self.i18n);
        let mut text = if localized {
            display_strings::source(&self.i18n, raw).into_owned()
        } else {
            raw.to_string()
        };
        if localized {
            display_strings::translate(&self.i18n, &mut text);
        }
        if !text.contains('{') {
            return text;
        }
        let weather_str = match self.clock.weather {
            Weather::Sunny => "Sunny",
            Weather::Rain => "Rain",
            Weather::Breeze => "Breeze",
            Weather::Snow => "Snow",
        };
        let zone_display = self
            .zone_docs
            .get(&self.current_map)
            .and_then(|z| z.display_name.as_deref())
            .unwrap_or(&self.current_map);
        let buff_spd = format!("{:.0}%", (self.buff_tracker.speed_multiplier() - 1.0) * 100.0);
        let zone_display = display_strings::value(&self.i18n, &format!("zone.{}", self.current_map), zone_display);
        let season = display_strings::value(&self.i18n, &format!("season.{}", self.season), &self.season);
        let weather = display_strings::value(&self.i18n, &format!("weather.{weather_str}"), weather_str);
        let minutes = self.clock.minutes_of_day;
        let mut s = text
            .replace("{gold}", &self.gold.to_string())
            .replace("{day}", &self.day.to_string())
            .replace("{season}", season)
            .replace("{weather}", weather)
            .replace("{clock_hm}", &format!("{:02}:{:02}", (minutes / 60) % 24, minutes % 60))
            .replace("{clock}", &self.clock.formatted_time())
            .replace("{stamina}", &format!("{}", self.stamina.round() as i32))
            .replace("{max_stamina}", &format!("{}", self.max_stamina.round() as i32))
            .replace("{hp}", &self.player_hp.to_string())
            .replace("{max_hp}", &self.player_max_hp().to_string())
            .replace("{items_consumed}", &self.items_consumed.to_string())
            .replace(
                "{selected_item}",
                self.backpack
                    .slots
                    .get(self.selected_bag_slot)
                    .and_then(|s| s.as_ref())
                    .and_then(|st| self.item_registry.get(&st.item_id).map(|d| display_strings::item_name(&self.i18n, d)))
                    .unwrap_or(""),
            )
            .replace("{zone}", &self.current_map)
            .replace("{zone_name}", zone_display)
            .replace("{hotbar}", &(self.hotbar_slot + 1).to_string())
            .replace("{ship_value}", &self.shipping_bin_value().to_string())
            .replace("{buff_spd}", &buff_spd)
            .replace("{fair_score}", &self.last_fair_score.to_string())
            .replace("{fair_rank}", &self.last_fair_rank)
            .replace("{mine_floor}", &self.mine_floor.to_string())
            .replace("{fish_caught}", &self.fish_caught_count.to_string())
            .replace("{enemies_defeated}", &self.enemies_defeated.to_string())
            .replace("{quests_done}", &self.quest_log.completed_count().to_string());
        if let Some(ds) = &self.active_dialogue {
            if let Some(dn) = ds.node() {
                s = s
                    .replace("{dialogue_speaker}", &display_strings::source(&self.i18n, &dn.speaker))
                    .replace("{dialogue_text}", &display_strings::source(&self.i18n, &dn.text));
            }
        }
        while let Some(start) = s.find("{npc_hearts:") {
            let rest = &s[start + 12..];
            let Some(end_rel) = rest.find('}') else {
                break;
            };
            let nid = &rest[..end_rel];
            let h = self.friendship_book.hearts_of(nid);
            let pat = format!("{{npc_hearts:{nid}}}");
            s = s.replace(&pat, &h.to_string());
        }
        while let Some(start) = s.find("{inv:") {
            let rest = &s[start + 5..];
            let Some(end_rel) = rest.find('}') else {
                break;
            };
            let item_id = &rest[..end_rel];
            let qty = self.backpack.count_of(item_id);
            let pat = format!("{{inv:{item_id}}}");
            s = s.replace(&pat, &qty.to_string());
        }
        // KV strings are data: never interpret their contents as fixed bindings.
        self.expand_fixed_labels(&mut s);
        let mut cursor = 0usize;
        while let Some(rel) = s[cursor..].find("{kv.") {
            let start = cursor + rel;
            let rest = &s[start + 4..];
            let Some(end_rel) = rest.find('}') else {
                break;
            };
            let key = rest[..end_rel].to_string();
            let val = self.script_kv.get(&key).cloned().unwrap_or_default();
            let end = start + 4 + end_rel + 1;
            s.replace_range(start..end, &val);
            cursor = start + val.len();
        }
        if !localized {
            display_strings::translate(&self.i18n, &mut s);
        }
        s
    }

    pub fn player_max_hp(&self) -> i32 {
        self.effective_player_stats().max_hp.max(1)
    }

    pub fn sync_vitals_ui(&mut self) {
        let sta = self.stamina;
        let max_sta = self.max_stamina.max(1.0);
        let hp = self.player_hp.max(0) as f32;
        let max_hp = self.player_max_hp() as f32;
        if let Some(tree) = self.ui_tree.as_mut() {
            let _ = tree.set_progress_with_max("stamina_bar", sta, max_sta);
            let _ = tree.set_progress_with_max("hp_bar", hp, max_hp);
            let (sta_label, hp_label) = if display_strings::compact(&self.i18n) { ("","") } else { ("体 ","命 ") };
            let _ = tree.set_text("stamina_lbl", format!("{sta_label}{}", sta.round() as i32));
            let _ = tree.set_text("hp_lbl", format!("{hp_label}{}", hp.round() as i32));
        }
    }

    pub fn trigger_pass_out(&mut self, reason: &str) {
        self.pass_outs += 1;
        let fee = self.gold.min(50);
        self.gold = self.gold.saturating_sub(fee);
        if self.zone_docs.contains_key("cottage") && self.current_map != "cottage" {
            let _ = self.switch_zone("cottage", None);
        }
        self.stamina = (self.max_stamina * 0.5).max(20.0).min(self.max_stamina);
        let max_hp = self.player_max_hp();
        self.player_hp = (max_hp / 2).max(20).min(max_hp);
        let msg = if fee > 0 {
            format!("昏迷送回小屋 ({reason}) -{fee}g")
        } else {
            format!("昏迷送回小屋 ({reason})")
        };
        self.node_script_banner = msg.clone();
        self.spawn_floating_text(msg, [1.0, 0.42, 0.28, 1.0]);
        self.sync_vitals_ui();
    }

    pub fn modify_stamina(&mut self, delta: f32) {
        self.stamina = (self.stamina + delta).clamp(0.0, self.max_stamina);
        if delta < 0.0 && self.stamina <= 0.0 {
            self.trigger_pass_out("体力耗尽");
            return;
        }
        self.sync_vitals_ui();
    }

    pub fn modify_player_hp(&mut self, delta: i32) {
        let max_hp = self.player_max_hp();
        self.player_hp = (self.player_hp + delta).clamp(0, max_hp);
        if delta < 0 && self.player_hp <= 0 {
            self.trigger_pass_out("生命归零");
            return;
        }
        self.sync_vitals_ui();
    }

    pub fn consume_item_at_slot(&mut self, slot_idx: usize) -> Result<String, String> {
        let Some(stack) = self
            .backpack
            .slots
            .get(slot_idx)
            .and_then(|s| s.clone())
        else {
            return Err(format!("slot {slot_idx} is empty"));
        };
        let Some(def) = self.item_registry.get(&stack.item_id).cloned() else {
            return Err(format!("unknown item {}", stack.item_id));
        };
        if !def.is_consumable() {
            return Err(format!("{} is not edible", def.name));
        }
        let (sta_gain, hp_gain) = def.effective_restore(stack.quality);
        if let Some(slot_mut) = self.backpack.slots.get_mut(slot_idx) {
            if let Some(st) = slot_mut.as_mut() {
                if st.count <= 1 {
                    *slot_mut = None;
                } else {
                    st.count -= 1;
                }
            }
        }
        self.modify_stamina(sta_gain as f32);
        self.modify_player_hp(hp_gain);
        let mut buff_note = String::new();
        if let Some(eff) = &def.consumable {
            if let Some(bk) = eff.buff_kind.as_deref() {
                let kind = match bk.trim().to_ascii_lowercase().as_str() {
                    "speed_boost" => Some(BuffKind2d::SpeedBoost),
                    "mining_luck" => Some(BuffKind2d::MiningLuck),
                    "fishing_focus" => Some(BuffKind2d::FishingFocus),
                    "farming_yield" => Some(BuffKind2d::FarmingYield),
                    _ => None,
                };
                if let Some(k) = kind {
                    let dur = eff.buff_duration_sec.max(15.0);
                    let mag = eff.buff_magnitude.max(0.1);
                    self.buff_tracker.apply_buff(ActiveBuff2d {
                        kind: k,
                        magnitude: mag,
                        remaining_sec: dur,
                        label: def.name.clone(),
                    });
                    buff_note = format!(" · {} {:.0}s", bk, dur);
                }
            }
            if let Some(sfx) = eff.use_sfx.as_deref() {
                if !sfx.is_empty() {
                    let _ = self.audio_engine.play_sfx(sfx, 0.85, 1.0);
                }
            } else {
                let _ = self.audio_engine.play_sfx("sfx_gift", 0.75, 1.0);
            }
        } else {
            let _ = self.audio_engine.play_sfx("sfx_gift", 0.75, 1.0);
        }
        let summary = format!("食用 {} (+{} 体力 / +{} 生命{buff_note})", def.name, sta_gain, hp_gain);
        self.items_consumed += 1;
        self.last_consumed_summary = summary.clone();
        self.node_script_banner = summary.clone();
        self.spawn_floating_text(
            format!("+{sta_gain} 体 / +{hp_gain} 命"),
            [0.36, 0.90, 0.56, 1.0],
        );
        self.sync_inventory_slots();
        self.sync_vitals_ui();
        Ok(summary)
    }

    pub fn consume_item_by_id(&mut self, item_id: &str) -> Result<String, String> {
        let Some(idx) = self
            .backpack
            .slots
            .iter()
            .position(|s| s.as_ref().is_some_and(|st| st.item_id == item_id))
        else {
            return Err(format!("item {item_id} not in backpack"));
        };
        self.consume_item_at_slot(idx)
    }

    pub fn sync_inventory_slots(&mut self) {
        let localized = display_strings::compact(&self.i18n);
        let capacity = self.backpack.slots.len();
        let mut tips: Vec<Option<String>> = Vec::with_capacity(capacity);
        for i in 0..capacity {
            let tip = self
                .backpack
                .slots
                .get(i)
                .and_then(|s| s.as_ref())
                .map(|st| {
                    if let Some(def) = self.item_registry.get(&st.item_id) {
                        if localized {
                            let name = display_strings::item_name(&self.i18n, def);
                            let price = (def.sell_price as f32 * st.quality.price_multiplier()).round() as u32;
                            let gain = if def.is_consumable() {
                                let (sta, hp) = def.effective_restore(st.quality);
                                format!("  +{sta} {}  +{hp} {}", self.i18n.tr("inventory.stamina"), self.i18n.tr("inventory.health"))
                            } else { String::new() };
                            return format!("{name} ×{} · {price}g{gain}", st.count);
                        }
                        if def.is_consumable() {
                            let (sta, hp) = def.effective_restore(st.quality);
                            format!(
                                "{} x{} · {}g | +{}体 +{}命",
                                def.name, st.count, def.sell_price, sta, hp
                            )
                        } else {
                            format!("{} x{} · {}g", def.name, st.count, def.sell_price)
                        }
                    } else {
                        format!("{} x{}", st.item_id, st.count)
                    }
                });
            tips.push(tip);
        }
        let sel_idx = self.selected_bag_slot.min(capacity.saturating_sub(1));
        let detail = self
            .backpack
            .slots
            .get(sel_idx)
            .and_then(|s| s.as_ref())
            .map(|st| {
                let icon = self
                    .item_icons
                    .get(&st.item_id)
                    .map(|ic| (ic.atlas.clone(), ic.rect))
                    .unwrap_or_else(|| (String::new(), [0; 4]));
                let qlabel = match st.quality {
                    ItemQuality::Iridium => " [铱星]",
                    ItemQuality::Gold => " [金星]",
                    ItemQuality::Silver => " [银星]",
                    ItemQuality::Normal => "",
                };
                let (name, meta, stats, desc, edible) =
                    if localized {
                        if let Some(def) = self.item_registry.get(&st.item_id) {
                            display_strings::detail(&self.i18n, def, st)
                        } else {
                            (format!("[color=#173E36]{}[/color]", st.item_id), format!("[color=#6D5335]×{}[/color]",st.count), String::new(), String::new(), false)
                        }
                    } else if let Some(def) = self.item_registry.get(&st.item_id) {
                        let cat_lbl = def.category.display_label();
                        let sell_each = (def.sell_price as f32 * st.quality.price_multiplier()).round() as u32;
                        let meta = format!("[color=#5A412B]分类: {cat_lbl} · 数量: {} · 售价: {sell_each}g[/color]", st.count);
                        let stats = if def.is_consumable() {
                            let (sta, hp) = def.effective_restore(st.quality);
                            let buff_txt = def
                                .consumable
                                .as_ref()
                                .and_then(|c| c.buff_kind.as_deref().map(|bk| (bk, c.buff_duration_sec)))
                                .map(|(bk, dur)| format!(" · 增益: {bk} ({dur:.0}s)"))
                                .unwrap_or_default();
                            format!("[color=#2D7A4A]+{sta} 体力[/color] · [color=#B23626]+{hp} 生命[/color]{buff_txt}")
                        } else if let Some(tk) = def.tool_kind.as_deref() {
                            format!("[color=#5B3A1E]农具类型: {tk}[/color]")
                        } else {
                            format!("[color=#6A5740]可出货换取铜钱[/color]")
                        };
                        let desc = if def.description.is_empty() {
                            "[color=#3B2A1B]风栖桃源日常风物。[/color]".to_string()
                        } else {
                            format!("[color=#3B2A1B]{}[/color]", def.description)
                        };
                        (format!("[b][color=#2A1E15]{}{qlabel}[/color][/b]", def.name), meta, stats, desc, def.is_consumable())
                    } else {
                        (
                            format!("[b][color=#2A1E15]{}{qlabel}[/color][/b]", st.item_id),
                            format!("[color=#5A412B]数量: {}[/color]", st.count),
                            String::new(),
                            "[color=#3B2A1B]未登记风物。[/color]".to_string(),
                            false,
                        )
                    };
                (icon.0, icon.1, name, meta, stats, desc, edible)
            });

        let Some(tree) = self.ui_tree.as_mut() else {
            return;
        };
        for i in 0..capacity {
            let stack_opt = self.backpack.slots.get(i).and_then(|s| s.as_ref());
            let (atlas, rect, count, qcol) = if let Some(st) = stack_opt {
                let icon = self.item_icons.get(&st.item_id);
                let qc = match st.quality {
                    ItemQuality::Iridium => Some([0.78, 0.42, 0.98, 1.0]),
                    ItemQuality::Gold => Some([0.98, 0.82, 0.22, 1.0]),
                    ItemQuality::Silver => Some([0.78, 0.84, 0.92, 1.0]),
                    ItemQuality::Normal => None,
                };
                if let Some(ic) = icon {
                    (ic.atlas.clone(), ic.rect, st.count, qc)
                } else {
                    (String::new(), [0; 4], st.count, qc)
                }
            } else {
                (String::new(), [0; 4], 0, None)
            };
            let tip = tips.get(i).cloned().flatten();
            if i < 9 {
                let hid = format!("hotbar_{i}");
                let _ = tree.set_item_slot(
                    &hid,
                    atlas.clone(),
                    rect,
                    count,
                    qcol,
                    i == self.hotbar_slot,
                );
                let _ = tree.set_tooltip(&hid, tip.clone());
            }
            let bid = format!("bag_{i}");
            let _ = tree.set_item_slot(&bid, atlas, rect, count, qcol, i == sel_idx);
            let _ = tree.set_tooltip(&bid, tip);
        }
        let use_label = display_strings::value(&self.i18n, "inventory.use", "食用 / 使用");
        let disabled_label = display_strings::value(&self.i18n, "inventory.no_use", "不可食用");
        if let Some((atlas, rect, name, meta, stats, desc, edible)) = detail {
            let _ = tree.set_texture("item_detail_icon", atlas, rect);
            let _ = tree.set_text("item_detail_name", name);
            let _ = tree.set_text("item_detail_meta", meta);
            let _ = tree.set_text("item_detail_stats", stats);
            let _ = tree.set_text("item_detail_desc", desc);
            let _ = tree.set_button_state(
                "btn_item_use",
                Some(if edible { use_label } else { disabled_label }),
                Some(!edible),
            );
        } else {
            let _ = tree.set_texture("item_detail_icon", "", [0; 4]);
            let empty = display_strings::value(&self.i18n, "inventory.empty", "空行囊格");
            let inspect = display_strings::value(&self.i18n, "inventory.inspect", "点击左侧任意格子查看详情");
            let _ = tree.set_text("item_detail_name", format!("[b][color=#2A1E15]{empty}[/color][/b]"));
            let _ = tree.set_text("item_detail_meta", format!("[color=#5A412B]{inspect}[/color]"));
            let _ = tree.set_text("item_detail_stats", "");
            let _ = tree.set_text("item_detail_desc", "");
            let _ = tree.set_button_state("btn_item_use", Some(use_label), Some(true));
        }
    }

    /// Returns `true` only if `(tx, ty)` is untiled farmable ground (grass/dirt/ground),
    /// non-solid, and not covered by a prop center.
    pub fn is_tile_tillable(&self, tx: i32, ty: i32) -> bool {
        let layer = usize::from(self.map.layers().len() > 1);
        let cell = self
            .map
            .get_tile(layer, tx, ty)
            .or_else(|| (layer > 0).then(|| self.map.get_tile(0, tx, ty)).flatten());
        let Some(cell) = cell else {
            return false;
        };
        let Some(tile) = self.map.tileset().tile(cell.tile_id) else {
            return false;
        };
        if tile.solid {
            return false;
        }
        let name = tile.name.as_str();
        let farmable_ground = name == "dirt"
            || name.starts_with("dirt_")
            || name == "grass"
            || name.starts_with("grass_")
            || name == "ground";
        if !farmable_ground {
            return false;
        }
        let cx = tx as f32 + 0.5;
        let cy = ty as f32 + 0.5;
        for prop in &self.props {
            let dx = prop.world_pos[0] - cx;
            let dy = prop.world_pos[1] - cy;
            if dx * dx + dy * dy < 0.45 * 0.45 {
                return false;
            }
        }
        true
    }

    pub fn farm_hoe_at(&mut self, tx: i32, ty: i32) -> bool {
        if self
            .farm_plots
            .iter()
            .any(|p| p.zone == self.current_map && p.tx == tx && p.ty == ty)
        {
            return false;
        }
        if !self.is_tile_tillable(tx, ty) {
            return false;
        }
        if let Some(tid) = self.map.tileset().tile_by_name("soil_dry_0").map(|d| d.id) {
            let layer = usize::from(self.map.layers().len() > 1);
            let _ = self.map.set_tile(layer, tx, ty, TileCellV2::new(tid));
        }
        self.farm_plots.push(FarmPlotRuntime {
            zone: self.current_map.clone(),
            tx,
            ty,
            tilled: true,
            watered: self.clock.weather == Weather::Rain,
            crop_id: None,
            stage: 0,
            days_in_stage: 0,
        });
        true
    }

    pub fn farm_plant_at(&mut self, tx: i32, ty: i32, crop_id: &str) -> bool {
        let Some(def) = self.crop_defs.get(crop_id).cloned() else {
            return false;
        };
        if !def.seed_item.is_empty() && self.backpack.count_of(&def.seed_item) == 0 {
            return false;
        }
        let has_plot = self
            .farm_plots
            .iter()
            .any(|p| p.zone == self.current_map && p.tx == tx && p.ty == ty);
        if has_plot {
            let occupied = self
                .farm_plots
                .iter()
                .any(|p| p.zone == self.current_map && p.tx == tx && p.ty == ty && p.crop_id.is_some());
            if occupied {
                return false;
            }
        } else if !self.farm_hoe_at(tx, ty) {
            return false;
        }
        if !def.seed_item.is_empty() {
            let _ = self.backpack.remove_item(&def.seed_item, 1);
        }
        if let Some(plot) = self
            .farm_plots
            .iter_mut()
            .find(|p| p.zone == self.current_map && p.tx == tx && p.ty == ty)
        {
            plot.crop_id = Some(crop_id.to_string());
            plot.stage = 1;
            plot.days_in_stage = 0;
        }
        self.sync_inventory_slots();
        true
    }

    pub fn farm_water_at(&mut self, tx: i32, ty: i32) -> bool {
        let Some(plot) = self
            .farm_plots
            .iter_mut()
            .find(|p| p.zone == self.current_map && p.tx == tx && p.ty == ty)
        else {
            return false;
        };
        if plot.watered {
            return false;
        }
        plot.watered = true;
        if let Some(tid) = self.map.tileset().tile_by_name("soil_wet_0").map(|d| d.id) {
            let layer = usize::from(self.map.layers().len() > 1);
            let _ = self.map.set_tile(layer, tx, ty, TileCellV2::new(tid));
        }
        true
    }

    pub fn farm_harvest_at(&mut self, tx: i32, ty: i32) -> Option<String> {
        let idx = self.farm_plots.iter().position(|p| {
            if p.zone != self.current_map || p.tx != tx || p.ty != ty {
                return false;
            }
            let Some(cid) = &p.crop_id else {
                return false;
            };
            let max_stage = self
                .crop_defs
                .get(cid)
                .map(|d| d.stages.len().max(1))
                .unwrap_or(3);
            p.stage >= max_stage
        })?;
        let cid = self.farm_plots[idx].crop_id.take()?;
        self.farm_plots[idx].stage = 0;
        self.farm_plots[idx].days_in_stage = 0;
        let harvest_item = self
            .crop_defs
            .get(&cid)
            .map(|d| d.harvest_item.clone())
            .unwrap_or(cid);
        let _ = self
            .backpack
            .add_item(&harvest_item, 1, ItemQuality::Gold, &self.item_registry);
        self.farm_harvested_count += 1;
        self.sync_inventory_slots();
        let item_name = self.display_item_name(&harvest_item);
        self.spawn_floating_text(format!("+1 {item_name}"), [0.45, 0.96, 0.56, 1.0]);
        Some(harvest_item)
    }

    /// Smart contextual farming action matching the facing tile's exact state:
    /// - Mature plot -> harvest
    /// - Empty tilled plot -> plant held seed or first available seed (keeps dry/wet state)
    /// - Planted dry plot -> water
    /// - Planted watered plot -> non-destructive growing notice
    /// - Untiled tillable ground -> till dry soil (only when holding hoe)
    /// - Stone/water/wood/prop -> blocked (no terrain mutation, no stamina cost)
    pub fn farm_interact_at(&mut self, tx: i32, ty: i32) -> &'static str {
        let plot_state = self
            .farm_plots
            .iter()
            .find(|p| p.zone == self.current_map && p.tx == tx && p.ty == ty)
            .map(|p| {
                let mature = p.crop_id.as_ref().is_some_and(|cid| {
                    let max_stage = self
                        .crop_defs
                        .get(cid)
                        .map(|d| d.stages.len().max(1))
                        .unwrap_or(3);
                    p.stage >= max_stage
                });
                (p.crop_id.is_some(), p.watered, mature)
            });

        if let Some((has_crop, watered, mature)) = plot_state {
            if mature {
                if let Some(harvest_item) = self.farm_harvest_at(tx, ty) {
                    let item_name = self
                        .item_registry
                        .get(&harvest_item)
                        .map(|d| d.name.clone())
                        .unwrap_or(harvest_item);
                    self.modify_stamina(-2.0);
                    let _ = self.audio_engine.play_sfx("sfx_harvest", 0.85, 1.0);
                    self.node_script_banner = format!("收获 {item_name} (-2 体力)");
                    return "harvested";
                }
            }
            if !has_crop {
                let held_item_id = self
                    .backpack
                    .slots
                    .get(self.hotbar_slot)
                    .and_then(|s| s.as_ref())
                    .map(|st| st.item_id.clone());
                let held_crop = held_item_id.as_deref().and_then(|iid| {
                    self.crop_defs
                        .iter()
                        .find(|(_, d)| d.seed_item == iid)
                        .map(|(cid, _)| cid.clone())
                });
                let chosen_crop = held_crop.or_else(|| {
                    self.crop_defs
                        .iter()
                        .find(|(_, d)| {
                            !d.seed_item.is_empty() && self.backpack.count_of(&d.seed_item) > 0
                        })
                        .map(|(cid, _)| cid.clone())
                });
                if let Some(crop_id) = chosen_crop {
                    if self.farm_plant_at(tx, ty, &crop_id) {
                        self.modify_stamina(-2.0);
                        let _ = self.audio_engine.play_sfx("sfx_plant", 0.85, 1.0);
                        self.spawn_floating_text("已播种", [0.58, 0.92, 0.56, 1.0]);
                        self.node_script_banner = format!("已播种 {crop_id} (-2 体力)");
                        return "planted";
                    }
                }
                self.spawn_floating_text("背包中没有种子", [0.95, 0.78, 0.36, 1.0]);
                self.node_script_banner = "背包中没有种子".to_string();
                return "no_seed";
            }
            if !watered {
                if self.farm_water_at(tx, ty) {
                    self.modify_stamina(-3.0);
                    let _ = self.audio_engine.play_sfx("sfx_water", 0.85, 1.0);
                    self.spawn_floating_text("已浇水", [0.45, 0.85, 1.0, 1.0]);
                    self.node_script_banner = "已浇水 (-3 体力)".to_string();
                    return "watered";
                }
            }
            self.spawn_floating_text("生长中 (已浇水)", [0.70, 0.92, 0.78, 1.0]);
            self.node_script_banner = "作物生长中 (已浇水)".to_string();
            return "growing";
        }

        if self.is_tile_tillable(tx, ty) {
            let holding_hoe = self
                .backpack
                .slots
                .get(self.hotbar_slot)
                .and_then(|s| s.as_ref())
                .is_some_and(|st| {
                    st.item_id == "tool_hoe"
                        || self
                            .item_registry
                            .get(&st.item_id)
                            .and_then(|d| d.tool_kind.as_deref())
                            == Some("hoe")
                });
            if holding_hoe && self.farm_hoe_at(tx, ty) {
                self.modify_stamina(-4.0);
                let _ = self.audio_engine.play_sfx("sfx_plant", 0.85, 1.0);
                self.spawn_floating_text("已开垦土地", [0.88, 0.72, 0.45, 1.0]);
                self.node_script_banner = "已开垦土地 (-4 体力)".to_string();
                return "hoed";
            }
            self.spawn_floating_text("请切至 [1] 锄头开垦土地", [0.95, 0.80, 0.36, 1.0]);
            self.node_script_banner = "请切至 [1] 锄头开垦土地".to_string();
            return "need_hoe";
        }

        self.spawn_floating_text("此处不可开垦", [0.92, 0.56, 0.48, 1.0]);
        self.node_script_banner = "此处不可开垦".to_string();
        "blocked"
    }

    pub fn farm_harvest_near(&mut self, tx: i32, ty: i32) -> Option<String> {
        let mut best_idx: Option<(usize, i32)> = None;
        for (idx, p) in self.farm_plots.iter().enumerate() {
            if p.zone != self.current_map {
                continue;
            }
            let Some(cid) = &p.crop_id else {
                continue;
            };
            let max_stage = self
                .crop_defs
                .get(cid)
                .map(|d| d.stages.len().max(1))
                .unwrap_or(3);
            if p.stage < max_stage {
                continue;
            }
            let dist = (p.tx - tx).abs() + (p.ty - ty).abs();
            if dist <= 3 && best_idx.is_none_or(|(_, bd)| dist < bd) {
                best_idx = Some((idx, dist));
            }
        }
        let (idx, _) = best_idx?;
        let cid = self.farm_plots[idx].crop_id.take()?;
        self.farm_plots[idx].stage = 0;
        self.farm_plots[idx].days_in_stage = 0;
        let harvest_item = self
            .crop_defs
            .get(&cid)
            .map(|d| d.harvest_item.clone())
            .unwrap_or(cid);
        let _ = self
            .backpack
            .add_item(&harvest_item, 1, ItemQuality::Gold, &self.item_registry);
        self.farm_harvested_count += 1;
        self.sync_inventory_slots();
        let name = self.display_item_name(&harvest_item);
        self.spawn_floating_text(format!("+1 {name}"), [0.45, 0.96, 0.56, 1.0]);
        Some(harvest_item)
    }

    pub fn advance_overnight_world(&mut self) -> u64 {
        let mut ship_payout = 0u64;
        for slot in &mut self.shipping_bin.slots {
            if let Some(st) = slot.take() {
                let price = self
                    .item_registry
                    .get(&st.item_id)
                    .map(|d| d.sell_price as u64)
                    .unwrap_or(30);
                ship_payout += price * st.count as u64;
            }
        }
        if ship_payout > 0 {
            self.gold = self.gold.saturating_add(ship_payout);
            self.spawn_floating_text(format!("+{ship_payout}g Shipped"), [1.0, 0.85, 0.35, 1.0]);
        }

        let seed = self.day as u64 * 31 + self.gold + 7;
        let _ = self.clock.sleep_to_next_day(seed);
        self.day = self.clock.day;
        self.season = self.clock.season.label().to_string();
        // A finite mine must still offer enough encounters to train every rank.
        if self.trade_clip("combat").is_some() {
            self.mine_floor = 1;
            for enemy in &mut self.enemies {
                enemy.alive = true;
                enemy.hp = enemy.doc.max_hp.max(1);
                enemy.pos = enemy.doc.pos;
                enemy.hit_flash = 0.;
            }
        }
        self.stamina = self.max_stamina;
        self.player_hp = self.player_max_hp();
        self.sync_vitals_ui();
        self.set_dusk(false);

        let rain_water = self.clock.weather == Weather::Rain;
        let wet_tid = self.map.tileset().tile_by_name("soil_wet_0").map(|d| d.id);
        let dry_tid = self.map.tileset().tile_by_name("soil_dry_0").map(|d| d.id);
        let layer = usize::from(self.map.layers().len() > 1);
        for plot in &mut self.farm_plots {
            if let Some(cid) = &plot.crop_id {
                if plot.watered || rain_water {
                    let (max_stage, dps) = self
                        .crop_defs
                        .get(cid)
                        .map(|d| (d.stages.len().max(1), d.days_per_stage.max(1)))
                        .unwrap_or((3, 1));
                    plot.days_in_stage += 1;
                    if plot.days_in_stage >= dps && plot.stage < max_stage {
                        plot.days_in_stage = 0;
                        plot.stage += 1;
                    }
                }
            }
            plot.watered = rain_water;
            if plot.zone == self.current_map {
                let tid = if plot.watered { wet_tid } else { dry_tid };
                if let Some(t) = tid {
                    let _ = self.map.set_tile(layer, plot.tx, plot.ty, TileCellV2::new(t));
                }
            }
        }
        let _ = self.livestock.advance_day(&self.item_registry);
        self.artisan_workshop.advance_hours(8.0);
        self.friendship_book.reset_daily_gifts();
        ship_payout
    }

    pub fn nearest_npc_in_zone(&self, max_dist: f32) -> Option<String> {
        let ppos = self.physics.body_pos(self.player_body).unwrap_or([0.0, 0.0]);
        let mut best: Option<(f32, &str)> = None;
        for npc in &self.npcs {
            if npc.map_id != self.current_map {
                continue;
            }
            let d = (npc.pos[0] - ppos[0]).hypot(npc.pos[1] - ppos[1]);
            if d <= max_dist && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, npc.id.as_str()));
            }
        }
        best.map(|(_, id)| id.to_string())
    }

    pub fn step_fishing(&mut self, dt: f32, hold_reel: bool) {
        let prev = self.fishing.phase;
        let next = self.fishing.step(dt, hold_reel);
        if prev != FishingPhase::Caught && next == FishingPhase::Caught {
            let fish = self.fishing.fish_id.clone();
            let overflow = self
                .backpack
                .add_item(&fish, 1, ItemQuality::Gold, &self.item_registry);
            if overflow > 0 {
                self.fishing.cancel();
                self.spawn_floating_text(self.say("行囊已满", "Bag full"), [1., 0.71, 0.49, 1.]);
                return;
            }
            self.award_trade("fishing");
            self.fish_caught_count += 1;
            self.sync_inventory_slots();
            self.spawn_floating_text(format!("{} ×1", self.display_item_name(&fish)), [0.42, 0.92, 1.0, 1.0]);
            let _ = self.audio_engine.play_sfx("sfx_fish_catch", 0.9, 1.0);
            self.fishing.cancel();
        } else if next == FishingPhase::Escaped {
            self.spawn_floating_text(self.say("鱼儿跑了", "Fish escaped"), [1.0, 0.55, 0.45, 1.0]);
            self.fishing.cancel();
        }
    }

    pub fn melee_swing(&mut self, damage: i32, range: f32) -> usize {
        let tier = self.trade_tier("combat");
        let damage = damage.saturating_add(12 * tier as i32);
        let range = range + 0.5 * tier as f32;
        let ppos = self.physics.body_pos(self.player_body).unwrap_or([0.0, 0.0]);
        let mut hits = 0usize;
        let mut new_drops = Vec::new();
        for enemy in &mut self.enemies {
            if !enemy.alive || enemy.doc.zone != self.current_map || enemy.doc.floor != self.mine_floor {
                continue;
            }
            let dx = enemy.pos[0] - ppos[0];
            let dy = enemy.pos[1] - ppos[1];
            let d = dx.hypot(dy);
            if d <= range {
                hits += 1;
                enemy.hp -= damage;
                enemy.hit_flash = 0.28;
                if d > 1e-4 {
                    enemy.pos[0] += (dx / d) * 0.45;
                    enemy.pos[1] += (dy / d) * 0.45;
                }
                self.floating_texts.push(FloatingText2d {
                    pos: [enemy.pos[0], enemy.pos[1] - 0.7],
                    text: format!("-{damage}"),
                    color: [1.0, 0.42, 0.36, 1.0],
                    age: 0.0,
                    max_age: 1.0,
                });
                self.floating_texts_spawned += 1;
                if enemy.hp <= 0 {
                    enemy.alive = false;
                    self.enemies_defeated += 1;
                    let icon = self.item_icons.get(&enemy.doc.loot_item);
                    let (atlas, rect) = icon
                        .map(|ic| (ic.atlas.clone(), ic.rect))
                        .unwrap_or_else(|| (enemy.doc.atlas.clone(), enemy.doc.rect));
                    new_drops.push(LootDrop2d {
                        pos: enemy.pos,
                        item_id: enemy.doc.loot_item.clone(),
                        gold: enemy.doc.loot_gold,
                        atlas,
                        rect,
                    });
                }
            }
        }
        self.loot_drops.extend(new_drops);
        if hits > 0 {
            self.award_trade("combat");
            let _ = self.audio_engine.play_sfx("sfx_harvest", 0.8, 1.15);
        }
        hits
    }

    pub fn mine_descend(&mut self) {
        self.mine_floor = self.mine_floor.saturating_add(1);
        for enemy in &mut self.enemies {
            if enemy.doc.zone == self.current_map && enemy.doc.floor == self.mine_floor {
                enemy.hp = enemy.doc.max_hp.max(1);
                enemy.pos = enemy.doc.pos;
                enemy.alive = true;
                enemy.hit_flash = 0.0;
            }
        }
        self.spawn_floating_text(format!("Floor B{}", self.mine_floor), [0.58, 0.88, 1.0, 1.0]);
    }

    pub(super) fn trigger_combat_action(&mut self, move_id: &str) {
        if self.facing_dir == FacingDir::West {
            self.combat_ctrl.facing_x = -1.0;
        } else if self.facing_dir == FacingDir::East {
            self.combat_ctrl.facing_x = 1.0;
        }
        if let Some(started) = self.combat_ctrl.trigger_or_buffer(move_id) {
            self.spawn_move_slash_vfx(&started);
            if let Some(def) = self.combat_ctrl.moves.get(&started).cloned() {
                let _ = self.physics.move_character_2d(
                    self.player_body,
                    [def.lunge_vel[0] * self.combat_ctrl.facing_x * 0.08, def.lunge_vel[1] * 0.08],
                    self.player_elev.z,
                    0.016,
                );
            }
            self.evaluate_combat_hitboxes();
        }
    }

    pub(super) fn spawn_move_slash_vfx(&mut self, move_id: &str) {
        let ppos = self.active_player_pos().unwrap_or([0.0, 0.0]);
        let col = self
            .combat_ctrl
            .moves
            .get(move_id)
            .map(|m| m.arc_color)
            .unwrap_or([1.0, 0.48, 0.28, 0.88]);
        let (sdeg, edeg) = if self.combat_ctrl.facing_x < 0.0 {
            (115.0f32, 245.0f32)
        } else {
            (-65.0f32, 65.0f32)
        };
        self.slash_arcs.push(SlashArc2d {
            origin: [ppos[0], ppos[1] - 0.25],
            inner_radius: 0.55,
            outer_radius: 1.55,
            start_rad: sdeg.to_radians(),
            end_rad: edeg.to_radians(),
            color: col,
            age: 0.0,
            max_age: 0.24,
        });
        self.slash_arcs_spawned += 1;
    }

    pub(super) fn evaluate_combat_hitboxes(&mut self) {
        let boxes: Vec<CombatBox2d> = self
            .combat_ctrl
            .active_hitboxes()
            .into_iter()
            .cloned()
            .collect();
        let flip_x = self.combat_ctrl.facing_x < 0.0;
        let hit_ids: Vec<(usize, CombatBox2d)> = {
            let ppos = self.active_player_pos().unwrap_or([0.0, 0.0]);
            let mut hits = Vec::new();
            for bx in &boxes {
                let hb = combat_box_world_aabb(ppos, bx, flip_x);
                for ei in 0..self.enemies.len() {
                    if !self.enemies[ei].alive
                        || self.enemies[ei].doc.zone != self.current_map
                        || self.enemies[ei].doc.floor != self.mine_floor
                    {
                        continue;
                    }
                    let e = &self.enemies[ei];
                    let e_hw = e.doc.size[0] * 0.5;
                    let e_hh = e.doc.size[1] * 0.5;
                    let hurt = [e.pos[0] - e_hw, e.pos[1] - e_hh, e.pos[0] + e_hw, e.pos[1] + e_hh];
                    if aabb_overlap(hb, hurt) && self.combat_ctrl.mark_hit_target(&e.doc.id) {
                        hits.push((ei, bx.clone()));
                    }
                }
            }
            hits
        };
        self.apply_hitbox_strikes(&hit_ids);
    }

    fn apply_hitbox_strikes(&mut self, hits: &[(usize, CombatBox2d)]) -> usize {
        if hits.is_empty() {
            return 0;
        }
        let ppos = self.active_player_pos().unwrap_or([0.0, 0.0]);
        let mut new_drops = Vec::new();
        let mut hitstop_max = 0.0f32;
        for (ei, bx) in hits {
            let ei = *ei;
            if ei >= self.enemies.len() || !self.enemies[ei].alive {
                continue;
            }
            let is_stag = self.enemies[ei].ai_state == EnemyAiState::Staggered;
            let atk_stats = self.effective_player_stats();
            let res = resolve_damage(&DamageRequest {
                attacker: &atk_stats,
                defender: &self.enemies[ei].stats,
                base_damage: bx.damage,
                posture_damage: bx.posture_damage,
                is_elemental: false,
                is_staggered: is_stag,
                roll_seed: (self.elapsed_sec * 1000.0) as u64 + ei as u64 + self.combat_ctrl.combo_count as u64,
            });
            if res.is_crit {
                self.crit_hits += 1;
            }
            let e_mut = &mut self.enemies[ei];
            e_mut.hp -= res.final_damage;
            e_mut.hit_flash = 0.28;
            e_mut.poise -= res.posture_damage;
            let dx = e_mut.pos[0] - ppos[0];
            let dy = e_mut.pos[1] - ppos[1];
            let d = dx.hypot(dy).max(1e-4);
            e_mut.pos[0] += (dx / d) * bx.knockback.max(0.25);
            e_mut.pos[1] += (dy / d) * bx.knockback.max(0.25);
            if e_mut.poise <= 0.0 && e_mut.hp > 0 {
                e_mut.ai_state = EnemyAiState::Staggered;
                e_mut.ai_timer = e_mut
                    .doc
                    .combat_profile
                    .as_ref()
                    .map_or(1.4, |p| p.stagger_sec);
                e_mut.poise = e_mut.stats.poise_max;
            }
            hitstop_max = hitstop_max.max(bx.hitstop_sec.max(0.04));
            let pos_ft = [e_mut.pos[0], e_mut.pos[1] - 0.75];
            if e_mut.hp <= 0 {
                e_mut.alive = false;
                self.enemies_defeated += 1;
                let icon = self.item_icons.get(&e_mut.doc.loot_item);
                let (atlas, rect) = icon
                    .map(|ic| (ic.atlas.clone(), ic.rect))
                    .unwrap_or_else(|| (e_mut.doc.atlas.clone(), e_mut.doc.rect));
                new_drops.push(LootDrop2d {
                    pos: e_mut.pos,
                    item_id: e_mut.doc.loot_item.clone(),
                    gold: e_mut.doc.loot_gold,
                    atlas,
                    rect,
                });
            }
            self.floating_texts.push(FloatingText2d {
                pos: pos_ft,
                text: if res.is_crit {
                    format!("CRIT -{}!", res.final_damage)
                } else {
                    format!("-{}", res.final_damage)
                },
                color: if res.is_crit {
                    [1.0, 0.86, 0.24, 1.0]
                } else {
                    [1.0, 0.42, 0.36, 1.0]
                },
                age: 0.0,
                max_age: 1.0,
            });
            self.floating_texts_spawned += 1;
        }
        self.loot_drops.extend(new_drops);
        if hitstop_max > 0.0 {
            self.combat_time.trigger_hitstop(hitstop_max);
            self.camera2d.add_trauma(0.22);
            let _ = self.audio_engine.play_sfx("sfx_harvest", 0.85, 1.12);
        }
        hits.len()
    }

    pub(super) fn set_ik_target_and_solve(
        &mut self,
        skeleton_id: &str,
        constraint_id: &str,
        target: [f32; 2],
        weight: Option<f32>,
    ) {
        for st in &mut self.ik_stacks {
            if st.skeleton_id == skeleton_id {
                st.set_target(constraint_id, target, weight);
            }
        }
        self.apply_ik_stacks();
    }

    pub(super) fn apply_ik_stacks(&mut self) {
        if self.ik_stacks.is_empty() || self.skeletons.is_empty() {
            return;
        }
        let mut solved = 0usize;
        let mut max_err = 0.0f32;
        for stack in &self.ik_stacks {
            if let Some(skel) = self.skeletons.iter_mut().find(|s| s.id == stack.skeleton_id) {
                let err = stack.evaluate(skel);
                solved += 1;
                max_err = max_err.max(err);
            }
        }
        if solved > 0 {
            self.ik_stacks_solved += solved;
            self.ik_max_err = max_err;
            self.ik_end_effector_err = max_err;
        }
    }

    pub(super) fn start_action_clip(&mut self, clip_id: &str, facing_x: f32) -> bool {
        if !self.action_clips.iter().any(|c| c.id == clip_id) {
            return false;
        }
        self.action_player.play(clip_id, facing_x);
        self.action_clips_played += 1;
        self.weapon_trails.clear();
        true
    }

    fn apply_root_motion_delta(&mut self, delta: [f32; 2]) {
        if delta[0].abs() <= 1e-6 && delta[1].abs() <= 1e-6 {
            return;
        }
        let before = self.active_player_pos().unwrap_or([0.0, 0.0]);
        if let Some(mut cb) = self.character_body.take() {
            let dt = 1.0 / 60.0;
            cb.velocity = [delta[0] / dt, delta[1] / dt];
            let _ = cb.move_and_slide(&mut self.physics, dt);
            let _ = self.physics.set_body_pos(self.player_body, cb.pos);
            self.character_body = Some(cb);
        } else {
            let _ = self
                .physics
                .move_character_2d(self.player_body, delta, self.player_elev.z, 1.0 / 60.0);
        }
        if let Some(after) = self.active_player_pos() {
            self.root_motion_distance += (after[0] - before[0]).hypot(after[1] - before[1]);
        }
    }

    pub(super) fn step_action_timeline(&mut self, dt: f32) {
        if !self.action_player.is_playing() {
            return;
        }
        let res = self
            .action_player
            .step(dt, &self.action_clips, &mut self.skeletons);
        self.apply_ik_stacks();
        self.apply_root_motion_delta(res.root_delta);
        if res.is_iframe {
            self.combat_ctrl.start_dash_iframe(dt.max(0.02));
        }
        self.action_vfx_cues_fired += res.cues_fired;

        let ppos = self.active_player_pos().unwrap_or([0.0, 0.0]);
        for aft in &res.afterimages {
            self.afterimages.push(Afterimage2d {
                atlas: self.player_doc.atlas.clone(),
                rect: self.player_doc.rect,
                world_pos: [ppos[0], ppos[1] - self.player_doc.size[1] * 0.45],
                size: self.player_doc.size,
                color: aft.tint,
                age: 0.0,
                max_age: aft.max_age,
            });
            self.afterimages_spawned += 1;
        }
        for sr in &res.slash_spawns {
            let origin = sr
                .bone_idx
                .and_then(|bi| {
                    let clip_skel = self
                        .action_clips
                        .iter()
                        .find(|c| Some(&c.id) == self.action_player.active_clip.as_ref())
                        .and_then(|c| c.skeleton_id.as_deref());
                    clip_skel
                        .and_then(|sid| self.skeletons.iter().find(|s| s.id == sid))
                        .or_else(|| self.skeletons.first())
                        .and_then(|sk| sk.end_effector(bi))
                })
                .unwrap_or([ppos[0], ppos[1] - 0.25]);
            self.slash_arcs.push(SlashArc2d {
                origin,
                inner_radius: sr.inner_radius,
                outer_radius: sr.outer_radius,
                start_rad: sr.start_rad,
                end_rad: sr.end_rad,
                color: sr.color,
                age: 0.0,
                max_age: 0.28,
            });
            self.slash_arcs_spawned += 1;
        }
        for tr in &res.trail_samples {
            let clip_skel = self
                .action_clips
                .iter()
                .find(|c| Some(&c.id) == self.action_player.active_clip.as_ref())
                .and_then(|c| c.skeleton_id.as_deref());
            if let Some(tip) = clip_skel
                .and_then(|sid| self.skeletons.iter().find(|s| s.id == sid))
                .or_else(|| self.skeletons.first())
                .and_then(|sk| sk.end_effector(tr.bone_idx))
            {
                if self.weapon_trails.is_empty() {
                    self.weapon_trails.push((vec![tip], tr.width, tr.color));
                    self.action_vfx_cues_fired += 1;
                } else if let Some((pts, width, col)) = self.weapon_trails.first_mut() {
                    *width = tr.width;
                    *col = tr.color;
                    pts.push(tip);
                    while pts.len() > tr.max_points.max(2) {
                        pts.remove(0);
                    }
                }
            }
        }

        let flip_x = self.action_player.facing_x < 0.0;
        let hit_ids: Vec<(usize, CombatBox2d)> = {
            let mut hits = Vec::new();
            for bx in &res.active_boxes {
                if bx.kind != CombatBoxKind::Hitbox {
                    continue;
                }
                let hb = combat_box_world_aabb(ppos, bx, flip_x);
                for ei in 0..self.enemies.len() {
                    if !self.enemies[ei].alive
                        || self.enemies[ei].doc.zone != self.current_map
                        || self.enemies[ei].doc.floor != self.mine_floor
                    {
                        continue;
                    }
                    let e = &self.enemies[ei];
                    let e_hw = e.doc.size[0] * 0.5;
                    let e_hh = e.doc.size[1] * 0.5;
                    let hurt = [e.pos[0] - e_hw, e.pos[1] - e_hh, e.pos[0] + e_hw, e.pos[1] + e_hh];
                    if aabb_overlap(hb, hurt) && self.action_player.mark_hit_target(&e.doc.id) {
                        hits.push((ei, bx.clone()));
                    }
                }
            }
            hits
        };
        let landed = self.apply_hitbox_strikes(&hit_ids);
        self.action_hitbox_hits += landed;
    }

    pub(super) fn perform_combat_dash(&mut self, dx: f32, dy: f32, iframe_sec: f32) {
        let start = self.active_player_pos().unwrap_or([0.0, 0.0]);
        self.combat_ctrl.start_dash_iframe(iframe_sec);
        let len = dx.hypot(dy);
        if len > 1e-4 {
            self.combat_ctrl.facing_x = if dx < 0.0 { -1.0 } else { 1.0 };
        }
        for step_i in 0..3usize {
            let frac = (step_i as f32) / 3.0;
            self.afterimages.push(Afterimage2d {
                atlas: self.player_doc.atlas.clone(),
                rect: self.player_doc.rect,
                world_pos: [
                    start[0] + dx * frac * 0.35,
                    start[1] + dy * frac * 0.35 - self.player_doc.size[1] * 0.45,
                ],
                size: self.player_doc.size,
                color: [0.45, 0.86, 1.0, 0.62 - step_i as f32 * 0.14],
                age: 0.0,
                max_age: 0.30,
            });
            self.afterimages_spawned += 1;
        }
        let _ = self.physics.move_character_2d(
            self.player_body,
            [dx * 0.35, dy * 0.35],
            self.player_elev.z,
            0.016,
        );
    }

    pub(super) fn apply_combat_status(
        &mut self,
        target: &str,
        kind: StatusEffectKind,
        stacks: u32,
        dur_sec: f32,
    ) {
        let dps = match kind {
            StatusEffectKind::Burn => 6.0 * stacks as f32,
            StatusEffectKind::Bleed => 4.5 * stacks as f32,
            _ => 0.0,
        };
        let inst = StatusEffectInstance {
            kind,
            stacks,
            dps,
            remaining_sec: dur_sec,
        };
        if target.eq_ignore_ascii_case("player") {
            self.player_statuses.push(inst);
            return;
        }
        let ppos = self.active_player_pos().unwrap_or([0.0, 0.0]);
        let match_idx = if target.eq_ignore_ascii_case("nearest") {
            self.enemies
                .iter()
                .enumerate()
                .filter(|(_, e)| e.alive && e.doc.zone == self.current_map)
                .min_by(|(_, a), (_, b)| {
                    let da = (a.pos[0] - ppos[0]).hypot(a.pos[1] - ppos[1]);
                    let db = (b.pos[0] - ppos[0]).hypot(b.pos[1] - ppos[1]);
                    da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|(i, _)| i)
        } else {
            self.enemies.iter().position(|e| e.alive && e.doc.id == target)
        };
        if let Some(idx) = match_idx {
            self.enemies[idx].statuses.push(inst);
        }
    }

    pub(super) fn step_combat_statuses(&mut self, dt: f32) {
        for s in &mut self.player_statuses {
            s.remaining_sec -= dt;
        }
        self.player_statuses.retain(|s| s.remaining_sec > 0.0);
        for e in &mut self.enemies {
            let mut dmg_acc = 0.0f32;
            for s in &mut e.statuses {
                s.remaining_sec -= dt;
                if s.dps > 0.0 && e.alive {
                    dmg_acc += s.dps * dt;
                }
            }
            e.statuses.retain(|s| s.remaining_sec > 0.0);
            let idmg = dmg_acc.round() as i32;
            if idmg > 0 && e.alive {
                e.hp -= idmg;
                if e.hp <= 0 {
                    e.alive = false;
                    self.enemies_defeated += 1;
                }
            }
        }
    }

    pub(super) fn resolve_enemy_strike(&mut self, enemy_id: &str) {
        for t in &mut self.telegraphs {
            if t.enemy_id == enemy_id || t.id == enemy_id {
                t.executed = true;
            }
        }
        if self.combat_ctrl.is_parrying() {
            self.combat_ctrl.parry_count += 1;
            self.combat_time.trigger_hitstop(0.08);
            self.combat_time.trigger_slowmo(0.32, 0.45);
            self.camera2d.add_trauma(0.30);
            if let Some(e) = self.enemies.iter_mut().find(|e| e.doc.id == enemy_id) {
                e.ai_state = EnemyAiState::Staggered;
                e.ai_timer = e.doc.combat_profile.as_ref().map_or(1.6, |p| p.stagger_sec);
                e.poise = 0.0;
                e.hit_flash = 0.30;
            }
            self.spawn_floating_text("PARRY!", [1.0, 0.88, 0.25, 1.0]);
        } else if self.combat_ctrl.is_invulnerable() {
            self.combat_ctrl.perfect_dodges += 1;
            self.spawn_floating_text("PERFECT EVADE!", [0.45, 0.92, 1.0, 1.0]);
        } else if self.combat_ctrl.is_guarding() {
            self.spawn_floating_text("GUARDED", [0.80, 0.88, 0.95, 1.0]);
        } else {
            let def_stats = self.effective_player_stats();
            let raw_atk = self
                .enemies
                .iter()
                .find(|e| e.doc.id == enemy_id)
                .map_or(14, |e| e.stats.attack.max(8));
            let dmg = (raw_atk - def_stats.defense / 2).max(4);
            self.player_hit_flash = Some((0.25, [1.0, 0.25, 0.25]));
            self.camera2d.add_trauma(0.22);
            self.spawn_floating_text(format!("-{dmg} HP"), [1.0, 0.32, 0.32, 1.0]);
            self.modify_player_hp(-dmg);
        }
    }

    pub fn effective_player_stats(&self) -> StatBlock2d {
        self.equipment_loadout
            .effective_stats(&self.player_stats, &self.equipment_sets)
    }

    pub(super) fn apply_skill_damage_to_enemy(
        &mut self,
        ei: usize,
        base_damage: i32,
        posture_damage: f32,
        is_elemental: bool,
    ) {
        if !self.enemies[ei].alive {
            return;
        }
        let atk_stats = self.effective_player_stats();
        let is_stag = self.enemies[ei].ai_state == EnemyAiState::Staggered;
        let res = resolve_damage(&DamageRequest {
            attacker: &atk_stats,
            defender: &self.enemies[ei].stats,
            base_damage,
            posture_damage,
            is_elemental,
            is_staggered: is_stag,
            roll_seed: (self.elapsed_sec * 1000.0) as u64 + ei as u64 + 71,
        });
        if res.is_crit {
            self.crit_hits += 1;
        }
        let mut new_drop = None;
        {
            let e_mut = &mut self.enemies[ei];
            e_mut.hp -= res.final_damage;
            e_mut.hit_flash = 0.28;
            e_mut.poise -= res.posture_damage;
            if e_mut.poise <= 0.0 && e_mut.hp > 0 {
                e_mut.ai_state = EnemyAiState::Staggered;
                e_mut.ai_timer = e_mut
                    .doc
                    .combat_profile
                    .as_ref()
                    .map_or(1.4, |p| p.stagger_sec);
                e_mut.poise = e_mut.stats.poise_max;
            }
            if e_mut.hp <= 0 {
                e_mut.alive = false;
                self.enemies_defeated += 1;
                let icon = self.item_icons.get(&e_mut.doc.loot_item);
                let (atlas, rect) = icon
                    .map(|ic| (ic.atlas.clone(), ic.rect))
                    .unwrap_or_else(|| (e_mut.doc.atlas.clone(), e_mut.doc.rect));
                new_drop = Some(LootDrop2d {
                    pos: e_mut.pos,
                    item_id: e_mut.doc.loot_item.clone(),
                    gold: e_mut.doc.loot_gold,
                    atlas,
                    rect,
                });
            }
        }
        if let Some(d) = new_drop {
            self.loot_drops.push(d);
        }
        self.spawn_floating_text(
            if res.is_crit {
                format!("SKILL CRIT -{}!", res.final_damage)
            } else {
                format!("SKILL -{}", res.final_damage)
            },
            if res.is_crit {
                [1.0, 0.86, 0.24, 1.0]
            } else {
                [0.45, 0.92, 1.0, 1.0]
            },
        );
    }

    pub(super) fn step_skill_visuals_only(&mut self, dt: f32) {
        for p in &mut self.skill_aoe_pulses {
            p.age += dt;
        }
        self.skill_aoe_pulses.retain(|p| p.age < p.max_age);
    }

    pub(super) fn step_skill_combat(&mut self, dt: f32) {
        self.step_skill_visuals_only(dt);
        let ppos = self.active_player_pos().unwrap_or([0.0, 0.0]);
        let facing = if self.combat_ctrl.facing_x < 0.0 {
            -1.0
        } else {
            1.0
        };
        let fired = self.skill_runtime.step(dt, &self.skill_defs);
        for (_skill_id, ev) in fired {
            match ev.kind {
                SkillEventKind::SpawnSlashArc {
                    radius,
                    start_deg,
                    end_deg,
                    color,
                    damage,
                } => {
                    self.slash_arcs.push(SlashArc2d {
                        origin: ppos,
                        inner_radius: radius * 0.45,
                        outer_radius: radius,
                        start_rad: start_deg.to_radians(),
                        end_rad: end_deg.to_radians(),
                        color,
                        age: 0.0,
                        max_age: 0.28,
                    });
                    self.slash_arcs_spawned += 1;
                    for ei in 0..self.enemies.len() {
                        if !self.enemies[ei].alive
                            || self.enemies[ei].doc.zone != self.current_map
                            || self.enemies[ei].doc.floor != self.mine_floor
                        {
                            continue;
                        }
                        let d = (self.enemies[ei].pos[0] - ppos[0])
                            .hypot(self.enemies[ei].pos[1] - ppos[1]);
                        if d <= radius + 0.6 {
                            self.apply_skill_damage_to_enemy(ei, damage, 14.0, true);
                        }
                    }
                }
                SkillEventKind::SpawnProjectile {
                    speed,
                    radius,
                    damage,
                    color,
                    ttl_sec,
                } => {
                    self.skill_projectiles.push(SkillProjectile2d {
                        pos: [ppos[0] + facing * 0.4, ppos[1] - 0.15],
                        vel: [facing * speed, 0.0],
                        radius,
                        damage,
                        color,
                        age: 0.0,
                        ttl_sec,
                        hit: false,
                    });
                }
                SkillEventKind::AoeBurst {
                    radius,
                    damage,
                    posture_damage,
                    color,
                } => {
                    self.skill_aoe_pulses.push(SkillAoePulse2d {
                        origin: ppos,
                        radius,
                        color,
                        age: 0.0,
                        max_age: 0.36,
                    });
                    for ei in 0..self.enemies.len() {
                        if !self.enemies[ei].alive
                            || self.enemies[ei].doc.zone != self.current_map
                            || self.enemies[ei].doc.floor != self.mine_floor
                        {
                            continue;
                        }
                        let d = (self.enemies[ei].pos[0] - ppos[0])
                            .hypot(self.enemies[ei].pos[1] - ppos[1]);
                        if d <= radius + 0.5 {
                            self.apply_skill_damage_to_enemy(ei, damage, posture_damage, true);
                        }
                    }
                }
                SkillEventKind::ApplyStatus {
                    status,
                    stacks,
                    dur_sec,
                } => {
                    self.apply_combat_status("nearest", status, stacks, dur_sec);
                }
                SkillEventKind::Hitstop { sec } => {
                    self.combat_time.trigger_hitstop(sec);
                }
                SkillEventKind::CameraShake { trauma } => {
                    self.camera2d.add_trauma(trauma);
                }
                SkillEventKind::PlaySfx { clip } => {
                    let _ = self.audio_engine.play_sfx(&clip, 0.9, 1.0);
                    self.node_script_sfx_played.push(clip);
                }
                SkillEventKind::SpawnTelegraph { radius, dur_sec } => {
                    self.telegraphs.push(Telegraph2d {
                        id: "skill_telegraph".into(),
                        enemy_id: String::new(),
                        origin: ppos,
                        shape: TelegraphShape::Circle { radius },
                        age: 0.0,
                        duration: dur_sec,
                        damage: 0,
                        executed: false,
                    });
                    self.telegraphs_shown += 1;
                }
            }
        }

        for i in 0..self.skill_projectiles.len() {
            if self.skill_projectiles[i].hit {
                continue;
            }
            self.skill_projectiles[i].pos[0] += self.skill_projectiles[i].vel[0] * dt;
            self.skill_projectiles[i].pos[1] += self.skill_projectiles[i].vel[1] * dt;
            self.skill_projectiles[i].age += dt;
            let pr_pos = self.skill_projectiles[i].pos;
            let pr_rad = self.skill_projectiles[i].radius;
            let pr_dmg = self.skill_projectiles[i].damage;
            for ei in 0..self.enemies.len() {
                if !self.enemies[ei].alive
                    || self.enemies[ei].doc.zone != self.current_map
                    || self.enemies[ei].doc.floor != self.mine_floor
                {
                    continue;
                }
                let e_rad = self.enemies[ei].doc.size[0].max(self.enemies[ei].doc.size[1]) * 0.45;
                let d = (self.enemies[ei].pos[0] - pr_pos[0])
                    .hypot(self.enemies[ei].pos[1] - pr_pos[1]);
                if d <= pr_rad + e_rad {
                    self.skill_projectiles[i].hit = true;
                    self.skill_projectiles_hit += 1;
                    self.apply_skill_damage_to_enemy(ei, pr_dmg, 16.0, true);
                    self.combat_time.trigger_hitstop(0.05);
                    break;
                }
            }
        }
        self.skill_projectiles
            .retain(|p| !p.hit && p.age < p.ttl_sec);
    }
}

/// Keep I/O, cancellation, path, metadata budget and shared tileset errors
/// outside the recoverable boundary. Only the map document itself may fail.
/// Use the normal TileMapV2 parser after resolving its dependency explicitly.
fn optional_zone_map(source: &dyn AssetSource, path: &str) -> Result<Option<TileMapV2>, String> {
    use agp::render2d::tileset::{TileSetV2, MAX_TILESET_JSON_BYTES};

    #[derive(serde::Deserialize)]
    struct MapHeader {
        tileset: String,
    }

    let bytes = source.read_bytes(path)?;
    if bytes.len() > MAX_TILESET_JSON_BYTES {
        return Err(format!("tilemap_v2.budget: {path} exceeds 4MiB"));
    }
    let Ok(header) = serde_json::from_slice::<MapHeader>(&bytes) else {
        return Ok(None);
    };
    if !is_safe_relative(&header.tileset) {
        return Err(format!("game2d.zone: unsafe tileset path {:?}", header.tileset));
    }
    let tileset = TileSetV2::load_from_source(source, &header.tileset)?;
    Ok(TileMapV2::from_json_bytes(&bytes, tileset).ok())
}

fn add_map_and_prop_colliders(
    physics: &mut PhysicsWorld2d,
    map: &TileMapV2,
    props: &[PropDoc],
    atlas_images: &BTreeMap<String, ImageData>,
) -> Result<(usize, usize, BTreeMap<String, [f32; 2]>), String> {
    let mut groups: BTreeMap<(i32, i32), Vec<[i32; 2]>> = BTreeMap::new();
    let mut raw_solid_tiles = 0usize;
    let ([min_cx, min_cy], [max_cx, max_cy]) = find_occupied_bounds(map);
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
    let mut autobump_footprints = BTreeMap::new();
    for prop in props {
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
    Ok((raw_solid_tiles, merged_collider_count, autobump_footprints))
}

pub(super) fn shape_outline_polygon(pos: [f32; 2], shape: &ColliderShape2d) -> Option<Vec<[f32; 2]>> {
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

pub(super) fn build_dummy_wav_bytes(sample_rate: u32, num_samples: usize) -> Vec<u8> {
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

pub(super) fn find_occupied_bounds(map: &TileMapV2) -> ([i32; 2], [i32; 2]) {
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

pub(super) fn parse_slot_index(id: &str) -> Option<usize> {
    if let Some(rest) = id.strip_prefix("bag_") {
        return rest.parse::<usize>().ok();
    }
    if let Some(rest) = id.strip_prefix("hotbar_") {
        return rest.parse::<usize>().ok();
    }
    None
}
