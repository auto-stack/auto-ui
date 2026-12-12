//! 2D rendering helpers: glyph-atlas text (fontdue) and 3/4 oblique Y-sort
//! sprite pipeline on top of the wgpu foundation. Shapes/colored quads live in
//! `renderer::QuadPipeline`.

pub mod anim2d;
pub mod autobump;
pub mod autotile;
pub mod camera2d;
pub mod lighting2d;
pub mod oblique2d;
pub mod particles2d;
pub mod projection;
pub mod sprite_fx;
pub mod text;
pub mod tilemap;
pub mod tilemap_gpu;
pub mod tilemap_v2;
pub mod tileset;

pub use anim2d::{
    AnimClipDef, AnimNotifyDef, AnimNotifyEvent, AnimSample, FacingDir, PaperDollLayer,
    PaperDollRig, PaperDollSlot, SpriteAnimGraph,
};
pub use autobump::{
    autobump_rect, merge_solid_cells, AutoBumpConfig, AutoBumpMode, AutoBumpResult, BumpShape,
};
pub use autotile::{blob47_index, blob47_mask, cardinal_mask, dirty_neighborhood, solve_cell};
pub use camera2d::Camera2d;
pub use lighting2d::{evaluate_light_at, CanvasModulate, Lighting2dPass, PointLight2d};
pub use oblique2d::{
    Oblique2dRenderer, ObliqueFrame, ObliqueSprite, SpriteAnimClip, YSortedSprite,
};
pub use particles2d::{Particle2d, ParticleEmitter2d, ParticleEmitterConfig, ParticlePreset};
pub use projection::{GridLayout, GridProjection};
pub use sprite_fx::{SpriteBlendMode, SpriteEffect, SpriteFxCmd, SpriteFxPipeline};
pub use text::{GlyphQuad, TextRenderer};
pub use tilemap_v2::{
    LayerPass, TileCellV2, TileLayerV2, TileMapV2, TileMapV2Camera, TileMapV2Entity,
    TileMapV2Renderer,
};
pub use tileset::{
    AutoTileMode, AutoTileRule, PropValue, TerrainDef, TerrainSetDef, TileDef, TileSetAtlas,
    TileSetV2,
};
