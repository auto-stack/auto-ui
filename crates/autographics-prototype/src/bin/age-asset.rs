//! CLI for the same recipe loader and renderer that game hosts use.
#[path = "../../examples/relay/game.rs"]
mod relay;
#[path = "age_asset/viewer.rs"]
mod viewer;

use agp::{
    asset3d::{
        atom, human, mesh_audit, motion_budget, quality, retopo, rig_glb, templates::BodyPlan,
        topology, world::World, CompiledScene,
    },
    renderer::{capture::capture_png, device::GpuDevice, target::OffscreenTarget},
};
use serde_json::{json, Value};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
    process::ExitCode,
};

const USAGE: &str = "AGE 3D assets  (.age3d.at, .age3d.atom, .age3d.json5 or .age3d.json)
  age-asset schema [world]
  age-asset convert <source> <new-config.at|new-config.json>
  age-asset atomize <world|recipe> <new-source-directory>
  age-asset bundle <world> <new-directory>
  age-asset play <relay-project> [--smoke]
  age-asset replay <relay-project> <new-directory>
  age-asset init <new-scene.age3d.at>
  age-asset validate <scene>
  age-asset skeleton <recipe>
  age-asset mesh-audit <model.glb>
  age-asset motion-budget <model.glb>
  age-asset motion-library <model.glb> <new-directory>
  age-asset optimize-motion <model.glb> <new-optimized.glb>
  age-asset optimize-motion <model.glb> <new-optimized.glb> --clip <name>
  age-asset export-figure <recipe> <mesh> <new-static.glb>
  age-asset figure <human|humanoid|quadruped|vehicle> <new-static.glb>
  age-asset topology <static.glb> <new-clean.glb> [ratio] [--no-weld]
  age-asset retopo <source.glb> <new-directory> [--all-quads]
  age-asset base-mesh <recipe> <mesh> <new-directory>
  age-asset resolve-human <recipe> <mesh> <new-config.at|new-config.json>
  age-asset visemes <speech.wav> <new-track.json>
  age-asset rig <human|humanoid|quadruped|vehicle> <static.glb> <new-animated.glb> [landmarks-or-hints.at] [--skin auto|smooth|geodesic|voxel_geodesic|rigid]
  age-asset skin-bake <recipe> <human-mesh> <2048|4096> <new-directory>
  age-asset bake <recipe> <material> <2048|4096> <new-directory>
  age-asset pack <recipe> <bundle.json>
  age-asset view <world|recipe|model.glb|model.gltf|model.agemotion|model.af9> [--smoke]
  age-asset check <scene> <output-dir> [--baseline <reference-dir>] [--ssaa 2] [--masks subjects]
    --ssaa 2 renders at twice the width and height before Lanczos downsampling.
    --masks subjects saves the existing per-entity visibility passes at render size.
Exit codes: 0 success, 1 visual check failed, 2 input, IO or device error.";

fn main() -> ExitCode {
    match run(&std::env::args().skip(1).collect::<Vec<_>>()) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("{}", json!({"passed":false,"error":e}));
            ExitCode::from(2)
        }
    }
}

