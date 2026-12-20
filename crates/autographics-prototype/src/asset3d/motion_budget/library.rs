//! AGEMOT v1. One mesh GLB, one bounded binary stream of reduced actions.
//! Chunks contain only node ordinals, target paths, clocks and values. Rebuild
//! one glTF animation description per action for AGE's normal checked sampler.
use super::{
    analyze, curve::Stream, index, list, pack, parse, GLB_BYTES, MAX_CHANNELS, MAX_MORPH_TARGETS,
    MAX_SAMPLES,
};
use crate::assets::{glb::DeformAsset, node_animation::deformation::DeformAnimation};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fs, io::Write, path::Path};

const MAGIC: &[u8; 8] = b"AGEMOT\0\x01";
const MODEL: &str = "model.glb";
const MOTION: &str = "model.agemotion";
const PATHS: [&str; 4] = ["translation", "rotation", "scale", "weights"];
pub(crate) const MAX_BYTES: usize = 16 << 20;
const MAX_ACTIONS: usize = 64;
const MAX_TRACKS: usize = 4096;
const MAX_KEYS: usize = 131072;
const MAX_DECODED: usize = 24 << 20;

#[derive(Debug, Clone)]
pub(crate) struct Library {
    pub actions: Vec<DeformAnimation>,
    pub bytes: usize,
    pub cpu_bytes: usize,
}

fn budget(actions: usize, tracks: usize, keys: usize) -> Result<(), String> {
    if !(1..=MAX_ACTIONS).contains(&actions) || tracks > MAX_TRACKS || keys > MAX_KEYS {
        return Err(format!("motion library exceeds budget: {actions} actions (1..64), {tracks} channels (4096), {keys} samples (131072)"));
    }
    Ok(())
}

fn word(dst: &mut Vec<u8>, n: usize) {
    dst.extend_from_slice(&(n as u32).to_le_bytes());
}

/// Write a fresh model.glb and model.agemotion pair. No animation is silently
/// discarded. The output directory must not exist. Verify by reloading the pair.
pub fn extract_library(bytes: &[u8], dest: &Path) -> Result<Value, String> {
    let (doc, bin) = parse(bytes)?;
    let (report, plan) = analyze(&doc, bin, None)?;
    let clips = list(&report, "clips")?;
    budget(
        clips.len(),
        index(&report["retained_channels"])?,
        index(&report["retained_samples"])?,
    )?;
    let mut body = Vec::new();
    word(&mut body, clips.len());
    let mut summary = Vec::new();
    for (i, keys) in plan.iter().enumerate() {
        let clip = &doc["animations"][i];
        let info = &clips[i];
        let name = info["name"].as_str().ok_or("missing clip name")?;
        if info["fits_after_reduction"] != true {
            return Err(format!("{name}: cannot fit a single AGE action after reduction ({} channels, {} samples). Check motion-budget diagnostics.",
                info["retained_channels"],info["retained_samples"]));
        }
        let start = body.len();
        word(&mut body, 0);
        word(&mut body, name.len());
        body.extend_from_slice(name.as_bytes());
        body.resize(body.len().next_multiple_of(4), 0);
        word(&mut body, index(&info["retained_channels"])?);
        for (j, keep) in keys.iter().enumerate() {
            if keep.is_empty() {
                continue;
            }
            let ch = &clip["channels"][j];
            let sampler = &clip["samplers"][index(&ch["sampler"])?];
            let input = Stream::read(&doc, bin, index(&sampler["input"])?)?;
            let output = Stream::read(&doc, bin, index(&sampler["output"])?)?;
            let arity = output.count / input.count;
            let path = PATHS
                .iter()
                .position(|p| ch["target"]["path"] == *p)
                .ok_or("invalid motion path")?;
            body.extend_from_slice(&(index(&ch["target"]["node"])? as u16).to_le_bytes());
            body.push(path as u8);
            body.push(u8::from(sampler["interpolation"] == "STEP"));
            word(&mut body, keep.len());
            word(&mut body, output.width * arity);
            for &k in keep {
                body.extend_from_slice(input.bytes(k));
            }
            for &k in keep {
                for n in k * arity..(k + 1) * arity {
                    body.extend_from_slice(output.bytes(n));
                }
            }
        }
        let len = body.len() - start - 4;
        body[start..start + 4].copy_from_slice(&(len as u32).to_le_bytes());
        summary.push(
            json!({"name":name,"duration":info["duration"],"channels":info["retained_channels"],
            "samples":info["retained_samples"],"bytes":len+4}),
        );
    }
    let model = pack::encode(doc, bin, vec![])?;
    let hash = Sha256::digest(&model);
    let mut library = Vec::from(*MAGIC);
    library.extend_from_slice(&hash);
    library.extend_from_slice(&Sha256::digest(&body));
    library.extend_from_slice(&body);
    if library.len() > MAX_BYTES || model.len() + library.len() > GLB_BYTES {
        return Err("motion library exceeds 16 MiB or pair exceeds 128 MiB".into());
    }
    fs::create_dir(dest).map_err(|e| format!("choose a new motion library directory: {e}"))?;
    let mut created = Vec::new();
    let result = (|| -> Result<Value, String> {
        for (name, payload) in [(MODEL, &model), (MOTION, &library)] {
            let path = dest.join(name);
            let mut f = fs::File::create_new(&path).map_err(|e| e.to_string())?;
            created.push(path);
            f.write_all(payload).map_err(|e| e.to_string())?;
        }
        let world = crate::asset3d::world::World::load(dest.join(MOTION))?;
        if world.stats().motion_clips != summary.len() {
            return Err("motion library reload count mismatch".into());
        }
        Ok(
            json!({"model":MODEL,"source":MOTION,"source_bytes":bytes.len(),"model_bytes":model.len(),
            "library_bytes":library.len(),"total_bytes":model.len()+library.len(),
            "model_sha256":format!("{hash:x}"),"clip_count":summary.len(),"clips":summary,
            "channels":report["retained_channels"],"samples":report["retained_samples"],
            "motion_cpu_bytes":world.stats().motion_cpu_bytes}),
        )
    })();
    if result.is_err() {
        for path in created {
            let _ = fs::remove_file(path);
        }
        let _ = fs::remove_dir(dest);
    }
    result
}

struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let (data, next) = self
            .0
            .split_at_checked(n)
            .ok_or("truncated motion library")?;
        self.0 = next;
        Ok(data)
    }
    fn word(&mut self) -> Result<usize, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()) as usize)
    }
}

pub(crate) fn decode(
    bytes: &[u8],
    model: &[u8],
    raw: &Value,
    asset: &DeformAsset,
) -> Result<Library, String> {
    if bytes.len() > MAX_BYTES || model.len() + bytes.len() > GLB_BYTES {
        return Err("motion library exceeds byte limits".into());
    }
    if !list(raw, "animations")?.is_empty()
        || list(raw, "images")?.iter().any(|i| i.get("uri").is_some())
    {
        return Err("motion base must be an animation-free GLB with embedded images".into());
    }
    let mut reader = Reader(bytes);
    if reader.take(MAGIC.len())? != MAGIC {
        return Err("unknown AGE motion format/version".into());
    }
    if reader.take(32)? != &Sha256::digest(model)[..] {
        return Err("motion library model/skeleton SHA-256 mismatch".into());
    }
    let digest = reader.take(32)?;
    if digest != &Sha256::digest(reader.0)[..] {
        return Err("motion library payload SHA-256 mismatch".into());
    }
    let count = reader.word()?;
    budget(count, 0, 0)?;
    let mut names = BTreeSet::new();
    let (mut tracks, mut samples, mut cpu_bytes) = (0usize, 0usize, 0usize);
    let mut actions = Vec::with_capacity(count);
    // The TRS adapter mutably visits meshes before validating array fields.
    // Omission would insert JSON null. Actual morph defaults come from asset.
    let mut source = json!({"nodes":raw["nodes"],"meshes":[]});
    for _ in 0..count {
        let length = reader.word()?;
        let chunk = reader.take(length)?;
        let mut data = Reader(chunk);
        let n = data.word()?;
        if !(1..=256).contains(&n) {
            return Err("invalid motion clip name length".into());
        }
        let name = std::str::from_utf8(data.take(n)?).map_err(|e| e.to_string())?;
        if !names.insert(name)
            || data
                .take(n.next_multiple_of(4) - n)?
                .iter()
                .any(|v| *v != 0)
        {
            return Err(format!("duplicate or malformed action name {name}"));
        }
        let channels = data.word()?;
        if !(1..=MAX_CHANNELS).contains(&channels) {
            return Err(format!("{name}: invalid channel count {channels}"));
        }
        tracks += channels;
        budget(count, tracks, samples)?;
        let mut keys = 0usize;
        let (mut views, mut accessors, mut samplers, mut targets) =
            (vec![], vec![], vec![], vec![]);
        for i in 0..channels {
            let header = data.take(4)?;
            let node = u16::from_le_bytes([header[0], header[1]]) as usize;
            let path = *PATHS
                .get(header[2] as usize)
                .ok_or("invalid motion target path")?;
            let interpolation = match header[3] {
                0 => "LINEAR",
                1 => "STEP",
                _ => return Err("invalid motion interpolation".into()),
            };
            let n = data.word()?;
            let width = data.word()?;
            if n == 0 || n > MAX_SAMPLES - keys || node >= asset.nodes.len() {
                return Err(format!("{name}: invalid target or sample budget"));
            }
            keys += n;
            samples += n;
            budget(count, tracks, samples)?;
            let (kind, arity) = match (path, width) {
                ("rotation", 4) => ("VEC4", 1),
                ("translation" | "scale", 3) => ("VEC3", 1),
                ("weights", 1..=MAX_MORPH_TARGETS) => ("SCALAR", width),
                _ => return Err(format!("{name}: invalid motion width")),
            };
            for (ty, rows, size) in [("SCALAR", n, n * 4), (kind, n * arity, n * width * 4)] {
                let offset = chunk.len() - data.0.len();
                data.take(size)?;
                accessors.push(
                    json!({"bufferView":views.len(),"type":ty,"componentType":5126,"count":rows}),
                );
                views.push(json!({"buffer":0,"byteOffset":offset,"byteLength":size}));
            }
            samplers.push(json!({"input":2*i,"output":2*i+1,"interpolation":interpolation}));
            targets.push(json!({"sampler":i,"target":{"node":node,"path":path}}));
        }
        if !data.0.is_empty() {
            return Err(format!("{name}: trailing motion data"));
        }
        source["bufferViews"] = Value::Array(views);
        source["accessors"] = Value::Array(accessors);
        source["animations"] = json!([{"name":name,"channels":targets,"samplers":samplers}]);
        let animation = DeformAnimation::from_parts(&source, chunk, asset)
            .map_err(|e| format!("motion {name}: {e}"))?;
        cpu_bytes += animation.cpu_bytes;
        if cpu_bytes > MAX_DECODED {
            return Err("decoded motion library exceeds 24 MiB".into());
        }
        actions.push(animation);
    }
    if !reader.0.is_empty() {
        return Err("trailing motion library bytes".into());
    }
    Ok(Library {
        actions,
        bytes: bytes.len(),
        cpu_bytes,
    })
}
