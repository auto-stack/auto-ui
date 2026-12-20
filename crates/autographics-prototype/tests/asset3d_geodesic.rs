use agp::{
    asset3d::{
        binding::{Region, SkinBinding, SkinMode},
        geodesic::{bind_with_stats, Method},
        rig::Rig,
        rig_glb,
        templates::BodyPlan,
    },
    assets::glb::{DeformAsset, VertexInfluence},
};
use serde_json::json;

fn arm() -> Rig {
    serde_json::from_value(json!({"bones":[{"name":"upper"},
        {"name":"lower","parent":"upper","offset":[1,0,0]},
        {"name":"tip","parent":"lower","offset":[1,0,0]}]}))
    .unwrap()
}
fn rows(s: &SkinBinding) -> &[VertexInfluence] {
    s.geometry.influences.as_deref().unwrap()
}
fn normalized(rows: &[VertexInfluence], bones: usize) {
    for r in rows {
        assert!((r.weights.iter().sum::<f32>() - 1.).abs() < 1e-6);
        assert!(r.weights.windows(2).all(|pair| pair[0] >= pair[1]));
        for (i, &w) in r.weights.iter().enumerate() {
            assert!(w.is_finite() && w >= 0. && (r.joints[i] as usize) < bones);
            if w > 0. {
                assert!(!r.joints[..i].contains(&r.joints[i]));
            }
        }
    }
}

#[test]
fn folded_ribbon_uses_topological_paths_instead_of_crossing_the_gap() {
    let rig: Rig = serde_json::from_value(json!({"bones":[
        {"name":"a"},{"name":"a_tip","parent":"a","offset":[0.2,0,0]},
        {"name":"b","offset":[0,0.1,0]},{"name":"b_tip","parent":"b","offset":[0.2,0,0]}
    ]}))
    .unwrap();
    // Two close folds are connected only at their far end. The third row
    // on the first fold lies physically closer to B than to its own bone A.
    let mut points = vec![];
    let mut faces = vec![];
    for (x, y) in [
        (0., 0.),
        (0.2, 0.),
        (0.8, 0.08),
        (2., 0.),
        (2., 0.1),
        (0.8, 0.1),
        (0.2, 0.1),
        (0., 0.1),
    ] {
        let k = points.len() as u32;
        points.extend([[x, y, -0.02], [x, y, 0.02]]);
        if k > 0 {
            faces.extend([k - 2, k - 1, k, k, k - 1, k + 1]);
        }
    }
    let envelope = SkinBinding::bind(&rig, &points, &faces, SkinMode::Smooth).unwrap();
    assert_eq!(rows(&envelope)[4].joints[0], 2);
    for method in [Method::Surface, Method::Voxel] {
        let (skin, s) = bind_with_stats(&rig, &points, &faces, &[], method).unwrap();
        let w = rows(&skin);
        assert_eq!(s.components, 1);
        assert_eq!(s.voxel_cells, 0);
        assert_eq!((w[4].joints[0], w[4].weights[0]), (0, 1.));
        assert_eq!((w[10].joints[0], w[10].weights[0]), (2, 1.));
        normalized(w, 4);
    }
}

#[test]
fn shared_uv_edge_welds_but_region_boundaries_and_single_contacts_do_not() {
    let p = [
        [0., -0.9, 0.],
        [0., 0.1, 0.],
        [1., -0.1, 0.],
        [1., 0.1, 0.],
        [1., -0.1, -0.],
        [1., 0.1, 0.],
        [2., -0.1, 0.],
        [2., 0.1, 0.],
        [0., -0.9, 0.],
        [0.1, -0.8, 0.],
        [0.2, -0.8, 0.],
    ];
    let f = [0, 1, 2, 2, 1, 3, 4, 5, 6, 6, 5, 7, 8, 9, 10];
    let rig = arm();
    let (skin, s) = bind_with_stats(&rig, &p, &f, &[], Method::Surface).unwrap();
    let w = rows(&skin);
    assert_eq!((s.welded_vertices, s.components), (2, 2));
    assert_eq!((s.fallback_components, s.fallback_vertices), (1, 3));
    assert_eq!(w[2], w[4]);
    assert_eq!(w[3], w[5]);
    assert!((w[2].weights[0] - 0.5).abs() < 1e-5);
    assert!(w[8..]
        .iter()
        .all(|v| v.joints[0] == 0 && v.weights[0] == 1.));
    let regions = [
        Region {
            name: "brace".into(),
            first: 0,
            count: 4,
            bones: vec!["upper".into()],
        },
        Region {
            name: "sleeve".into(),
            first: 4,
            count: 4,
            bones: vec!["lower".into(), "tip".into()],
        },
    ];
    for method in [Method::Surface, Method::Voxel] {
        let (bound, stats) = bind_with_stats(&rig, &p, &f, &regions, method).unwrap();
        assert_eq!(
            (
                stats.components,
                stats.welded_vertices,
                stats.pinned_vertices
            ),
            (3, 0, 4)
        );
        for r in &rows(&bound)[..4] {
            assert_eq!((r.joints[0], r.weights[0]), (0, 1.));
        }
        for r in &rows(&bound)[4..8] {
            assert!(r
                .joints
                .iter()
                .zip(r.weights)
                .all(|(&b, w)| w == 0. || b == 1 || b == 2));
        }
        normalized(rows(&bound), 3);
    }
}

