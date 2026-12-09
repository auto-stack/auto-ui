//! PLAN-058 T-04: the UI-side segment/sweep/image2d arms against the landed
//! record ABI (`D-981-GFX-PORT-ABI`; auto-lang `5ee4d23c0`, receipt `381d7a364`).
//!
//! Values are the fixture's own numbers (`fixtures/plan058/topdown-node/main.at`
//! rows: ground 0 render-only, player 1, walls 2/3, targets 4/5), checked
//! element-by-element against `AGE_PORT_FIELDS` order. Charging lives in the 981
//! `AgeGfxSession`; these arms only execute and are therefore never metered.
use autographics_auto_driver::authoring::{
    document::Layer,
    gfx_host_arms::{
        GfxArg, GfxFault, GfxReturn, GfxValue, HostRow, NeutralGfxHost, IMAGE_SYMBOL, SEGMENT_SYMBOL,
        SWEEP_SYMBOL,
    },
};
use sha2::{Digest, Sha256};
use std::time::Instant;

const ASSET: &str = "95a08525ebe48c2423f04ecb8105965109c5a1c6b55fb6d15c154f3338a5bbb1.png";

fn rows() -> Vec<HostRow> {
    vec![
        HostRow {
            ordinal: 0,
            world: [8.0, 0.0],
            half: [6.0, 4.0],
            layer: Layer::RenderOnly,
            visible: true,
        },
        HostRow {
            ordinal: 1,
            world: [4.0, 0.0],
            half: [0.4, 0.5],
            layer: Layer::Collision,
            visible: true,
        },
        HostRow {
            ordinal: 2,
            world: [10.0, 0.0],
            half: [1.0, 3.0],
            layer: Layer::Collision,
            visible: true,
        },
        HostRow {
            ordinal: 3,
            world: [4.0, -2.5],
            half: [1.0, 1.0],
            layer: Layer::Collision,
            visible: true,
        },
        HostRow {
            ordinal: 4,
            world: [4.0, 2.0],
            half: [0.5, 0.5],
            layer: Layer::Collision,
            visible: true,
        },
        HostRow {
            ordinal: 5,
            world: [4.0, 3.25],
            half: [0.5, 0.5],
            layer: Layer::Collision,
            visible: true,
        },
    ]
}

fn assets_root() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../autographics-node2d-pilot/fixtures/sprites2d/assets")
}

fn fixture_host() -> NeutralGfxHost {
    NeutralGfxHost::new(rows(), assets_root())
}

#[test]
fn segment_matches_the_abi_record_and_the_fixture_geometry() {
    let t0 = Instant::now();
    let mut host = fixture_host();
    let c = host
        .segment(1, true, 4.0, 0.0, 4.0, 6.0)
        .expect("segment executes");
    assert!(c.hit);
    assert_eq!(c.node, 4, "target_a (ordinal 4) is nearest");
    assert_eq!(c.t, 0.25, "bare box, no Minkowski: t=0.25 exactly");
    assert_eq!((c.point_x, c.point_y), (4.0, 1.5));
    assert_eq!((c.normal_x, c.normal_y), (0.0, -1.0), "bottom face normal");
    // Record order: hit, node, t, point_x, point_y, normal_x, normal_y.
    let record = host
        .dispatch_args(
            SEGMENT_SYMBOL,
            &[
                GfxArg::I32(1),
                GfxArg::Bool(true),
                GfxArg::F32(4.0),
                GfxArg::F32(0.0),
                GfxArg::F32(4.0),
                GfxArg::F32(6.0),
            ],
        )
        .expect("dispatch");
    assert_eq!(
        record,
        GfxReturn::Record(vec![
            GfxValue::Bool(true),
            GfxValue::I32(4),
            GfxValue::F32(0.25),
            GfxValue::F32(4.0),
            GfxValue::F32(1.5),
            GfxValue::F32(0.0),
            GfxValue::F32(-1.0),
        ]),
        "the record is AGE_PORT_FIELDS-ordered and exact"
    );
    match record {
        GfxReturn::Record(fields) => assert_eq!(fields.len(), 7),
        GfxReturn::Scalar(_) => panic!("segment returns a record"),
    }
    // Miss: node -1, t 1, point/normal 0.
    let miss = host.segment(1, true, 4.0, 0.0, 4.0, 1.0).expect("miss");
    assert!(!miss.hit);
    assert_eq!((miss.node, miss.t), (-1, 1.0));
    assert_eq!((miss.point_x, miss.point_y, miss.normal_x, miss.normal_y), (0.0, 0.0, 0.0, 0.0));
    println!(
        "PLAN058_TIMING test=segment_matches_the_abi_record_and_the_fixture_geometry ms={} node=4 t=0.25 record=7",
        t0.elapsed().as_millis()
    );
}

