use std::collections::BTreeSet;
use std::sync::Arc;

use agp::assets::ImageData;
use agp::core::scene::Color;
use agp::host::surface_runtime::{Game2dContent, SurfaceContent, SurfaceRuntime};
use agp::render2d::tilemap::{
    chunk_coord, MapError, TileLayer, TileMapAsset, TileMapStream, TileViewport,
    MAX_GPU_BUFFER_BYTES, MAX_METADATA_BYTES, MAX_VISIBLE_QUADS,
};
use agp::render2d::tilemap_gpu::{MapSprite, TileMapGpu};
use agp::renderer::{capture::sha256_hex, target::OffscreenTarget, GpuDevice};
use serde_json::{json, Value};

#[path = "support/plan099.rs"]
mod fixture;
use fixture::document;

const LAYERS: [TileLayer; 2] = [
    TileLayer { layer: 0, order: 0 },
    TileLayer { layer: 1, order: 1 },
];

fn atlas() -> ImageData {
    let mut rgba = vec![0; 16 * 16 * 4];
    rgba[0..4].copy_from_slice(&[255, 0, 0, 255]);
    rgba[8..12].copy_from_slice(&[0, 0, 255, 255]);
    rgba[255 * 4..256 * 4].copy_from_slice(&[0, 255, 0, 255]);
    ImageData {
        width: 16,
        height: 16,
        source_sha256: sha256_hex(&rgba),
        rgba,
    }
}

fn decode(doc: &Value) -> Result<Arc<TileMapAsset>, MapError> {
    TileMapAsset::decode(serde_json::to_vec(doc).unwrap()).map(Arc::new)
}

fn view(x: i32, y: i32) -> TileViewport {
    TileViewport {
        min: [x, y],
        size: [16, 16],
    }
}

#[test]
fn four_resident_chunks_project_two_layers_and_signed_world_coordinates() {
    let mut input = document(&atlas().source_sha256);
    // A solid marker with no visual tests that collision never samples a sprite.
    input["chunks"][0]["cells"][255] = json!({"visual": null, "solid": true});
    let asset = decode(&input).unwrap();
    assert_eq!(
        [
            chunk_coord([-1, 0]),
            chunk_coord([15, 0]),
            chunk_coord([16, 0])
        ],
        [(-1, 0), (0, 0), (1, 0)]
    );
    let mut map = TileMapStream::default();
    let generation = map.begin_generation().unwrap();
    let frame = map
        .prepare(asset.clone(), generation, 1, view(15, 15), LAYERS)
        .unwrap();
    let keys: BTreeSet<_> = frame.chunk_keys().map(|key| (key.cx, key.cy)).collect();
    assert_eq!(keys, BTreeSet::from([(0, 0), (0, 1), (1, 0), (1, 1)]));
    assert_eq!(frame.chunk_keys().count(), 8);
    assert_eq!(frame.tiles().len(), MAX_VISIBLE_QUADS);
    assert_eq!(frame.tiles()[0].cell, [0, 0]);
    assert_eq!(frame.tiles()[1023].cell, [31, 31]);
    assert_eq!(frame.tiles()[1024].layer.layer, 1);
    assert_eq!(frame.solid_at([15, 15]), Some(false));
    assert_eq!(frame.solid_at([16, 15]), Some(true));
    assert_eq!(frame.solid_at([-1, 0]), None);
    let first = map.publish(frame, |_| Ok(())).unwrap();
    let signed = map
        .prepare(asset.clone(), generation, 2, view(-1, -1), LAYERS)
        .unwrap();
    assert_eq!(signed.solid_at([-1, -1]), Some(true));
    assert!(!signed
        .tiles()
        .iter()
        .any(|tile| tile.layer.layer == 0 && tile.cell == [-1, -1]));

    let frame = map
        .prepare(asset.clone(), generation, 2, view(16, 15), LAYERS)
        .unwrap();
    assert_eq!(
        frame
            .chunk_keys()
            .map(|key| key.cx)
            .collect::<BTreeSet<_>>(),
        BTreeSet::from([1])
    );
    assert_eq!(frame.tiles().len(), 1024);
    assert_eq!(frame.solid_at([15, 15]), None);
    assert_eq!(frame.solid_at([16, 15]), Some(true));
    let second = map.publish(frame, |_| Ok(())).unwrap();
    assert_eq!((first.tick(), second.tick()), (1, 2));
    assert_eq!(first.solid_at([15, 15]), Some(false));
}

