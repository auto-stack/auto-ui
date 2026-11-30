//! 2D rendering helpers: glyph-atlas text (fontdue) on top of the wgpu
//! foundation. Shapes/colored quads live in `renderer::QuadPipeline`.

pub mod text;
pub mod tilemap;
pub mod tilemap_gpu;

pub use text::{GlyphQuad, TextRenderer};