#[test]
fn sweep_matches_the_abi_record_minkowski_and_start_overlap() {
    let t0 = Instant::now();
    let mut moved = rows();
    moved[1].world = [8.533333, 0.0];
    let mut host = NeutralGfxHost::new(moved, assets_root());
    let s = host
        .sweep(1, true, 0.13333334, 0.0)
        .expect("sweep executes");
    assert!(s.hit);
    assert_eq!(s.node, 2, "the wall in the corridor");
    assert!(
        (s.t - 0.5).abs() <= 1e-4,
        "Minkowski entry t≈0.5, got {}",
        s.t
    );
    assert_eq!((s.origin_x, s.origin_y), (8.533333, 0.0), "origin = mover world");
    assert_eq!((s.normal_x, s.normal_y), (-1.0, 0.0), "left face normal");
    assert!(!s.start_overlap);
    // Record order: hit, node, t, origin_x, origin_y, normal_x, normal_y,
    // start_overlap.
    let record = host
        .dispatch_args(
            SWEEP_SYMBOL,
            &[
                GfxArg::I32(1),
                GfxArg::Bool(true),
                GfxArg::F32(0.13333334),
                GfxArg::F32(0.0),
            ],
        )
        .expect("dispatch");
    match &record {
        GfxReturn::Record(fields) => {
            assert_eq!(fields.len(), 8, "Sweep2D has 8 port fields");
            assert_eq!(fields[0], GfxValue::Bool(true));
            assert_eq!(fields[1], GfxValue::I32(2));
            match fields[2] {
                GfxValue::F32(t) => assert!((t - 0.5).abs() <= 1e-4),
                ref other => panic!("t is f32: {other:?}"),
            }
            assert_eq!(fields[3], GfxValue::F32(8.533333));
            assert_eq!(fields[4], GfxValue::F32(0.0));
            assert_eq!(fields[5], GfxValue::F32(-1.0));
            assert_eq!(fields[6], GfxValue::F32(0.0));
            assert_eq!(fields[7], GfxValue::Bool(false));
        }
        GfxReturn::Scalar(_) => panic!("sweep returns a record"),
    }
    // Inside the expanded wall box: t=0 and start_overlap in either direction.
    let mut inside = rows();
    inside[1].world = [9.5, 0.0];
    let inside_host = NeutralGfxHost::new(inside, assets_root());
    for dx in [1.0, -1.0] {
        let s = inside_host
            .sweep(1, true, dx, 0.0)
            .expect("inside sweep executes");
        assert!(s.hit && s.node == 2, "the containing wall, not a farther row");
        assert_eq!(s.t, 0.0, "start overlap is t=0");
        assert!(s.start_overlap);
        assert_eq!((s.normal_x, s.normal_y), (0.0, 0.0), "no hit face");
    }
    // Miss keeps the origin and t=1: outside wall 2 at x=8.533333, moving away (-X).
    let miss = host.sweep(1, true, -1.0, 0.0).expect("away sweep");
    assert!(
        !miss.hit && miss.node == -1 && miss.t == 1.0 && !miss.start_overlap,
        "moving away from outside cannot enter the wall behind the origin"
    );
    assert_eq!((miss.origin_x, miss.origin_y), (8.533333, 0.0));
    println!(
        "PLAN058_TIMING test=sweep_matches_the_abi_record_minkowski_and_start_overlap ms={} node=2 t≈0.5 inside=(t0,overlap) record=8",
        t0.elapsed().as_millis()
    );
}

