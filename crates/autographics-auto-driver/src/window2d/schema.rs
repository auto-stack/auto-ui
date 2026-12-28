//! Serialization schemas for `Window2dSession` (`age.game2d/1` & `age.game2d/2`).

use serde::{Deserialize, Serialize};

use super::*;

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
fn default_uv_full() -> [f32; 4] {
    [0.0, 0.0, 1.0, 1.0]
}
fn default_skin_falloff() -> f32 {
    2.0
}

#[derive(Clone, Debug, Deserialize)]
pub struct SkinnedMeshVertexDoc {
    pub rest_pos: [f32; 2],
    #[serde(default)]
    pub uv: [f32; 2],
    #[serde(default = "default_white4_arr")]
    pub color: [f32; 4],
    pub bone_indices: Vec<usize>,
    pub weights: Vec<f32>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SkinnedAutoGridDoc {
    pub origin: [f32; 2],
    pub size: [f32; 2],
    pub cols: usize,
    pub rows: usize,
    #[serde(default = "default_uv_full")]
    pub uv_rect: [f32; 4],
    #[serde(default = "default_skin_falloff")]
    pub falloff: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SkinnedAutoPolygonDoc {
    pub outline: Vec<[f32; 2]>,
    #[serde(default = "default_uv_full")]
    pub uv_bounds: [f32; 4],
    #[serde(default = "default_skin_falloff")]
    pub falloff: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SkinnedMesh2dDoc {
    pub id: String,
    pub skeleton_id: String,
    #[serde(default)]
    pub atlas: Option<String>,
    #[serde(default)]
    pub vertices: Vec<SkinnedMeshVertexDoc>,
    #[serde(default)]
    pub indices: Vec<u32>,
    #[serde(default)]
    pub auto_grid: Option<SkinnedAutoGridDoc>,
    #[serde(default)]
    pub auto_polygon: Option<SkinnedAutoPolygonDoc>,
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
    #[serde(default)]
    pub occlusion_fade: bool,
    #[serde(default)]
    pub cast_sun_shadow: bool,
    #[serde(default)]
    pub shadow: Option<Shadow2d>,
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
pub struct AutoScriptModuleDoc {
    pub id: String,
    pub path: String,
}

fn default_script_entry_module() -> String {
    "app::main".into()
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct NodeScript2dBinding {
    pub node_name: String,
    #[serde(default)]
    pub script: Option<String>,
    #[serde(default)]
    pub on_ready: Option<String>,
    #[serde(default)]
    pub on_update: Option<String>,
    #[serde(default)]
    pub on_signal: Option<String>,
    #[serde(default)]
    pub on_ui_action: Option<String>,
    /// Receives `event=tile_click:X,Y;` for unhandled clicks on the map grid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_tile_click: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_fixed_command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_fixed_tick: Option<String>,
    #[serde(default)]
    pub on_interact: Option<String>,
    #[serde(default)]
    pub on_timer: Option<String>,
    #[serde(default)]
    pub on_area_enter: Option<String>,
    #[serde(default)]
    pub on_area_exit: Option<String>,
    #[serde(default)]
    pub exports: BTreeMap<String, f32>,
    #[serde(default)]
    pub typed_ffi: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Zone2dDoc {
    pub tilemap: String,
    /// Isolate malformed tilemap content for a non-initial destination.
    #[serde(default)]
    pub optional: bool,
    /// Opt in to a bounded pointer camera for ordinary (non-fixed) sessions.
    #[serde(default)]
    pub browse_camera: bool,
    #[serde(default)]
    pub environment: Option<Environment2d>,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub spawn: Option<[f32; 2]>,
    #[serde(default)]
    pub props: Vec<PropDoc>,
    #[serde(default)]
    pub lights: Vec<PointLight2d>,
    #[serde(default)]
    pub ambient: Option<[f32; 3]>,
    #[serde(default)]
    pub clear_color: Option<[f64; 4]>,
    #[serde(default)]
    pub bgm_layer: Option<String>,
    #[serde(default)]
    pub camera_bounds: Option<[f32; 4]>,
    #[serde(default)]
    pub camera_zoom: Option<f32>,
    #[serde(default)]
    pub warps: Vec<WarpPortal>,
    #[serde(default)]
    pub indoor: bool,
    #[serde(default)]
    pub water_regions: Option<Vec<agp::render2d::postfx2d::WaterReflectionRegion>>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ItemIconDoc {
    pub atlas: String,
    pub rect: [u32; 4],
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CropDefDoc {
    pub id: String,
    pub seed_item: String,
    pub harvest_item: String,
    #[serde(default = "default_one_u32_p7")]
    pub days_per_stage: u32,
    pub atlas: String,
    pub stages: Vec<[u32; 4]>,
    #[serde(default)]
    pub sell_gold: u64,
}

fn default_one_u32_p7() -> u32 {
    1
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FarmPlotInitDoc {
    pub zone: String,
    pub tx: i32,
    pub ty: i32,
    #[serde(default)]
    pub crop_id: Option<String>,
    #[serde(default)]
    pub stage: usize,
    #[serde(default)]
    pub watered: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ShopItemDoc {
    pub item_id: String,
    pub buy_price: u64,
    #[serde(default)]
    pub sell_price: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NpcFriendshipInitDoc {
    pub npc_id: String,
    pub display_name: String,
    #[serde(default)]
    pub loved: Vec<String>,
    #[serde(default)]
    pub liked: Vec<String>,
    #[serde(default)]
    pub disliked: Vec<String>,
    #[serde(default)]
    pub portrait_atlas: Option<String>,
    #[serde(default)]
    pub portrait_rect: Option<[u32; 4]>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Enemy2dDoc {
    pub id: String,
    pub name: String,
    pub zone: String,
    pub pos: [f32; 2],
    pub atlas: String,
    pub rect: [u32; 4],
    pub size: [f32; 2],
    #[serde(default = "default_enemy_hp")]
    pub max_hp: i32,
    #[serde(default = "default_enemy_speed")]
    pub speed: f32,
    #[serde(default = "default_enemy_aggro")]
    pub aggro_radius: f32,
    #[serde(default)]
    pub loot_item: String,
    #[serde(default)]
    pub loot_gold: u64,
    #[serde(default = "default_one_u32_p7")]
    pub floor: u32,
    #[serde(default)]
    pub combat_profile: Option<EnemyCombatProfile>,
    #[serde(default)]
    pub stats: Option<StatBlock2d>,
}

fn default_enemy_hp() -> i32 {
    50
}
fn default_enemy_speed() -> f32 {
    1.4
}
fn default_enemy_aggro() -> f32 {
    5.5
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LivestockInitDoc {
    pub id: String,
    pub def_id: String,
    pub name: String,
    pub zone: String,
    pub pos: [f32; 2],
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArtisanStationDoc {
    pub id: String,
    pub label: String,
    pub zone: String,
    pub pos: [f32; 2],
    pub input_item: String,
    pub output_item: String,
    pub process_hours: f32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AutoScript2dConfig {
    #[serde(default)]
    pub modules: Vec<AutoScriptModuleDoc>,
    #[serde(default = "default_script_entry_module")]
    pub entry_module: String,
    #[serde(default)]
    pub extra_entries: Vec<String>,
    #[serde(default)]
    pub initial_state: BTreeMap<String, f32>,
    #[serde(default)]
    pub interact_replace_tile: Option<u32>,
    #[serde(default)]
    pub node_scripts: Vec<NodeScript2dBinding>,
}

fn default_minimap_rect() -> [f32; 4] {
    [1068.0, 14.0, 196.0, 136.0]
}

fn default_true_bool() -> bool {
    true
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Minimap2dConfig {
    #[serde(default = "default_true_bool")]
    pub enabled: bool,
    /// Draw terrain and landmarks using the same logical canvas as the HUD.
    #[serde(default)]
    pub illustrated: bool,
    #[serde(default = "default_minimap_rect")]
    pub anchor_px: [f32; 4],
    #[serde(default = "default_true_bool")]
    pub show_enemies: bool,
    #[serde(default = "default_true_bool")]
    pub show_npcs: bool,
    #[serde(default = "default_true_bool")]
    pub show_plots: bool,
    #[serde(default = "default_true_bool")]
    pub show_nodes: bool,
}

impl Default for Minimap2dConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            illustrated: false,
            anchor_px: default_minimap_rect(),
            show_enemies: true,
            show_npcs: true,
            show_plots: true,
            show_nodes: true,
        }
    }
}

fn default_sun_shadow_dir() -> [f32; 2] {
    [0.45, 0.25]
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Game2dProjectDoc {
    #[serde(default)]
    pub simulation: Option<Simulation2dConfig>,
    pub schema: String,
    pub title: String,
    #[serde(default)]
    pub environment: Option<Environment2d>,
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
    pub multimesh_wind: Option<[f32; 2]>,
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
    pub ik_stacks: Vec<IkConstraintStack2d>,
    #[serde(default)]
    pub action_clips: Vec<ActionTimelineClip2d>,
    #[serde(default)]
    pub render_baked_tile_overlays: bool,
    #[serde(default)]
    pub auto_scripts: Option<AutoScript2dConfig>,
    #[serde(default)]
    pub ui_tree: Option<agp::gameplay2d::UiTree2d>,
    #[serde(default)]
    pub ui_tree_file: Option<String>,
    #[serde(default)]
    pub stretch_mode: Option<StretchMode2d>,
    #[serde(default)]
    pub stretch_aspect: Option<StretchAspect2d>,
    #[serde(default)]
    pub base_viewport: Option<[u32; 2]>,
    #[serde(default)]
    pub chunk_stream: Option<ChunkStreamConfig>,
    #[serde(default)]
    pub layered_bgm: Vec<BgmLayerSpec>,
    #[serde(default)]
    pub extra_atlases: BTreeMap<String, String>,
    #[serde(default)]
    pub zones: BTreeMap<String, Zone2dDoc>,
    #[serde(default)]
    pub animal_defs: Vec<AnimalDef>,
    #[serde(default)]
    pub livestock: Vec<LivestockInitDoc>,
    #[serde(default)]
    pub artisan_stations: Vec<ArtisanStationDoc>,
    #[serde(default)]
    pub cooking_recipes: Vec<CookingRecipe>,
    #[serde(default)]
    pub festivals: Vec<FestivalDef>,
    #[serde(default)]
    pub item_categories: BTreeMap<String, FairCategory>,
    #[serde(default)]
    pub initial_stamina: Option<f32>,
    #[serde(default)]
    pub initial_hp: Option<i32>,
    #[serde(default)]
    pub initial_season: Option<String>,
    #[serde(default)]
    pub living_world: bool,
    #[serde(default)]
    pub world_art: world_art::WorldArt,
    #[serde(default)]
    pub trades: Option<trades::Catalog>,
    #[serde(default)]
    pub initial_day: Option<u32>,
    #[serde(default)]
    pub sound_assets: BTreeMap<String, String>,
    #[serde(default)]
    pub item_icons: BTreeMap<String, ItemIconDoc>,
    #[serde(default)]
    pub animal_icons: BTreeMap<String, ItemIconDoc>,
    #[serde(default)]
    pub crop_defs: Vec<CropDefDoc>,
    #[serde(default)]
    pub initial_plots: Vec<FarmPlotInitDoc>,
    #[serde(default)]
    pub save_dir: Option<String>,
    #[serde(default)]
    pub shop_catalog: Vec<ShopItemDoc>,
    #[serde(default)]
    pub npc_friendships: Vec<NpcFriendshipInitDoc>,
    #[serde(default)]
    pub quests: Vec<QuestEntry>,
    #[serde(default)]
    pub enemies: Vec<Enemy2dDoc>,
    #[serde(default)]
    pub minimap: Option<Minimap2dConfig>,
    #[serde(default)]
    pub sandbox_scripts: bool,
    #[serde(default)]
    pub initial_kv: BTreeMap<String, String>,
    #[serde(default)]
    pub multimesh_atlas: Option<String>,
    #[serde(default)]
    pub sfx_pools: BTreeMap<String, SfxRandomizerPool>,
    #[serde(default)]
    pub surface_audio: BTreeMap<String, String>,
    #[serde(default = "default_sun_shadow_dir")]
    pub sun_shadow_dir: [f32; 2],
    #[serde(default)]
    pub combat_moves: BTreeMap<String, ActionMoveDef>,
    #[serde(default)]
    pub player_stats: Option<StatBlock2d>,
    #[serde(default)]
    pub dialogue_graphs: BTreeMap<String, DialogueGraph2d>,
    #[serde(default)]
    pub quest_dags: Vec<QuestDagDef>,
    #[serde(default)]
    pub skills: Vec<SkillTimelineDef>,
    #[serde(default)]
    pub equipment_catalog: Vec<EquipmentItemDef>,
    #[serde(default)]
    pub equipment_sets: Vec<SetBonusDef>,
    #[serde(default)]
    pub loot_tables: Vec<LootTable2d>,
    #[serde(default)]
    pub affix_pool: Vec<ItemAffix>,
    #[serde(default)]
    pub balance_curves: BTreeMap<String, BalanceCurve2d>,
    #[serde(default)]
    pub combat_sim_presets: BTreeMap<String, CombatSimConfig>,
    #[serde(default)]
    pub economy_sim_presets: BTreeMap<String, EconomySimConfig>,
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
    WorldPointer { event: WorldPointer },
    QueueCommand(FixedCommand),
    AdvanceTicks { steps: u64 },
    Pause,
    Resume,
    SingleStep,
    ResetSession,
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
    ScriptStep {
        dx: f32,
        dy: f32,
        steps: u32,
        #[serde(default = "default_dt")]
        dt: f32,
    },
    ScriptInteract {
        #[serde(default)]
        target_tile: Option<[i32; 2]>,
    },
    ScriptCall {
        func: String,
        #[serde(default)]
        args_i32: Vec<i32>,
        #[serde(default)]
        args_f32: Vec<f32>,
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
    /// Sample a trade pose and its effects without touching inventory or progression.
    PreviewTrade {
        key: String,
        tier: usize,
        direction: FacingDir,
        time: f32,
    },
    UiFocusMove {
        dir: [i32; 2],
    },
    UiConfirm,
    UiClick {
        px: [f32; 2],
    },
    UiSetText {
        id: String,
        text: String,
    },
    UiSetProgress {
        id: String,
        value: f32,
    },
    UiSetVisible {
        id: String,
        visible: bool,
    },
    SetViewport {
        width: u32,
        height: u32,
    },
    SetStretchMode {
        mode: StretchMode2d,
        aspect: StretchAspect2d,
    },
    SetBgmLayers {
        targets: BTreeMap<String, f32>,
        fade_sec: f32,
    },
    StepBgm {
        dt: f32,
        steps: u32,
    },
    RunBatchBenchmark {
        sprite_count: usize,
        atlas_count: usize,
    },
    DispatchUiAction {
        action: String,
    },
    TriggerNodeInteract {
        #[serde(default)]
        arg: Option<String>,
    },
    WarpZone {
        zone: String,
        #[serde(default)]
        spawn: Option<[f32; 2]>,
    },
    SelectHotbar {
        slot: usize,
    },
    SetSeason {
        season: Season,
    },
    #[serde(alias = "set_weather")]
    StepWeather {
        weather: Weather,
    },
    TriggerFadeWarp {
        zone: String,
        #[serde(default)]
        spawn: Option<[f32; 2]>,
    },
    StepFishing {
        hold_reel: bool,
        steps: u32,
        #[serde(default = "default_dt")]
        dt: f32,
    },
    MeleeSwing {
        damage: i32,
        range: f32,
    },
    UiScroll {
        px: [f32; 2],
        delta_y: f32,
    },
    UiTypeText {
        text: String,
    },
    UiDragDrop {
        from_px: [f32; 2],
        to_px: [f32; 2],
    },
    UiHover {
        px: [f32; 2],
    },
    SetMinimapEnabled {
        enabled: bool,
    },
    SetIkTarget {
        skeleton_id: String,
        constraint_id: String,
        target: [f32; 2],
        #[serde(default)]
        weight: Option<f32>,
    },
    PlayActionClip {
        clip_id: String,
        #[serde(default = "default_bend_sign")]
        facing_x: f32,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fixed: Option<FixedReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub builder: Option<super::BuilderHud>,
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
    pub script_loaded: bool,
    pub script_module_count: usize,
    pub script_entry_count: usize,
    pub script_ticks: u64,
    pub script_state: BTreeMap<String, f32>,
    pub script_commands_executed: usize,
    pub script_call_results: BTreeMap<String, f32>,
    #[serde(default)]
    pub ui_actions_triggered: Vec<String>,
    #[serde(default)]
    pub ui_focused_id: Option<String>,
    #[serde(default)]
    pub node_script_exports: BTreeMap<String, BTreeMap<String, f32>>,
    #[serde(default)]
    pub node_script_commands_executed: usize,
    #[serde(default)]
    pub node_script_sfx_played: Vec<String>,
    #[serde(default)]
    pub node_script_banner: String,
    #[serde(default)]
    pub stretch_render_rect: [f32; 4],
    #[serde(default)]
    pub stretch_letterboxed: bool,
    #[serde(default)]
    pub batch_items_submitted: usize,
    #[serde(default)]
    pub batch_draw_calls: usize,
    #[serde(default)]
    pub batch_savings_ratio: f32,
    #[serde(default)]
    pub active_streamed_chunks: usize,
    #[serde(default)]
    pub bgm_layer_weights: BTreeMap<String, f32>,
    #[serde(default)]
    pub zone_count: usize,
    #[serde(default)]
    pub visited_zones: Vec<String>,
    #[serde(default)]
    pub season: String,
    #[serde(default)]
    pub day: u32,
    #[serde(default)]
    pub stamina: f32,
    #[serde(default)]
    pub player_hp: i32,
    #[serde(default)]
    pub player_max_hp: i32,
    #[serde(default)]
    pub items_consumed: usize,
    #[serde(default)]
    pub pass_outs: usize,
    #[serde(default)]
    pub selected_bag_slot: usize,
    #[serde(default)]
    pub is_dusk: bool,
    #[serde(default)]
    pub livestock_count: usize,
    #[serde(default)]
    pub livestock_collected: usize,
    #[serde(default)]
    pub artisan_station_count: usize,
    #[serde(default)]
    pub artisan_collected: usize,
    #[serde(default)]
    pub cooked_dishes_count: usize,
    #[serde(default)]
    pub active_buff_speed_mult: f32,
    #[serde(default)]
    pub last_fair_score: u32,
    #[serde(default)]
    pub last_fair_rank: String,
    #[serde(default)]
    pub festival_star_tokens: u32,
    #[serde(default)]
    pub weather: String,
    #[serde(default)]
    pub hotbar_slot: usize,
    #[serde(default)]
    pub farm_plots_count: usize,
    #[serde(default)]
    pub farm_harvested_count: usize,
    #[serde(default)]
    pub shipping_bin_value: u64,
    #[serde(default)]
    pub floating_texts_spawned: usize,
    #[serde(default)]
    pub sounds_loaded: usize,
    #[serde(default)]
    pub disk_save_path: Option<String>,
    #[serde(default)]
    pub npc_hearts: BTreeMap<String, u8>,
    #[serde(default)]
    pub quests_completed: usize,
    #[serde(default)]
    pub quests_claimed: usize,
    #[serde(default)]
    pub shop_transactions: usize,
    #[serde(default)]
    pub dialogue_lines_shown: usize,
    #[serde(default)]
    pub fish_caught_count: usize,
    #[serde(default)]
    pub fishing_phase: String,
    #[serde(default)]
    pub enemies_defeated: usize,
    #[serde(default)]
    pub loot_collected_count: usize,
    #[serde(default)]
    pub mine_floor: u32,
    #[serde(default)]
    pub script_kv: BTreeMap<String, String>,
    #[serde(default)]
    pub last_script_error: Option<String>,
    #[serde(default)]
    pub script_error_count: usize,
    #[serde(default)]
    pub minimap_rendered: bool,
    #[serde(default)]
    pub unified_ysort_items: usize,
    #[serde(default)]
    pub ui_drag_swaps: usize,
    #[serde(default)]
    pub fixed_ticks: u64,
    #[serde(default)]
    pub timers_fired: usize,
    #[serde(default)]
    pub dynamic_lights_count: usize,
    #[serde(default)]
    pub node_kinematics_hits: usize,
    #[serde(default)]
    pub signals_bridged_to_scripts: usize,
    #[serde(default)]
    pub audio_bus_volumes: BTreeMap<String, f64>,
    #[serde(default)]
    pub spatial_sfx_played: usize,
    #[serde(default)]
    pub platformer_active: bool,
    #[serde(default)]
    pub water_ripples_active: usize,
    #[serde(default)]
    pub foliage_culled_drawn: usize,
    #[serde(default)]
    pub occluded_props_count: usize,
    #[serde(default)]
    pub active_lut_preset: String,
    #[serde(default)]
    pub fog_density: f32,
    #[serde(default)]
    pub bgm_duck_gain: f32,
    #[serde(default)]
    pub randomized_sfx_played: usize,
    #[serde(default)]
    pub surface_sfx_played: usize,
    #[serde(default)]
    pub hitstop_triggers: usize,
    #[serde(default)]
    pub active_time_scale: f32,
    #[serde(default)]
    pub combo_count: usize,
    #[serde(default)]
    pub max_combo_count: usize,
    #[serde(default)]
    pub parry_count: usize,
    #[serde(default)]
    pub perfect_dodges: usize,
    #[serde(default)]
    pub crit_hits: usize,
    #[serde(default)]
    pub telegraphs_shown: usize,
    #[serde(default)]
    pub afterimages_spawned: usize,
    #[serde(default)]
    pub slash_arcs_spawned: usize,
    #[serde(default)]
    pub active_statuses: Vec<String>,
    #[serde(default)]
    pub staggered_enemies: usize,
    #[serde(default)]
    pub dialogue_graph_nodes_visited: usize,
    #[serde(default)]
    pub dialogue_graph_active_emotion: Option<String>,
    #[serde(default)]
    pub dialogue_graph_last_voice: Option<String>,
    #[serde(default)]
    pub quest_dag_active_stage: BTreeMap<String, String>,
    #[serde(default)]
    pub quest_dag_completed_count: usize,
    #[serde(default)]
    pub quest_dag_waypoints_rendered: usize,
    #[serde(default)]
    pub skills_cast_count: usize,
    #[serde(default)]
    pub skill_projectiles_hit: usize,
    #[serde(default)]
    pub equipped_items: Vec<String>,
    #[serde(default)]
    pub active_set_bonuses: Vec<String>,
    #[serde(default)]
    pub effective_attack: i32,
    #[serde(default)]
    pub effective_defense: i32,
    #[serde(default)]
    pub loot_rolls_count: usize,
    #[serde(default)]
    pub loot_pity_triggers: usize,
    #[serde(default)]
    pub loot_dropped_items: Vec<String>,
    #[serde(default)]
    pub balance_curves_evaluated: usize,
    #[serde(default)]
    pub combat_sim_trials_run: u32,
    #[serde(default)]
    pub combat_sim_last_win_rate: f32,
    #[serde(default)]
    pub combat_sim_last_avg_ttk: f32,
    #[serde(default)]
    pub combat_sim_alerts: Vec<String>,
    #[serde(default)]
    pub economy_sim_days_run: u32,
    #[serde(default)]
    pub economy_sim_final_gold: f32,
    #[serde(default)]
    pub economy_sim_alerts: Vec<String>,
    #[serde(default)]
    pub script3_state_keys: usize,
    #[serde(default)]
    pub script3_active_coros: usize,
    #[serde(default)]
    pub script3_calls_executed: usize,
    // Phase 17: 4-Bone Skinning, IK Stacks & Frame-Data Action Timeline metrics
    #[serde(default)]
    pub ik_stacks_solved: usize,
    #[serde(default)]
    pub ik_max_err: f32,
    #[serde(default)]
    pub skinned_4bone_verts: usize,
    #[serde(default)]
    pub action_clips_played: usize,
    #[serde(default)]
    pub root_motion_distance: f32,
    #[serde(default)]
    pub action_vfx_cues_fired: usize,
    #[serde(default)]
    pub action_hitbox_hits: usize,
}
