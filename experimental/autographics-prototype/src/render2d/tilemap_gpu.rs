//! Tile-map batches on the existing sprite pipeline and image store.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use crate::assets::{decode_png_bytes, preflight_png, ImageData};
use crate::renderer::{
    capture::sha256_hex,
    sprite::{frame_uv, SpriteCmd, SpritePipeline, SpriteStore, SpriteTexture, MAX_SPRITES},
    GpuDevice,
};

use super::tilemap::{
    read_asset, MapError, TileLayer, TileMapAsset, TileMapFrame, TileMapStream, TileViewport,
    MAX_GPU_BUFFER_BYTES, MAX_VISIBLE_QUADS,
};

/// Source-bound CPU data, admitted before the device receives any work.
pub struct TileMapFiles {
    pub asset: Arc<TileMapAsset>,
    pub atlases: Vec<ImageData>,
}

impl TileMapFiles {
    pub fn load(root: &Path, path: &str) -> Result<Self, MapError> {
        let asset = Arc::new(TileMapAsset::load(root, path)?);
        let mut atlases = Vec::with_capacity(asset.atlases().len());
        for atlas in asset.atlases() {
            let bytes = read_asset(root, &atlas.path, super::tilemap::MAX_METADATA_BYTES)?;
            let sha = sha256_hex(&bytes);
            let header = preflight_png(&bytes)
                .map_err(|error| MapError::new("tilemap.atlas-format", error))?;
            if sha != atlas.sha256 || [header.width, header.height] != [atlas.width, atlas.height] {
                return Err(MapError::new("tilemap.atlas-identity", atlas.path.clone()));
            }
            let image = decode_png_bytes(&bytes, &sha)
                .map_err(|error| MapError::new("tilemap.atlas-format", error))?;
            atlases.push(image);
        }
        Ok(Self { asset, atlases })
    }
}

/// A sprite published by the checked graphics host at the same world Tick.
pub struct MapSprite {
    pub world: [f32; 2],
    pub size: [f32; 2],
    pub atlas: u8,
    pub tile: u8,
    pub flip: bool,
}

pub struct TileMapGpu {
    stream: TileMapStream,
    pipeline: SpritePipeline,
    store: SpriteStore,
    layers: [Vec<SpriteCmd>; 2],
    actors: Vec<SpriteCmd>,
}

/// Fully admitted draw and collision data. Dropping it keeps the accepted map.
pub struct StagedTileMap<'a> {
    map: &'a mut TileMapGpu,
    stream: TileMapStream,
    frame: Arc<TileMapFrame>,
    store: SpriteStore,
    layers: [Vec<SpriteCmd>; 2],
    actors: Vec<SpriteCmd>,
}

impl StagedTileMap<'_> {
    pub fn publish(self) -> Arc<TileMapFrame> {
        let map = self.map;
        if map.store.keys().any(|key| self.store.get(key).is_none()) {
            map.pipeline.invalidate_bind_groups();
        }
        map.stream = self.stream;
        map.store = self.store;
        map.layers = self.layers;
        map.actors = self.actors;
        self.frame
    }
}

impl TileMapGpu {
    pub fn new(gpu: &GpuDevice, format: wgpu::TextureFormat) -> Result<Self, MapError> {
        let pipeline = SpritePipeline::new_with_capacity(gpu, format, MAX_VISIBLE_QUADS)
            .map_err(|err| MapError::new("tilemap.gpu", err.to_string()))?;
        if pipeline.owned_buffer_bytes() > MAX_GPU_BUFFER_BYTES {
            return Err(MapError::new(
                "tilemap.gpu-budget",
                pipeline.owned_buffer_bytes().to_string(),
            ));
        }
        Ok(Self {
            stream: TileMapStream::default(),
            pipeline,
            store: SpriteStore::default(),
            layers: Default::default(),
            actors: Vec::new(),
        })
    }

    pub fn begin_generation(&mut self) -> Result<u64, MapError> {
        self.stream.begin_generation()
    }

    pub fn prepare(
        &self,
        asset: Arc<TileMapAsset>,
        generation: u64,
        tick: u64,
        viewport: TileViewport,
        layers: [TileLayer; 2],
    ) -> Result<Arc<TileMapFrame>, MapError> {
        self.stream
            .prepare(asset, generation, tick, viewport, layers)
    }

