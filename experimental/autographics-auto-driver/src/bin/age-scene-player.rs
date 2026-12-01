use std::fs;
use std::path::PathBuf;

use agp::host::surface_runtime::SurfaceRuntime;
use agp::renderer::device::GpuDevice;
use autographics_auto_driver::scene_asset::SceneAssetSession;
use glam::Mat4;

fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let usage = "usage: age-scene-player <project-directory> <output.png> [--pbr] [--send EVENT]";
    let [project, output, options @ ..] = args.as_slice() else {
        return Err(usage.into());
    };
    let pbr = options.first().is_some_and(|arg| arg == "--pbr");
    let options = &options[usize::from(pbr)..];
    let message = match options {
        [] => None,
        [flag, event] if flag == "--send" => {
            Some(event.to_str().ok_or("scene event name must be UTF-8")?)
        }
        _ => return Err(usage.into()),
    };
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
    let gpu = GpuDevice::new().map_err(|error| error.to_string())?;
    let mut runtime = SurfaceRuntime::new(gpu).map_err(|error| error.to_string())?;
    let mount: fn(_, _, _, _, _, _) -> Result<SceneAssetSession, String> = if pbr {
        SceneAssetSession::mount_pbr
    } else {
        SceneAssetSession::mount
    };
    let mut scene = mount(
        &mut runtime,
        &modules,
        "main",
        &project,
        [480.0, 320.0],
        Mat4::IDENTITY,
    )?;
    if let Some(message) = message {
        scene.send(&mut runtime, message)?;
    }
    runtime
        .frame(None, &Default::default())
        .map_err(|error| error.to_string())?;
    let (digest, png, width, height) = runtime
        .capture(scene.surface(), "scene-asset")
        .ok_or("scene-asset.capture: frame readback failed")?;
    fs::write(&output, png).map_err(|error| format!("{}: {error}", output.display()))?;
    scene.close(&mut runtime)?;
    println!("{width}x{height} {digest} {}", output.display());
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
