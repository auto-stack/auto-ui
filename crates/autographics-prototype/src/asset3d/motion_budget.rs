//! Offline GLB animation admission diagnostics and key reduction. No device,
//! scene import, external file access or runtime limit changes are involved.
mod curve;
pub(crate) mod library;
mod pack;
pub use library::extract_library;

use crate::assets::{
    glb::{MAX_MORPH_TARGETS, MAX_SKIN_JOINTS},
    node_animation::{MAX_CHANNELS, MAX_CLIPS, MAX_SAMPLES},
};
use curve::Curve;
use serde_json::{json, Value};
use std::collections::BTreeSet;

const GLB_BYTES: usize = 128 << 20;
const JSON_BYTES: usize = 4 << 20;
const MAX_NODES: usize = 512; // asset3d::import::document, not the rigid TRS importer
const MAX_WORK: usize = 2_000_000; // offline bound, including reused samplers

fn index(value: &Value) -> Result<usize, String> {
    value
        .as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(|| "invalid GLB index or count".into())
}

fn list<'a>(object: &'a Value, key: &str) -> Result<&'a [Value], String> {
    match object.get(key) {
        Some(Value::Array(v)) => Ok(v),
        None => Ok(&[]),
        _ => Err(format!("expected {key} array")),
    }
}

fn parse(bytes: &[u8]) -> Result<(Value, &[u8]), String> {
    if !(28..=GLB_BYTES).contains(&bytes.len())
        || bytes[8..12] != (bytes.len() as u32).to_le_bytes()
    {
        return Err("invalid GLB length or exceeds 128 MiB".into());
    }
    let glb = gltf::Glb::from_slice(bytes).map_err(|e| e.to_string())?;
    let size = glb.bin.as_ref().ok_or("missing BIN chunk")?.len();
    if glb.json.len() > JSON_BYTES
        || glb.json.len() % 4 != 0
        || size % 4 != 0
        || 28 + glb.json.len() + size != bytes.len()
    {
        return Err("expected JSON up to 4 MiB and one aligned BIN chunk".into());
    }
    let doc: Value = serde_json::from_slice(&glb.json).map_err(|e| e.to_string())?;
    let buffers = list(&doc, "buffers")?;
    if doc["asset"]["version"] != "2.0" || buffers.len() != 1 || buffers[0].get("uri").is_some() {
        return Err("expected GLB 2.0 with one embedded buffer".into());
    }
    let n = index(&buffers[0]["byteLength"])?;
    if n == 0 || size.checked_sub(n).is_none_or(|pad| pad > 3) {
        return Err("BIN and declared length differ".into());
    }
    let start = bytes.len() - size;
    Ok((doc, &bytes[start..start + n]))
}

// Outer index is the original clip, inner index is the original channel.
// An empty list skips the corresponding clip/channel during repacking.
type Plan = Vec<Vec<Vec<usize>>>;

