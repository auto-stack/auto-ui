use std::fs;
use std::path::PathBuf;

use agp::host::surface_runtime::SurfaceRuntime;
use agp::renderer::device::GpuDevice;
#[cfg(windows)]
use autographics_auto_driver::scene_asset::SceneAssetProfile;
use autographics_auto_driver::scene_asset::{PreparedSceneAsset, SceneAssetSession};
use glam::Mat4;

fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let usage = "usage: age-scene-player <project-directory> <output.png> [--pbr|--clips] [--ac-modules DIR|--ac-load DIR|--a2r-modules DIR|--a2r-load DIR] [--send EVENT|--tick SECONDS|--step SECONDS]...";
    let [project, output, options @ ..] = args.as_slice() else {
        return Err(usage.into());
    };
    let pbr = options.first().is_some_and(|arg| arg == "--pbr");
    let clips = options.first().is_some_and(|arg| arg == "--clips");
    let options = &options[usize::from(pbr || clips)..];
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
    let actions = options
        .chunks(2)
        .map(|pair| {
            let [flag, value] = pair else {
                return Err(usage);
            };
            let value = value
                .to_str()
                .ok_or("scene action argument must be UTF-8")?;
            match flag.to_str() {
                Some("--send") => Ok(Action::Send(value)),
                Some(name @ ("--tick" | "--step")) if clips => {
                    let seconds = value
                        .parse::<f32>()
                        .map_err(|_| "invalid animation seconds")?;
                    if !seconds.is_finite() || seconds < 0.0 {
                        return Err("invalid animation seconds");
                    }
                    Ok(if name == "--tick" {
                        Action::Tick(seconds)
                    } else {
                        Action::Step(seconds)
                    })
                }
                _ => Err(usage),
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    #[cfg(not(windows))]
    if backend_input.is_some() {
        return Err("the AC/A2R scene player requires Windows x64".into());
    }
    let project = PathBuf::from(project);
    let output = PathBuf::from(output);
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
    let (digest, png, width, height) = runtime
        .capture(scene.surface(), "scene-asset")
        .ok_or("scene-asset.capture: frame readback failed")?;
    fs::write(&output, png).map_err(|error| format!("{}: {error}", output.display()))?;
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
