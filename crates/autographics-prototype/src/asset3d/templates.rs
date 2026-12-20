//! Proportional T-pose, standing quadruped and four-wheel templates. Y is up,
//! +Z is forward and +X is the subject's left. A tip closes a weighting segment.
//! Landmarks are absolute points in the mesh's coordinate system.
use super::rig::Rig;
use glam::Vec3;
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BodyPlan {
    Human,
    Humanoid,
    Quadruped,
    Vehicle,
}

type Point = [f32; 3];
type Joint = (&'static str, &'static str, Point);

// (joint, parent, fractions of the bounding box). Mirror left chains across X.
const HUMAN: &[Joint] = &[
    ("pelvis", "", [0.5, 0.51, 0.5]),
    ("spine", "pelvis", [0.5, 0.63, 0.5]),
    ("chest", "spine", [0.5, 0.76, 0.5]),
    ("neck", "chest", [0.5, 0.835, 0.5]),
    ("head", "neck", [0.5, 0.89, 0.5]),
    ("head_tip", "head", [0.5, 0.99, 0.5]),
    ("left_upper_arm", "chest", [0.60, 0.76, 0.5]),
    ("left_forearm", "left_upper_arm", [0.765, 0.76, 0.5]),
    ("left_hand", "left_forearm", [0.91, 0.76, 0.5]),
    ("left_hand_tip", "left_hand", [0.99, 0.76, 0.5]),
    ("left_thigh", "pelvis", [0.555, 0.50, 0.5]),
    ("left_shin", "left_thigh", [0.555, 0.285, 0.54]),
    ("left_foot", "left_shin", [0.555, 0.055, 0.40]),
    ("left_toe_tip", "left_foot", [0.555, 0.026, 0.96]),
];
const QUAD: &[Joint] = &[
    ("pelvis", "", [0.5, 0.57, 0.24]),
    ("spine", "pelvis", [0.5, 0.59, 0.43]),
    ("chest", "spine", [0.5, 0.63, 0.70]),
    ("neck", "chest", [0.5, 0.70, 0.78]),
    ("head", "neck", [0.5, 0.835, 0.875]),
    ("head_tip", "head", [0.5, 0.805, 0.985]),
    ("tail", "pelvis", [0.5, 0.64, 0.18]),
    ("tail_tip", "tail", [0.5, 0.73, 0.018]),
    ("front_left_upper", "chest", [0.80, 0.60, 0.70]),
    ("front_left_lower", "front_left_upper", [0.80, 0.325, 0.66]),
    ("front_left_paw", "front_left_lower", [0.80, 0.075, 0.705]),
    ("front_left_paw_tip", "front_left_paw", [0.80, 0.035, 0.78]),
    ("rear_left_upper", "pelvis", [0.80, 0.56, 0.24]),
    ("rear_left_lower", "rear_left_upper", [0.80, 0.32, 0.305]),
    ("rear_left_paw", "rear_left_lower", [0.80, 0.075, 0.22]),
    ("rear_left_paw_tip", "rear_left_paw", [0.80, 0.035, 0.295]),
];
const CAR: &[Joint] = &[
    ("body", "", [0.5, 0.5, 0.5]),
    ("front_left_steer", "body", [0.88, 0.36, 0.78]),
    ("front_left_wheel", "front_left_steer", [0.88, 0.20, 0.78]),
    (
        "front_left_wheel_tip",
        "front_left_wheel",
        [0.98, 0.20, 0.78],
    ),
    ("rear_left_wheel", "body", [0.88, 0.20, 0.22]),
    ("rear_left_wheel_tip", "rear_left_wheel", [0.98, 0.20, 0.22]),
];

