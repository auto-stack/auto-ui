use std::collections::BTreeSet;

use agp::assets::ImageData;
use agp::render2d::autotile::{
    blob47_index, blob47_mask, cardinal_mask, dirty_neighborhood, BLOB47_CANONICAL_MASKS,
};
use agp::render2d::projection::{GridLayout, GridProjection};
use agp::render2d::tilemap_v2::{
    LayerPass, TileCellV2, TileMapV2, TileMapV2Camera, TileMapV2Entity, TileMapV2Renderer,
};
use agp::render2d::tileset::{PropValue, TileSetV2};
use agp::renderer::{
    capture::{capture_png, sha256_hex},
    target::OffscreenTarget,
    GpuDevice,
};
use serde_json::json;

fn sample_tileset_bytes() -> Vec<u8> {
    let mut rules = Vec::new();
    // 4-bit Cardinal fence rules (terrain_set 1, terrain 1) -> tile_id 10..26
    for mask in 0u8..16 {
        rules.push(json!({
            "terrain": 1,
            "mask": mask,
            "tile_id": 10 + u32::from(mask),
        }));
    }
    // Build tiles 1..=26 plus animated water tile 30 and variant grass tile 31
    let mut tiles = vec![
        json!({
            "id": 1,
            "name": "grass",
            "atlas": "main",
            "rect": [0, 0, 16, 16],
            "props": {"surface": "grass", "tillable": true}
        }),
        json!({
            "id": 2,
            "name": "pillar",
            "atlas": "main",
            "rect": [16, 0, 16, 32],
            "size_world": [1.0, 2.0],
            "anchor": [0.5, 0.75],
            "solid": true,
            "y_sort_origin": 0.0
        }),
        json!({
            "id": 30,
            "name": "water",
            "atlas": "main",
            "rect": [32, 0, 16, 16],
            "anim": {"frames": [[32, 0, 16, 16], [48, 0, 16, 16]], "fps": 2.0},
            "solid": true,
            "props": {"surface": "water"}
        }),
        json!({
            "id": 31,
            "name": "grass_varied",
            "atlas": "main",
            "rect": [0, 0, 16, 16],
            "variants": [
                {"rect": [0, 0, 16, 16], "weight": 3},
                {"rect": [64, 0, 16, 16], "weight": 1}
            ]
        }),
    ];
    for mask in 0u32..16 {
        let col = (mask % 8) * 16;
        let row = 32 + (mask / 8) * 16;
        tiles.push(json!({
            "id": 10 + mask,
            "name": format!("soil_{mask}"),
            "atlas": "main",
            "rect": [col, row, 16, 16],
            "props": {"surface": "soil"}
        }));
    }

    let doc = json!({
        "schema": "age.tileset/2",
        "tile_px": 16,
        "atlases": [{
            "id": "main",
            "path": "atlas.png",
            "width": 128,
            "height": 128
        }],
        "tiles": tiles,
        "terrain_sets": [{
            "id": 1,
            "name": "tilled_soil",
            "mode": "cardinal4",
            "terrains": [{"id": 1, "name": "soil", "default_tile": 10}],
            "rules": rules
        }]
    });
    serde_json::to_vec(&doc).unwrap()
}

fn sample_atlas_image() -> ImageData {
    let w = 128u32;
    let h = 128u32;
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    let mut fill_rect = |rx: u32, ry: u32, rw: u32, rh: u32, color: [u8; 4]| {
        for py in ry..(ry + rh) {
            for px in rx..(rx + rw) {
                let idx = ((py * w + px) * 4) as usize;
                rgba[idx..idx + 4].copy_from_slice(&color);
            }
        }
    };
    // Grass green (0,0,16,16)
    fill_rect(0, 0, 16, 16, [48, 160, 64, 255]);
    // Tall pillar red (16,0,16,32)
    fill_rect(16, 0, 16, 32, [200, 40, 40, 255]);
    // Water frame 0 blue (32,0,16,16), frame 1 cyan (48,0,16,16)
    fill_rect(32, 0, 16, 16, [30, 90, 220, 255]);
    fill_rect(48, 0, 16, 16, [40, 190, 240, 255]);
    // Grass variant (64,0,16,16)
    fill_rect(64, 0, 16, 16, [80, 190, 80, 255]);
    // Actor gold (80,0,16,16)
    fill_rect(80, 0, 16, 16, [250, 210, 40, 255]);
    // Soil tiles 10..26 (distinct brown/amber shades by mask)
    for mask in 0u32..16 {
        let col = (mask % 8) * 16;
        let row = 32 + (mask / 8) * 16;
        fill_rect(col, row, 16, 16, [130 + (mask as u8) * 6, 82, 42, 255]);
    }
    ImageData {
        width: w,
        height: h,
        source_sha256: sha256_hex(&rgba),
        rgba,
    }
}

