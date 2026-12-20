//! Bilateral section estimates in the same coordinates as the humanoid rig.
//! Confidence measures agreement with the rest-pose assumptions, not a
//! calibrated probability of locating an anatomical joint.
use super::super::templates::{generate, BodyPlan};
use glam::Vec3;
use serde_json::{json, Value};
use std::collections::BTreeMap;

const LIMITS:&str="One upright humanoid in a symmetric T pose. Y up, +Z forward, +X left. Clothing, props, dense accessories and uneven sampling can bias joint centers. No finger or facial landmarks.";
pub(super) fn unsupported(reason: &str) -> (Value, Value) {
    (
        json!({}),
        json!({"supported":false,"confidence":0,"reason":reason,"limitations":LIMITS}),
    )
}

fn percentile(mut values: Vec<f32>, fraction: f32) -> f32 {
    let i = ((values.len() - 1) as f32 * fraction).round() as usize;
    *values.select_nth_unstable_by(i, f32::total_cmp).1
}

fn median(points: &[Vec3], axis: usize) -> f32 {
    percentile(points.iter().map(|v| v[axis]).collect(), 0.5)
}

/// Return a plain `rig humanoid` landmark map and separate diagnostics.
/// Unsupported poses get an empty map. Invalid point data is an error.
pub fn infer_landmarks(positions: &[[f32; 3]]) -> Result<(Value, Value), String> {
    if positions.is_empty()
        || positions.len() > 1_000_000
        || positions.iter().flatten().any(|x| !x.is_finite())
    {
        return Err("landmarks require 1..=1M finite positions".into());
    }
    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for &p in positions {
        lo = lo.min(p.into());
        hi = hi.max(p.into());
    }
    let size = hi - lo;
    if positions.len() < 32
        || !size.is_finite()
        || size.min_element() <= 1e-6
        || !(0.72..=1.32).contains(&(size.x / size.y))
        || !(0.05..=0.55).contains(&(size.z / size.y))
    {
        return Ok(unsupported(
            "insufficient samples or bounds inconsistent with an upright T pose",
        ));
    }
    let points: Vec<_> = positions
        .iter()
        .map(|&p| {
            let q = (Vec3::from_array(p) - lo) / size;
            Vec3::new(q.x - 0.5, q.y, q.z)
        })
        .collect();
    let section = |keep: &dyn Fn(Vec3) -> bool| {
        points
            .iter()
            .copied()
            .filter(|&p| keep(p))
            .collect::<Vec<_>>()
    };
    let head = section(&|p| p.y > 0.88);
    let trunk = section(&|p| (0.5..0.675).contains(&p.y));
    let legs = section(&|p| (0.09..0.4).contains(&p.y));
    if head.len() < 4
        || trunk.len() < 4
        || legs.len() < 8
        || percentile(head.iter().map(|p| p.x.abs()).collect(), 0.8) > 0.14
        || percentile(legs.iter().map(|p| p.x.abs()).collect(), 0.9) > 0.19
    {
        return Ok(unsupported(
            "expected a centered head, torso and two legs below it",
        ));
    }
    let mut sides = vec![];
    for sign in [1., -1.] {
        let arm = section(&|p| sign * p.x > 0.20);
        let leg: Vec<_> = legs
            .iter()
            .copied()
            .filter(|p| sign * p.x > 0.008)
            .collect();
        if arm.len() < 6 || leg.len() < 4 {
            return Ok(unsupported(
                "both lateral arm and leg sections are required",
            ));
        }
        let y = median(&arm, 1);
        let spread = percentile(arm.iter().map(|p| (p.y - y).abs()).collect(), 0.9);
        let x = median(&leg, 0);
        if !(0.66..=0.86).contains(&y) || spread > 0.089 || !(0.018..=0.148).contains(&x.abs()) {
            return Ok(unsupported(
                "arms are not level or lower limbs do not match humanoid proportions",
            ));
        }
        sides.push((sign, arm, leg, y, x, spread));
    }
    let mismatch = (sides[0].3 - sides[1].3).abs() + (sides[0].4 + sides[1].4).abs();
    if mismatch > 0.075 {
        return Ok(unsupported(
            "left and right limb heights or offsets disagree",
        ));
    }
    let shoulder_y = (sides[0].3 + sides[1].3) * 0.5;
    let trunk_z = median(&trunk, 2);
    let head_z = median(&head, 2);
    let half_width =
        percentile(trunk.iter().map(|p| p.x.abs()).collect(), 0.88).clamp(0.078, 0.145);
    let crotch = points
        .iter()
        .filter(|p| p.x.abs() < 0.023 && p.y > 0.32)
        .map(|p| p.y)
        .fold(1., f32::min);
    let hip = if crotch < 0.56 {
        (crotch + 0.043).clamp(0.46, 0.555)
    } else {
        0.51
    };
    let mut map = BTreeMap::new();
    let mut add = |name: &str, x: f32, y: f32, z: f32| {
        let q = Vec3::new(x + 0.5, y, z).clamp(Vec3::ZERO, Vec3::ONE);
        map.insert(name.to_string(), (lo + q * size).clamp(lo, hi).to_array());
    };
    add("pelvis", 0., hip, trunk_z);
    add("spine", 0., (hip + shoulder_y) * 0.5, trunk_z);
    add("chest", 0., shoulder_y, trunk_z);
    add(
        "neck",
        0.,
        (shoulder_y + 0.07).min(0.87),
        (head_z + trunk_z) * 0.5,
    );
    add("head", 0., 0.91, head_z);
    add("head_tip", 0., 0.99, head_z);
    let confidence = (0.98 - 2. * mismatch - 0.75 * (sides[0].5 + sides[1].5)).clamp(0.4, 0.96);
    for (sign, arm, leg, arm_y, leg_x, _) in sides {
        let side = if sign > 0. { "left" } else { "right" };
        let arm_z = median(&arm, 2);
        for (name, at) in [
            ("upper_arm", half_width),
            ("forearm", half_width + (0.41 - half_width) * 0.535),
            ("hand", 0.41),
            ("hand_tip", 0.49),
        ] {
            let near: Vec<_> = arm
                .iter()
                .copied()
                .filter(|p| (sign * p.x - at).abs() < 0.026)
                .collect();
            let (x, y, z) = if near.len() >= 3 {
                (
                    0.65 * sign * at + 0.35 * median(&near, 0),
                    median(&near, 1),
                    median(&near, 2),
                )
            } else {
                (sign * at, arm_y, arm_z)
            };
            add(&format!("{side}_{name}"), x, y, z);
        }
        let knee: Vec<_> = leg
            .iter()
            .copied()
            .filter(|p| (p.y - hip * 0.55).abs() < 0.05)
            .collect();
        let shin = if knee.len() > 2 { &knee } else { &leg };
        let foot = section(&|p| p.y < 0.09 && sign * p.x > 0.);
        if foot.len() < 2 {
            return Ok(unsupported("missing feet on one side of the stance"));
        }
        let heel = percentile(foot.iter().map(|p| p.z).collect(), 0.08);
        let toe = percentile(foot.iter().map(|p| p.z).collect(), 0.96);
        let foot_x = median(&foot, 0);
        add(&format!("{side}_thigh"), leg_x, hip - 0.01, median(&leg, 2));
        add(
            &format!("{side}_shin"),
            median(shin, 0),
            hip * 0.55,
            median(shin, 2),
        );
        add(
            &format!("{side}_foot"),
            foot_x,
            0.055,
            heel + (toe - heel) * 0.32,
        );
        add(&format!("{side}_toe_tip"), foot_x, 0.024, toe);
    }
    if generate(BodyPlan::Humanoid, [lo.to_array(), hi.to_array()], &map).is_err() {
        return Ok(unsupported(
            "section estimates produced a collapsed or out-of-bounds rig",
        ));
    }
    Ok((
        json!(map),
        json!({"supported":true,"template":"humanoid","confidence":confidence,
        "reason":"bilateral horizontal arm bands, narrow centered head and paired leg sections",
        "arm_height_fraction":shoulder_y,"hip_height_fraction":hip,"limitations":LIMITS}),
    ))
}