    pub fn publish(
        &mut self,
        gpu: &GpuDevice,
        frame: Arc<TileMapFrame>,
        atlases: &[ImageData],
    ) -> Result<Arc<TileMapFrame>, MapError> {
        self.publish_with_actors(gpu, frame, atlases, &[])
    }

    pub fn publish_with_actors(
        &mut self,
        gpu: &GpuDevice,
        frame: Arc<TileMapFrame>,
        atlases: &[ImageData],
        actors: &[MapSprite],
    ) -> Result<Arc<TileMapFrame>, MapError> {
        Ok(self
            .stage_with_actors(gpu, frame, atlases, actors)?
            .publish())
    }

    pub fn stage_with_actors(
        &mut self,
        gpu: &GpuDevice,
        frame: Arc<TileMapFrame>,
        atlases: &[ImageData],
        actors: &[MapSprite],
    ) -> Result<StagedTileMap<'_>, MapError> {
        let mut stream = self.stream.clone();
        let mut actors_next = Vec::with_capacity(actors.len().min(MAX_SPRITES));
        let mut store = self.store.staged();
        let mut layers: [Vec<SpriteCmd>; 2] = Default::default();
        let mut keep = BTreeSet::new();
        let frame = stream.publish(frame, |frame| {
            if self.pipeline.device_ordinal != Some(gpu.token().ordinal) {
                return Err(MapError::new(
                    "tilemap.device",
                    "map pipeline belongs to another device",
                ));
            }
            let descriptions = frame.asset().atlases();
            if descriptions.len() != atlases.len() {
                return Err(MapError::new(
                    "tilemap.atlas-count",
                    atlases.len().to_string(),
                ));
            }
            for (desc, image) in descriptions.iter().zip(atlases) {
                if (desc.width, desc.height) != (image.width, image.height)
                    || desc.sha256 != image.source_sha256
                    || image.byte_length() != image.width as usize * image.height as usize * 4
                {
                    return Err(MapError::new("tilemap.atlas-identity", desc.path.clone()));
                }
            }
            let min = frame.viewport().min;
            let mut used = BTreeSet::new();
            for tile in frame.tiles() {
                let index = usize::from(tile.tile.atlas);
                let desc = &descriptions[index];
                let uv = frame_uv(
                    desc.frame_rect(tile.tile.tile),
                    desc.width,
                    desc.height,
                    false,
                )
                .map_err(|err| MapError::new("tilemap.atlas-frame", err))?;
                layers[usize::from(tile.layer.layer)].push(SpriteCmd {
                    center: [0, 1].map(|axis| {
                        (i64::from(tile.cell[axis]) - i64::from(min[axis])) as f32 + 0.5
                    }),
                    size: [1.0, 1.0],
                    uv,
                    color: [1.0; 4],
                    texture: desc.sha256.clone(),
                });
                used.insert(index);
                keep.insert(desc.sha256.clone());
            }
            if actors.len() > MAX_SPRITES {
                return Err(MapError::new(
                    "tilemap.actor-budget",
                    actors.len().to_string(),
                ));
            }
            let actors = if frame.viewport().size.contains(&0) {
                &[]
            } else {
                actors
            };
            for actor in actors {
                let index = usize::from(actor.atlas);
                let desc = descriptions
                    .get(index)
                    .ok_or_else(|| MapError::new("tilemap.atlas-index", index.to_string()))?;
                if actor.world.iter().any(|v| !v.is_finite())
                    || actor.size.iter().any(|v| !v.is_finite() || *v <= 0.0)
                {
                    return Err(MapError::new("tilemap.actor", "invalid sprite geometry"));
                }
                let uv = frame_uv(
                    desc.frame_rect(actor.tile),
                    desc.width,
                    desc.height,
                    actor.flip,
                )
                .map_err(|err| MapError::new("tilemap.atlas-frame", err))?;
                actors_next.push(SpriteCmd {
                    center: [0, 1]
                        .map(|axis| (f64::from(actor.world[axis]) - f64::from(min[axis])) as f32),
                    size: actor.size,
                    uv,
                    color: [1.0; 4],
                    texture: desc.sha256.clone(),
                });
                used.insert(index);
                keep.insert(desc.sha256.clone());
            }
            store.retain(|key| keep.contains(key));
            for &index in &used {
                let image = &atlases[index];
                if let Some(old) = store.get(&image.source_sha256) {
                    if [old.width, old.height] != [image.width, image.height] {
                        return Err(MapError::new(
                            "tilemap.atlas-identity",
                            "cached atlas extent differs",
                        ));
                    }
                }
            }
            for index in used {
                let image = &atlases[index];
                store
                    .get_or_upload(gpu, &image.source_sha256, image)
                    .map_err(|err| MapError::new("tilemap.gpu-upload", err.to_string()))?;
            }
            Ok(())
        })?;
        Ok(StagedTileMap {
            map: self,
            stream,
            frame,
            store,
            layers,
            actors: actors_next,
        })
    }

    /// Activate a new generation only if both projection and GPU admission pass.
    pub fn replace(
        &mut self,
        gpu: &GpuDevice,
        files: &TileMapFiles,
        tick: u64,
        viewport: TileViewport,
        layers: [TileLayer; 2],
        actors: &[MapSprite],
    ) -> Result<(u64, Arc<TileMapFrame>), MapError> {
        let previous = self.stream.clone();
        let result = (|| {
            let generation = self.begin_generation()?;
            let candidate =
                self.prepare(Arc::clone(&files.asset), generation, tick, viewport, layers)?;
            let frame = self.publish_with_actors(gpu, candidate, &files.atlases, actors)?;
            Ok((generation, frame))
        })();
        if result.is_err() {
            self.stream = previous;
        }
        result
    }

    pub fn current(&self) -> Option<&Arc<TileMapFrame>> {
        self.stream.current()
    }

    pub fn draw_layer(
        &self,
        gpu: &GpuDevice,
        target: &wgpu::TextureView,
        layer: u8,
    ) -> Result<(), MapError> {
        let commands = self
            .layers
            .get(usize::from(layer))
            .ok_or_else(|| MapError::new("tilemap.layer", layer.to_string()))?;
        self.draw(gpu, target, commands)
    }

    pub(crate) fn draw_actors(
        &self,
        gpu: &GpuDevice,
        target: &wgpu::TextureView,
    ) -> Result<(), MapError> {
        self.draw(gpu, target, &self.actors)
    }

    fn draw(
        &self,
        gpu: &GpuDevice,
        target: &wgpu::TextureView,
        commands: &[SpriteCmd],
    ) -> Result<(), MapError> {
        let Some(frame) = self.current() else {
            return Ok(());
        };
        if commands.is_empty() {
            return Ok(());
        }
        if self.pipeline.device_ordinal != Some(gpu.token().ordinal) {
            return Err(MapError::new(
                "tilemap.device",
                "map pipeline belongs to another device",
            ));
        }
        let [width, height] = frame.viewport().size;
        self.pipeline
            .set_ortho_camera_with(gpu.queue(), 0.0, width as f32, height as f32, 0.0);
        self.pipeline
            .render_with(gpu.device(), gpu.queue(), target, commands, &self.store)
            .map_err(|err| MapError::new("tilemap.gpu-draw", err.to_string()))
    }

    pub fn stop(&mut self) -> Result<(), MapError> {
        self.stream.stop()?;
        self.layers.iter_mut().for_each(Vec::clear);
        self.actors.clear();
        self.store.retain(|_| false);
        self.pipeline.invalidate_bind_groups();
        Ok(())
    }

    pub fn resident_textures(&self) -> usize {
        self.store.len()
    }

    pub fn pin_texture(&self, sha256: &str) -> Option<Arc<SpriteTexture>> {
        self.store.get(sha256).cloned()
    }

    pub fn created_textures(&self) -> u64 {
        self.store.created
    }

    pub fn owned_buffer_bytes(&self) -> u64 {
        self.pipeline.owned_buffer_bytes()
    }

    pub fn device_ordinal(&self) -> Option<u64> {
        self.pipeline.device_ordinal
    }
}
