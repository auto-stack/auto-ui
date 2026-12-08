//! 2D rendering helpers: glyph-atlas text (fontdue) and 3/4 oblique Y-sort
//! sprite pipeline on top of the wgpu foundation. Shapes/colored quads live in
//! `renderer::QuadPipeline`.

pub mod oblique2d;
pub mod text;
pub mod tilemap;
pub mod tilemap_gpu;

pub use oblique2d::{
    Oblique2dRenderer, ObliqueFrame, ObliqueSprite, SpriteAnimClip, YSortedSprite,
};
pub use text::{GlyphQuad, TextRenderer};