fn bar() -> (Vec<[f32; 3]>, Vec<u32>) {
    let (mut v, mut f) = (Vec::new(), vec![0, 1, 2, 0, 2, 3]);
    for x in [0., 0.5, 0.96, 1.5, 2.] {
        let k = v.len() as u32;
        for [y, z] in [[-0.2, -0.2], [-0.2, 0.2], [0.2, 0.2], [0.2, -0.2]] {
            v.push([x, y, z]);
        }
        if k > 0 {
            for i in 0..4 {
                let a = k + i;
                let b = k + (i + 1) % 4;
                f.extend([a - 4, a, b, b, b - 4, a - 4]);
            }
        }
    }
    f.extend([16, 18, 17, 16, 19, 18]);
    (v, f)
}

#[test]
fn zero_area_faces_cannot_stitch_parts_or_split_a_region() {
    let rig = arm();
    let points = [
        [0., -0.1, 0.],
        [0.8, -0.1, 0.],
        [0.4, 0.1, 0.],
        [1.2, -0.1, 0.],
        [2., -0.1, 0.],
        [1.6, 0.1, 0.],
    ];
    // A repeated-index bridge and three distinct collinear points.
    let faces = [0, 1, 2, 3, 4, 5, 1, 3, 1, 0, 1, 3];
    let region = Region {
        name: "brace".into(),
        first: 0,
        count: 3,
        bones: vec!["upper".into()],
    };
    for method in [Method::Surface, Method::Voxel] {
        let (reference, _) = bind_with_stats(&rig, &points, &faces[..6], &[], method).unwrap();
        let (skin, stats) = bind_with_stats(&rig, &points, &faces, &[], method).unwrap();
        assert_eq!(stats.components, 2);
        assert_eq!(rows(&skin), rows(&reference));
        let (_, pinned) =
            bind_with_stats(&rig, &points, &faces, std::slice::from_ref(&region), method).unwrap();
        assert_eq!((pinned.components, pinned.pinned_vertices), (2, 3));
        assert!(bind_with_stats(&rig, &points, &faces[6..], &[], method).is_err());
    }
}

#[test]
fn unreferenced_rows_cannot_steal_bone_seeds_or_change_normalization() {
    let rig = arm();
    let (p, f) = bar();
    let mut with_unused = p.clone();
    // Place unused rows exactly at every station, inside the closed bar.
    for k in 0..12 {
        with_unused.push([(k as f32 + 0.5) / 6., 0., 0.]);
    }
    with_unused.extend([[f32::MAX, 0., 0.], [-f32::MAX, 0., 0.]]);
    for method in [Method::Surface, Method::Voxel] {
        let (reference, a) = bind_with_stats(&rig, &p, &f, &[], method).unwrap();
        let (skin, b) = bind_with_stats(&rig, &with_unused, &f, &[], method).unwrap();
        assert_eq!((a.seeds, a.voxel_cells), (b.seeds, b.voxel_cells));
        assert_eq!(b.fallback_vertices, a.fallback_vertices + 14);
        assert_eq!(rows(&reference), &rows(&skin)[..p.len()]);
        assert!(rows(&skin)[p.len()..].iter().all(|r| r.weights[0] == 1.));
        normalized(rows(&skin), 3);
    }
}