fn run(args: &[String]) -> Result<bool, String> {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    match a.as_slice() {
        [] | ["help" | "-h" | "--help"] => println!("{USAGE}"),
        ["schema"] => print!("{}", include_str!("../asset3d/recipe.schema.json")),
        ["schema", "world"] => print!("{}", include_str!("../asset3d/world.schema.json")),
        ["convert", input, output] => {
            let v = atom::decode(Path::new(input), &bounded_read(input, 2 * 1024 * 1024)?)?;
            write_source(output, &v)?;
        }
        ["bundle" | "atomize", file, directory] => {
            let world = World::load(file)?;
            let path = if a[0] == "atomize" {
                world.export_atom(directory)?
            } else {
                world.bundle(directory)?
            };
            println!(
                "{}",
                json!({"entry":path,"stats":World::load(&path)?.stats()})
            );
        }
        ["init", path] => {
            let src = include_bytes!("../../examples/asset3d/beacon.age3d.json");
            if matches!(
                Path::new(path).extension().and_then(|x| x.to_str()),
                Some("at" | "atom")
            ) {
                write_source(
                    path,
                    &serde_json::from_slice(src).map_err(|e| e.to_string())?,
                )?;
            } else {
                fs::File::create_new(path)
                    .and_then(|mut f| f.write_all(src))
                    .map_err(|e| format!("{path}: {e}"))?;
                println!("{}", json!({"created":path}));
            }
        }
        ["validate", file] => {
            let scene = World::load(file)?;
            println!(
                "{}",
                json!({"passed":true,"stats":scene.stats(),"size":scene.size(),"shots":scene.shots()})
            );
        }
        ["skeleton", file] => {
            let scene = CompiledScene::load(file)?;
            println!(
                "{}",
                serde_json::to_string_pretty(scene.rigs()).map_err(|e| e.to_string())?
            );
        }
        ["mesh-audit" | "motion-budget", path] => {
            let bytes = bounded_read(path, 128 * 1024 * 1024)?;
            let report = if a[0] == "mesh-audit" {
                mesh_audit::inspect(&bytes)?
            } else {
                motion_budget::inspect(&bytes)?
            };
            println!(
                "{}",
                serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
            );
        }
        ["motion-library", source, dir] => {
            println!(
                "{}",
                motion_budget::extract_library(
                    &bounded_read(source, 128 * 1024 * 1024)?,
                    Path::new(dir)
                )?
            );
        }
        ["optimize-motion", source, out] | ["optimize-motion", source, out, "--clip", _] => {
            let source = bounded_read(source, 128 * 1024 * 1024)?;
            let optimized = match a.get(4) {
                Some(name) => motion_budget::optimize_clip(&source, name)?,
                None => motion_budget::optimize(&source)?,
            };
            write_glb(out, &optimized)?;
        }
        ["export-figure", file, name, out] => {
            write_glb(out, &rig_glb::recipe_figure_glb(Path::new(file), name)?)?;
        }
        ["figure", kind, out] => {
            write_glb(out, &rig_glb::figure_glb(body_plan(kind)?)?)?;
        }
        ["topology", source, out, tail @ ..] => {
            let (args, weld) = match tail {
                [rest @ .., "--no-weld"] => (rest, false),
                _ => (tail, true),
            };
            let ratio = match args {
                [] => 1.,
                [s] => s.parse::<f32>().map_err(|_| "invalid triangle ratio")?,
                _ => return Err(USAGE.into()),
            };
            let bytes = bounded_read(source, 128 * 1024 * 1024)?;
            let (clean, mut report) =
                topology::process_glb(&bytes, topology::Options { ratio, weld })?;
            create_glb(out, &clean)?;
            report["glb"] = json!(out);
            println!("{report}");
        }
        ["retopo", source, out] | ["retopo", source, out, "--all-quads"] => {
            let options = retopo::Options {
                all_quads: a.len() == 4,
                ..Default::default()
            };
            let product = retopo::process_glb(&bounded_read(source, 128 << 20)?, options)?;
            let marks = serde_json::to_vec_pretty(&product.landmarks).map_err(|e| e.to_string())?;
            write_product(
                Path::new(out),
                &[
                    ("mesh.glb", &product.glb),
                    ("mesh.obj", &product.obj),
                    ("landmarks.json", &marks),
                ],
                &product.report,
            )?;
        }
        ["base-mesh", recipe, mesh, out] => {
            let (obj, report) = human::base::export(Path::new(recipe), mesh)?;
            write_product(Path::new(out), &[("base.obj", &obj)], &report)?;
        }
        ["resolve-human", file, name, out] => {
            let doc = human::identity::resolve_recipe(Path::new(file), name)?;
            write_source(out, &doc)?;
        }
        ["visemes", source, out] => {
            let track = human::action::Track::from_wav(&bounded_read(source, 128 << 20)?)?;
            let bytes = serde_json::to_vec_pretty(&track).map_err(|e| e.to_string())?;
            create_file(Path::new(out), &bytes)?;
            println!("{}", json!({"track":out,"bytes":bytes.len()}));
        }
        ["rig", kind, source, out, tail @ ..] => {
            let (hint, mode) = match tail {
                [h @ .., "--skin", s] if h.len() <= 1 => (h.first(), *s),
                [] => (None, "auto"),
                [h] if *h != "--skin" => (Some(h), "auto"),
                _ => return Err(USAGE.into()),
            };
            let mode = serde_json::from_value(json!(mode)).map_err(|e| format!("skin: {e}"))?;
            let plan = body_plan(kind)?;
            let bytes = bounded_read(source, 128 * 1024 * 1024)?;
            let glb = if let Some(path) = hint {
                let data = atom::decode(Path::new(path), &bounded_read(path, 65536)?)?;
                if data.get("plan").is_some() {
                    let hints: agp::asset3d::binding::BindingHints =
                        serde_json::from_value(data).map_err(|e| format!("{path}: {e}"))?;
                    if hints.plan != plan {
                        return Err(format!("{path}: binding plan must match {kind}"));
                    }
                    rig_glb::bind_glb_with_hints_mode(&bytes, &hints, mode)?
                } else {
                    let marks = serde_json::from_value(data).map_err(|e| format!("{path}: {e}"))?;
                    rig_glb::bind_glb_mode(&bytes, plan, &marks, mode)?
                }
            } else {
                rig_glb::bind_glb_mode(&bytes, plan, &Default::default(), mode)?
            };
            write_glb(out, &glb)?;
        }
        ["skin-bake", file, mesh, res @ ("2048" | "4096"), out] => {
            let size = if *res == "2048" { 2048 } else { 4096 };
            let out = Path::new(out);
            if out.exists() {
                return Err("choose a new directory".into());
            }
            let maps = CompiledScene::load(file)?.bake_skin(mesh, size)?;
            write_maps(
                out,
                maps,
                size,
                json!({"mesh":mesh,"size":size,"orm_channels":["occlusion","roughness","metallic","skin_scatter"],"images":{}}),
            )?;
        }
        ["bake", file, material, res @ ("2048" | "4096"), out] => {
            let size = if *res == "2048" { 2048 } else { 4096 };
            bake(file, material, size, Path::new(out))?;
        }
        ["pack", file, path] => {
            let scene = CompiledScene::load(file)?;
            let bytes = scene.packed();
            let check = CompiledScene::from_slice(bytes)?;
            if check.packed() != bytes {
                return Err("pack did not round-trip".into());
            }
            if Path::new(path).exists() && fs::read(path).map_err(|e| e.to_string())? != bytes {
                return Err(format!(
                    "{path}: a different file already exists, choose a new destination"
                ));
            }
            if !Path::new(path).exists() {
                fs::File::create_new(path)
                    .and_then(|mut f| f.write_all(bytes))
                    .map_err(|e| format!("{path}: {e}"))?;
            }
            println!("{}", json!({"packed":path,"stats":scene.stats()}));
        }
        ["play", dir] | ["play", dir, "--smoke"] => {
            let (world, rules) = relay::Rules::open(Path::new(dir))?;
            viewer::run(world, a.len() == 3, Some(rules))?;
        }
        ["replay", dir, out] => return relay::replay(Path::new(dir), Path::new(out)),
        ["view", file] | ["view", file, "--smoke"] => {
            viewer::run(World::load(file)?, a.len() == 3, None)?;
        }
        ["check", file, out, tail @ ..] => {
            let (base, ssaa, masks) = check_options(tail)?;
            return check(Path::new(file), Path::new(out), base, ssaa, masks);
        }
        _ => return Err(USAGE.into()),
    }
    Ok(true)
}

