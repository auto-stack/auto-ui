use super::{hands, head, Face, Rig};
use crate::render3d::ik::solve_two_bone;
use glam::{vec3, Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

type Joint = (String, String, [f32; 3]);
pub(super) fn joints(face: Face) -> Vec<Joint> {
    let mut out = Vec::new();
    let mut add =
        |name: &str, parent: &str, p: [f32; 3]| out.push((name.to_owned(), parent.to_owned(), p));
    add("pelvis", "", [0., 0.936, 0.]);
    add("spine", "pelvis", [0., 1.076, 0.]);
    add("chest", "spine", [0., 1.267, 0.]);
    add("neck", "chest", [0., 1.494, -0.012]);
    add("head", "neck", [0., 1.568, -0.018]);
    for (side, s) in [("left", 1.), ("right", -1.)] {
        let b = |n: &str| format!("{side}_{n}");
        add(&b("clavicle"), "chest", [s * 0.034, 1.417, -0.006]);
        add(&b("upper_arm"), &b("clavicle"), [s * 0.19, 1.456, 0.]);
        add(&b("forearm"), &b("upper_arm"), [s * 0.477, 1.456, 0.]);
        add(&b("elbow_support"), &b("upper_arm"), [s * 0.477, 1.456, 0.]);
        add(&b("forearm_twist"), &b("forearm"), [s * 0.60, 1.456, 0.]);
        add(&b("hand"), &b("forearm"), [s * 0.737, 1.456, 0.]);
        add(&b("thigh"), "pelvis", [s * 0.093, 0.919, 0.]);
        add(&b("shin"), &b("thigh"), [s * 0.093, 0.505, 0.028]);
        add(&b("knee_support"), &b("thigh"), [s * 0.093, 0.505, 0.028]);
        add(&b("foot"), &b("shin"), [s * 0.093, 0.09, -0.022]);
        add(&b("toe"), &b("foot"), [s * 0.093, 0.045, 0.119]);
    }
    out.extend(head::joints(face));
    out.extend(hands::joints());
    out
}

pub(in crate::asset3d) fn skeleton(
    bounds: [[f32; 3]; 2],
    points: &BTreeMap<String, [f32; 3]>,
) -> Result<Rig, String> {
    let mut bones = vec![];
    let mut known = BTreeMap::new();
    let [lo, hi] = bounds.map(Vec3::from_array);
    for (name, parent, _) in joints(Default::default()) {
        let p = Vec3::from_array(
            *points
                .get(&name)
                .ok_or_else(|| format!("missing human landmark '{name}'; fit a human mesh"))?,
        );
        if !p.is_finite() || p.cmplt(lo).any() || p.cmpgt(hi).any() {
            return Err(format!("human landmark '{name}' outside mesh"));
        }
        let mut bone = json!({"name":name});
        let offset = if parent.is_empty() {
            p
        } else {
            bone["parent"] = json!(parent);
            let d: Vec3 = p - known[&parent];
            if d.length() < 0.00001 {
                return Err(format!("collapsed human bone '{name}'"));
            }
            d
        };
        bone["offset"] = json!(offset.to_array());
        known.insert(name, p);
        bones.push(bone);
    }
    if let Some(k) = points.keys().find(|k| !known.contains_key(*k)) {
        return Err(format!("unknown human landmark '{k}'"));
    }
    let scale = known["pelvis"].y / 0.936;
    let rig: Rig = serde_json::from_value(json!({"bones":bones,"clips":clips(scale)}))
        .map_err(|e| e.to_string())?;
    rig.validate()?;
    Ok(rig)
}

const X: [i32; 3] = [1, 0, 0];
const Y: [i32; 3] = [0, 1, 0];
const Z: [i32; 3] = [0, 0, 1];
fn angle(b: &str, axis: [i32; 3], a: f32) -> Value {
    json!({"bone":b,"kind":"keyframes","axis":axis,"keys":[[0,a],[1,a]]})
}
fn swing(b: &str, axis: [i32; 3], a: f32, n: i32) -> Value {
    json!({"bone":b,"axis":axis,"amplitude":a,"cycles":n})
}
fn clips(scale: f32) -> Value {
    let mut idle = vec![
        swing("chest", X, 1.7, 1),
        swing("head", Y, 8., 1),
        swing("left_eye", Y, 9., 2),
        swing("right_eye", Y, 9., 2),
        swing("jaw", X, 2., 2),
    ];
    let mut walk = vec![swing("chest", Y, 5., 1), swing("head", Y, -3., 1)];
    let mut wave = vec![
        angle("right_upper_arm", Z, 77.),
        angle("right_forearm", Y, 14.),
        angle("left_clavicle", Z, 8.),
        angle("left_upper_arm", Z, 8.),
        angle("left_forearm", Z, 69.),
        swing("left_forearm", Z, 12., 2),
        swing("left_hand", Z, 23., 3),
        swing("head", Y, 12., 1),
    ];
    let mut crouch = vec![
        json!({"bone":"pelvis","kind":"translate_keys","axis":Y,"keys":[[0,0],[0.86,-0.31*scale],[1.14,-0.31*scale],[2,0]]}),
        json!({"bone":"pelvis","kind":"translate_keys","axis":Z,"keys":[[0,0],[0.86,-0.16*scale],[1.14,-0.16*scale],[2,0]]}),
        json!({"bone":"spine","kind":"keyframes","axis":X,"keys":[[0,0],[0.86,22],[1.14,22],[2,0]]}),
        json!({"bone":"head","kind":"keyframes","axis":X,"keys":[[0,0],[0.86,-15],[1.14,-15],[2,0]]}),
    ];
    let mut grip = hands::grip();
    for (side, s) in [("left", 1.), ("right", -1.)] {
        let arm = format!("{side}_upper_arm");
        let fore = format!("{side}_forearm");
        let hand = format!("{side}_hand");
        idle.extend([
            angle(&arm, Z, -s * 77.),
            angle(&fore, Y, -s * 12.),
            swing(&arm, X, 3., 1),
        ]);
        walk.extend([
            swing(&arm, X, s * 21., 1),
            angle(&arm, Z, -s * 76.),
            angle(&fore, Y, -s * 21.),
        ]);
        grip.extend([
            angle(&arm, Y, -s * 62.),
            angle(&arm, Z, -s * 60.),
            angle(&fore, Z, s * 76.),
            swing(&hand, X, 18., 1),
        ]);
        crouch.extend([
            angle(&arm, Y, -s * 52.),
            angle(&arm, Z, -s * 54.),
            angle(&fore, Z, s * 56.),
        ]);
    }
    wave.push(angle("left_hand", X, 78.));
    json!({
        "idle":{"duration":2.0,"tracks":idle,"foot_ik":{}},
        "walk":{"duration":1.2,"tracks":walk,"foot_ik":{"stride":0.55*scale,"lift":0.106*scale}},
        "wave":{"duration":2.0,"tracks":wave,"foot_ik":{}},
        "grip":{"duration":2.0,"tracks":grip,"foot_ik":{}},
        "squat":{"duration":2.0,"tracks":crouch,"foot_ik":{}}
    })
}

#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FootIk {
    /// Travel in +Z per cycle. The in-place sole offsets cancel this motion.
    pub stride: f32,
    pub lift: f32,
    pub ground: [f32; 2],
}
pub(in crate::asset3d) fn validate_ik(
    ik: FootIk,
    ids: &BTreeMap<String, usize>,
    parents: &[Option<usize>],
) -> Result<(), String> {
    if !(0. ..=1.2).contains(&ik.stride)
        || !(0. ..=0.35).contains(&ik.lift)
        || ik.ground.iter().any(|v| !(-0.4..=0.4).contains(v))
    {
        return Err("invalid foot_ik stride, lift or ground".into());
    }
    if ids.get("pelvis") != Some(&0) || parents[0].is_some() {
        return Err("foot_ik requires human pelvis root".into());
    }
    for s in ["left", "right"] {
        let id = |n: &str| {
            ids.get(&format!("{s}_{n}"))
                .copied()
                .ok_or_else(|| format!("foot_ik missing {s}_{n}"))
        };
        for (a, b) in [
            ("thigh", "shin"),
            ("shin", "foot"),
            ("thigh", "knee_support"),
            ("upper_arm", "forearm"),
            ("upper_arm", "elbow_support"),
            ("forearm", "forearm_twist"),
            ("forearm", "hand"),
        ] {
            if parents[id(b)?] != Some(id(a)?) {
                return Err(format!("foot_ik expects {s}_{a} parent of {s}_{b}"));
            }
        }
        if parents[id("thigh")?] != Some(0) {
            return Err("foot_ik expects thigh under pelvis".into());
        }
    }
    Ok(())
}

