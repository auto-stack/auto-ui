use super::super::super::{motion, Face, Hair};
use super::*;

#[test]
fn art_directed_rims_cover_the_iris_and_mouth_at_both_resolutions() {
    use super::super::super::look::Look;
    for subdivide in [false, true] {
        for sign in [-1.0, 1.] {
            let spec = super::super::BaseMesh {
                subdivide,
                ..Default::default()
            };
            let p = Profile {
                native_face: true,
                groom: Some(Default::default()),
                face: Face {
                    smile: 0.,
                    ..Default::default()
                },
                base_mesh: Some(spec),
                look: Some(Look {
                    angularity: sign,
                    eye_open: -sign,
                    eye_tilt: sign,
                    nose_tip: sign,
                    mouth_width: sign,
                    lip_fullness: -sign,
                    brow_tilt: sign,
                    ..Default::default()
                }),
                ..Default::default()
            };
            let (points, normals) = fitted(p, spec);
            let cage = cage::source(subdivide);
            assert_eq!(points.len(), cage.p.len());
            assert!(normals.iter().all(|n| n.is_finite()));
            let posed = |i: usize, channel| {
                let row = cage.rows[i];
                let jaw = row
                    .joints
                    .iter()
                    .position(|&j| j == 27)
                    .map_or(0., |j| row.weights[j]);
                let raw = cage.p[i] * 1000.;
                let point = points[i] * 1000.;
                point + Site { raw, jaw }.delta(channel, point, p)
            };
            let upper = points[6785].y * 1000.;
            let lower = points[6828].y * 1000.;
            let iris_top = 1672.64 + 6.13 - sign * 0.13;
            assert!(upper < iris_top - 0.92 && upper - lower > 7.0);
            assert!((posed(6785, 0).y - posed(6828, 0).y).abs() < 0.09);
            let contact = (points[474].y - points[493].y) * 1000.;
            assert!(contact.abs() < 0.32, "lip contact gap: {contact} mm");
            assert!(posed(474, 3).y - posed(493, 3).y > 15.);
        }
    }
}

#[test]
fn native_sculpt_controls_are_local_and_opt_in() {
    use super::super::super::look::Look;
    use super::super::beauty;
    let cage = cage::source(false);
    let legacy = Profile::default();
    let original = [0.8, 0.51, 0.38];
    for &v in &cage.p {
        assert_eq!(beauty::sculpt(v, v, legacy), v);
        assert_eq!(beauty::tint(v, v, legacy, original), original);
    }
    let profile = |amount: f32| Profile {
        native_face: true,
        groom: Some(Default::default()),
        base_mesh: Some(Default::default()),
        look: Some(Look {
            nose_tip: amount,
            mouth_width: amount,
            lip_fullness: amount,
            lip_tint: amount,
            eye_tilt: amount,
            stubble: amount.max(0.),
            ..Default::default()
        }),
        ..Default::default()
    };
    let draw = |i: usize, amount: f32| {
        let raw = cage.p[i];
        let p = profile(amount);
        let v = beauty::sculpt(raw, raw, p);
        (v, beauty::tint(raw, v, p, original))
    };
    assert!(draw(297, 1.).0.z - draw(297, -1.).0.z > 0.005);
    assert!(draw(7176, 1.).0.x - draw(7176, -1.).0.x > 0.005);
    assert!(draw(6805, 1.).0.y - draw(6805, -1.).0.y > 0.001);
    let (full, red) = draw(509, 1.);
    let (thin, pale) = draw(509, -1.);
    assert!(full.y > thin.y && red[1] < pale[1]);
    assert!(draw(5162, 1.).1[0] < draw(5162, -1.).1[0]);
    let shoulder = vec3(0.2, 1.48, 0.);
    assert_eq!(beauty::sculpt(shoulder, shoulder, profile(1.)), shoulder);
}