#[test]
fn ground_layer_decides_candidacy_and_render_only_mover_is_named() {
    let t0 = Instant::now();
    let mut host = fixture_host();
    // Positive: the render-only ground is never hit or selected.
    let c = host.segment(1, true, 4.0, 0.0, 4.0, 6.0).expect("segment");
    assert_ne!(c.node, 0, "the ground is not a candidate");
    // Admit the ground as a collision row: both arms hit it at t=0/overlap.
    let mut admitted = rows();
    admitted[0].layer = Layer::Collision;
    let mut host = NeutralGfxHost::new(admitted, assets_root());
    let c = host.segment(1, true, 4.0, 0.0, 4.0, 6.0).expect("segment");
    assert!(c.hit);
    assert_eq!((c.node, c.t), (0, 0.0), "the ground wins with t=0 (055)");
    let s = host.sweep(1, true, 0.1, 0.0).expect("sweep");
    assert_eq!((s.node, s.t), (0, 0.0), "sweep start overlap on the ground");
    assert!(s.start_overlap);
    // A render-only mover is a named refusal.
    let mut host = fixture_host();
    let err = host.sweep(0, true, 0.1, 0.0).expect_err("render-only mover");
    assert_fault(&err, "age-gfx.render-only-mover");
    let err = host
        .segment(0, true, 4.0, 0.0, 4.0, 6.0)
        .expect_err("render-only mover");
    assert_fault(&err, "age-gfx.render-only-mover");
    // Out-of-range rows are named too.
    assert_fault(&host.sweep(9, true, 1.0, 0.0).expect_err("row 9"), "age-gfx.bad-row");
    assert_fault(
        &host.segment(-1, true, 0.0, 0.0, 1.0, 1.0).expect_err("row -1"),
        "age-gfx.bad-row",
    );
    println!(
        "PLAN058_TIMING test=ground_layer_decides_candidacy_and_render_only_mover_is_named ms={} positive=(node4) admitted=(node0,t0,overlap) faults=render-only-mover/bad-row",
        t0.elapsed().as_millis()
    );
}

fn assert_fault(fault: &GfxFault, code: &str) {
    assert_eq!(fault.code, code, "fault code: {}", fault.message);
}

#[test]
fn image2d_record_is_content_identity_and_image_faults_are_named() {
    let t0 = Instant::now();
    let mut host = fixture_host();
    let image = host.image_png(ASSET).expect("image2d.png");
    let bytes = std::fs::read(assets_root().join(ASSET)).expect("fixture png");
    let want_sha = format!("{:x}", Sha256::digest(&bytes));
    assert_eq!(image.sha256, want_sha, "sha256 is the full content identity");
    assert_eq!(image.byte_length, bytes.len() as i32);
    // Independent IHDR read via the png dev-dependency.
    let decoder = png::Decoder::new(std::io::Cursor::new(&bytes));
    let reader = decoder.read_info().expect("png info");
    let info = reader.info();
    assert_eq!((image.width, image.height), (96, 32));
    assert_eq!((image.width as u32, info.width), (96, 96), "both widths come from IHDR");
    assert_eq!(image.height as u32, info.height);
    // Record order: sha256 Str, byte_length i32, width i32, height i32.
    let record = host
        .dispatch_args(IMAGE_SYMBOL, &[GfxArg::Str(ASSET.into())])
        .expect("dispatch");
    assert_eq!(
        record,
        GfxReturn::Record(vec![
            GfxValue::Str(want_sha.clone()),
            GfxValue::I32(bytes.len() as i32),
            GfxValue::I32(96),
            GfxValue::I32(32),
        ])
    );
    // Faults: missing, path escape (relative and absolute), bad magic.
    let missing = host.image_png("nope.png").expect_err("missing");
    assert_fault(&missing, "age-gfx.image-missing");
    for escape in ["../assets/x.png", "..\\x.png", "C:\\windows\\x.png", "/etc/x.png"] {
        let err = host.image_png(escape).expect_err("escape");
        assert_fault(&err, "age-gfx.image-path");
    }
    let junk_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/plan058-t04-arms")
        .join(format!("{}", std::process::id()));
    std::fs::create_dir_all(&junk_dir).expect("junk dir");
    std::fs::write(junk_dir.join("junk.png"), b"not a png at all").expect("junk png");
    let mut junk = NeutralGfxHost::new(rows(), &junk_dir);
    let err = junk.image_png("junk.png").expect_err("bad magic");
    assert_fault(&err, "age-gfx.image-bad-png");
    println!(
        "PLAN058_TIMING test=image2d_record_is_content_identity_and_image_faults_are_named ms={} sha={} len={} 96x32 faults=missing/path/bad-png",
        t0.elapsed().as_millis(),
        &want_sha[..16],
        bytes.len()
    );
}