pub(in crate::asset3d) fn apply_pose(
    rig: &Rig,
    pose: &mut [Mat4],
    ik: FootIk,
    phase: f32,
) -> Result<(), String> {
    if ik.ground.iter().any(|v| !(-0.4..=0.4).contains(v)) {
        return Err("ground heights outside -0.4..0.4 m".into());
    }
    let rest = rig.sample("", 0.)?;
    let mut targets = [Vec3::ZERO; 2];
    let mut shift = ik.ground[0].min(ik.ground[1]);
    let at = |p: &[Mat4], i: usize| p[i].w_axis.truncate();
    let sides = ["left", "right"];
    for (leg, s) in sides.iter().enumerate() {
        let id = |n: &str| rig.bone_index(&format!("{s}_{n}")).unwrap();
        let (a, b, c) = (id("thigh"), id("shin"), id("foot"));
        let t = (phase + leg as f32 * 0.5).fract();
        let (z, y) = if t < 0.5 {
            (0.25 - t, 0.)
        } else {
            let u = 2. * t - 1.;
            (
                -0.25 + 0.5 * u * u * (3. - 2. * u),
                (std::f32::consts::PI * u).sin().powi(2) * ik.lift,
            )
        };
        targets[leg] = at(&rest, c) + vec3(0., y + ik.ground[leg], z * ik.stride);
        let reach =
            at(&rest, b).distance(at(&rest, a)) + at(&rest, c).distance(at(&rest, b)) - 0.0002;
        let delta = targets[leg] - at(pose, a);
        let vertical = reach * reach - delta.x * delta.x - delta.z * delta.z;
        if vertical <= 0. {
            return Err("foot_ik target outside leg reach".into());
        }
        shift = shift.min(delta.y + vertical.sqrt());
    }
    // Lower all hips together before solving either foot. Retain original local
    // transforms for toe descendants and all unrelated branches.
    for p in pose.iter_mut() {
        p.w_axis.y += shift;
    }
    let original = pose.to_vec();
    for (leg, s) in sides.iter().enumerate() {
        let id = |n: &str| rig.bone_index(&format!("{s}_{n}")).unwrap();
        let (a, b, c) = (id("thigh"), id("shin"), id("foot"));
        let hip = at(pose, a);
        let u = at(&rest, b) - at(&rest, a);
        let v = at(&rest, c) - at(&rest, b);
        let result = solve_two_bone(hip, targets[leg], Vec3::Z, u.length(), v.length());
        if result.effector_error > 0.0001 {
            return Err("foot_ik cannot reach foot target".into());
        }
        let knee = result.joints[1];
        let foot = result.joints[2];
        let align = |v: Vec3, w: Vec3, p: Vec3| {
            Mat4::from_rotation_translation(
                Quat::from_rotation_arc(v.normalize(), w.normalize()),
                p,
            )
        };
        pose[a] = align(u, knee - hip, hip);
        pose[b] = align(v, foot - knee, knee);
        pose[c] = Mat4::from_translation(foot);
        let mut changed = vec![false; pose.len()];
        changed[a] = true;
        changed[b] = true;
        changed[c] = true;
        for i in 1..pose.len() {
            if changed[i] {
                continue;
            }
            if let Some(parent) = rig.parent_index(i).filter(|&j| changed[j]) {
                pose[i] = pose[parent] * original[parent].inverse() * original[i];
                changed[i] = true;
            }
        }
        // A joint-centred half bend holds the profile of the elbow and knee.
        // The roll helper takes half the wrist's twist about the forearm axis.
        for (from, to, support) in [
            ("thigh", "shin", "knee_support"),
            ("upper_arm", "forearm", "elbow_support"),
        ] {
            let q = Quat::from_mat4(&pose[id(from)]).slerp(Quat::from_mat4(&pose[id(to)]), 0.5);
            pose[id(support)] = Mat4::from_rotation_translation(q.normalize(), at(pose, id(to)));
        }
        let fore = Quat::from_mat4(&pose[id("forearm")]);
        let roll = fore.inverse() * Quat::from_mat4(&pose[id("hand")]);
        let twist = Quat::from_xyzw(roll.x, 0., 0., roll.w);
        if twist.length_squared() > 1e-9 {
            pose[id("forearm_twist")] *=
                Mat4::from_quat(Quat::IDENTITY.slerp(twist.normalize(), 0.5));
        }
    }
    if !pose.iter().all(|m| m.is_finite()) {
        return Err("non-finite foot_ik result".into());
    }
    Ok(())
}