fn sample(subdivide: bool, action: bool) -> (Mesh, Profile, Vec<MorphTarget>) {
    let spec = super::super::BaseMesh {
        subdivide,
        ..Default::default()
    };
    let p = Profile {
        native_face: true,
        base_mesh: Some(spec),
        face: Face {
            hair: Hair::Shaved,
            ..Default::default()
        },
        groom: Some(Default::default()),
        action: action.then(Default::default),
        ..Default::default()
    };
    let mut m = Mesh::new(&motion::joints(p.face));
    super::super::append(&mut m, p, spec).unwrap();
    m.compact();
    let t = targets(&m, p).unwrap();
    (m, p, t)
}

#[test]
fn native_targets_keep_the_control_rows_and_close_only_the_requested_lid() {
    let (m, _, targets) = sample(false, true);
    assert_eq!(targets.len(), 24);
    let body = region(&m, "hm08_body").unwrap();
    assert_eq!(body.len(), m.hm08.len());
    let attached = region(&m, "face_skin").unwrap();
    let globe = region(&m, "left_eye").unwrap();
    let teeth = region(&m, "hm08_upper_teeth").unwrap();
    let tongue = region(&m, "hm08_tongue").unwrap();
    for (k, t) in targets.iter().enumerate() {
        let d = t.positions.as_ref().unwrap();
        assert_eq!(d.len(), m.p.len());
        assert_eq!(t.normals.as_ref().unwrap().len(), m.p.len());
        assert!(
            d.iter().flatten().any(|v| v.abs() > 0.0005),
            "inactive channel {k}"
        );
        assert!(d[globe.clone()].iter().all(|v| *v == [0.; 3]));
        assert!(d[teeth.clone()].iter().all(|v| *v == [0.; 3]));
        if matches!(k, 9 | 10 | 12 | 13) {
            assert!(d[attached.clone()]
                .iter()
                .flatten()
                .any(|v| v.abs() > 0.001));
            assert!(d.iter().zip(&m.p).all(|(&v, p)| (if matches!(k, 9 | 12) {
                p.x
            } else {
                -p.x
            }) > -0.005
                || v == [0.; 3]));
        }
        if k == 22 {
            assert!(d[tongue.clone()].iter().any(|v| v[1] > 0.003));
            assert!(d[body.clone()].iter().all(|v| *v == [0.; 3]));
        }
    }
    let row = |k| m.hm08.iter().position(|&id| id == k).unwrap();
    let y = |k, channel: usize| {
        let i = row(k);
        m.p[i].y + targets[channel].positions.as_ref().unwrap()[i][1]
    };
    assert!((y(6785, 0) - y(6828, 0)).abs() < 0.0001);
    assert!(y(474, 3) - y(493, 3) > 0.015);
}

#[test]
fn subdivided_control_cage_has_a_visible_dental_arcade_when_open() {
    use glam::vec2;
    let (m, _, targets) = sample(true, false);
    assert_eq!(targets.len(), 12);
    let open = targets[3].positions.as_ref().unwrap();
    let teeth = region(&m, "hm08_upper_teeth").unwrap();
    let mut depth = f32::NEG_INFINITY;
    let mut hit = None;
    let query = vec2(0.00373, 1.6004);
    for indices in m.idx.chunks_exact(3) {
        let ids = [indices[0], indices[1], indices[2]].map(|i| i as usize);
        let [a, b, c] = ids.map(|i| m.p[i] + Vec3::from_array(open[i]));
        let u = (b - a).truncate();
        let v = (c - a).truncate();
        let area = u.perp_dot(v);
        if area <= 0. {
            continue;
        }
        let t = query - a.truncate();
        let ub = t.perp_dot(v) / area;
        let vc = u.perp_dot(t) / area;
        let wa = 1. - ub - vc;
        let z = a.z * wa + b.z * ub + c.z * vc;
        if wa.min(ub).min(vc) >= 0. && z > depth {
            depth = z;
            hit = Some(ids[0]);
        }
    }
    assert!(
        teeth.contains(&hit.unwrap()),
        "unexpected surface {hit:?} at {depth}"
    );
    let mut lookup = std::collections::BTreeMap::new();
    for (i, &k) in m.hm08.iter().enumerate() {
        if let Some(existing) = lookup.insert(k, open[i]) {
            assert_eq!(existing, open[i]);
        }
    }
}