fn check_options<'a>(args: &[&'a str]) -> Result<(Option<&'a Path>, u32, bool), String> {
    let (mut baseline, mut ssaa, mut masks) = (None, 1, false);
    for option in args.chunks(2) {
        match option {
            ["--baseline", path] if baseline.is_none() && !path.starts_with("--") => {
                baseline = Some(Path::new(*path))
            }
            ["--ssaa", "2"] if ssaa == 1 => ssaa = 2,
            ["--ssaa", ..] => return Err("check accepts --ssaa 2 once".into()),
            ["--masks", "subjects"] if !masks => masks = true,
            ["--masks", ..] => return Err("check accepts --masks subjects once".into()),
            _ => return Err(USAGE.into()),
        }
    }
    Ok((baseline, ssaa, masks))
}

fn create_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    fs::File::create_new(path)
        .and_then(|mut f| f.write_all(bytes))
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn write_product(out: &Path, files: &[(&str, &[u8])], report: &Value) -> Result<(), String> {
    let text = serde_json::to_vec_pretty(report).map_err(|e| e.to_string())?;
    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    fs::create_dir(out).map_err(|e| format!("{}: use a new directory ({e})", out.display()))?;
    for (name, bytes) in files {
        create_file(&out.join(name), bytes)?;
    }
    create_file(&out.join("report.json"), &text)?;
    println!("{report}");
    Ok(())
}

