//! Standard W2D-2B 2D gameplay systems: `AStarGrid2d` pathfinding, inventory/
//! crafting/machines, world clock/seasons/warp/NPC schedule/dialogue/Save v2,
//! and AutoUI/Iced HUD components.

pub mod action_timeline;
pub mod astar;
pub mod balance_sim;
pub mod combat2d;
pub mod cooking_buffs;
pub mod festival;
pub mod hud_ui;
pub mod inventory;
pub mod livestock;
pub mod navmesh2d;
pub mod richtext_i18n;
pub mod rpg_content;
pub mod ui_layout;
pub mod ui_menu;
pub mod world_sim;

pub use action_timeline::{
    ActionFrameSample2d, ActionStepResult2d, ActionTimelineClip2d, ActionTimelinePlayer2d,
    ActionVfxCue2d, ActionVfxKind, AfterimageSpawnCmd2d, BonePoseKey2d, BonePoseTrack2d,
    BoxKeyframe2d, CombatBoxTrack2d, FrameWindow2d, RootMotionKey2d, RootMotionTrack2d,
    SlashRibbonSpawnCmd2d, WeaponTrailSampleCmd2d,
};
pub use astar::AStarGrid2d;
pub use balance_sim::{
    run_combat_monte_carlo, run_economy_sim, BalanceColumnSchema, BalanceCurve2d, BalanceFieldType,
    BalanceTable2d, BalanceTableSchema, CombatSimActor, CombatSimConfig, CombatSimReport,
    CurveFormula, EconomyDaySample, EconomySimConfig, EconomySimReport, EconomySourceSink,
};
pub use combat2d::{
    aabb_overlap, combat_box_world_aabb, step_enemy_combat_ai, ActionCombatController,
    ActionMoveDef, Afterimage2d, CombatBox2d, CombatBoxKind, CombatTimeController, DamageRequest,
    DamageResult, EnemyAiState, EnemyCombatProfile, SlashArc2d, StatBlock2d, StatusEffectInstance,
    StatusEffectKind, Telegraph2d, TelegraphShape, resolve_damage,
};
pub use cooking_buffs::{
    ActiveBuff2d, ArtisanStation, ArtisanWorkshop, BuffKind2d, BuffTracker2d, CookedOutcome,
    CookingBook, CookingRecipe,
};
pub use festival::{
    FairCategory, FairDisplaySlot, FairJudgment, FairRank, FestivalBook, FestivalDef,
};
pub use hud_ui::{Game2dHudUi, HudAction};
pub use inventory::{
    ConsumableEffect2d, Container, CraftRecipe, CraftingBook, ItemCategory, ItemDef, ItemQuality,
    ItemRegistry, ItemStack, MachineInstance, RecipeIngredient,
};
pub use livestock::{AnimalDef, AnimalInstance, AnimalSpecies, LivestockBook, PetResult};
pub use navmesh2d::{
    NavPolygon2d, NavTri2d, NavigationLink2D, NavigationMap2d, NavigationObstacle2D,
    NavigationRegion2d, RvoAgent2d, RvoCrowd2d,
};
pub use richtext_i18n::{
    layout_rich_text, parse_bbcode, I18nTable, InlineImgRef, PositionedInlineImg,
    PositionedRichGlyph, RichTextEffect, RichTextLabelState, RichTextLayoutOutput, RichTextSpan,
    UrlHitRect,
};
pub use rpg_content::{
    AiDialogueAssistant, DialogueCondition, DialogueGraph2d, DialogueGraphChoice,
    DialogueGraphEffect, DialogueGraphNode, DialogueGraphRunner, EquipSlot, EquipmentItemDef,
    EquipmentLoadout2d, ItemAffix, ItemRarity, LootDropResult, LootEntry2d, LootRoller2d,
    LootTable2d, PortraitEmotion, QuestBranchRule, QuestDagDef, QuestDagState, QuestDagTracker,
    QuestObjectiveDef, QuestStageDef, SetBonusDef, SkillEventKind, SkillRuntimeState,
    SkillTimelineDef, SkillTimelineEvent,
};
pub use ui_layout::{
    AnchorPreset, ControlKind2d, ControlNode2d, FocusMode2d, SizeFlags2d, StyleBox2d, TextAlign2d,
    UiLayoutResult, UiRect2d, UiSpriteDraw, UiTextDraw, UiTheme2d, UiTree2d,
};
pub use ui_menu::{
    list_save_slots, save_slot_path, FishingMiniGame, FishingPhase, FriendshipBook, GiftPreference,
    GiftResult, MenuScreenKind, NpcRelationship, QuestEntry, QuestLog, SaveSlotSummary, UiFocusNav,
};
pub use world_sim::{
    check_warp, load_verified, save_atomic, DialogueChoice, DialogueEffect, DialogueNode,
    DialogueSession, DialogueTree, NpcAgent, NpcScheduleEntry, SaveV2Doc, SaveV2Payload, Season,
    WarpPortal, Weather, Weekday, WorldClock, SAVE_V2_SCHEMA,
};