#[test]
fn dispatch_refuses_unknown_symbols_and_bad_arguments() {
    let t0 = Instant::now();
    let mut host = fixture_host();
    assert_fault(
        &host.dispatch_args("age.row.place.v1", &[GfxArg::I32(1)]).expect_err("scalar op"),
        "age-gfx.unknown-op",
    );
    assert_fault(
        &host.dispatch_args("age.nope.v1", &[]).expect_err("unknown"),
        "age-gfx.unknown-op",
    );
    // Wrong arity / wrong variant / non-finite endpoint.
    assert_fault(
        &host
            .dispatch_args(
                SEGMENT_SYMBOL,
                &[GfxArg::I32(1), GfxArg::Bool(true), GfxArg::F32(4.0), GfxArg::F32(0.0), GfxArg::F32(4.0)]
                    .to_vec(),
            )
            .expect_err("5 args"),
        "age-gfx.bad-args",
    );
    assert_fault(
        &host
            .dispatch_args(
                SEGMENT_SYMBOL,
                &[
                    GfxArg::I32(1),
                    GfxArg::I32(1),
                    GfxArg::F32(4.0),
                    GfxArg::F32(0.0),
                    GfxArg::F32(4.0),
                    GfxArg::F32(6.0),
                ],
            )
            .expect_err("visible_only as i32"),
        "age-gfx.bad-args",
    );
    assert_fault(
        &host
            .dispatch_args(SWEEP_SYMBOL, &[GfxArg::I32(1), GfxArg::Bool(true), GfxArg::F32(f32::NAN), GfxArg::F32(0.0)])
            .expect_err("NaN"),
        "age-gfx.bad-args",
    );
    assert_fault(
        &host
            .dispatch_args(IMAGE_SYMBOL, &[GfxArg::I32(1)])
            .expect_err("image arg as i32"),
        "age-gfx.bad-args",
    );
    println!(
        "PLAN058_TIMING test=dispatch_refuses_unknown_symbols_and_bad_arguments ms={} faults=unknown-op/bad-args",
        t0.elapsed().as_millis()
    );
}

#[test]
fn arms_do_not_charge_and_visible_only_filters_rows() {
    let t0 = Instant::now();
    let mut host = fixture_host();
    // The 981 AgeGfxSession owns the 32-credit pool; these arms never meter, so
    // repeating a paid op many times cannot fault here.
    for _ in 0..10 {
        assert!(host.segment(1, true, 4.0, 0.0, 4.0, 6.0).is_ok());
        assert!(host.sweep(1, true, 0.1, 0.0).is_ok());
    }
    // visible_only skips an invisible nearest target: target_a hidden -> node 5.
    let mut hidden = rows();
    hidden[4].visible = false;
    let host = NeutralGfxHost::new(hidden, assets_root());
    let c = host.segment(1, true, 4.0, 0.0, 4.0, 6.0).expect("segment");
    assert_eq!(c.node, 5, "the far target, because the near one is invisible");
    // Without the filter the invisible row is a legal candidate again.
    let c = host.segment(1, false, 4.0, 0.0, 4.0, 6.0).expect("segment");
    assert_eq!(c.node, 4);
    println!(
        "PLAN058_TIMING test=arms_do_not_charge_and_visible_only_filters_rows ms={} repeats=10 visible_only=5/no-filter=4",
        t0.elapsed().as_millis()
    );
}

