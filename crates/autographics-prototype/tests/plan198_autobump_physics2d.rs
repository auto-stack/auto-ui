use std::collections::BTreeSet;

use agp::assets::ImageData;
use agp::physics2d::{
    can_clear_obstacle, project_shadow_scale, BodyKind2d, BodySpec2d, ColliderShape2d,
    ElevationState, PhysicsWorld2d,
};
use agp::render2d::autobump::{
    autobump_rect, merge_solid_cells, AutoBumpConfig, BumpShape,
};
use agp::renderer::capture::sha256_hex;

fn make_tree_image() -> ImageData {
    let w = 64u32;
    let h = 64u32;
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    let mut paint = |x0: u32, y0: u32, x1: u32, y1: u32, c: [u8; 4]| {
        for y in y0..y1 {
            for x in x0..x1 {
                let idx = ((y * w + x) * 4) as usize;
                rgba[idx..idx + 4].copy_from_slice(&c);
            }
        }
    };
    // Wide canopy across upper 44px (x=4..60, y=2..44)
    paint(4, 2, 60, 44, [40, 140, 50, 255]);
    // Narrow trunk at bottom (x=26..38, y=44..62)
    paint(26, 44, 38, 62, [110, 70, 40, 255]);
    ImageData {
        width: w,
        height: h,
        source_sha256: sha256_hex(&rgba),
        rgba,
    }
}

#[test]
fn autobump_topdown_footprint_excludes_wide_canopy() {
    let img = make_tree_image();
    let res = autobump_rect(&img, [0, 0, 64, 64], &AutoBumpConfig::top_down_default()).unwrap();
    let BumpShape::Aabb { min, max } = res.shape else {
        panic!("expected Aabb footprint, got {:?}", res.shape);
    };
    let width_ratio = max[0] - min[0];
    let height_ratio = max[1] - min[1];
    // Trunk is 12px wide out of 64px (~0.1875), well below canopy 56px (~0.875).
    assert!(width_ratio <= 0.25, "width_ratio={width_ratio}");
    assert!(height_ratio <= 0.35, "height_ratio={height_ratio}");
    assert!(min[1] >= 0.65, "foot y_min should be near bottom: {min:?}");
    assert!(res.overhang_rect.is_some(), "expected canopy overhang rect");
}

#[test]
fn autobump_full_silhouette_convex_hull_and_rdp() {
    let w = 32u32;
    let h = 32u32;
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 4..28 {
        for x in 4..28 {
            // Diamond / octagon rock silhouette
            if (x as i32 - 16).abs() + (y as i32 - 16).abs() <= 12 {
                let idx = ((y * w + x) * 4) as usize;
                rgba[idx..idx + 4].copy_from_slice(&[140, 140, 150, 255]);
            }
        }
    }
    let img = ImageData {
        width: w,
        height: h,
        source_sha256: sha256_hex(&rgba),
        rgba,
    };
    let res = autobump_rect(&img, [0, 0, 32, 32], &AutoBumpConfig::silhouette_default()).unwrap();
    let BumpShape::ConvexPolygon { points } = res.shape else {
        panic!("expected ConvexPolygon, got {:?}", res.shape);
    };
    assert!(points.len() >= 4, "expected >=4 hull points, got {points:?}");
    for p in &points {
        assert!((0.0..=1.0).contains(&p[0]) && (0.0..=1.0).contains(&p[1]));
    }
}

#[test]
fn merge_solid_cells_greedy_rect_reduction_and_exact_coverage() {
    let mut cells = Vec::new();
    // 10x2 wall + L-shaped 1x5 vertical bar
    for y in 0..2 {
        for x in 0..10 {
            cells.push([x, y]);
        }
    }
    for y in 2..7 {
        cells.push([0, y]);
    }
    let rects = merge_solid_cells(&cells);
    assert_eq!(rects.len(), 2, "expected 2 merged rects, got {rects:?}");

    let mut covered = BTreeSet::new();
    for [rx, ry, rw, rh] in rects {
        for dy in 0..rh {
            for dx in 0..rw {
                assert!(covered.insert([rx + dx, ry + dy]), "overlap detected");
            }
        }
    }
    let orig: BTreeSet<[i32; 2]> = cells.into_iter().collect();
    assert_eq!(covered, orig);
}