#[test]
fn enclosed_volume_adds_interior_paths_and_both_methods_are_repeatable() {
    let (p, f) = bar();
    let rig = arm();
    let (surface, stats) = bind_with_stats(&rig, &p, &f, &[], Method::Surface).unwrap();
    assert_eq!(stats.voxel_cells, 0);
    let (volume, stats3) = bind_with_stats(&rig, &p, &f, &[], Method::Voxel).unwrap();
    assert_eq!(stats3.voxel_components, 1);
    assert!(stats3.voxel_cells > stats3.interior_voxels && stats3.interior_voxels > 100);
    assert_eq!(stats3.fallback_components, 0);
    assert_ne!(rows(&surface), rows(&volume));
    for (skin, mode) in [
        (&surface, SkinMode::Geodesic),
        (&volume, SkinMode::VoxelGeodesic),
    ] {
        normalized(rows(skin), 3);
        assert_eq!(rows(skin)[0].joints[0], 0);
        assert_eq!(rows(skin)[16].joints[0], 1);
        let again = SkinBinding::bind(&rig, &p, &f, mode).unwrap();
        assert_eq!(rows(skin), rows(&again));
        let rest = skin.palette(&rig.sample("", 0.).unwrap()).unwrap();
        assert!(rest
            .iter()
            .all(|m| m.abs_diff_eq(glam::Mat4::IDENTITY, 1e-6)));
    }
    eprintln!(
        "surface {stats:?}, voxel {stats3:?}, joint samples {:?} vs {:?}",
        rows(&surface)[8],
        rows(&volume)[8]
    );
}

#[test]
fn five_equal_candidates_use_stable_joint_order_and_four_weights() {
    let rig: Rig = serde_json::from_value(json!({"bones":[{"name":"a"},{"name":"b"},
        {"name":"c"},{"name":"d"},{"name":"e"}]}))
    .unwrap();
    let p = [[1., 0., 0.], [0., 1., 0.], [-1., 0., 0.]];
    let (skin, s) = bind_with_stats(&rig, &p, &[0, 1, 2], &[], Method::Surface).unwrap();
    assert_eq!(s.max_influences, 4);
    for v in rows(&skin) {
        assert_eq!(v.joints, [0, 1, 2, 3]);
        assert_eq!(v.weights, [0.25; 4]);
    }
}

#[test]
fn bad_indices_ranges_nonfinite_points_and_over_budget_fail_before_graph_build() {
    let (mut p, f) = bar();
    let rig = arm();
    let check = |points: &[[f32; 3]], face: &[u32], regions: &[Region]| {
        bind_with_stats(&rig, points, face, regions, Method::Voxel).is_err()
    };
    assert!(check(&p, &[0, 1, 999], &[]));
    assert!(check(&p, &[], &[]));
    let mut bad = Region {
        name: "bad".into(),
        first: 0,
        count: 1,
        bones: vec!["upper".into()],
    };
    assert!(check(&p, &f, &[bad.clone()]));
    bad.count = p.len();
    bad.bones.push("missing".into());
    assert!(check(&p, &f, &[bad]));
    p[5][1] = f32::NAN;
    assert!(check(&p, &f, &[]));
    assert!(check(&vec![[0.; 3]; 300_001], &f, &[]));
}

#[test]
fn humanoid_glb_roundtrips_both_geodesic_modes() {
    let plan = BodyPlan::Humanoid;
    let source = rig_glb::figure_glb(plan).unwrap();
    for mode in [SkinMode::Geodesic, SkinMode::VoxelGeodesic] {
        let data = rig_glb::bind_glb_mode(&source, plan, &Default::default(), mode).unwrap();
        let model = DeformAsset::from_glb(&data).unwrap();
        let deform = model.meshes[0].primitives[0].as_ref().unwrap();
        let weights = deform.influences.as_deref().unwrap();
        normalized(weights, model.skins[0].joints.len());
        assert!(weights.iter().any(|w| w.weights[1] > 1e-4));
        eprintln!(
            "{mode:?}: {} vertices, {} mixed",
            weights.len(),
            weights.iter().filter(|w| w.weights[1] > 1e-4).count()
        );
    }
}
