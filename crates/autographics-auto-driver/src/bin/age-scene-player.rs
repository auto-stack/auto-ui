use std::fs;
use std::path::PathBuf;

use ace_av::age_package::{
    AdvancedSimCommand, ComputeShaderCommand, EffectsCommand, LargeSceneCommand, PhysicsCommand,
    SplatCommand,
};
use agp::host::surface_runtime::SurfaceRuntime;
use agp::render3d::camera_controls::CameraControlInput;
use agp::render3d::{Camera3d, Projection};
use agp::renderer::device::GpuDevice;
#[cfg(windows)]
use autographics_auto_driver::lighting_env_scene::{Wave2Module, Wave2SceneProfile, Wave3Module};
use autographics_auto_driver::lighting_env_scene::{
    LightingEnvSession, PhysicsInput, PointerPhase3d, PreparedLightingEnv, PreparedWave3,
    Wave3SceneProfile,
};
#[cfg(windows)]
use autographics_auto_driver::procedural_scene::PreparedProceduralScene;
use autographics_auto_driver::procedural_scene::ProceduralSceneSession;
#[cfg(windows)]
use autographics_auto_driver::scene_asset::SceneAssetProfile;
use autographics_auto_driver::scene_asset::{PreparedSceneAsset, SceneAssetSession};
use glam::{Mat4, Vec2, Vec3};

const DEFAULT_EYE: Vec3 = Vec3::new(0.0, 4.0, 10.0);