#[test]
fn square_and_isometric_projection_roundtrip_and_picking() {
    let sq = GridProjection::square(1.0).with_elev_scale(0.5);
    assert_eq!(sq.layout, GridLayout::Square);
    for cy in -5..=5 {
        for cx in -5..=5 {
            let w = sq.cell_to_world(cx, cy, 2.0);
            assert_eq!(sq.world_to_cell(w[0], w[1], 2.0), [cx, cy]);
        }
    }

    let iso = GridProjection::isometric_diamond(2.0, 1.0);
    for cy in -6..=6 {
        for cx in -6..=6 {
            let center = iso.cell_to_world(cx, cy, 0.0);
            assert_eq!(iso.world_to_cell(center[0], center[1], 0.0), [cx, cy]);
            // Off-center interior sample still picks the exact diamond cell.
            assert_eq!(
                iso.world_to_cell(center[0] + 0.35, center[1] - 0.12, 0.0),
                [cx, cy]
            );
            assert_eq!(
                iso.world_to_cell(center[0] - 0.28, center[1] + 0.14, 0.0),
                [cx, cy]
            );
        }
    }

    let stag = GridProjection::isometric_staggered(2.0, 1.0);
    for cy in -4..=4 {
        for cx in -4..=4 {
            let center = stag.cell_to_world(cx, cy, 0.0);
            assert_eq!(stag.world_to_cell(center[0], center[1], 0.0), [cx, cy]);
        }
    }

    let (bmin, bmax) = iso.visible_cell_bounds(-4.0, -2.0, 8.0, 6.0, 1);
    assert!(bmin[0] < 0 && bmax[0] > 0);
    assert!(bmin[1] < 0 && bmax[1] > 0);
}

#[test]
fn autotile_cardinal4_and_blob47_exhaustive_truth_tables() {
    // 4-bit Cardinal: all 16 combinations are unique.
    let mut seen4 = BTreeSet::new();
    for bits in 0u8..16 {
        let m = cardinal_mask(
            (bits & 1) != 0,
            (bits & 2) != 0,
            (bits & 4) != 0,
            (bits & 8) != 0,
        );
        assert_eq!(m, bits);
        seen4.insert(m);
    }
    assert_eq!(seen4.len(), 16);

    // 8-bit Minimal Blob: all 256 neighbor configurations collapse to exact 47 canonical masks.
    let mut seen47 = BTreeSet::new();
    for raw in 0u16..256 {
        let mut flags = [false; 8];
        for (i, flag) in flags.iter_mut().enumerate() {
            *flag = (raw & (1 << i)) != 0;
        }
        let m = blob47_mask(flags);
        assert!(blob47_index(m).is_some(), "mask {m} must exist in Blob47");
        seen47.insert(m);
    }
    assert_eq!(seen47.len(), 47);
    assert_eq!(BLOB47_CANONICAL_MASKS.len(), 47);

    // Dirty neighborhood has 9 distinct cells centered at (cx, cy).
    let n = dirty_neighborhood(3, -2);
    let uniq: BTreeSet<[i32; 2]> = n.into_iter().collect();
    assert_eq!(uniq.len(), 9);
}

#[test]
fn tileset_v2_validation_anim_variants_and_rejection() {
    let ts = TileSetV2::from_json_bytes(&sample_tileset_bytes()).unwrap();
    assert_eq!(
        ts.tile_prop(1, "surface"),
        Some(&PropValue::Str("grass".into()))
    );
    assert_eq!(ts.tile_prop(1, "tillable"), Some(&PropValue::Bool(true)));

    // Animated water frames step cleanly at fps = 2.0.
    assert_eq!(ts.resolve_rect(30, 0, 0, 0.1), Some(("main", [32, 0, 16, 16])));
    assert_eq!(ts.resolve_rect(30, 0, 0, 0.6), Some(("main", [48, 0, 16, 16])));
    assert_eq!(ts.resolve_rect(30, 0, 0, 1.1), Some(("main", [32, 0, 16, 16])));

    // Variant selection is deterministic per coordinate and samples both variants across coordinates.
    let mut seen_rects = BTreeSet::new();
    for y in 0..8 {
        for x in 0..8 {
            let (_, r) = ts.resolve_rect(31, x, y, 0.0).unwrap();
            assert_eq!(Some(("main", r)), ts.resolve_rect(31, x, y, 0.0));
            seen_rects.insert(r);
        }
    }
    assert_eq!(seen_rects.len(), 2);

    // Reject path traversal & oversized atlas (>2048).
    let bad_path = json!({
        "schema": "age.tileset/2",
        "atlases": [{"id": "main", "path": "../secret.png", "width": 64, "height": 64}],
        "tiles": []
    });
    assert!(TileSetV2::from_json_bytes(&serde_json::to_vec(&bad_path).unwrap()).is_err());

    let bad_extent = json!({
        "schema": "age.tileset/2",
        "atlases": [{"id": "main", "path": "atlas.png", "width": 4096, "height": 64}],
        "tiles": []
    });
    assert!(TileSetV2::from_json_bytes(&serde_json::to_vec(&bad_extent).unwrap()).is_err());
}

