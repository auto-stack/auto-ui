//! Standard W2D-2B 2D gameplay systems: `AStarGrid2d` pathfinding, inventory/
//! crafting/machines, world clock/seasons/warp/NPC schedule/dialogue/Save v2,
//! and AutoUI/Iced HUD components.

pub mod astar;
pub mod hud_ui;
pub mod inventory;
pub mod navmesh2d;
pub mod richtext_i18n;
pub mod world_sim;

pub use astar::AStarGrid2d;
pub use hud_ui::{Game2dHudUi, HudAction};
pub use inventory::{
    Container, CraftRecipe, CraftingBook, ItemDef, ItemQuality, ItemRegistry, ItemStack,
    MachineInstance, RecipeIngredient,
};
pub use navmesh2d::{
    NavPolygon2d, NavTri2d, NavigationLink2D, NavigationMap2d, NavigationObstacle2D,
    NavigationRegion2d, RvoAgent2d, RvoCrowd2d,
};
pub use richtext_i18n::{
    layout_rich_text, parse_bbcode, I18nTable, InlineImgRef, PositionedInlineImg,
    PositionedRichGlyph, RichTextEffect, RichTextLabelState, RichTextLayoutOutput, RichTextSpan,
    UrlHitRect,
};
pub use world_sim::{
    check_warp, load_verified, save_atomic, DialogueChoice, DialogueEffect, DialogueNode,
    DialogueSession, DialogueTree, NpcAgent, NpcScheduleEntry, SaveV2Doc, SaveV2Payload, Season,
    WarpPortal, Weather, Weekday, WorldClock, SAVE_V2_SCHEMA,
};
