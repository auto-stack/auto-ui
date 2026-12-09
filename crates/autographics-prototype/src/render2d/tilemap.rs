//! Bounded tile-map asset, shared by draw and collision projection.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Display};
use std::fs::File;
use std::io::Read;
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

use serde::Deserialize;
use serde_json::value::RawValue;
use sha2::{Digest, Sha256};

pub const CHUNK_EDGE: i32 = 16;
pub const MAP_EDGE: i32 = 64;
const LAYERS: u8 = 2;
const CELLS_PER_CHUNK: usize = (CHUNK_EDGE * CHUNK_EDGE) as usize;
const CHUNKS_PER_EDGE: usize = (MAP_EDGE / CHUNK_EDGE) as usize;
const ATLAS_GRID: u32 = 16;
pub const MAX_ATLASES: usize = 8;
pub const MAX_ATLAS_EDGE: u32 = 256;
pub const MAX_RESIDENT_CHUNKS: usize = 4;
pub const MAX_VISIBLE_QUADS: usize = MAX_RESIDENT_CHUNKS * CELLS_PER_CHUNK * LAYERS as usize;
pub const MAX_METADATA_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_GPU_BUFFER_BYTES: u64 = 16 * 1024 * 1024;

type ChunkCoord = (i32, i32);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapError {
    pub code: &'static str,
    pub detail: String,
}

impl MapError {
    pub fn new(code: &'static str, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: detail.into(),
        }
    }
}

impl Display for MapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.detail)
    }
}

impl std::error::Error for MapError {}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TileAtlas {
    pub path: String,
    pub sha256: String,
    pub width: u32,
    pub height: u32,
}