#[test]
fn invalid_chunks_and_late_candidates_preserve_the_last_frame() {
    let good = document(&atlas().source_sha256);
    let asset = decode(&good).unwrap();
    for len in [255, 257] {
        let mut bad = good.clone();
        let cells = bad["chunks"][0]["cells"].as_array_mut().unwrap();
        cells.resize(len, json!({"visual":null,"solid":false}));
        let error = decode(&bad).unwrap_err();
        assert_eq!(error.code, "tilemap.chunk-length");
        assert!(error.detail.ends_with(&len.to_string()));
    }
    let mut bad = good.clone();
    bad["chunks"][0]["cells"][255]["visual"]["atlas"] = json!(1);
    assert_eq!(decode(&bad).unwrap_err().code, "tilemap.atlas-index");
    assert_eq!(
        TileMapAsset::decode(vec![b' '; MAX_METADATA_BYTES + 1])
            .unwrap_err()
            .code,
        "tilemap.metadata-budget"
    );
    let mut map = TileMapStream::default();
    let generation = map.begin_generation().unwrap();
    let legal = map
        .prepare(asset.clone(), generation, 1, view(15, 15), LAYERS)
        .unwrap();
    let accepted = map.publish(legal, |_| Ok(())).unwrap();
    let oversized = TileViewport {
        min: [0, 0],
        size: [48, 32],
    };
    assert_eq!(
        map.prepare(asset.clone(), generation, 2, oversized, LAYERS)
            .unwrap_err()
            .code,
        "tilemap.resident-budget"
    );
    let late = map
        .prepare(asset.clone(), generation, 2, view(15, 15), LAYERS)
        .unwrap();
    let generation = map.begin_generation().unwrap();
    let error = map
        .publish(late, |_| panic!("stale work must never upload"))
        .unwrap_err();
    assert_eq!(error.code, "tilemap.stale-generation");
    let candidate = map
        .prepare(asset.clone(), generation, 2, view(16, 15), LAYERS)
        .unwrap();
    assert_eq!(
        map.publish(candidate, |_| Err(MapError::new(
            "tilemap.test-upload",
            "reject"
        )))
        .unwrap_err()
        .code,
        "tilemap.test-upload"
    );
    assert!(Arc::ptr_eq(&accepted, map.current().unwrap()));
    let candidate = map
        .prepare(asset, generation, 2, view(16, 15), LAYERS)
        .unwrap();
    assert_eq!(map.publish(candidate, |_| Ok(())).unwrap().tick(), 2);
}

#[test]
fn actual_tilemap_sprite_batches_paint_atlas_endpoints_and_reuse_texture() {
    let atlas = atlas();
    let asset = decode(&document(&atlas.source_sha256)).unwrap();
    let gpu = GpuDevice::new().expect("GPU");
    let mut runtime = SurfaceRuntime::new(gpu).expect("surface runtime");
    let mut content = Game2dContent::simple(runtime.gpu(), Color::rgb(0.0, 0.0, 0.0));
    content.tilemap = Some(TileMapGpu::new(runtime.gpu(), OffscreenTarget::FORMAT).unwrap());
    let id = runtime
        .add_surface([64.0, 64.0], SurfaceContent::Game2d(Box::new(content)))
        .unwrap();
    runtime.add_view(id, true).unwrap();
    let generation = runtime
        .update_tilemap(id, |gpu, map| {
            let generation = map.begin_generation()?;
            let frame = map.prepare(asset.clone(), generation, 1, view(15, 15), LAYERS)?;
            let actors = [15.5, 16.5].map(|x| MapSprite {
                world: [x, 15.5],
                size: [1.0, 1.0],
                atlas: 0,
                tile: 2,
                flip: false,
            });
            map.publish_with_actors(gpu, frame, std::slice::from_ref(&atlas), &actors)?;
            assert_eq!(map.resident_textures(), 1);
            assert_eq!(map.created_textures(), 1);
            assert!(map.owned_buffer_bytes() <= MAX_GPU_BUFFER_BYTES);
            Ok(generation)
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    assert_eq!(runtime.probe_pixel(id, [2.0, 2.0]), Some([0, 0, 255, 255]));
    assert_eq!(runtime.probe_pixel(id, [6.0, 2.0]), Some([0, 255, 0, 255]));

    runtime
        .update_tilemap(id, |gpu, map| {
            let frame = map.prepare(asset, generation, 2, view(16, 15), LAYERS)?;
            let pinned = map.publish(gpu, frame, std::slice::from_ref(&atlas))?;
            assert_eq!(pinned.solid_at([16, 15]), Some(true));
            assert_eq!(map.created_textures(), 1);
            Ok(())
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    assert_eq!(runtime.probe_pixel(id, [2.0, 2.0]), Some([0, 255, 0, 255]));
    assert_eq!(runtime.probe_pixel(id, [6.0, 2.0]), Some([255, 0, 0, 255]));
}