fn write_source(output: &str, v: &Value) -> Result<(), String> {
    let path = Path::new(output);
    let text = match path.extension().and_then(|s| s.to_str()) {
        Some("at" | "atom") => atom::encode(v)?,
        Some("json" | "json5") => serde_json::to_string_pretty(v).map_err(|e| e.to_string())?,
        _ => return Err("expected .at, .atom, .json or .json5 output".into()),
    };
    if atom::decode(path, text.as_bytes())? != *v {
        return Err("conversion failed the round-trip check".into());
    }
    fs::File::create_new(path)
        .and_then(|mut f| f.write_all(text.as_bytes()))
        .map_err(|e| format!("{output}: {e}"))?;
    println!("{}", json!({"created":output,"bytes":text.len()}));
    Ok(())
}

fn body_plan(name: &str) -> Result<BodyPlan, String> {
    serde_json::from_value(json!(name)).map_err(|e| e.to_string())
}

fn bounded_read(path: &str, limit: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|f| f.take(limit + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("{path}: {e}"))?;
    if bytes.len() as u64 > limit {
        return Err(format!("{path}: exceeds {limit} bytes"));
    }
    Ok(bytes)
}

fn create_glb(path: &str, bytes: &[u8]) -> Result<(), String> {
    create_file(Path::new(path), bytes)
}
fn write_glb(path: &str, bytes: &[u8]) -> Result<(), String> {
    create_glb(path, bytes)?;
    println!("{}", json!({"glb":path,"bytes":bytes.len()}));
    Ok(())
}