fn analyze(doc: &Value, bin: &[u8], selected: Option<&str>) -> Result<(Value, Plan), String> {
    let nodes = list(doc, "nodes")?;
    let mut joints = 0;
    for skin in list(doc, "skins")? {
        joints = joints.max(list(skin, "joints")?.len());
    }
    let mut targets = 0;
    for mesh in list(doc, "meshes")? {
        for p in list(mesh, "primitives")? {
            targets = targets.max(list(p, "targets")?.len());
        }
    }
    let mut issues: Vec<String> = Vec::new();
    let mut clips = Vec::new();
    let mut names = BTreeSet::new();
    let mut plan = Plan::new();
    let (mut total, mut channels) = (0usize, 0usize);
    let topology_fits =
        nodes.len() <= MAX_NODES && joints <= MAX_SKIN_JOINTS && targets <= MAX_MORPH_TARGETS;
    for (ci, clip) in list(doc, "animations")?.iter().enumerate() {
        let name = match clip.get("name") {
            None => format!("animation_{ci}"),
            Some(v) if v == "" => format!("animation_{ci}"),
            Some(v) => v.as_str().ok_or("clip name must be text")?.to_owned(),
        };
        if selected.is_some_and(|s| s != name) {
            plan.push(vec![]);
            continue;
        }
        if name.len() > 256 || !names.insert(name.clone()) {
            return Err(format!("duplicate or long animation name '{name}'"));
        }
        let prior_issues = issues.len();
        let mut tracks = Vec::new();
        let mut kept = Vec::new();
        let mut seen = BTreeSet::new();
        let mut samples = 0usize;
        let mut duration = 0f32;
        let mut active_end = None::<f32>;
        let mut tail = None;
        let samplers = list(clip, "samplers")?;
        for (i, ch) in list(clip, "channels")?.iter().enumerate() {
            let target = &ch["target"];
            let node = index(&target["node"])?;
            let path = target["path"].as_str().ok_or("missing target path")?;
            if !seen.insert((node, path)) {
                return Err(format!("{name}: duplicate channel {node}.{path}"));
            }
            let sampler = samplers
                .get(index(&ch["sampler"])?)
                .ok_or("unknown sampler")?;
            let interpolation = match sampler.get("interpolation") {
                None => "LINEAR",
                Some(v) => v
                    .as_str()
                    .filter(|s| s.len() <= 64)
                    .ok_or("invalid interpolation")?,
            };
            let count = index(&doc["accessors"][index(&sampler["input"])?]["count"])?;
            samples = samples.checked_add(count).ok_or("sample count overflow")?;
            total = total.checked_add(count).ok_or("sample count overflow")?;
            channels += 1;
            if channels > 16384 {
                return Err("offline analysis exceeds 16384 channels".into());
            }
            let mut row =
                json!({"node":node,"path":path,"samples":count,"interpolation":interpolation});
            if let Some(label) = nodes
                .get(node)
                .and_then(|n| n["name"].as_str())
                .filter(|s| s.len() <= 256)
            {
                row["node_name"] = json!(label);
            }
            let result = if total > MAX_WORK {
                Err("offline analysis exceeds 2 million channel samples".to_string())
            } else {
                Curve::read(doc, bin, target, sampler)
            };
            match result {
                Err(reason) => {
                    issues.push(format!("{name} channel {i} ({node}.{path}): {reason}"));
                    row["issue"] = json!(reason);
                    kept.push(Vec::new());
                }
                Ok(curve) => {
                    let end = curve.time(curve.len() - 1);
                    row["start"] = json!(curve.time(0));
                    row["end"] = json!(end);
                    row["constant"] = json!(curve.constant);
                    row["rest"] = json!(curve.rest);
                    if tail.is_none() || end > duration {
                        duration = end;
                        tail = Some((i, curve.len() - 1));
                    }
                    if curve.rest {
                        kept.push(Vec::new());
                    } else {
                        active_end = Some(end.max(active_end.unwrap_or_default()));
                        kept.push(curve.retained());
                    }
                }
            }
            tracks.push(row);
        }
        if tracks.is_empty() {
            return Err(format!("empty clip '{name}'"));
        }
        // A rest-only track can supply the clip's duration. Preserve its two
        // endpoints, including an all-rest clip and a one-key still pose.
        if active_end != Some(duration) {
            if let Some((i, end)) = tail {
                kept[i] = if end == 0 { vec![0] } else { vec![0, end] };
            }
        }
        for (row, keys) in tracks.iter_mut().zip(&kept) {
            row["retained_samples"] = json!(keys.len());
        }
        let reduced_channels = kept.iter().filter(|v| !v.is_empty()).count();
        let reduced_samples = kept.iter().map(Vec::len).sum::<usize>();
        let valid = topology_fits && issues.len() == prior_issues;
        clips.push(
            json!({"name":name,"duration":duration,"channels":tracks.len(),"samples":samples,
            "fits":valid && tracks.len()<=MAX_CHANNELS && samples<=MAX_SAMPLES,
            "fits_after_reduction":valid && reduced_channels<=MAX_CHANNELS && reduced_samples<=MAX_SAMPLES,
            "retained_channels":reduced_channels,"retained_samples":reduced_samples,"tracks":tracks}),
        );
        plan.push(kept);
    }
    if let Some(name) = selected {
        if clips.is_empty() {
            return Err(format!("unknown animation clip '{name}'"));
        }
    }
    let retained_samples = plan.iter().flatten().map(Vec::len).sum::<usize>();
    let retained_channels = plan.iter().flatten().filter(|v| !v.is_empty()).count();
    let mut limits = json!({});
    let mut reducible = issues.is_empty();
    for (key, n, limit, reduced) in [
        ("nodes", nodes.len(), MAX_NODES, nodes.len()),
        ("clips", clips.len(), MAX_CLIPS, clips.len()),
        ("channels", channels, MAX_CHANNELS, retained_channels),
        ("samples", total, MAX_SAMPLES, retained_samples),
        ("joints_per_skin", joints, MAX_SKIN_JOINTS, joints),
        ("morph_targets", targets, MAX_MORPH_TARGETS, targets),
    ] {
        limits[key] = json!(limit);
        if n > limit {
            issues.push(format!("{key}: {n} exceeds {limit}"));
        }
        reducible &= reduced <= limit;
    }
    let report = json!({"fits":issues.is_empty(),"limits":limits,"issues":issues,"nodes":nodes.len(),
        "clip_count":clips.len(),"channels":channels,"samples":total,"joints_per_skin":joints,
        "morph_targets":targets,"clips":clips,"retained_channels":retained_channels,
        "retained_samples":retained_samples,"fits_after_reduction":reducible});
    Ok((report, plan))
}

/// Count input keys once per channel, even when channels share a sampler.
/// The report covers motion, not mesh, texture or full scene validation.
pub fn inspect(bytes: &[u8]) -> Result<Value, String> {
    let (doc, bin) = parse(bytes)?;
    analyze(&doc, bin, None).map(|(report, _)| report)
}

/// Reduce LINEAR/STEP channels, retaining non-default constants and endpoints.
/// Error bounds are local (1e-5 at original knots, 1e-6 for rest channels).
pub fn optimize(bytes: &[u8]) -> Result<Vec<u8>, String> {
    build(bytes, None)
}

/// Keep just the named action, including its original key times and duration.
pub fn optimize_clip(bytes: &[u8], name: &str) -> Result<Vec<u8>, String> {
    build(bytes, Some(name))
}

fn build(bytes: &[u8], selected: Option<&str>) -> Result<Vec<u8>, String> {
    let (doc, bin) = parse(bytes)?;
    let (report, plan) = analyze(&doc, bin, selected)?;
    if report["fits_after_reduction"] != true {
        return Err(format!("motion cannot fit AGE after reduction ({} channels, {} samples). Original issues: {}. Select one clip or simplify the source.",
            report["retained_channels"],report["retained_samples"],report["issues"]));
    }
    if plan.is_empty() {
        return Err("GLB contains no animations".into());
    }
    pack::encode(doc, bin, plan)
}