pub fn generate(
    plan: BodyPlan,
    bounds: [Point; 2],
    landmarks: &BTreeMap<String, Point>,
) -> Result<Rig, String> {
    let [lo, hi] = bounds.map(Vec3::from_array);
    let span = hi - lo;
    if !span.is_finite() || span.min_element() <= 0.0 {
        return Err("auto-rig requires finite bounds with positive width, height and depth".into());
    }
    let joints = match plan {
        BodyPlan::Human => return super::human::skeleton(bounds, landmarks),
        BodyPlan::Humanoid => HUMAN,
        BodyPlan::Quadruped => QUAD,
        BodyPlan::Vehicle => CAR,
    };
    let mut points = BTreeMap::<String, Vec3>::new();
    let mut bones = Vec::new();
    for &(joint, parent, xyz) in joints {
        for side in ["left", "right"] {
            let mut q = Vec3::from_array(xyz);
            if side == "right" {
                if !joint.contains("left") {
                    continue;
                }
                q.x = 1.0 - q.x;
            }
            let name = joint.replace("left", side);
            let parent = parent.replace("left", side);
            let p = landmarks
                .get(&name)
                .map_or(lo + q * span, |&v| Vec3::from_array(v));
            if !p.is_finite() || p.cmplt(lo).any() || p.cmpgt(hi).any() {
                return Err(format!(
                    "landmark '{name}' must be finite and inside the mesh bounds"
                ));
            }
            let mut bone = json!({"name": name});
            let offset = if parent.is_empty() {
                p
            } else {
                let delta = p - points[&parent];
                if (delta / span).abs().max_element() < 1e-6 || delta.try_normalize().is_none() {
                    return Err(format!("zero-length link '{parent}' to '{name}'"));
                }
                bone["parent"] = json!(parent);
                delta
            };
            bone["offset"] = json!(offset.to_array());
            bones.push(bone);
            points.insert(name, p);
        }
    }
    if let Some(name) = landmarks.keys().find(|n| !points.contains_key(*n)) {
        return Err(format!("unknown {plan:?} landmark '{name}'"));
    }
    let clips = match plan {
        BodyPlan::Vehicle => drive(),
        BodyPlan::Humanoid | BodyPlan::Human => walk(true, span.y),
        BodyPlan::Quadruped => walk(false, span.y),
    };
    let rig: Rig = serde_json::from_value(json!({"bones":bones,"clips":clips}))
        .map_err(|e| format!("auto-rig template: {e}"))?;
    rig.validate()?;
    Ok(rig)
}

const X: Point = [1., 0., 0.];
const Y: Point = [0., 1., 0.];
const Z: Point = [0., 0., 1.];

fn swing(bone: &str, axis: Point, amplitude: f32, phase: f32) -> Value {
    json!({"bone":bone,"axis":axis,"amplitude":amplitude,"phase":phase})
}

fn keys(bone: &str, axis: Point, duration: f32, values: &[f32]) -> Value {
    let pairs: Vec<_> = values
        .iter()
        .enumerate()
        .map(|(i, &v)| [duration * (i as f32 / (values.len() - 1) as f32), v])
        .collect();
    json!({"bone":bone,"kind":"keyframes","axis":axis,"keys":pairs})
}

fn drive() -> Value {
    let mut tracks = Vec::new();
    for side in ["left", "right"] {
        tracks.push(swing(&format!("front_{side}_steer"), Y, 18., 45.));
        for end in ["front", "rear"] {
            tracks.push(json!({"bone":format!("{end}_{side}_wheel"),
                "kind":"spin","axis":X,"cycles":5}));
        }
    }
    json!({"drive":{"duration":2,"tracks":tracks}})
}

// Four phases: contact, stance, push-off, swing. Compensate the two joint
// angles at the ankle to keep the foot level. Front and rear knees flex in
// opposite directions. The diagonal pairs of paws move together.
fn leg(tracks: &mut Vec<Value>, names: [&str; 3], front: bool, opposite: bool) {
    let bend = if front { -1.0 } else { 1.0 };
    let hip = [-18., 0., 18., -24. * bend];
    let knee = [0., 0., 0., 46. * bend];
    let foot = [18., 0., -18., -22. * bend];
    for (bone, mut angles) in names.into_iter().zip([hip, knee, foot]) {
        if opposite {
            angles.rotate_left(2);
        }
        let [a, b, c, d] = angles;
        tracks.push(keys(bone, X, 1.2, &[a, b, c, d, a]));
    }
}