fn bake(file: &str, material: &str, size: u32, out: &Path) -> Result<(), String> {
    if out.exists() {
        return Err(format!("{}: choose a new directory", out.display()));
    }
    let scene = CompiledScene::load(file)?;
    let gpu = GpuDevice::new().map_err(|e| e.to_string())?;
    let maps = scene.bake_material(&gpu, material, size)?;
    let report = json!({"material":material,"size":size,"gpu":gpu.adapter_info().name, "backend":gpu.adapter_info().backend,
        "orm_channels":["occlusion","roughness","metallic"],"images":{}});
    write_maps(out, maps, size, report)
}
fn write_maps(
    out: &Path,
    maps: agp::render3d::MaterialMaps,
    size: u32,
    mut report: Value,
) -> Result<(), String> {
    use image::{codecs::png::PngEncoder, ExtendedColorType, ImageEncoder};
    if let Some(p) = out.parent() {
        fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    fs::create_dir(out).map_err(|e| e.to_string())?;
    for (name, map) in [
        ("albedo.png", maps.albedo),
        ("normal.png", maps.normal),
        ("orm.png", maps.roughness),
    ] {
        let map = map.ok_or_else(|| format!("baker missing {name}"))?;
        if (map.width, map.height) != (size, size) {
            return Err(format!("invalid dimensions for {name}"));
        }
        let mut f = fs::File::create_new(out.join(name)).map_err(|e| e.to_string())?;
        PngEncoder::new(&mut f)
            .write_image(&map.rgba, size, size, ExtendedColorType::Rgba8)
            .map_err(|e| e.to_string())?;
        report["images"][name] = json!({"srgb":map.srgb,"rgba_sha256":map.sha256,"bytes":f.metadata().map_err(|e|e.to_string())?.len()});
    }
    fs::File::create_new(out.join("maps.json"))
        .and_then(|mut f| f.write_all(report.to_string().as_bytes()))
        .map_err(|e| e.to_string())?;
    println!("{report}");
    Ok(())
}

fn check(
    input: &Path,
    out: &Path,
    baseline: Option<&Path>,
    ssaa: u32,
    masks: bool,
) -> Result<bool, String> {
    fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    if let Some(base) = baseline {
        if !base.is_dir() || fs::canonicalize(out).ok() == fs::canonicalize(base).ok() {
            return Err("baseline must be an existing directory distinct from the output".into());
        }
    }
    let report = out.join("report.json");
    let html = out.join("report.html");
    let directory = fs::canonicalize(out).map_err(|e| e.to_string())?;
    if input.parent().is_some_and(|parent| {
        fs::canonicalize(if parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            parent
        })
        .is_ok_and(|p| p == directory)
    }) && input.file_name().is_some_and(|n| {
        n.to_str().is_some_and(|s| {
            s.eq_ignore_ascii_case("report.json") || s.eq_ignore_ascii_case("report.html")
        })
    }) {
        return Err("use a separate check directory for this input".into());
    }
    // Load library inputs before any output writes. Never leave a previous
    // success in place if validating the new recipe failed.
    let scene = World::load(input);
    fs::write(&report, br#"{"passed":false,"status":"pending"}"#).map_err(|e| e.to_string())?;
    fs::write(&html, "<!doctype html><title>AGE</title>Checks pending")
        .map_err(|e| e.to_string())?;
    let result = scene.and_then(|scene| render_checks(&scene, out, baseline, ssaa, masks));
    if let Err(e) = &result {
        fs::write(&report, json!({"passed":false,"error":e}).to_string())
            .map_err(|e| e.to_string())?;
        fs::write(&html, "<!doctype html><title>AGE</title>Check failed. See <a href='report.json'>report.json</a>.")
            .map_err(|e| e.to_string())?;
    }
    let data = result?;
    let text = serde_json::to_string_pretty(&data).map_err(|e| e.to_string())?;
    let embedded = text
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026");
    fs::write(
        &html,
        include_str!("age_asset/report.html").replace("__AGE_REPORT__", &embedded),
    )
    .map_err(|e| e.to_string())?;
    fs::write(&report, &text).map_err(|e| e.to_string())?;
    println!("{text}");
    Ok(data["passed"] == true)
}

fn render_size(
    [w, h]: [u32; 2],
    ssaa: u32,
    side_limit: u32,
    buffer_limit: u64,
) -> Result<[u32; 2], String> {
    let w = w.checked_mul(ssaa).ok_or("SSAA width overflow")?;
    let h = h.checked_mul(ssaa).ok_or("SSAA height overflow")?;
    if w == 0 || h == 0 || w > side_limit || h > side_limit {
        return Err(format!(
            "render target {w}x{h} exceeds GPU dimension limit {side_limit}"
        ));
    }
    // capture_png uses a 256-byte row pitch and u32 copy arithmetic.
    let pitch = (u64::from(w) * 4).next_multiple_of(256);
    let budget = buffer_limit.min(u64::from(u32::MAX));
    if pitch
        .checked_mul(u64::from(h))
        .is_none_or(|bytes| bytes > budget)
    {
        return Err(format!("readback of {w}x{h} exceeds {budget} bytes"));
    }
    Ok([w, h])
}

fn render_checks(
    scene: &World,
    out: &Path,
    baseline: Option<&Path>,
    ssaa: u32,
    masks: bool,
) -> Result<Value, String> {
    let gpu = GpuDevice::new().map_err(|e| e.to_string())?;
    let [w, h] = scene.size();
    let limits = gpu.device().limits();
    let size = render_size(
        [w, h],
        ssaa,
        limits.max_texture_dimension_2d,
        limits.max_buffer_size,
    )?;
    let target = OffscreenTarget::new(&gpu, size[0], size[1]).map_err(|e| e.to_string())?;
    let mut renderer = scene.renderer(&gpu, target.format)?;
    let mut passed = true;
    let mut previous = None;
    let mut shots = vec![];
    if masks {
        fs::create_dir_all(out.join("masks")).map_err(|e| e.to_string())?;
    }
    for shot in scene.shots() {
        let file = format!("{}.png", shot.name);
        let reference = baseline
            .map(|base| {
                let path = base.join(&file);
                let load = || -> Result<_, String> {
                    let dims = image::image_dimensions(&path).map_err(|e| e.to_string())?;
                    if dims != (w, h) {
                        return Err(format!("expected {w}x{h}, got {}x{}", dims.0, dims.1));
                    }
                    image::open(&path)
                        .map(|x| x.into_rgba8())
                        .map_err(|e| e.to_string())
                };
                load().map_err(|e| format!("baseline {}: {e}", path.display()))
            })
            .transpose();
        let stats = renderer.render_at(&gpu, target.view(), size, shot, 0.)?;
        let (png, captured) = capture_png(&gpu, &target).map_err(|e| e.to_string())?;
        let pixels = if ssaa == 1 {
            fs::write(out.join(&file), png).map_err(|e| format!("{file}: {e}"))?;
            captured
        } else {
            drop(png);
            let resized =
                image::imageops::resize(&captured, w, h, image::imageops::FilterType::Lanczos3);
            drop(captured);
            resized
                .save_with_format(out.join(&file), image::ImageFormat::Png)
                .map_err(|e| format!("{file}: {e}"))?;
            resized
        };
        let mut inspection = quality::inspect(
            &pixels,
            scene.quality(),
            reference.as_ref().ok().and_then(|v| v.as_ref()),
            previous.as_ref().filter(|_| shot.motion),
            shot.motion,
        );
        if let Err(e) = reference {
            inspection.failures.push(e);
        }
        renderer.render_mask(&gpu, target.view(), size, shot)?;
        let (_, mask) = capture_png(&gpu, &target).map_err(|e| e.to_string())?;
        let visible = mask.pixels().filter(|p| p[0] > 128).count();
        drop(mask);
        let coverage = visible as f64 / (f64::from(size[0]) * f64::from(size[1]));
        if visible == 0 {
            inspection
                .failures
                .push("no visible geometry in camera frustum".into());
        }
        let mut subjects = json!({});
        let mut files = json!({});
        for (index, id) in scene.subjects(&shot.name).iter().enumerate() {
            renderer.render_entity_mask(&gpu, target.view(), size, shot, id)?;
            let (png, mask) = capture_png(&gpu, &target).map_err(|e| e.to_string())?;
            if masks {
                // Neither a shot name nor a user-supplied entity ID forms a path component.
                let path = format!("masks/{:03}-{index:02}.png", shots.len());
                fs::write(out.join(&path), png).map_err(|e| format!("{path}: {e}"))?;
                files[id] = json!(path);
            }
            let pixels = mask.pixels().filter(|p| p[0] > 128).count();
            subjects[id] = json!(pixels);
            if pixels == 0 {
                inspection
                    .failures
                    .push(format!("entity '{id}' has no visible pixels"));
            }
        }
        passed &= inspection.failures.is_empty();
        let mut row = json!({"name":shot.name,"time":shot.time,"draw_calls":stats.draw_calls,
            "lod":renderer.instance.lod_selections(),"file":file,"coverage":coverage,"subjects":subjects,"inspection":inspection});
        if masks {
            row["subject_masks"] = files;
        }
        shots.push(row);
        previous = Some(pixels);
    }
    Ok(
        json!({"passed":passed,"adapter":gpu.adapter_info().name,"backend":gpu.adapter_info().backend,
        "stats":scene.stats(),"limits":scene.quality(),"shots":shots,
        "ssaa":ssaa,"size":[w,h],"render_size":size,"mask_size":size}),
    )
}

#[cfg(test)]
mod cli_tests {
    use super::*;
    #[test]
    fn ssaa_defaults_and_both_baseline_orders() {
        assert_eq!(check_options(&[]).unwrap(), (None, 1, false));
        for args in [
            ["--baseline", "gold", "--ssaa", "2"],
            ["--ssaa", "2", "--baseline", "gold"],
        ] {
            assert_eq!(
                check_options(&args).unwrap(),
                (Some(Path::new("gold")), 2, false)
            );
        }
        assert!(check_options(&["--ssaa", "4"]).is_err());
        assert!(check_options(&["--ssaa", "2", "--ssaa", "2"]).is_err());
        assert!(check_options(&["--baseline"]).is_err());
        assert_eq!(
            check_options(&["--masks", "subjects", "--ssaa", "2"]).unwrap(),
            (None, 2, true)
        );
        assert!(check_options(&["--masks", "all"]).is_err());
        assert!(check_options(&["--masks", "subjects", "--masks", "subjects"]).is_err());
    }
    #[test]
    fn checks_actual_extent_and_padded_readback_before_rendering() {
        assert_eq!(
            render_size([1280, 720], 2, 4096, 64 << 20).unwrap(),
            [2560, 1440]
        );
        assert!(render_size([2049, 128], 2, 4096, 64 << 20).is_err());
        assert!(render_size([65, 64], 2, 4096, 130 * 128 * 4).is_err());
        assert!(render_size([u32::MAX, 64], 2, u32::MAX, u64::MAX).is_err());
    }
}
