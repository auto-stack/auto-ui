use std::fs;
use std::path::PathBuf;

use agp::host::surface_runtime::SurfaceRuntime;
use agp::render3d::{Camera3d, Projection};
use agp::renderer::device::GpuDevice;
use autographics_auto_driver::procedural_scene::ProceduralSceneSession;
#[cfg(windows)]
use autographics_auto_driver::scene_asset::SceneAssetProfile;
use autographics_auto_driver::scene_asset::{PreparedSceneAsset, SceneAssetSession};
use glam::{Mat4, Vec3};

fn default_instancing_view_proj() -> Mat4 {
    Camera3d {
        eye: Vec3::new(0.0, 4.0, 10.0),
        target: Vec3::ZERO,
        up: Vec3::Y,
        projection: Projection::Perspective {
            fov_y_deg: 45.0,
            aspect: 480.0 / 320.0,
            near: 0.1,
            far: 200.0,
        },
    }
    .view_proj()
}

fn load_instancing_modules(project: &PathBuf) -> Result<Vec<(String, String)>, String> {
    let entries = fs::read_dir(project).map_err(|error| format!("{}: {error}", project.display()))?;
    let mut paths = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("{}: {error}", project.display()))?;
        let path = entry.path();
        if path.is_file() && path.extension().and_then(|ext| ext.to_str()) == Some("at") {
            paths.push(path);
        }
    }
    paths.sort();
    let mut modules = Vec::new();
    for path in paths {
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let source =
            fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        modules.push((stem.to_owned(), source));
    }
    if !modules.iter().any(|(id, _)| id == "main") {
        let main_path = project.join("main.at");
        return Err(format!("{}: missing main.at", main_path.display()));
    }
    Ok(modules)
}

fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let usage = "usage: age-scene-player <project-directory> <output.png> [--pbr|--clips|--instancing] [--ac-modules DIR|--ac-load DIR|--a2r-modules DIR|--a2r-load DIR] [--stats-json PATH] [--send EVENT|--tick SECONDS|--step SECONDS]...";
    let [project, output, options @ ..] = args.as_slice() else {
        return Err(usage.into());
    };
    let pbr = options.first().is_some_and(|arg| arg == "--pbr");
    let clips = options.first().is_some_and(|arg| arg == "--clips");
    let instancing = options.first().is_some_and(|arg| arg == "--instancing");
    let options = &options[usize::from(pbr || clips || instancing)..];
    enum BackendInput {
        Ac { prebuilt: bool, directory: PathBuf },
        A2r { prebuilt: bool, directory: PathBuf },
    }
    let (backend_input, options) = match options.first().and_then(|arg| arg.to_str()) {
        Some(flag @ ("--ac-modules" | "--ac-load")) => {
            let directory = options.get(1).ok_or(usage)?;
            (
                Some(BackendInput::Ac {
                    prebuilt: flag == "--ac-load",
                    directory: PathBuf::from(directory),
                }),
                &options[2..],
            )
        }
        Some(flag @ ("--a2r-modules" | "--a2r-load")) => {
            let directory = options.get(1).ok_or(usage)?;
            (
                Some(BackendInput::A2r {
                    prebuilt: flag == "--a2r-load",
                    directory: PathBuf::from(directory),
                }),
                &options[2..],
            )
        }
        _ => (None, options),
    };
    enum Action<'a> {
        Send(&'a str),
        Tick(f32),
        Step(f32),
    }
    let mut actions = Vec::new();
    let mut stats_json: Option<PathBuf> = None;
    for pair in options.chunks(2) {
        let [flag, value] = pair else {
            return Err(usage.into());
        };
        match flag.to_str() {
            Some("--stats-json") => {
                stats_json = Some(PathBuf::from(value));
            }
            Some("--send") => {
                let value = value
                    .to_str()
                    .ok_or("scene action argument must be UTF-8")?;
                actions.push(Action::Send(value));
            }
            Some(name @ ("--tick" | "--step")) if clips || instancing => {
                let value = value
                    .to_str()
                    .ok_or("scene action argument must be UTF-8")?;
                let seconds = value
                    .parse::<f32>()
                    .map_err(|_| "invalid animation seconds")?;
                if !seconds.is_finite() || seconds < 0.0 {
                    return Err("invalid animation seconds".into());
                }
                actions.push(if name == "--tick" {
                    Action::Tick(seconds)
                } else {
                    Action::Step(seconds)
                });
            }
            _ => return Err(usage.into()),
        }
    }
    let project = PathBuf::from(project);
    let output = PathBuf::from(output);

    if instancing {
        if backend_input.is_some() {
            return Err(
                "instancing.backend-unsupported: W1-1 --instancing currently supports AV backend; AC/A2R parity lands at Wave 1 closing gate"
                    .into(),
            );
        }
        let modules = load_instancing_modules(&project)?;
        let gpu = GpuDevice::new().map_err(|error| error.to_string())?;
        let mut runtime = SurfaceRuntime::new(gpu).map_err(|error| error.to_string())?;
        let mut scene = ProceduralSceneSession::mount(
            &mut runtime,
            &modules,
            "main",
            [480.0, 320.0],
            default_instancing_view_proj(),
        )?;
        for action in actions {
            match action {
                Action::Send(message) => scene.send(&mut runtime, message)?,
                Action::Tick(seconds) => scene.advance(&mut runtime, seconds)?,
                Action::Step(seconds) => scene.step(&mut runtime, seconds)?,
            }
        }
        runtime
            .frame(None, &Default::default())
            .map_err(|error| error.to_string())?;
        let stats = scene.stats(&runtime).unwrap_or_default();
        let mesh_uploads = scene.mesh_uploads();
        let (digest, png, width, height) = runtime
            .capture(scene.surface(), "procedural-instancing")
            .ok_or("procedural-instancing.capture: frame readback failed")?;
        fs::write(&output, png).map_err(|error| format!("{}: {error}", output.display()))?;
        if let Some(stats_path) = &stats_json {
            let payload = serde_json::json!({
                "draw_calls": stats.draw_calls,
                "instances": stats.instances,
                "mesh_uploads": mesh_uploads,
            });
            let json_text =
                serde_json::to_string_pretty(&payload).map_err(|error| error.to_string())?;
            fs::write(stats_path, json_text)
                .map_err(|error| format!("{}: {error}", stats_path.display()))?;
        }
        scene.close(&mut runtime)?;
        println!(
            "{width}x{height} {digest} {} backend=av draw_calls={} instances={} mesh_uploads={}",
            output.display(),
            stats.draw_calls,
            stats.instances,
            mesh_uploads,
        );
        return Ok(());
    }

    #[cfg(not(windows))]
    if backend_input.is_some() {
        return Err("the AC/A2R scene player requires Windows x64".into());
    }
    let modules = ["main", "resources"]
        .into_iter()
        .map(|id| {
            let path = project.join(format!("{id}.at"));
            fs::read_to_string(&path)
                .map(|source| (id.to_owned(), source))
                .map_err(|error| format!("{}: {error}", path.display()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    #[cfg(windows)]
    let prepared = backend_input
        .as_ref()
        .map(|input| {
            let profile = if clips {
                SceneAssetProfile::Clips
            } else if pbr {
                SceneAssetProfile::Pbr
            } else {
                SceneAssetProfile::Static
            };
            match input {
                BackendInput::Ac {
                    prebuilt: true,
                    directory,
                } => PreparedSceneAsset::load_ac(&modules, "main", &project, directory, profile),
                BackendInput::Ac {
                    prebuilt: false,
                    directory,
                } => {
                    let prepare = if clips {
                        PreparedSceneAsset::prepare_ac_animated
                    } else if pbr {
                        PreparedSceneAsset::prepare_ac_pbr
                    } else {
                        PreparedSceneAsset::prepare_ac
                    };
                    prepare(&modules, "main", &project, directory)
                }
                BackendInput::A2r {
                    prebuilt: true,
                    directory,
                } => PreparedSceneAsset::load_a2r(&modules, "main", &project, directory, profile),
                BackendInput::A2r {
                    prebuilt: false,
                    directory,
                } => {
                    let prepare = if clips {
                        PreparedSceneAsset::prepare_a2r_animated
                    } else if pbr {
                        PreparedSceneAsset::prepare_a2r_pbr
                    } else {
                        PreparedSceneAsset::prepare_a2r
                    };
                    prepare(&modules, "main", &project, directory)
                }
            }
        })
        .transpose()?;
    #[cfg(not(windows))]
    let prepared: Option<PreparedSceneAsset> = None;
    let gpu = GpuDevice::new().map_err(|error| error.to_string())?;
    let mut runtime = SurfaceRuntime::new(gpu).map_err(|error| error.to_string())?;
    let mount: fn(_, _, _, _, _, _) -> Result<SceneAssetSession, String> = if clips {
        SceneAssetSession::mount_animated
    } else if pbr {
        SceneAssetSession::mount_pbr
    } else {
        SceneAssetSession::mount
    };
    let mut scene = match prepared {
        Some(prepared) => prepared.mount(&mut runtime, [480.0, 320.0], Mat4::IDENTITY)?,
        None => mount(
            &mut runtime,
            &modules,
            "main",
            &project,
            [480.0, 320.0],
            Mat4::IDENTITY,
        )?,
    };
    let backend = scene.backend();
    let module_sha = scene.module_sha256().map(str::to_owned);
    for action in actions {
        match action {
            Action::Send(message) => scene.send(&mut runtime, message)?,
            Action::Tick(seconds) => scene.advance(&mut runtime, seconds)?,
            Action::Step(seconds) => scene.step(&mut runtime, seconds)?,
        }
    }
    runtime
        .frame(None, &Default::default())
        .map_err(|error| error.to_string())?;
    let stats = runtime.last_scene_stats(scene.surface()).unwrap_or_default();
    let (digest, png, width, height) = runtime
        .capture(scene.surface(), "scene-asset")
        .ok_or("scene-asset.capture: frame readback failed")?;
    fs::write(&output, png).map_err(|error| format!("{}: {error}", output.display()))?;
    if let Some(stats_path) = &stats_json {
        let payload = serde_json::json!({
            "draw_calls": stats.draw_calls,
            "instances": stats.instances,
            "mesh_uploads": 0,
        });
        let json_text =
            serde_json::to_string_pretty(&payload).map_err(|error| error.to_string())?;
        fs::write(stats_path, json_text)
            .map_err(|error| format!("{}: {error}", stats_path.display()))?;
    }
    scene.close(&mut runtime)?;
    if let Some(sha) = module_sha {
        println!(
            "{width}x{height} {digest} {} backend={backend} module_sha256={sha}",
            output.display()
        );
    } else {
        println!("{width}x{height} {digest} {} backend={backend}", output.display());
    }
    Ok(())
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}