#[test]
fn tilemap_v2_dynamic_mutation_dirty_chunks_and_gpu_render() {
    let ts = TileSetV2::from_json_bytes(&sample_tileset_bytes()).unwrap();
    let mut map = TileMapV2::new(GridProjection::square(1.0), ts).unwrap();
    let ground = map.add_layer("ground", LayerPass::Ground, 0, 0);
    let ysort = map.add_layer("ysort", LayerPass::YSort, 1, 0);

    // Fill 2 chunks horizontally: chunk (0,0) and chunk (1,0), leaving (1,0) untouched later.
    for y in 0..6 {
        for x in 0..20 {
            map.set_tile(ground, x, y, TileCellV2::new(1)).unwrap();
        }
    }
    // Place a Y-sorted tall pillar at (3, 3) (world center [3.5, 3.5], foot_y = 3.5).
    map.set_tile(ysort, 3, 3, TileCellV2::new(2)).unwrap();

    let gpu = GpuDevice::new().expect("GPU device for plan196 test");
    let target = OffscreenTarget::new(&gpu, 256, 128).unwrap();
    let mut renderer = TileMapV2Renderer::new(&gpu, target.format, 4096).unwrap();
    renderer
        .register_atlas_image(&gpu, "main", &sample_atlas_image())
        .unwrap();

    let cam = TileMapV2Camera {
        left: 0.0,
        top: 0.0,
        width: 8.0,
        height: 4.0,
        clear_color: wgpu::Color::BLACK,
    };

    // Entity standing behind pillar (foot_y = 3.0 < 3.5), then in front (foot_y = 4.0 > 3.5).
    let entity_behind = [TileMapV2Entity {
        atlas: "main".into(),
        rect: [80, 0, 16, 16],
        world_pos: [3.5, 2.8],
        size: [1.0, 1.0],
        foot_y: 3.0,
        flip_x: false,
        color: [1.0; 4],
    }];
    renderer
        .sync_and_render(&gpu, target.view(), &mut map, &cam, 0.0, &entity_behind)
        .unwrap();
    let initial_rebuilds = renderer.rebuilt_chunks;
    assert_eq!(initial_rebuilds, 3); // ground(0,0), ground(1,0), ysort(0,0)
    let (before_png, _) = capture_png(&gpu, &target).unwrap();
    let before_sha = sha256_hex(&before_png);

    // Paint AutoTile soil at (2, 2) and (3, 2) -> only ground chunk (0,0) is dirtied!
    map.paint_terrain(ground, 2, 2, 1, 1).unwrap();
    map.paint_terrain(ground, 3, 2, 1, 1).unwrap();
    assert_eq!(map.dirty_chunk_count(), 1);
    // (2,2) has East neighbor -> mask 2 (E=2) -> tile_id 12; (3,2) has West neighbor -> mask 8 (W=8) -> tile_id 18.
    assert_eq!(map.get_tile(ground, 2, 2).unwrap().tile_id, 12);
    assert_eq!(map.get_tile(ground, 3, 2).unwrap().tile_id, 18);

    let entity_front = [TileMapV2Entity {
        atlas: "main".into(),
        rect: [80, 0, 16, 16],
        world_pos: [3.5, 3.0],
        size: [1.0, 1.0],
        foot_y: 4.0,
        flip_x: false,
        color: [1.0; 4],
    }];
    renderer
        .sync_and_render(&gpu, target.view(), &mut map, &cam, 0.0, &entity_front)
        .unwrap();
    // Only 1 chunk rebuilt!
    assert_eq!(renderer.rebuilt_chunks, initial_rebuilds + 1);
    let (after_png, _) = capture_png(&gpu, &target).unwrap();
    let after_sha = sha256_hex(&after_png);
    assert_ne!(before_sha, after_sha);

    // Verify Isometric rendering also produces non-blank image cleanly.
    let ts_iso = TileSetV2::from_json_bytes(&sample_tileset_bytes()).unwrap();
    let mut iso_map = TileMapV2::new(GridProjection::isometric_diamond(2.0, 1.0), ts_iso).unwrap();
    let ig = iso_map.add_layer("ground", LayerPass::Ground, 0, 0);
    for cy in 0..4 {
        for cx in 0..4 {
            iso_map.set_tile(ig, cx, cy, TileCellV2::new(1)).unwrap();
        }
    }
    renderer.clear_cache();
    let iso_cam = TileMapV2Camera {
        left: -4.0,
        top: -1.0,
        width: 8.0,
        height: 4.0,
        clear_color: wgpu::Color::BLACK,
    };
    renderer
        .sync_and_render(&gpu, target.view(), &mut iso_map, &iso_cam, 0.0, &[])
        .unwrap();
    assert!(renderer.total_quads_drawn >= 16);
}