impl TileAtlas {
    pub fn frame_rect(&self, tile: u8) -> [u32; 4] {
        let width = self.width / ATLAS_GRID;
        let height = self.height / ATLAS_GRID;
        let tile = u32::from(tile);
        [
            (tile % ATLAS_GRID) * width,
            (tile / ATLAS_GRID) * height,
            width,
            height,
        ]
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TileCell {
    pub atlas: u8,
    pub tile: u8,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct MapCell {
    pub visual: Option<TileCell>,
    pub solid: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Chunk {
    layer: u8,
    x: i32,
    y: i32,
    cells: Vec<MapCell>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document<'a> {
    version: u32,
    origin: [i32; 2],
    atlases: Vec<TileAtlas>,
    #[serde(borrow)]
    chunks: Vec<&'a RawValue>,
}

#[derive(Debug)]
pub struct TileMapAsset {
    sha256: [u8; 32],
    origin: [i32; 2],
    atlases: Vec<TileAtlas>,
    bytes: Box<[u8]>,
    chunks: BTreeMap<(u8, ChunkCoord), Range<usize>>,
}

impl TileMapAsset {
    pub fn load(asset_root: &Path, path: &str) -> Result<Self, MapError> {
        Self::decode(read_asset(asset_root, path, MAX_METADATA_BYTES)?)
    }

    pub fn byte_length(&self) -> usize {
        self.bytes.len()
    }

    pub fn key_for_cell(&self, cell: [i32; 2]) -> Option<i32> {
        self.contains(cell).then(|| {
            let x = cell[0] - self.origin[0];
            let y = cell[1] - self.origin[1];
            y * MAP_EDGE + x
        })
    }

    /// Verify every chunk and index the original bytes. Only admitted visible
    /// chunks are subsequently decoded into resident cells.
    pub fn decode(bytes: Vec<u8>) -> Result<Self, MapError> {
        if bytes.len() > MAX_METADATA_BYTES {
            return Err(MapError::new(
                "tilemap.metadata-budget",
                bytes.len().to_string(),
            ));
        }
        let document: Document<'_> = serde_json::from_slice(&bytes)
            .map_err(|err| MapError::new("tilemap.format", err.to_string()))?;
        if document.version != 1 {
            return Err(MapError::new(
                "tilemap.version",
                document.version.to_string(),
            ));
        }
        if document
            .origin
            .iter()
            .any(|&axis| axis.rem_euclid(CHUNK_EDGE) != 0 || axis.checked_add(MAP_EDGE).is_none())
        {
            return Err(MapError::new(
                "tilemap.origin",
                "origin must align to a chunk",
            ));
        }
        if !(1..=MAX_ATLASES).contains(&document.atlases.len()) {
            return Err(MapError::new(
                "tilemap.atlas-budget",
                document.atlases.len().to_string(),
            ));
        }
        for atlas in &document.atlases {
            if !relative_asset_path(&atlas.path)
                || atlas.sha256.len() != 64
                || !atlas
                    .sha256
                    .bytes()
                    .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
                || [atlas.width, atlas.height].iter().any(|&axis| {
                    !(ATLAS_GRID..=MAX_ATLAS_EDGE).contains(&axis) || axis % ATLAS_GRID != 0
                })
            {
                return Err(MapError::new("tilemap.atlas", atlas.path.clone()));
            }
        }

        let origin_chunk = chunk_coord(document.origin);
        let mut chunks = BTreeMap::new();
        for raw in document.chunks {
            let chunk: Chunk = serde_json::from_str(raw.get())
                .map_err(|err| MapError::new("tilemap.chunk-format", err.to_string()))?;
            let id = (chunk.layer, (chunk.x, chunk.y));
            if chunk.layer >= LAYERS
                || !(origin_chunk.0..origin_chunk.0 + CHUNKS_PER_EDGE as i32).contains(&chunk.x)
                || !(origin_chunk.1..origin_chunk.1 + CHUNKS_PER_EDGE as i32).contains(&chunk.y)
            {
                return Err(MapError::new("tilemap.chunk-coordinate", format!("{id:?}")));
            }
            if chunk.cells.len() != CELLS_PER_CHUNK {
                return Err(MapError::new(
                    "tilemap.chunk-length",
                    format!("{id:?}: {}", chunk.cells.len()),
                ));
            }
            if chunk
                .cells
                .iter()
                .filter_map(|cell| cell.visual)
                .any(|tile| usize::from(tile.atlas) >= document.atlases.len())
            {
                return Err(MapError::new("tilemap.atlas-index", format!("{id:?}")));
            }
            let start = raw.get().as_ptr() as usize - bytes.as_ptr() as usize;
            if chunks.insert(id, start..start + raw.get().len()).is_some() {
                return Err(MapError::new("tilemap.chunk-duplicate", format!("{id:?}")));
            }
        }
        let expected = CHUNKS_PER_EDGE * CHUNKS_PER_EDGE * LAYERS as usize;
        if chunks.len() != expected {
            return Err(MapError::new(
                "tilemap.chunk-count",
                chunks.len().to_string(),
            ));
        }
        Ok(Self {
            sha256: Sha256::digest(&bytes).into(),
            origin: document.origin,
            atlases: document.atlases,
            chunks,
            bytes: bytes.into_boxed_slice(),
        })
    }

    pub fn sha256(&self) -> [u8; 32] {
        self.sha256
    }

    pub fn atlases(&self) -> &[TileAtlas] {
        &self.atlases
    }

    fn load_chunk(&self, layer: u8, coord: ChunkCoord) -> Result<Arc<[MapCell]>, MapError> {
        let range = self
            .chunks
            .get(&(layer, coord))
            .ok_or_else(|| MapError::new("tilemap.chunk-missing", format!("{layer}/{coord:?}")))?;
        let chunk: Chunk = serde_json::from_slice(&self.bytes[range.clone()])
            .map_err(|err| MapError::new("tilemap.chunk-format", err.to_string()))?;
        Ok(chunk.cells.into())
    }

    fn contains(&self, cell: [i32; 2]) -> bool {
        (0..2).all(|axis| (self.origin[axis]..self.origin[axis] + MAP_EDGE).contains(&cell[axis]))
    }
}

pub fn relative_asset_path(path: &str) -> bool {
    !path.is_empty()
        && !path.contains(['\\', ':', '\0'])
        && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

pub(crate) fn read_asset(
    asset_root: &Path,
    path: &str,
    max_bytes: usize,
) -> Result<Vec<u8>, MapError> {
    if !relative_asset_path(path) {
        return Err(MapError::new("tilemap.asset-path", path));
    }
    let io = |err: std::io::Error| MapError::new("tilemap.asset-read", format!("{path}: {err}"));
    let root = asset_root.canonicalize().map_err(io)?;
    let resolved = root.join(path).canonicalize().map_err(io)?;
    if !resolved.starts_with(&root) || resolved == root {
        return Err(MapError::new("tilemap.asset-path", path));
    }
    let file = File::open(resolved).map_err(io)?;
    if !file.metadata().map_err(io)?.is_file() {
        return Err(MapError::new("tilemap.asset-path", path));
    }
    let mut bytes = Vec::new();
    file.take(max_bytes as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(io)?;
    if bytes.len() > max_bytes {
        return Err(MapError::new("tilemap.asset-budget", path));
    }
    Ok(bytes)
}

pub fn chunk_coord(cell: [i32; 2]) -> ChunkCoord {
    (
        cell[0].div_euclid(CHUNK_EDGE),
        cell[1].div_euclid(CHUNK_EDGE),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileViewport {
    pub min: [i32; 2],
    pub size: [u32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileLayer {
    pub layer: u8,
    pub order: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ChunkKey {
    pub map_sha: [u8; 32],
    pub layer: u8,
    pub cx: i32,
    pub cy: i32,
    pub generation: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProjectedTile {
    pub layer: TileLayer,
    pub cell: [i32; 2],
    pub tile: TileCell,
}

#[derive(Debug)]
pub struct TileMapFrame {
    generation: u64,
    tick: u64,
    asset: Arc<TileMapAsset>,
    viewport: TileViewport,
    cells: BTreeMap<ChunkKey, Arc<[MapCell]>>,
    tiles: Vec<ProjectedTile>,
    solid_cells: Vec<[i32; 2]>,
}

impl TileMapFrame {
    pub fn tick(&self) -> u64 {
        self.tick
    }

    pub fn viewport(&self) -> TileViewport {
        self.viewport
    }

    pub fn asset(&self) -> &Arc<TileMapAsset> {
        &self.asset
    }

    pub fn chunk_keys(&self) -> impl Iterator<Item = &ChunkKey> {
        self.cells.keys()
    }

    pub fn tiles(&self) -> &[ProjectedTile] {
        &self.tiles
    }

    /// Collision bits have an independent lifetime and exist even with no visual.
    pub fn solid_cells(&self) -> &[[i32; 2]] {
        &self.solid_cells
    }

    /// Outside the authored extent is empty. In-bounds cells whose chunks
    /// were not admitted are distinguishable from known clear cells.
    pub fn solid_at(&self, cell: [i32; 2]) -> Option<bool> {
        if !self.asset.contains(cell) {
            return Some(false);
        }
        let coord = chunk_coord(cell);
        let (x, y) = (
            cell[0].rem_euclid(CHUNK_EDGE),
            cell[1].rem_euclid(CHUNK_EDGE),
        );
        let index = (y * CHUNK_EDGE + x) as usize;
        let mut seen = false;
        for layer in 0..LAYERS {
            if let Some(cells) =
                self.cells
                    .get(&chunk_key(&self.asset, self.generation, layer, coord))
            {
                seen = true;
                if cells[index].solid {
                    return Some(true);
                }
            }
        }
        seen.then_some(false)
    }
}

#[derive(Clone, Debug, Default)]
pub struct TileMapStream {
    generation: u64,
    accepted: Option<Arc<TileMapFrame>>,
}

impl TileMapStream {
    pub fn begin_generation(&mut self) -> Result<u64, MapError> {
        self.generation = self
            .generation
            .checked_add(1)
            .ok_or_else(|| MapError::new("tilemap.generation", "generation exhausted"))?;
        Ok(self.generation)
    }

    pub fn prepare(
        &self,
        asset: Arc<TileMapAsset>,
        generation: u64,
        tick: u64,
        viewport: TileViewport,
        layers: [TileLayer; LAYERS as usize],
    ) -> Result<Arc<TileMapFrame>, MapError> {
        self.check_candidate(generation, tick)?;
        if layers
            .iter()
            .map(|layer| layer.layer)
            .collect::<BTreeSet<_>>()
            != BTreeSet::from([0, 1])
        {
            return Err(MapError::new(
                "tilemap.layers",
                "each layer needs one view row",
            ));
        }

        let chunks = visible_chunks(&asset, viewport)?;
        let mut cells = BTreeMap::new();
        let mut tiles = Vec::new();
        let mut solid_cells = BTreeSet::new();
        for layer in layers {
            for coord in &chunks {
                let key = chunk_key(&asset, generation, layer.layer, *coord);
                let chunk = match self
                    .accepted
                    .as_ref()
                    .and_then(|frame| frame.cells.get(&key))
                {
                    Some(chunk) => Arc::clone(chunk),
                    None => asset.load_chunk(layer.layer, *coord)?,
                };
                for (index, cell) in chunk.iter().enumerate() {
                    let x = coord.0 * CHUNK_EDGE + index as i32 % CHUNK_EDGE;
                    let y = coord.1 * CHUNK_EDGE + index as i32 / CHUNK_EDGE;
                    if cell.solid {
                        solid_cells.insert((y, x));
                    }
                    let Some(tile) = cell.visual else { continue };
                    tiles.push(ProjectedTile {
                        layer,
                        cell: [x, y],
                        tile,
                    });
                }
                cells.insert(key, chunk);
            }
        }
        if tiles.len() > MAX_VISIBLE_QUADS {
            return Err(MapError::new(
                "tilemap.quad-budget",
                tiles.len().to_string(),
            ));
        }
        tiles.sort_by_key(|tile| {
            (
                tile.layer.layer,
                tile.layer.order,
                tile.cell[1],
                tile.cell[0],
            )
        });

        Ok(Arc::new(TileMapFrame {
            generation,
            tick,
            asset,
            viewport,
            cells,
            tiles,
            solid_cells: solid_cells.into_iter().map(|(y, x)| [x, y]).collect(),
        }))
    }

    /// Recheck after async work and before calling the host's upload closure.
    /// Only a fully admitted candidate can replace draw and collision together.
    pub fn publish(
        &mut self,
        frame: Arc<TileMapFrame>,
        upload: impl FnOnce(&TileMapFrame) -> Result<(), MapError>,
    ) -> Result<Arc<TileMapFrame>, MapError> {
        self.check_candidate(frame.generation, frame.tick)?;
        upload(&frame)?;
        self.accepted = Some(Arc::clone(&frame));
        Ok(frame)
    }

    pub fn current(&self) -> Option<&Arc<TileMapFrame>> {
        self.accepted.as_ref()
    }

    pub fn stop(&mut self) -> Result<(), MapError> {
        self.begin_generation()?;
        self.accepted = None;
        Ok(())
    }

    fn check_candidate(&self, generation: u64, tick: u64) -> Result<(), MapError> {
        if generation == 0 || generation != self.generation {
            return Err(MapError::new(
                "tilemap.stale-generation",
                generation.to_string(),
            ));
        }
        if self.accepted.as_ref().is_some_and(|frame| {
            tick < frame.tick || (generation == frame.generation && tick == frame.tick)
        }) {
            return Err(MapError::new("tilemap.stale-tick", tick.to_string()));
        }
        Ok(())
    }
}

fn chunk_key(asset: &TileMapAsset, generation: u64, layer: u8, (cx, cy): ChunkCoord) -> ChunkKey {
    ChunkKey {
        map_sha: asset.sha256,
        layer,
        cx,
        cy,
        generation,
    }
}

fn visible_chunks(
    asset: &TileMapAsset,
    viewport: TileViewport,
) -> Result<Vec<ChunkCoord>, MapError> {
    if viewport.size.contains(&0) {
        return Ok(Vec::new());
    }
    let bounds = [0, 1].map(|axis| {
        let min = i64::from(viewport.min[axis]);
        let map_origin = asset.origin[axis];
        let start = min.max(i64::from(map_origin)) as i32;
        let end =
            (min + i64::from(viewport.size[axis])).min(i64::from(map_origin) + i64::from(MAP_EDGE));
        (i64::from(start) < end)
            .then(|| start.div_euclid(CHUNK_EDGE)..=((end - 1) as i32).div_euclid(CHUNK_EDGE))
    });
    let [Some(xs), Some(ys)] = bounds else {
        return Ok(Vec::new());
    };
    let mut chunks = Vec::with_capacity(MAX_RESIDENT_CHUNKS);
    for coord in ys.flat_map(|y| xs.clone().map(move |x| (x, y))) {
        if chunks.len() == MAX_RESIDENT_CHUNKS {
            return Err(MapError::new(
                "tilemap.resident-budget",
                format!("spatial chunk {} at {coord:?}", MAX_RESIDENT_CHUNKS + 1),
            ));
        }
        chunks.push(coord);
    }
    Ok(chunks)
}