fn walk(human: bool, height: f32) -> Value {
    let mut bounce = keys(
        "pelvis",
        Y,
        1.2,
        &[-0.022 * height, 0., -0.022 * height, 0., -0.022 * height],
    );
    bounce["kind"] = json!("translate_keys");
    let mut tracks = vec![bounce, swing("head", Y, 5., 0.)];
    if human {
        tracks.push(swing("spine", Y, -6., 90.));
        leg(
            &mut tracks,
            ["left_thigh", "left_shin", "left_foot"],
            false,
            false,
        );
        leg(
            &mut tracks,
            ["right_thigh", "right_shin", "right_foot"],
            false,
            true,
        );
        for (side, sign) in [("left", 1.), ("right", -1.)] {
            let arm = format!("{side}_upper_arm");
            tracks.push(swing(&arm, X, sign * 22., 90.));
            tracks.push(keys(&arm, Z, 1.2, &[-sign * 74.; 2]));
            tracks.push(keys(&format!("{side}_forearm"), Y, 1.2, &[-sign * 19.; 2]));
        }
    } else {
        tracks.push(swing("tail", Y, 34., 20.));
        tracks.push(swing("neck", X, 8., 30.));
        for (prefix, front, opposite) in [
            ("front_left", true, false),
            ("front_right", true, true),
            ("rear_left", false, true),
            ("rear_right", false, false),
        ] {
            leg(
                &mut tracks,
                [
                    &format!("{prefix}_upper"),
                    &format!("{prefix}_lower"),
                    &format!("{prefix}_paw"),
                ],
                front,
                opposite,
            );
        }
    }
    let mut clips = json!({"walk":{"duration":1.2,"tracks":tracks}});
    if human {
        clips["wave"] = json!({"duration":2,"tracks":[
            keys("right_upper_arm", Z, 2., &[74.;2]),
            keys("left_upper_arm", Z, 2., &[4.,26.,21.,26.,4.]),
            keys("left_forearm", Z, 2., &[15.,62.,78.,52.,76.,56.,15.]),
            {"bone":"left_hand","axis":Z,"amplitude":26,"cycles":3},
            swing("head", Y, 11., 0.)
        ]});
    }
    clips
}

#[cfg(test)]
mod tests {
    use super::*;
    const BOUNDS: [Point; 2] = [[-1., 0., -2.], [1., 2., 2.]];

    #[test]
    fn templates_have_identity_rest_axes_and_looping_motion() {
        for (plan, count, clip, duration) in [
            (BodyPlan::Humanoid, 22, "walk", 1.2),
            (BodyPlan::Humanoid, 22, "wave", 2.),
            (BodyPlan::Quadruped, 24, "walk", 1.2),
            (BodyPlan::Vehicle, 11, "drive", 2.),
        ] {
            let rig = generate(plan, BOUNDS, &BTreeMap::new()).unwrap();
            assert_eq!(rig.bone_count(), count);
            for m in rig.sample("", 0.).unwrap() {
                assert_eq!(m.transform_vector3(Vec3::ONE), Vec3::ONE);
            }
            let start = rig.sample(clip, 0.).unwrap();
            assert_eq!(start, rig.sample(clip, duration).unwrap());
            assert_ne!(start, rig.sample(clip, duration * 0.25).unwrap());
        }
    }

    #[test]
    fn landmarks_override_absolute_joint_positions_only() {
        let mut marks = BTreeMap::from([("left_hand".into(), [0.71, 1.55, 0.1])]);
        let rig = generate(BodyPlan::Humanoid, BOUNDS, &marks).unwrap();
        let pose = rig.sample("", 0.).unwrap();
        let at = |name| pose[rig.bone_index(name).unwrap()].w_axis.truncate();
        assert!(at("left_hand").distance(Vec3::from_array(marks["left_hand"])) < 1e-5);
        assert!(at("left_hand_tip").distance(Vec3::new(0.98, 1.52, 0.)) < 1e-5);
        for bad in [[0.98, 1.52, 0.], [2., 0., 0.], [f32::NAN, 0., 0.]] {
            marks.insert("left_hand".into(), bad);
            assert!(generate(BodyPlan::Humanoid, BOUNDS, &marks).is_err());
        }
        assert!(generate(BodyPlan::Vehicle, BOUNDS, &marks).is_err());
        assert!(generate(BodyPlan::Quadruped, [BOUNDS[0]; 2], &BTreeMap::new()).is_err());
    }
}