fn default_instancing_view_proj() -> Mat4 {
    Camera3d {
        eye: DEFAULT_EYE,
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
    let usage = "usage: age-scene-player <project-directory> <output.png> [--pbr|--clips|--instancing|--lighting-env|--postfx|--interaction-camera|--physics|--particles-skinning|--wave2|--large-scene|--compute-shader|--advanced-sim|--gaussian-splat|--wave3] [--ac-modules DIR|--ac-load DIR|--a2r-modules DIR|--a2r-load DIR] [--stats-json PATH] [--send EVENT|--tick SECONDS|--step SECONDS]...\ninteraction actions: --pointer-move X,Y --pointer-down X,Y --pointer-up X,Y --look DX,DY --wheel LINES --keys WASDQE --lock true|false --resize WxH --scale FACTOR --interaction-json PATH\nphysics actions: --physics-command JSON --physics-json PATH --send Restart\nwave2 projectile action: --launch-projectile BODY,SPEED\neffects actions: --effects-command JSON --effects-json PATH --send Restart\nlarge-scene actions: --large-scene-command JSON --large-scene-json PATH --send Restart\ngaussian-splat actions: --gaussian-splat-command JSON --gaussian-splat-json PATH --send Restart\nwave3 actions: --wave3-json PATH [--large-scene-*|--compute-shader-*|--advanced-sim-*|--gaussian-splat-*]";
    let [project, output, options @ ..] = args.as_slice() else {
        return Err(usage.into());
    };
    let pbr = options.first().is_some_and(|arg| arg == "--pbr");
    let clips = options.first().is_some_and(|arg| arg == "--clips");
    let instancing = options.first().is_some_and(|arg| arg == "--instancing");
    let lighting_env = options.first().is_some_and(|arg| arg == "--lighting-env");
    let postfx = options.first().is_some_and(|arg| arg == "--postfx");
    let interaction = options.first().is_some_and(|arg| arg == "--interaction-camera");
    let physics = options.first().is_some_and(|arg| arg == "--physics");
    let effects = options
        .first()
        .is_some_and(|arg| arg == "--particles-skinning");
    let wave2 = options.first().is_some_and(|arg| arg == "--wave2");
    let large_scene = options.first().is_some_and(|arg| arg == "--large-scene");
    let compute_shader = options.first().is_some_and(|arg| arg == "--compute-shader");
    let advanced_sim = options.first().is_some_and(|arg| arg == "--advanced-sim");
    let gaussian_splat = options.first().is_some_and(|arg| arg == "--gaussian-splat");
    let wave3 = options.first().is_some_and(|arg| arg == "--wave3");
    let wave3_family = wave3 || large_scene || compute_shader || advanced_sim || gaussian_splat;
    let wave2_profile = interaction || physics || effects || wave2 || wave3_family;
    let options = &options
        [usize::from(pbr || clips || instancing || lighting_env || postfx || wave2_profile)..];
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
        Pointer(PointerPhase3d, Vec2),
        Look(Vec2),
        Wheel(f32),
        Keys(&'a str),
        Lock(bool),
        Resize([f32; 2]),
        Scale(f32),
        Physics(PhysicsCommand),
        LaunchProjectile(&'a str, f32),
        Effects(EffectsCommand),
        LargeScene(LargeSceneCommand),
        ComputeShader(ComputeShaderCommand),
        AdvancedSim(AdvancedSimCommand),
        GaussianSplat(SplatCommand),
    }
    let mut actions = Vec::new();
    let mut stats_json: Option<PathBuf> = None;
    let mut interaction_json = None;
    let mut physics_json = None;
    let mut effects_json = None;
    let mut large_scene_json = None;
    let mut compute_shader_json = None;
    let mut advanced_sim_json = None;
    let mut gaussian_splat_json = None;
    let mut wave3_json = None;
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
            Some(name @ ("--tick" | "--step"))
                if clips || instancing || lighting_env || postfx || wave2_profile =>
            {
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
            Some("--physics-json") if physics || wave2 => physics_json = Some(PathBuf::from(value)),
            Some("--physics-command") if physics || wave2 => {
                let raw = value
                    .to_str()
                    .ok_or("physics.command: argument must be UTF-8")?;
                let command = serde_json::from_str(raw)
                    .map_err(|error| format!("physics.command: {error}"))?;
                actions.push(Action::Physics(command));
            }
            Some("--launch-projectile") if wave2 => {
                let raw = value.to_str().ok_or("projectile argument must be UTF-8")?;
                let (body, speed) = raw.split_once(',').ok_or("projectile requires BODY,SPEED")?;
                actions.push(Action::LaunchProjectile(body, parse_finite(speed)?));
            }
            Some("--effects-json") if effects || wave2 => effects_json = Some(PathBuf::from(value)),
            Some("--effects-command") if effects || wave2 => {
                let raw = value
                    .to_str()
                    .ok_or("effects.command: argument must be UTF-8")?;
                let command = serde_json::from_str(raw)
                    .map_err(|error| format!("effects.command: {error}"))?;
                actions.push(Action::Effects(command));
            }
            Some("--large-scene-json") if large_scene || wave3 => {
                large_scene_json = Some(PathBuf::from(value))
            }
            Some("--large-scene-command") if large_scene || wave3 => {
                let raw = value
                    .to_str()
                    .ok_or("large_scene.command: argument must be UTF-8")?;
                let command = serde_json::from_str(raw)
                    .map_err(|error| format!("large_scene.command: {error}"))?;
                actions.push(Action::LargeScene(command));
            }
            Some("--compute-shader-json") if compute_shader || wave3 => {
                compute_shader_json = Some(PathBuf::from(value))
            }
            Some("--compute-shader-command") if compute_shader || wave3 => {
                let raw = value
                    .to_str()
                    .ok_or("compute_shader.command: argument must be UTF-8")?;
                let command = serde_json::from_str(raw)
                    .map_err(|error| format!("compute_shader.command: {error}"))?;
                actions.push(Action::ComputeShader(command));
            }
            Some("--advanced-sim-json") if advanced_sim || wave3 => {
                advanced_sim_json = Some(PathBuf::from(value))
            }
            Some("--advanced-sim-command") if advanced_sim || wave3 => {
                let raw = value
                    .to_str()
                    .ok_or("advanced_sim.command: argument must be UTF-8")?;
                let command = serde_json::from_str(raw)
                    .map_err(|error| format!("advanced_sim.command: {error}"))?;
                actions.push(Action::AdvancedSim(command));
            }
            Some("--gaussian-splat-json") if gaussian_splat || wave3 => {
                gaussian_splat_json = Some(PathBuf::from(value))
            }
            Some("--gaussian-splat-command") if gaussian_splat || wave3 => {
                let raw = value
                    .to_str()
                    .ok_or("gaussian_splat.command: argument must be UTF-8")?;
                let command = serde_json::from_str(raw)
                    .map_err(|error| format!("gaussian_splat.command: {error}"))?;
                actions.push(Action::GaussianSplat(command));
            }
            Some("--wave3-json") if wave3 => wave3_json = Some(PathBuf::from(value)),
            Some("--interaction-json") if wave2_profile => {
                interaction_json = Some(PathBuf::from(value))
            }
            Some(flag) if wave2_profile => {
                let raw = value.to_str().ok_or("interaction action must be UTF-8")?;
                let action = match flag {
                    "--pointer-move" => Action::Pointer(PointerPhase3d::Move, parse_pair(raw)?),
                    "--pointer-down" => Action::Pointer(PointerPhase3d::Down, parse_pair(raw)?),
                    "--pointer-up" => Action::Pointer(PointerPhase3d::Up, parse_pair(raw)?),
                    "--look" => Action::Look(parse_pair(raw)?),
                    "--wheel" => Action::Wheel(parse_finite(raw)?),
                    "--keys" if raw.bytes().all(|key| b"wasdqecr".contains(&key.to_ascii_lowercase())) => Action::Keys(raw),
                    "--lock" => Action::Lock(raw.parse().map_err(|_| "lock must be true or false")?),
                    "--resize" => {
                        let (width, height) = raw.split_once('x').ok_or("resize requires WxH")?;
                        let dimension = |s: &str| s.parse::<u32>().ok().filter(|v| *v > 0)
                            .map(|v| v as f32).ok_or("resize dimensions must be positive integers");
                        Action::Resize([dimension(width)?, dimension(height)?])
                    }
                    "--scale" => {
                        let scale = parse_finite(raw)?;
                        if scale <= 0.0 {
                            return Err("DPI scale must be positive".into());
                        }
                        Action::Scale(scale)
                    }
                    _ => return Err(usage.into()),
                };
                actions.push(action);
            }
            _ => return Err(usage.into()),
        }
    }
    let project = PathBuf::from(project);
    let output = PathBuf::from(output);

    if postfx || lighting_env || wave2_profile {
        #[cfg(not(windows))]
        if backend_input.is_some() {
            return Err("the AC/A2R scene player requires Windows x64".into());
        }
        let modules = load_instancing_modules(&project)?;
        let tex_root = if postfx || wave2_profile {
            Some(
                if project.file_name().and_then(|s| s.to_str()) == Some("src")
                    && !project.join("textures").is_dir()
                {
                    project
                        .parent()
                        .map(|p| p.to_path_buf())
                        .unwrap_or_else(|| project.clone())
                } else {
                    project.clone()
                },
            )
        } else {
            None
        };
        let label = if wave3 {
            "wave3"
        } else if gaussian_splat {
            "gaussian-splat"
        } else if advanced_sim {
            "advanced-sim"
        } else if compute_shader {
            "compute-shader"
        } else if large_scene {
            "large-scene"
        } else if wave2 {
            "wave2"
        } else if physics {
            "physics"
        } else if effects {
            "particles-skinning"
        } else if interaction {
            "interaction-camera"
        } else if postfx {
            "postfx"
        } else {
            "lighting-env"
        };
        let pixels = [480.0, 320.0];
        let default_vp = default_instancing_view_proj();
        #[cfg(windows)]
        let wave3_kind = if gaussian_splat {
            Wave3SceneProfile::GaussianSplat
        } else if advanced_sim {
            Wave3SceneProfile::AdvancedSim
        } else if compute_shader {
            Wave3SceneProfile::ComputeShader
        } else if large_scene {
            Wave3SceneProfile::LargeScene
        } else {
            Wave3SceneProfile::Unified
        };
        #[cfg(windows)]
        let prepared_wave3 = match &backend_input {
            Some(module) if wave3_family => {
                let module = match module {
                    BackendInput::Ac {
                        directory,
                        prebuilt,
                    } => Wave3Module::Ac {
                        directory,
                        prebuilt: *prebuilt,
                        profile: wave3_kind,
                    },
                    BackendInput::A2r {
                        directory,
                        prebuilt,
                    } => Wave3Module::A2r {
                        directory,
                        prebuilt: *prebuilt,
                        profile: wave3_kind,
                    },
                };
                Some(PreparedWave3::prepare_module(
                    &modules,
                    "main",
                    tex_root.clone().unwrap_or_else(|| project.clone()),
                    module,
                    pixels,
                    DEFAULT_EYE,
                    default_vp,
                )?)
            }
            None if wave3 => Some(PreparedWave3::prepare_av(
                &modules,
                "main",
                tex_root.clone().unwrap_or_else(|| project.clone()),
                Wave3SceneProfile::Unified,
                pixels,
                DEFAULT_EYE,
                default_vp,
            )?),
            _ => None,
        };
        #[cfg(windows)]
        let prepared = match (&backend_input, postfx) {
            (Some(_), _) if wave3_family => None,
            (Some(module), _) if wave2_profile => {
                let profile = if interaction {
                    Wave2SceneProfile::InteractionCamera
                } else if physics {
                    Wave2SceneProfile::Physics
                } else if effects {
                    Wave2SceneProfile::Effects
                } else {
                    Wave2SceneProfile::Unified
                };
                let module = match module {
                    BackendInput::Ac {
                        directory,
                        prebuilt,
                    } => Wave2Module::Ac {
                        directory,
                        prebuilt: *prebuilt,
                        profile,
                    },
                    BackendInput::A2r {
                        directory,
                        prebuilt,
                    } => Wave2Module::A2r {
                        directory,
                        prebuilt: *prebuilt,
                        profile,
                    },
                };
                Some(PreparedLightingEnv::prepare_wave2_module(
                    &modules,
                    "main",
                    tex_root.clone().unwrap_or_else(|| project.clone()),
                    module,
                    pixels,
                    DEFAULT_EYE,
                    default_vp,
                )?)
            }
            (
                Some(BackendInput::Ac {
                    prebuilt: true,
                    directory,
                }),
                true,
            ) => Some(PreparedLightingEnv::load_ac_materials_postfx(
                &modules,
                "main",
                tex_root.clone(),
                directory,
                pixels,
                DEFAULT_EYE,
                default_vp,
            )?),
            (
                Some(BackendInput::Ac {
                    prebuilt: false,
                    directory,
                }),
                true,
            ) => Some(PreparedLightingEnv::prepare_ac_materials_postfx(
                &modules,
                "main",
                tex_root.clone(),
                directory,
                pixels,
                DEFAULT_EYE,
                default_vp,
            )?),
            (
                Some(BackendInput::A2r {
                    prebuilt: true,
                    directory,
                }),
                true,
            ) => Some(PreparedLightingEnv::load_a2r_materials_postfx(
                &modules,
                "main",
                tex_root.clone(),
                directory,
                pixels,
                DEFAULT_EYE,
                default_vp,
            )?),
            (
                Some(BackendInput::A2r {
                    prebuilt: false,
                    directory,
                }),
                true,
            ) => Some(PreparedLightingEnv::prepare_a2r_materials_postfx(
                &modules,
                "main",
                tex_root.clone(),
                directory,
                pixels,
                DEFAULT_EYE,
                default_vp,
            )?),
            (
                Some(BackendInput::Ac {
                    prebuilt: true,
                    directory,
                }),
                false,
            ) => Some(PreparedLightingEnv::load_ac(
                &modules,
                "main",
                directory,
                pixels,
                DEFAULT_EYE,
                default_vp,
            )?),
            (
                Some(BackendInput::Ac {
                    prebuilt: false,
                    directory,
                }),
                false,
            ) => Some(PreparedLightingEnv::prepare_ac(
                &modules,
                "main",
                directory,
                pixels,
                DEFAULT_EYE,
                default_vp,
            )?),
            (
                Some(BackendInput::A2r {
                    prebuilt: true,
                    directory,
                }),
                false,
            ) => Some(PreparedLightingEnv::load_a2r(
                &modules,
                "main",
                directory,
                pixels,
                DEFAULT_EYE,
                default_vp,
            )?),
            (
                Some(BackendInput::A2r {
                    prebuilt: false,
                    directory,
                }),
                false,
            ) => Some(PreparedLightingEnv::prepare_a2r(
                &modules,
                "main",
                directory,
                pixels,
                DEFAULT_EYE,
                default_vp,
            )?),
            (None, _) => None,
        };
        let gpu = GpuDevice::new().map_err(|error| error.to_string())?;
        let mut runtime = SurfaceRuntime::new(gpu).map_err(|error| error.to_string())?;
        #[cfg(windows)]
        let mut scene = match (prepared_wave3, prepared) {
            (Some(pw3), _) => pw3.mount(&mut runtime, pixels, DEFAULT_EYE, default_vp)?,
            (None, Some(prepared)) => prepared.mount(&mut runtime, pixels, DEFAULT_EYE, default_vp)?,
            (None, None) if gaussian_splat => LightingEnvSession::mount_gaussian_splat(
                &mut runtime, &modules, "main", tex_root.unwrap_or_else(|| project.clone()),
                pixels, DEFAULT_EYE, default_vp,
            )?,
            (None, None) if advanced_sim => LightingEnvSession::mount_advanced_sim(
                &mut runtime, &modules, "main", tex_root.unwrap_or_else(|| project.clone()),
                pixels, DEFAULT_EYE, default_vp,
            )?,
            (None, None) if compute_shader => LightingEnvSession::mount_compute_shader(
                &mut runtime, &modules, "main", tex_root.unwrap_or_else(|| project.clone()),
                pixels, DEFAULT_EYE, default_vp,
            )?,
            (None, None) if large_scene => LightingEnvSession::mount_large_scene(
                &mut runtime, &modules, "main", tex_root.unwrap_or_else(|| project.clone()),
                pixels, DEFAULT_EYE, default_vp,
            )?,
            (None, None) if wave2 => PreparedLightingEnv::prepare_wave2(
                &modules,
                "main",
                tex_root.unwrap_or_else(|| project.clone()),
                pixels,
                DEFAULT_EYE,
                default_vp,
            )?
            .mount(&mut runtime, pixels, DEFAULT_EYE, default_vp)?,
            (None, None) if physics => LightingEnvSession::mount_physics(
                &mut runtime, &modules, "main", tex_root.unwrap_or_else(|| project.clone()),
                pixels, DEFAULT_EYE, default_vp,
            )?,
            (None, None) if effects => LightingEnvSession::mount_effects(
                &mut runtime, &modules, "main", tex_root.unwrap_or_else(|| project.clone()),
                pixels, DEFAULT_EYE, default_vp,
            )?,
            (None, None) if interaction => LightingEnvSession::mount_interaction_camera(
                &mut runtime, &modules, "main", tex_root.unwrap_or_else(|| project.clone()),
                pixels, DEFAULT_EYE, default_vp,
            )?,
            (None, None) if postfx => LightingEnvSession::mount_materials_postfx(
                &mut runtime,
                &modules,
                "main",
                tex_root,
                pixels,
                DEFAULT_EYE,
                default_vp,
            )?,
            (None, None) => LightingEnvSession::mount(
                &mut runtime,
                &modules,
                "main",
                pixels,
                DEFAULT_EYE,
                default_vp,
            )?,
        };
        #[cfg(not(windows))]
        let mut scene = if wave3 {
            PreparedWave3::prepare_av(
                &modules,
                "main",
                tex_root.unwrap_or_else(|| project.clone()),
                Wave3SceneProfile::Unified,
                pixels,
                DEFAULT_EYE,
                default_vp,
            )?
            .mount(&mut runtime, pixels, DEFAULT_EYE, default_vp)?
        } else if gaussian_splat {
            LightingEnvSession::mount_gaussian_splat(
                &mut runtime, &modules, "main", tex_root.unwrap_or_else(|| project.clone()),
                pixels, DEFAULT_EYE, default_vp,
            )?
        } else if advanced_sim {
            LightingEnvSession::mount_advanced_sim(
                &mut runtime, &modules, "main", tex_root.unwrap_or_else(|| project.clone()),
                pixels, DEFAULT_EYE, default_vp,
            )?
        } else if compute_shader {
            LightingEnvSession::mount_compute_shader(
                &mut runtime, &modules, "main", tex_root.unwrap_or_else(|| project.clone()),
                pixels, DEFAULT_EYE, default_vp,
            )?
        } else if large_scene {
            LightingEnvSession::mount_large_scene(
                &mut runtime, &modules, "main", tex_root.unwrap_or_else(|| project.clone()),
                pixels, DEFAULT_EYE, default_vp,
            )?
        } else if wave2 {
            PreparedLightingEnv::prepare_wave2(
                &modules,
                "main",
                tex_root.unwrap_or_else(|| project.clone()),
                pixels,
                DEFAULT_EYE,
                default_vp,
            )?
            .mount(&mut runtime, pixels, DEFAULT_EYE, default_vp)?
        } else if physics {
            LightingEnvSession::mount_physics(
                &mut runtime, &modules, "main", tex_root.unwrap_or_else(|| project.clone()),
                pixels, DEFAULT_EYE, default_vp,
            )?
        } else if effects {
            LightingEnvSession::mount_effects(
                &mut runtime, &modules, "main", tex_root.unwrap_or_else(|| project.clone()),
                pixels, DEFAULT_EYE, default_vp,
            )?
        } else if interaction {
            LightingEnvSession::mount_interaction_camera(
                &mut runtime, &modules, "main", tex_root.unwrap_or_else(|| project.clone()),
                pixels, DEFAULT_EYE, default_vp,
            )?
        } else if postfx {
            LightingEnvSession::mount_materials_postfx(
                &mut runtime,
                &modules,
                "main",
                tex_root,
                pixels,
                DEFAULT_EYE,
                default_vp,
            )?
        } else {
            LightingEnvSession::mount(
                &mut runtime,
                &modules,
                "main",
                pixels,
                DEFAULT_EYE,
                default_vp,
            )?
        };
        let backend = scene.backend();
        let module_sha = scene.module_sha256().map(str::to_owned);
        let mut input = CameraControlInput::default();
        let mut scale = 1.0;
        let mut physics_keys = None;
        let mut picks = Vec::new();
        for action in actions {
            match action {
                Action::Send(message) => scene.send(&mut runtime, message)?,
                Action::Tick(seconds) | Action::Step(seconds) => {
                    if let Some(keys) = physics_keys.filter(|_| scene.has_physics()) {
                        let camera = if scene.camera_controls().is_some() {
                            CameraControlInput {
                                movement: Vec3::ZERO,
                                ..input
                            }
                        } else {
                            CameraControlInput::default()
                        };
                        scene.step_physics_input(&mut runtime, seconds, camera, keys)?;
                    } else {
                        scene.step_camera(&mut runtime, seconds, input)?;
                    }
                    input.look = Vec2::ZERO;
                    input.wheel = 0.0;
                }
                Action::Pointer(phase, point) => picks.push(scene.pointer_event(&mut runtime, phase, point, scale)?),
                Action::Look(delta) => input.look += delta,
                Action::Wheel(wheel) => input.wheel += wheel,
                Action::Keys(keys) => {
                    let keys = keys.to_ascii_lowercase();
                    let axis = |positive, negative| f32::from(u8::from(keys.contains(positive)))
                        - f32::from(u8::from(keys.contains(negative)));
                    input.movement = Vec3::new(axis('d', 'a'), axis('r', 'c'), axis('w', 's'));
                    input.roll = axis('e', 'q');
                    if wave2 {
                        physics_keys = Some(PhysicsInput {
                            forward: input.movement.z,
                            strafe: input.movement.x,
                            ..Default::default()
                        });
                    }
                }
                Action::Lock(locked) => input.pointer_locked = locked,
                Action::Resize(size) => scene.resize(&mut runtime, size)?,
                Action::Scale(factor) => scale = factor,
                Action::Physics(command) => scene.physics_command(&mut runtime, command)?,
                Action::LaunchProjectile(body, speed) => scene.launch_projectile(&mut runtime, body, speed)?,
                Action::Effects(command) => scene.effects_command(&mut runtime, &command)?,
                Action::LargeScene(command) => scene.large_scene_command(&mut runtime, &command)?,
                Action::ComputeShader(command) => scene.compute_shader_command(&mut runtime, &command)?,
                Action::AdvancedSim(command) => scene.advanced_sim_command(&mut runtime, &command)?,
                Action::GaussianSplat(command) => scene.gaussian_splat_command(&mut runtime, &command)?,
            }
        }
        if let Some(path) = interaction_json {
            let camera = scene.camera();
            let payload = serde_json::json!({
                "profile": "age3d.interaction-camera.v1",
                "physical_size": scene.pixels(),
                "scale_factor": scale,
                "camera": {
                    "eye": camera.eye.to_array(),
                    "target": camera.target.to_array(),
                    "up": camera.up.to_array(),
                },
                "picks": picks,
            });
            fs::write(path, serde_json::to_vec_pretty(&payload).map_err(|error| error.to_string())?)
                .map_err(|error| error.to_string())?;
        }
        if let Some(path) = physics_json {
            let witness = scene.physics_witness().ok_or("physics.world: missing witness")?;
            fs::write(path, serde_json::to_vec_pretty(&witness).map_err(|error| error.to_string())?)
                .map_err(|error| error.to_string())?;
        }
        if let Some(path) = effects_json {
            let witness = scene.effects_witness()?;
            fs::write(path, serde_json::to_vec_pretty(&witness).map_err(|error| error.to_string())?)
                .map_err(|error| error.to_string())?;
        }
        if let Some(path) = large_scene_json {
            let witness = scene.large_scene_witness()?;
            fs::write(path, serde_json::to_vec_pretty(&witness).map_err(|error| error.to_string())?)
                .map_err(|error| error.to_string())?;
        }
        if let Some(path) = compute_shader_json {
            let witness = scene.compute_shader_witness()?;
            fs::write(path, serde_json::to_vec_pretty(&witness).map_err(|error| error.to_string())?)
                .map_err(|error| error.to_string())?;
        }
        if let Some(path) = advanced_sim_json {
            let witness = scene.advanced_sim_witness()?;
            fs::write(path, serde_json::to_vec_pretty(&witness).map_err(|error| error.to_string())?)
                .map_err(|error| error.to_string())?;
        }
        if let Some(path) = gaussian_splat_json {
            let witness = scene.gaussian_splat_witness()?;
            fs::write(path, serde_json::to_vec_pretty(&witness).map_err(|error| error.to_string())?)
                .map_err(|error| error.to_string())?;
        }
        if let Some(path) = wave3_json {
            let witness = scene.wave3_witness()?;
            fs::write(path, serde_json::to_vec_pretty(&witness).map_err(|error| error.to_string())?)
                .map_err(|error| error.to_string())?;
        }
        return finish_w1_scene_player(
            &mut runtime,
            scene.surface(),
            scene.mesh_uploads(),
            label,
            backend,
            module_sha.as_deref(),
            &output,
            stats_json.as_ref(),
            |rt| scene.close(rt),
        );
    }

    if instancing {
        #[cfg(not(windows))]
        if backend_input.is_some() {
            return Err("the AC/A2R scene player requires Windows x64".into());
        }
        let modules = load_instancing_modules(&project)?;
        #[cfg(windows)]
        let prepared = match &backend_input {
            Some(BackendInput::Ac {
                prebuilt: true,
                directory,
            }) => Some(PreparedProceduralScene::load_ac(&modules, "main", directory)?),
            Some(BackendInput::Ac {
                prebuilt: false,
                directory,
            }) => Some(PreparedProceduralScene::prepare_ac(
                &modules,
                "main",
                directory,
            )?),
            Some(BackendInput::A2r {
                prebuilt: true,
                directory,
            }) => Some(PreparedProceduralScene::load_a2r(&modules, "main", directory)?),
            Some(BackendInput::A2r {
                prebuilt: false,
                directory,
            }) => Some(PreparedProceduralScene::prepare_a2r(
                &modules,
                "main",
                directory,
            )?),
            None => None,
        };
        let gpu = GpuDevice::new().map_err(|error| error.to_string())?;
        let mut runtime = SurfaceRuntime::new(gpu).map_err(|error| error.to_string())?;
        #[cfg(windows)]
        let mut scene = match prepared {
            Some(prepared) => {
                prepared.mount(&mut runtime, [480.0, 320.0], default_instancing_view_proj())?
            }
            None => ProceduralSceneSession::mount(
                &mut runtime,
                &modules,
                "main",
                [480.0, 320.0],
                default_instancing_view_proj(),
            )?,
        };
        #[cfg(not(windows))]
        let mut scene = ProceduralSceneSession::mount(
            &mut runtime,
            &modules,
            "main",
            [480.0, 320.0],
            default_instancing_view_proj(),
        )?;
        let backend = scene.backend();
        let module_sha = scene.module_sha256().map(str::to_owned);
        for action in actions {
            match action {
                Action::Send(message) => scene.send(&mut runtime, message)?,
                Action::Tick(seconds) => scene.advance(&mut runtime, seconds)?,
                Action::Step(seconds) => scene.step(&mut runtime, seconds)?,
                _ => return Err("interaction-camera action used with instancing".into()),
            }
        }
        return finish_w1_scene_player(
            &mut runtime,
            scene.surface(),
            scene.mesh_uploads(),
            "procedural-instancing",
            backend,
            module_sha.as_deref(),
            &output,
            stats_json.as_ref(),
            |rt| scene.close(rt),
        );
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
            _ => return Err("interaction-camera action used with clips".into()),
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

#[allow(clippy::too_many_arguments)]
fn parse_finite(raw: &str) -> Result<f32, String> {
    raw.parse::<f32>().ok().filter(|value| value.is_finite())
        .ok_or_else(|| format!("invalid finite scalar {raw:?}"))
}

fn parse_pair(raw: &str) -> Result<Vec2, String> {
    let (x, y) = raw.split_once(',').ok_or("expected X,Y")?;
    Ok(Vec2::new(parse_finite(x)?, parse_finite(y)?))
}

fn finish_w1_scene_player(
    runtime: &mut SurfaceRuntime,
    surface: agp::core::composition::SurfaceId,
    mesh_uploads: u64,
    label: &str,
    backend: &str,
    module_sha: Option<&str>,
    output: &PathBuf,
    stats_json: Option<&PathBuf>,
    close_fn: impl FnOnce(&mut SurfaceRuntime) -> Result<(), String>,
) -> Result<(), String> {
    runtime
        .frame(None, &Default::default())
        .map_err(|error| error.to_string())?;
    let stats = runtime.last_scene_stats(surface).unwrap_or_default();
    let (digest, png, width, height) = runtime
        .capture(surface, label)
        .ok_or_else(|| format!("{label}.capture: frame readback failed"))?;
    fs::write(output, png).map_err(|error| format!("{}: {error}", output.display()))?;
    if let Some(stats_path) = stats_json {
        let mut payload = serde_json::json!({
            "draw_calls": stats.draw_calls,
            "instances": stats.instances,
            "mesh_uploads": mesh_uploads,
        });
        if label == "particles-skinning" || label == "compute-shader" {
            payload["active_particles"] = stats.active_particles.into();
        }
        let json_text =
            serde_json::to_string_pretty(&payload).map_err(|error| error.to_string())?;
        fs::write(stats_path, json_text)
            .map_err(|error| format!("{}: {error}", stats_path.display()))?;
    }
    close_fn(runtime)?;
    let profile_suffix = match label {
        "large-scene" => " profile=age3d.large-scene-perf.v1",
        "compute-shader" => " profile=age3d.compute-custom-wgsl.v1",
        "advanced-sim" => " profile=age3d.advanced-sim-render.v1",
        "gaussian-splat" => " profile=age3d.gaussian-splat.v1",
        "wave3" => " profile=age3d.wave3.v1",
        _ => "",
    };
    if let Some(sha) = module_sha {
        println!(
            "{width}x{height} {digest} {} backend={backend} module_sha256={sha} draw_calls={} instances={} mesh_uploads={}{profile_suffix}",
            output.display(),
            stats.draw_calls,
            stats.instances,
            mesh_uploads,
        );
    } else {
        println!(
            "{width}x{height} {digest} {} backend={backend} draw_calls={} instances={} mesh_uploads={}{profile_suffix}",
            output.display(),
            stats.draw_calls,
            stats.instances,
            mesh_uploads,
        );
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