#[test]
fn rapier2d_sliding_elevation_jump_clearance_sensors_and_raycast() {
    let mut world = PhysicsWorld2d::new([0.0, 0.0]);
    let player = world
        .add_body(BodySpec2d {
            kind: BodyKind2d::Kinematic,
            pos: [1.5, 2.5],
            shape: ColliderShape2d::Circle { radius: 0.3 },
            is_sensor: false,
            base_elevation: 0.0,
            height: 1.0,
            tag: "player".into(),
        })
        .unwrap();

    // Jumpable low fence at x=3..4 (height = 0.6).
    world
        .add_merged_tile_colliders(&[[3, 1, 1, 4]], 1.0, 1.0, 0.0, 0.6, "low_fence")
        .unwrap();
    // Full-height stone wall at x=6..7 (height = 0.0 = impassable).
    world
        .add_merged_tile_colliders(&[[6, 1, 1, 4]], 1.0, 1.0, 0.0, 0.0, "stone_wall")
        .unwrap();
    // Sensor on East side of low fence at x=4.8, y=2.5.
    let sensor = world
        .add_body(BodySpec2d {
            kind: BodyKind2d::Static,
            pos: [4.8, 2.5],
            shape: ColliderShape2d::Box {
                half_extents: [0.6, 1.0],
            },
            is_sensor: true,
            base_elevation: 0.0,
            height: 2.0,
            tag: "pasture_sensor".into(),
        })
        .unwrap();

    // 1. At z=0, walking East is blocked before x=3.0 and slides cleanly along Y if diagonal.
    for _ in 0..20 {
        world.move_character_2d(player, [0.15, 0.02], 0.0, 1.0 / 60.0).unwrap();
    }
    let blocked_pos = world.body_pos(player).unwrap();
    assert!(blocked_pos[0] < 2.75, "expected blocked at fence: {blocked_pos:?}");

    // Raycast at z=0 hits low_fence; raycast at z=0.8 clears low_fence and hits stone_wall!
    let hit_low = world.raycast([1.5, 2.5], [1.0, 0.0], 10.0, 0.0, Some(player)).unwrap();
    assert_eq!(world.body_tag(hit_low.body_id), Some("low_fence"));
    let hit_high = world.raycast([1.5, 2.5], [1.0, 0.0], 10.0, 0.8, Some(player)).unwrap();
    assert_eq!(world.body_tag(hit_high.body_id), Some("stone_wall"));

    // 2. Jump with ElevationState over the low fence and trigger pasture_sensor!
    let mut elev = ElevationState::new(0.0);
    assert!(elev.jump(9.5));
    let mut triggered = false;
    let mut peak_z = 0.0f32;
    for _ in 0..35 {
        elev.step(1.0 / 60.0, 0.0);
        peak_z = peak_z.max(elev.z);
        let mv = world
            .move_character_2d(player, [0.09, 0.0], elev.z, 1.0 / 60.0)
            .unwrap();
        if mv.overlapping_sensors.contains(&sensor) {
            triggered = true;
        }
    }
    assert!(can_clear_obstacle(peak_z, 0.0, 0.6));
    let (s, a) = project_shadow_scale(peak_z, 0.0);
    assert!(s < 0.85 && a < 0.85);
    assert!(triggered, "expected sensor trigger after jumping over fence");
    let final_pos = world.body_pos(player).unwrap();
    assert!(final_pos[0] > 4.0 && final_pos[0] < 5.75, "pos={final_pos:?}");

    // 3. Bouncing drop rebounds with restitution.
    let mut drop_elev = ElevationState::new(0.0).with_restitution(0.55);
    drop_elev.vz = 5.0;
    drop_elev.grounded = false;
    let mut bounced = false;
    for _ in 0..120 {
        let prev_vz = drop_elev.vz;
        drop_elev.step(1.0 / 60.0, 0.0);
        if prev_vz < -1.0 && drop_elev.vz > 0.5 {
            bounced = true;
        }
    }
    assert!(bounced, "expected drop bounce");
    assert!(drop_elev.grounded);
}
