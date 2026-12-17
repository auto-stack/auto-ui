//! 2D rendering helpers: glyph-atlas text (fontdue) and 3/4 oblique Y-sort
//! sprite pipeline on top of the wgpu foundation. Shapes/colored quads live in
//! `renderer::QuadPipeline`.

pub mod anim2d;
pub mod autobump;
pub mod autotile;
pub mod camera2d;
pub mod canvas_batch;
pub mod canvas_material2d;
pub mod chunk_stream;
pub mod compositor2d;
pub mod gpu_particles2d;
pub mod lighting2d;
pub mod lit_sprite2d;
pub mod oblique2d;
pub mod particles2d;
pub mod postfx2d;
pub mod primitives2d;
pub mod projection;
pub mod sdf2d;
pub mod skeleton2d;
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
pub use camera2d::{
    compute_stretch_viewport, Camera2d, StretchAspect2d, StretchMode2d, StretchViewportResult,
};
pub use canvas_batch::{CanvasBatch2d, CanvasBatchKey, CanvasBatchStats, CanvasBatcher2d, CanvasItem2d};
pub use canvas_material2d::{
    CanvasMaterial2D, CanvasMaterialCmd, CanvasMaterialPreset, CanvasMaterialSource,
};
pub use chunk_stream::{ChunkCoord, ChunkStreamConfig, ChunkStreamDelta, ChunkStreamer2d};
pub use compositor2d::{
    scatter_foliage_grid, sort_canvas_layers, BackBufferCopy2d, CanvasGroup2dConfig,
    CanvasGroup2dPass, CanvasLayer2d, MultiMesh2dInstance, MultiMesh2dPipeline,
    MAX_MULTIMESH_2D_INSTANCES,
};
pub use gpu_particles2d::{GpuParticlePreset, GpuParticles2dConfig, GpuParticles2dSystem};
pub use lighting2d::{
    evaluate_light_at, evaluate_light_with_shadows, ray_segment_occluded, shadow_visibility_at,
    shadow_visibility_segments, CanvasModulate, DayNightCurve2D, DayNightKeyframe, DayNightSample,
    DirectionalLight2D, LightBlendMode, LightOccluder2D, Lighting2dPass, OccluderCullMode,
    PointLight2d, ShadowFilter2D, ShadowSegment2d,
};
pub use sdf2d::{evaluate_sdf_cpu, GpuSdf2dPass};
pub use lit_sprite2d::{
    evaluate_lit_surface, generate_normal_map_from_rgba, generate_pbr2d_pack,
    generate_specular_map_from_rgba, LitSprite2dCmd, LitSprite2dPipeline, Pbr2dMaterialPack,
};
pub use oblique2d::{
    Oblique2dRenderer, ObliqueFrame, ObliqueSprite, SpriteAnimClip, YSortedSprite,
};
pub use particles2d::{Particle2d, ParticleEmitter2d, ParticleEmitterConfig, ParticlePreset};
pub use postfx2d::{
    ColorGradePreset, PostFx2dConfig, PostFx2dPass, SubViewport2d, WaterReflectionRegion,
    WaterRippleImpulse,
};
pub use primitives2d::{
    ear_clip_triangulate, Line2d, NinePatchRect, ParallaxLayer2d, Polygon2d, Trail2d,
    Vector2dPipeline,
};
pub use projection::{GridLayout, GridProjection};
pub use skeleton2d::{
    Bone2d, BoneWorldPose, FabrikIk2d, Skeleton2d, SkeletonMeshDeformer2d, SkinVertex2d,
    TwoBoneIk2d,
};
pub use sprite_fx::{SpriteBlendMode, SpriteEffect, SpriteFxCmd, SpriteFxPipeline};
pub use text::{DynamicTextRenderer, GlyphQuad, RichTextRenderStyle, TextRenderer};
pub use tilemap_v2::{
    LayerPass, TileCellV2, TileLayerV2, TileMapV2, TileMapV2Camera, TileMapV2Entity,
    TileMapV2Renderer,
};
pub use tileset::{
    AutoTileMode, AutoTileRule, PropValue, SceneTileDef, TerrainDef, TerrainSetDef,
    TileAlternative, TileDef, TileSetAtlas, TileSetV2,
};