/// PLAN-103 V-T5 (AG023 D-04): negative-axis sweep and bare-box segment against
/// ordinary non-tile rows, with positive mirror, away-travel, start-overlap,
/// tie-breaking, and render-only ground controls.
#[test]
fn v_t5_negative_axis_sweep_and_segment_first_contact() {
    let t0 = Instant::now();
    let make_scene = |wall_world: [f32; 2], wall_half: [f32; 2], ground_layer: Layer| {
        vec![
            HostRow {
                ordinal: 0,
                world: [0.0, 0.0],
                half: [10.0, 10.0],
                layer: ground_layer,
                visible: true,
            },
            HostRow {
                ordinal: 1,
                world: [0.0, 0.0],
                half: [0.5, 0.5],
                layer: Layer::Collision,
                visible: true,
            },
            HostRow {
                ordinal: 2,
                world: wall_world,
                half: wall_half,
                layer: Layer::Collision,
                visible: true,
            },
        ]
    };

    // Run 1 (-X): wall box [-3, -2] x [-1, 1], mover at (0, 0) half 0.5, dx = -4.
    // Expanded wall is [-3.5, -1.5] x [-1.5, 1.5] => t = 1.5 / 4 = 0.375, stop (-1.5, 0).
    let host_x = NeutralGfxHost::new(make_scene([-2.5, 0.0], [0.5, 1.0], Layer::RenderOnly), assets_root());
    let sx = host_x.sweep(1, true, -4.0, 0.0).expect("-X sweep");
    assert!(sx.hit, "V-T5 -X sweep must hit wall 2");
    assert_eq!(sx.node, 2);
    assert!((sx.t - 0.375).abs() <= 1e-6, "expected t=0.375, got {}", sx.t);
    assert!(!sx.start_overlap);
    assert_eq!((sx.origin_x, sx.origin_y), (0.0, 0.0));
    assert_eq!((sx.normal_x, sx.normal_y), (1.0, 0.0), "+X face normal");
    let stop_x = (sx.origin_x + -4.0 * sx.t, sx.origin_y);
    assert!((stop_x.0 - -1.5).abs() <= 1e-6 && stop_x.1.abs() <= 1e-6, "stop {stop_x:?}");

    // Shared segment on the same bare box [-3, -2] x [-1, 1] (no mover half-width): t = 2/4 = 0.5.
    let cx = host_x.segment(1, true, 0.0, 0.0, -4.0, 0.0).expect("-X segment");
    assert!(cx.hit, "V-T5 -X segment must hit wall 2");
    assert_eq!(cx.node, 2);
    assert!((cx.t - 0.5).abs() <= 1e-6, "expected bare-box t=0.5, got {}", cx.t);
    assert!((cx.point_x - -2.0).abs() <= 1e-6 && cx.point_y.abs() <= 1e-6);
    assert_eq!((cx.normal_x, cx.normal_y), (1.0, 0.0));

    // Away control: moving +X away from the -X wall misses cleanly.
    let away_x = host_x.sweep(1, true, 4.0, 0.0).expect("away +X sweep");
    assert!(!away_x.hit && away_x.node == -1 && away_x.t == 1.0 && !away_x.start_overlap);

    // Positive mirror control: wall [2, 3] x [-1, 1], dx = +4 => t = 0.375, stop (1.5, 0).
    let mirror_x = NeutralGfxHost::new(make_scene([2.5, 0.0], [0.5, 1.0], Layer::RenderOnly), assets_root());
    let mx = mirror_x.sweep(1, true, 4.0, 0.0).expect("+X mirror sweep");
    assert!(mx.hit && mx.node == 2 && (mx.t - 0.375).abs() <= 1e-6 && !mx.start_overlap);
    assert_eq!((mx.normal_x, mx.normal_y), (-1.0, 0.0));
    assert!(((mx.origin_x + 4.0 * mx.t) - 1.5).abs() <= 1e-6);

    // Start-overlap control on -X: mover starts inside expanded wall at (-2.5, 0).
    let mut ov_x_rows = make_scene([-2.5, 0.0], [0.5, 1.0], Layer::RenderOnly);
    ov_x_rows[1].world = [-2.5, 0.0];
    let ov_x = NeutralGfxHost::new(ov_x_rows, assets_root())
        .sweep(1, true, -4.0, 0.0)
        .expect("-X overlap sweep");
    assert!(ov_x.hit && ov_x.node == 2 && ov_x.t == 0.0 && ov_x.start_overlap);
    assert_eq!((ov_x.normal_x, ov_x.normal_y), (0.0, 0.0));

    // Tie and nearest controls on -X: equal t keeps lower ordinal 2; closer ordinal 3 wins.
    let mut tie_rows = make_scene([-2.5, 0.0], [0.5, 1.0], Layer::RenderOnly);
    tie_rows.push(HostRow {
        ordinal: 3,
        world: [-2.5, 0.0],
        half: [0.5, 1.0],
        layer: Layer::Collision,
        visible: true,
    });
    let tie = NeutralGfxHost::new(tie_rows, assets_root())
        .sweep(1, true, -4.0, 0.0)
        .expect("-X tie sweep");
    assert!(tie.hit && tie.node == 2 && (tie.t - 0.375).abs() <= 1e-6);

    let mut near_rows = make_scene([-2.5, 0.0], [0.5, 1.0], Layer::RenderOnly);
    near_rows.push(HostRow {
        ordinal: 3,
        world: [-1.7, 0.0],
        half: [0.5, 1.0],
        layer: Layer::Collision,
        visible: true,
    });
    let near = NeutralGfxHost::new(near_rows, assets_root())
        .sweep(1, true, -4.0, 0.0)
        .expect("-X nearest sweep");
    assert!(near.hit && near.node == 3 && (near.t - 0.175).abs() <= 1e-6);

    // Run 2 (-Y): wall box [-1, 1] x [-3, -2], mover at (0, 0) half 0.5, dy = -4.
    // Expanded wall is [-1.5, 1.5] x [-3.5, -1.5] => t = 1.5 / 4 = 0.375, stop (0, -1.5).
    let host_y = NeutralGfxHost::new(make_scene([0.0, -2.5], [1.0, 0.5], Layer::RenderOnly), assets_root());
    let sy = host_y.sweep(1, true, 0.0, -4.0).expect("-Y sweep");
    assert!(sy.hit, "V-T5 -Y sweep must hit wall 2");
    assert_eq!(sy.node, 2);
    assert!((sy.t - 0.375).abs() <= 1e-6, "expected t=0.375, got {}", sy.t);
    assert!(!sy.start_overlap);
    assert_eq!((sy.origin_x, sy.origin_y), (0.0, 0.0));
    assert_eq!((sy.normal_x, sy.normal_y), (0.0, 1.0), "+Y face normal");
    let stop_y = (sy.origin_x, sy.origin_y + -4.0 * sy.t);
    assert!(stop_y.0.abs() <= 1e-6 && (stop_y.1 - -1.5).abs() <= 1e-6, "stop {stop_y:?}");

    // Shared segment on the same bare box [-1, 1] x [-3, -2]: t = 2/4 = 0.5.
    let cy = host_y.segment(1, true, 0.0, 0.0, 0.0, -4.0).expect("-Y segment");
    assert!(cy.hit, "V-T5 -Y segment must hit wall 2");
    assert_eq!(cy.node, 2);
    assert!((cy.t - 0.5).abs() <= 1e-6, "expected bare-box t=0.5, got {}", cy.t);
    assert!(cy.point_x.abs() <= 1e-6 && (cy.point_y - -2.0).abs() <= 1e-6);
    assert_eq!((cy.normal_x, cy.normal_y), (0.0, 1.0));

    // Away control (+Y away from -Y wall) and positive mirror ([ -1, 1 ] x [ 2, 3 ]).
    let away_y = host_y.sweep(1, true, 0.0, 4.0).expect("away +Y sweep");
    assert!(!away_y.hit && away_y.node == -1 && away_y.t == 1.0 && !away_y.start_overlap);
    let mirror_y = NeutralGfxHost::new(make_scene([0.0, 2.5], [1.0, 0.5], Layer::RenderOnly), assets_root());
    let my = mirror_y.sweep(1, true, 0.0, 4.0).expect("+Y mirror sweep");
    assert!(my.hit && my.node == 2 && (my.t - 0.375).abs() <= 1e-6 && !my.start_overlap);
    assert_eq!((my.normal_x, my.normal_y), (0.0, -1.0));
    assert!(((my.origin_y + 4.0 * my.t) - 1.5).abs() <= 1e-6);

    // Start-overlap control on -Y.
    let mut ov_y_rows = make_scene([0.0, -2.5], [1.0, 0.5], Layer::RenderOnly);
    ov_y_rows[1].world = [0.0, -2.5];
    let ov_y = NeutralGfxHost::new(ov_y_rows, assets_root())
        .sweep(1, true, 0.0, -4.0)
        .expect("-Y overlap sweep");
    assert!(ov_y.hit && ov_y.node == 2 && ov_y.t == 0.0 && ov_y.start_overlap);

    // Non-blocking ground control: admitting ground as Collision causes t=0 overlap.
    let ground_col = NeutralGfxHost::new(
        make_scene([-2.5, 0.0], [0.5, 1.0], Layer::Collision),
        assets_root(),
    )
    .sweep(1, true, -4.0, 0.0)
    .expect("collision ground -X sweep");
    assert!(ground_col.hit && ground_col.node == 0 && ground_col.t == 0.0 && ground_col.start_overlap);

    println!(
        "PLAN103_TIMING test=v_t5_negative_axis_sweep_and_segment_first_contact ms={} x_t=0.375 y_t=0.375 seg_t=0.5",
        t0.elapsed().as_millis()
    );
}
