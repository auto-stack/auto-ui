//! Command line selection, final report and process exit.
use super::*;

pub(super) fn run() {
    let args: Vec<_> = std::env::args().collect();
    let value = |n: &str| {
        args.iter()
            .position(|v| v == n)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let ac_options: Vec<_> = ["--ac-modules", "--ac-load", "--a2r-modules", "--a2r-load"]
        .into_iter()
        .filter(|option| args.iter().any(|arg| arg == option))
        .collect();
    let ac_project_arguments = ["--open", "--inspect"]
        .into_iter()
        .filter(|option| args.iter().any(|arg| arg == option))
        .collect::<Vec<_>>();
    if !ac_options.is_empty()
        && (ac_options.len() != 1
            || value(ac_options[0]).is_none_or(|path| path.starts_with("--"))
            || ac_project_arguments.len() != 1
            || value(ac_project_arguments[0]).is_none_or(|path| path.starts_with("--"))
            || args.iter().any(|arg| arg == "--behavior"))
    {
        eprintln!("AC/A2R static project requires --open or --inspect and exactly one of --ac-modules/--ac-load/--a2r-modules/--a2r-load <directory>");
        std::process::exit(2);
    }
    let ac_entry = value("--ac-entry");
    if args.iter().any(|arg| arg == "--ac-entry")
        && (ac_options.is_empty()
            || ac_entry
                .as_deref()
                .is_none_or(|entry| entry.starts_with("--")))
    {
        eprintln!("--ac-entry requires a module name and AC static project mode");
        std::process::exit(2);
    }
    #[cfg(not(windows))]
    if !ac_options.is_empty() {
        eprintln!("AC static projects require Windows x64");
        std::process::exit(2);
    }
    #[cfg(windows)]
    let ac_modules = ac_options.first().and_then(|option| {
        use autographics_auto_driver::authoring::ac_static_project::ModuleInput;
        let constructor: fn(PathBuf) -> ModuleInput = match *option {
            "--ac-modules" => ModuleInput::Build,
            "--ac-load" => ModuleInput::Prebuilt,
            "--a2r-modules" => ModuleInput::A2rBuild,
            _ => ModuleInput::A2rPrebuilt,
        };
        value(option).map(PathBuf::from).map(constructor)
    });
    // A supplied option without its value must not become the default API.
    // The accepted value list is derived from Api::cli_name(), so a new profile
    // cannot be added without also becoming selectable here.
    let usage = autographics_auto_driver::authoring::behavior::Api::cli_usage();
    if args.iter().any(|v| v == "--behavior-api")
        && value("--behavior-api").is_none_or(|v| v.starts_with("--"))
    {
        eprintln!("--behavior-api requires {usage}");
        std::process::exit(2)
    }
    let behavior_api = match value("--behavior-api") {
        None => None,
        Some(v) => {
            if value("--behavior").is_none() {
                eprintln!("--behavior-api requires temporary --behavior");
                std::process::exit(2)
            }
            Some(
                autographics_auto_driver::authoring::behavior::Api::parse_cli(&v).unwrap_or_else(
                    || {
                        eprintln!("--behavior-api expects {usage}");
                        std::process::exit(2)
                    },
                ),
            )
        }
    };
    let a2r_play = args
        .iter()
        .any(|arg| arg == "--a2r-play-build" || arg == "--a2r-play-load");
    if a2r_play {
        std::env::set_var("AUTO_UI_PLAY_A2R", "1");
    }
    let ac_play_options: Vec<_> = [
        "--ac-play-build",
        "--ac-play-load",
        "--a2r-play-build",
        "--a2r-play-load",
    ]
        .into_iter()
        .filter(|option| args.iter().any(|arg| arg == option))
        .collect();
    let valid_path = |flag| value(flag).is_some_and(|path| !path.starts_with("--"));
    let ac_play_start = args.iter().any(|arg| arg == "--ac-play-start");
    if ac_play_start
        && !ac_play_options
            .iter()
            .any(|option| option.ends_with("play-load"))
    {
        eprintln!("--ac-play-start requires --ac-play-load <dir>");
        std::process::exit(2);
    }
    if !ac_play_options.is_empty()
        && (ac_play_options.len() != 1
            || !valid_path(ac_play_options[0])
            || !valid_path("--open")
            || !ac_options.is_empty()
            || args.iter().any(|arg| arg == "--inspect")
            || (ac_play_options[0].ends_with("play-build") && !valid_path("--collections-lib")))
    {
        eprintln!("AC playback requires --open and either --ac-play-build <dir> --collections-lib <path> or --ac-play-load <dir>");
        std::process::exit(2);
    }
    #[cfg(not(windows))]
    if !ac_play_options.is_empty() {
        eprintln!("AC playback requires Windows x64");
        std::process::exit(2);
    }
    #[cfg(windows)]
    let play_build = value("--ac-play-build").or_else(|| value("--a2r-play-build"));
    let play_load = value("--ac-play-load").or_else(|| value("--a2r-play-load"));
    if let Some(out) = play_build {
        let result = (|| {
            use autographics_auto_driver::authoring::storage::Storage;
            let project = PathBuf::from(value("--open").unwrap());
            let (doc, assets, code, _) = Storage::load_project_for_ac(&project, &Default::default())?;
            let mut host = Host::with_project(doc, assets, code)?;
            host.storage.path = Some(project);
            if let Some(behavior) = value("--behavior") {
                if let Some(api) = behavior_api {
                    host.select_behavior_api(api)?;
                }
                host.select_behavior(Some(behavior))?;
            }
            host.prebuild_selected_ac_play(
                std::path::Path::new(&out),
                std::path::Path::new(&value("--collections-lib").unwrap()),
            )
        })();
        if let Err(error) = result {
            eprintln!("{error}");
            std::process::exit(1)
        }
        return;
    }
    if args.iter().any(|v| {
        v == "--spatial-check"
            || v == "--segment-check"
            || v == "--sweep-check"
            || v == "--motion-check"
    }) && (value("--open").is_none()
        || !matches!(value("--spatial-space").as_deref(), Some("2") | Some("3")))
    {
        eprintln!("--spatial-check requires --open and --spatial-space 2 or 3");
        std::process::exit(2)
    }
    if let Some(path) = value("--inspect") {
        let result = (|| {
            let path = std::path::Path::new(&path);
            let load = || {
                let (doc, assets, code, _) =
                    autographics_auto_driver::authoring::storage::Storage::load_project(
                        path,
                        &Default::default(),
                    )?;
                Host::with_project(doc, assets, code)
            };
            #[cfg(windows)]
            let (mut h, identity) = if let Some(modules) = &ac_modules {
                let (host, identity) = StaticProject::load(
                    path,
                    modules,
                    ac_entry.as_deref().unwrap_or("main"),
                )?
                .into_host()?;
                (host, Some(identity))
            } else {
                (load()?, None)
            };
            #[cfg(not(windows))]
            let mut h = load()?;
            h.frame(None)?;
            let two = h.rt.capture(h.two, "reopen-2d").ok_or("2d capture")?.0;
            let three = h.rt.capture(h.three, "reopen-3d").ok_or("3d capture")?.0;
            let report = serde_json::json!({"closure_verified":true,"document":h.editor.document,"hash":h.editor.document.hash()?,"two":two,"three":three,"history":h.editor.history(),"selection":h.editor.selection,"dirty":h.editor.dirty(),"world":h.editor.preview.objects,"interaction":h.interaction_snapshot()});
            #[cfg(windows)]
            let report = {
                let mut report = report;
                if let Some(identity) = identity {
                    report[identity.report_key()] = serde_json::json!(identity);
                }
                report
            };
            println!("{report}");
            Ok::<_, String>(())
        })();
        if let Err(e) = result {
            eprintln!("{e}");
            std::process::exit(1)
        }
        return;
    }
    if args.iter().any(|v| v == "--behavior-check")
        && ((value("--behavior").is_none() && value("--open").is_none())
            || !matches!(
                value("--behavior-reference").as_deref().unwrap_or("move"),
                "move" | "move-fast" | "patrol"
            ))
    {
        let error = "behavior-check requires --behavior and a known independent behavior-reference";
        if let Some(path) = value("--report") {
            let _ = std::fs::write(
                path,
                serde_json::to_vec_pretty(&serde_json::json!({"passed":false,"error":error}))
                    .unwrap(),
            );
        }
        eprintln!("{error}");
        std::process::exit(2);
    }
    let mut app = App {
        viewport3d_probe: args
            .iter()
            .any(|v| v == "--viewport3d-check")
            .then(Default::default),
        viewport2d_probe: args
            .iter()
            .any(|v| v == "--viewport2d-check")
            .then(Default::default),
        character_probe: args
            .iter()
            .any(|v| v == "--character-check")
            .then(native_character2d::CharacterProbe::new),
        character3d_probe: args
            .iter()
            .any(|v| v == "--character3d-check")
            .then(native_character3d::Character3dProbe::new),
        runtime_camera_probe: args
            .iter()
            .any(|v| v == "--runtime-camera-check")
            .then(native_runtime_camera::RuntimeCameraProbe::new),
        play_probe: args
            .iter()
            .any(|v| v == "--play-check" || v == "--behavior-check")
            .then(|| {
                let mut probe = native_play::Probe::new(
                    value("--play-asset")
                        .unwrap_or_else(|| "research/asset-probe/two-parts.glb".into()),
                    args.iter().any(|v| v == "--wrong-play-focus"),
                    value("--play-gpu-fault"),
                    args.iter().any(|v| v == "--drop-play-tick"),
                );
                probe.step_delay_frames = value("--play-step-delay-frames")
                    .map(|v| v.parse::<u64>().expect("invalid native step delay"))
                    .unwrap_or(0);
                probe.drop_step = args.iter().any(|v| v == "--drop-play-step");
                probe.double_step = args.iter().any(|v| v == "--double-play-step");
                if args.iter().any(|v| v == "--behavior-check") {
                    probe.project_bind = args.iter().any(|v| v == "--project-bind-check");
                    probe.behavior_reference =
                        Some(value("--behavior-reference").unwrap_or_else(|| "move".into()));
                }
                probe
            }),
        asset_probe: args.iter().any(|v| v == "--asset-check").then(|| {
            let mut probe = native_assets::Probe::new(
                value("--asset-file").unwrap_or_default(),
                args.iter().any(|v| v == "--drop-release"),
                value("--asset-gpu-fault"),
            );
            probe.preparation_delay_frames = value("--probe-prepare-delay-frames")
                .map(|v| v.parse().expect("invalid probe preparation delay"))
                .unwrap_or(0);
            probe
        }),
        asset_save: value("--asset-save").map(PathBuf::from),
        wrong_asset: args.iter().any(|v| v == "--wrong-asset"),
        probe: args.iter().any(|v| v == "--window-probe"),
        interaction_probe: args
            .iter()
            .any(|v| v == "--interaction-probe" || v == "--interaction-check"),
        interaction_fault: value("--interaction-fault"),
        hierarchy_probe: args.iter().any(|v| v == "--hierarchy-check").then(|| {
            let mut probe = native_hierarchy::Probe::new(
                args.iter().any(|v| v == "--wrong-parent"),
                args.iter().any(|v| v == "--drop-release"),
            );
            probe.preparation_delay_frames = value("--probe-prepare-delay-frames")
                .map(|v| v.parse().expect("invalid probe preparation delay"))
                .unwrap_or(0);
            probe
        }),
        native_probe: args.iter().any(|v| v == "--interaction-check").then(|| {
            native_interaction::Probe::new(
                args.iter().any(|v| v == "--sabotage-target"),
                args.iter().any(|v| v == "--drop-release"),
            )
        }),
        limit: value("--frames").map(|v| v.parse().expect("frames")),
        open: value("--open").map(PathBuf::from),
        #[cfg(windows)]
        ac_modules,
        #[cfg(windows)]
        ac_entry,
        #[cfg(windows)]
        ac_play_modules: play_load.map(PathBuf::from),
        #[cfg(windows)]
        ac_play_start,
        behavior: value("--behavior"),
        behavior_api,
        spatial_probe: args
            .iter()
            .any(|v| {
                v == "--spatial-check"
                    || v == "--segment-check"
                    || v == "--sweep-check"
                    || v == "--motion-check"
            })
            .then(|| {
                let mut probe = native_spatial::Probe::new(
                    value("--spatial-space").unwrap().parse().unwrap(),
                    args.iter().any(|v| v == "--spatial-narrow"),
                    value("--play-gpu-fault"),
                );
                probe.update = args.iter().any(|v| {
                    v == "--spatial-update"
                        || v == "--segment-update"
                        || v == "--sweep-update"
                        || v == "--motion-update"
                });
                probe.sweep = args.iter().any(|v| v == "--sweep-check");
                probe.motion = args.iter().any(|v| v == "--motion-check");
                probe.segment = args.iter().any(|v| v == "--segment-check");
                probe
            }),
        report: value("--report").map(PathBuf::from),
        evidence_record: value("--evidence-record").map(PathBuf::from),
        evidence_attach: value("--evidence-attach").map(PathBuf::from),
        ..Default::default()
    };
    if let Err(error) = EventLoop::new().unwrap().run_app(&mut app) {
        app.error = Some(format!("native event loop failed: {error}"));
    }
    // Every event-loop return (limit, close, initialization failure, or oracle) shares this gate.
    app.finalize_checks();
    #[cfg(windows)]
    if app.ac_play_start {
        if let Some(play) = app
            .host
            .as_ref()
            .and_then(|host| host.play.as_ref())
            .filter(|play| play.state == autographics_auto_driver::authoring::play::State::Faulted)
        {
            app.error = Some(play.error.clone().unwrap_or_else(|| "AC playback faulted".into()));
        }
    }
    if let Some(path) = &app.report {
        if let Some(h) = app.host.as_mut() {
            let mut times: Vec<_> = h.frame_us.iter().skip(1).copied().collect();
            times.sort();
            let quantile = |p: usize| {
                times
                    .get(times.len().saturating_sub(1) * p / 100)
                    .copied()
                    .unwrap_or(0)
            };
            let two = h.rt.capture(h.two, "native-2d").map(|v| v.0);
            let three = h.rt.capture(h.three, "native-3d").map(|v| v.0);
            if let Some((_, png, _, _)) = h.rt.capture(h.top, "native-top") {
                std::fs::write(path.with_extension("png"), png).expect("capture");
            }
            let mut data = serde_json::Map::new();
            data.insert(
                "schema".into(),
                serde_json::json!("autographics-authoring-report/1"),
            );
            data.insert(
                "spatial_check".into(),
                serde_json::json!(app.spatial_probe.is_some()),
            );
            data.insert(
                "spatial_phase".into(),
                serde_json::json!(app.spatial_probe.as_ref().map(|p| p.phase)),
            );
            data.insert(
                "spatial_records".into(),
                serde_json::json!(app.spatial_probe.as_ref().map(|p| &p.records)),
            );
            data.insert("play_runtime".into(), serde_json::json!(h.play.as_ref().map(|p|serde_json::json!({"state":format!("{:?}",p.state),"error":p.error,"trace":p.reports,"frame":p.last.as_ref().map(|f|&f.document)}))));
            data.insert(
                "behavior_backend".into(),
                serde_json::json!(h.play.as_ref().map(|play| {
                    if play.ac_modules().is_some() {
                        if std::env::var_os("AUTO_UI_PLAY_A2R").is_some() { "a2r" } else { "ac" }
                    } else {
                        "sdk"
                    }
                })),
            );
            data.insert(
                "character_check".into(),
                serde_json::json!(app.character_probe.is_some()),
            );
            data.insert(
                "character_phase".into(),
                serde_json::json!(app.character_probe.as_ref().map(|p| p.phase)),
            );
            data.insert(
                "character_records".into(),
                serde_json::json!(app.character_probe.as_ref().map(|p| &p.records)),
            );
            data.insert(
                "character3d_check".into(),
                serde_json::json!(app.character3d_probe.is_some()),
            );
            data.insert(
                "character3d_phase".into(),
                serde_json::json!(app.character3d_probe.as_ref().map(|p| p.phase)),
            );
            data.insert(
                "character3d_records".into(),
                serde_json::json!(app.character3d_probe.as_ref().map(|p| &p.records)),
            );
            data.insert(
                "runtime_camera_check".into(),
                serde_json::json!(app.runtime_camera_probe.is_some()),
            );
            data.insert(
                "runtime_camera_phase".into(),
                serde_json::json!(app.runtime_camera_probe.as_ref().map(|p| p.phase)),
            );
            data.insert(
                "runtime_camera_records".into(),
                serde_json::json!(app.runtime_camera_probe.as_ref().map(|p| &p.records)),
            );
            data.insert(
                "play_check".into(),
                serde_json::json!(app.play_probe.is_some()),
            );
            data.insert(
                "play_phase".into(),
                serde_json::json!(app.play_probe.as_ref().map(|p| p.phase)),
            );
            data.insert(
                "play_records".into(),
                serde_json::json!(app.play_probe.as_ref().map(|p| &p.records)),
            );
            data.insert("frames".into(), serde_json::json!(app.frames));
            data.insert(
                "interaction_check".into(),
                serde_json::json!(app.native_probe.is_some()),
            );
            data.insert(
                "interaction_phase".into(),
                serde_json::json!(app.native_probe.as_ref().map(|p| p.phase())),
            );
            data.insert(
                "interaction_records".into(),
                serde_json::json!(app.native_probe.as_ref().map(|p| &p.records)),
            );
            data.insert("inputs".into(), serde_json::json!(app.native_inputs));
            data.insert("probe".into(), serde_json::json!(app.probe));
            data.insert("phase".into(), serde_json::json!(app.phase));
            data.insert("passed".into(), serde_json::json!(app.passed));
            data.insert("error".into(), serde_json::json!(app.error));
            data.insert("document".into(), serde_json::json!(h.editor.document));
            #[cfg(windows)]
            if let Some(identity) = &app.ac_identity {
                data.insert(identity.report_key().into(), serde_json::json!(identity));
            }
            data.insert("two".into(), serde_json::json!(two));
            data.insert("three".into(), serde_json::json!(three));
            data.insert(
                "cold_frame_us".into(),
                serde_json::json!(h.frame_us.first()),
            );
            data.insert("warm_p50_us".into(), serde_json::json!(quantile(50)));
            data.insert("warm_p95_us".into(), serde_json::json!(quantile(95)));
            data.insert("p50_us".into(), serde_json::json!(quantile(50)));
            data.insert("p95_us".into(), serde_json::json!(quantile(95)));
            data.insert(
                "compile_us".into(),
                serde_json::json!(h.editor.preview.compile_us),
            );
            data.insert("accepted".into(), serde_json::json!(h.accepted));
            data.insert("resources".into(), serde_json::json!(h.resource_snapshot()));
            data.insert(
                "window_scale".into(),
                serde_json::json!(app.window.as_ref().map(|w| w.scale_factor())),
            );
            data.insert(
                "window_px".into(),
                serde_json::json!(app.window.as_ref().map(|w| {
                    let s = w.inner_size();
                    [s.width, s.height]
                })),
            );
            data.insert("working_set_bytes".into(), serde_json::json!(working_set()));
            data.insert(
                "target_bytes".into(),
                serde_json::json!(h.rt.owned_target_bytes()),
            );
            data.insert(
                "uploads".into(),
                serde_json::json!(format!("{:?}", h.rt.upload_stats())),
            );
            data.insert(
                "asset_check".into(),
                serde_json::json!(app.asset_probe.is_some()),
            );
            data.insert(
                "asset_phase".into(),
                serde_json::json!(app.asset_probe.as_ref().map(|p| p.phase)),
            );
            data.insert(
                "asset_records".into(),
                serde_json::json!(app.asset_probe.as_ref().map(|p| &p.records)),
            );
            data.insert(
                "hierarchy_check".into(),
                serde_json::json!(app.hierarchy_probe.is_some()),
            );
            data.insert(
                "hierarchy_phase".into(),
                serde_json::json!(app.hierarchy_probe.as_ref().map(|p| p.phase)),
            );
            data.insert(
                "hierarchy_records".into(),
                serde_json::json!(app.hierarchy_probe.as_ref().map(|p| &p.records)),
            );
            let mut data = data;
            data.insert(
                "viewport3d_check".into(),
                serde_json::json!(app.viewport3d_probe.is_some()),
            );
            data.insert(
                "viewport3d_phase".into(),
                serde_json::json!(app.viewport3d_probe.as_ref().map(|p| p.phase)),
            );
            data.insert(
                "viewport3d_records".into(),
                serde_json::json!(app.viewport3d_probe.as_ref().map(|p| &p.records)),
            );
            data.insert(
                "viewport2d_check".into(),
                serde_json::json!(app.viewport2d_probe.is_some()),
            );
            data.insert(
                "viewport2d_phase".into(),
                serde_json::json!(app.viewport2d_probe.as_ref().map(|p| p.phase)),
            );
            data.insert(
                "viewport2d_records".into(),
                serde_json::json!(app.viewport2d_probe.as_ref().map(|p| &p.records)),
            );
            let runner = std::env::current_exe().expect("runner path");
            data.insert(
                "runner_sha256".into(),
                serde_json::json!(agp::renderer::capture::sha256_hex(
                    &std::fs::read(&runner).expect("runner bytes")
                )),
            );
            data.insert("runner_path".into(), serde_json::json!(runner));
            std::fs::write(path, serde_json::to_vec_pretty(&data).unwrap()).expect("report");
        } else {
            let mut data = serde_json::Map::new();
            data.insert(
                "schema".into(),
                serde_json::json!("autographics-authoring-report/1"),
            );
            data.insert(
                "spatial_check".into(),
                serde_json::json!(app.spatial_probe.is_some()),
            );
            data.insert(
                "spatial_phase".into(),
                serde_json::json!(app.spatial_probe.as_ref().map(|p| p.phase)),
            );
            data.insert(
                "spatial_records".into(),
                serde_json::json!(app.spatial_probe.as_ref().map(|p| &p.records)),
            );
            data.insert(
                "character_check".into(),
                serde_json::json!(app.character_probe.is_some()),
            );
            data.insert(
                "character_phase".into(),
                serde_json::json!(app.character_probe.as_ref().map(|p| p.phase)),
            );
            data.insert(
                "character_records".into(),
                serde_json::json!(app.character_probe.as_ref().map(|p| &p.records)),
            );
            data.insert(
                "character3d_check".into(),
                serde_json::json!(app.character3d_probe.is_some()),
            );
            data.insert(
                "character3d_phase".into(),
                serde_json::json!(app.character3d_probe.as_ref().map(|p| p.phase)),
            );
            data.insert(
                "character3d_records".into(),
                serde_json::json!(app.character3d_probe.as_ref().map(|p| &p.records)),
            );
            data.insert(
                "runtime_camera_check".into(),
                serde_json::json!(app.runtime_camera_probe.is_some()),
            );
            data.insert(
                "runtime_camera_phase".into(),
                serde_json::json!(app.runtime_camera_probe.as_ref().map(|p| p.phase)),
            );
            data.insert(
                "runtime_camera_records".into(),
                serde_json::json!(app.runtime_camera_probe.as_ref().map(|p| &p.records)),
            );
            data.insert(
                "play_check".into(),
                serde_json::json!(app.play_probe.is_some()),
            );
            data.insert(
                "play_phase".into(),
                serde_json::json!(app.play_probe.as_ref().map(|p| p.phase)),
            );
            data.insert(
                "play_records".into(),
                serde_json::json!(app.play_probe.as_ref().map(|p| &p.records)),
            );
            data.insert("frames".into(), serde_json::json!(app.frames));
            data.insert("probe".into(), serde_json::json!(app.probe));
            data.insert(
                "interaction_check".into(),
                serde_json::json!(app.native_probe.is_some()),
            );
            data.insert("passed".into(), serde_json::json!(app.passed));
            data.insert("error".into(), serde_json::json!(app.error));
            data.insert(
                "interaction_records".into(),
                serde_json::json!(app.native_probe.as_ref().map(|p| &p.records)),
            );
            data.insert(
                "asset_check".into(),
                serde_json::json!(app.asset_probe.is_some()),
            );
            data.insert(
                "asset_phase".into(),
                serde_json::json!(app.asset_probe.as_ref().map(|p| p.phase)),
            );
            data.insert(
                "asset_records".into(),
                serde_json::json!(app.asset_probe.as_ref().map(|p| &p.records)),
            );
            data.insert(
                "hierarchy_check".into(),
                serde_json::json!(app.hierarchy_probe.is_some()),
            );
            data.insert(
                "hierarchy_phase".into(),
                serde_json::json!(app.hierarchy_probe.as_ref().map(|p| p.phase)),
            );
            let mut data = data;
            let runner = std::env::current_exe().expect("runner path");
            data.insert(
                "runner_sha256".into(),
                serde_json::json!(agp::renderer::capture::sha256_hex(
                    &std::fs::read(&runner).expect("runner bytes")
                )),
            );
            data.insert("runner_path".into(), serde_json::json!(runner));
            std::fs::write(path, serde_json::to_vec_pretty(&data).unwrap()).expect("report");
        }
    }
    // PLAN-071 T-04: read-only evidence record (schema
    // autographics.m1-native-evidence/1). Binds the ACTUAL project/current
    // state identity and optionally attaches an original OS-phase report by
    // content identity. It runs no oracle and never upgrades to a native pass
    // (mode 'state-record' is a binding tier for AG027 consumption).
    if let Some(out) = app.evidence_record.clone() {
        match app.host.as_mut() {
            Some(h) => {
                let mut record = autographics_auto_driver::m1_evidence::EvidenceRecord::new(
                    "authoring-editor",
                    "state-record",
                );
                let mut bindings = serde_json::json!({
                    "open_path": app
                        .open
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default(),
                    "history": serde_json::json!(h.editor.history()),
                    "dirty": serde_json::json!(h.editor.dirty()),
                    "selection": serde_json::json!(h.editor.selection),
                });
                if let Ok(doc) = h.editor.document.hash() {
                    bindings["document_sha256"] = serde_json::json!(doc);
                }
                record.bind_project("editor-project", bindings);
                let runner = std::env::current_exe().ok().map(|p| {
                    let bytes = std::fs::read(&p).unwrap_or_default();
                    serde_json::json!({
                        "runner_path": p,
                        "runner_sha256": agp::renderer::capture::sha256_hex(&bytes),
                    })
                });
                record.bind_candidate(serde_json::json!({ "runner": runner }));
                if let Some(w) = app.window.as_ref() {
                    let size = w.inner_size();
                    let scale = w.scale_factor();
                    record.observe_window(
                        scale,
                        [
                            size.width.max(1) as f64 / scale,
                            size.height.max(1) as f64 / scale,
                        ],
                        [size.width, size.height],
                    );
                }
                let two = h.rt.capture(h.two, "evidence-2d").map(|v| v.0);
                let three = h.rt.capture(h.three, "evidence-3d").map(|v| v.0);
                let top = h.rt.capture(h.top, "evidence-top").map(|v| v.0);
                record.checkpoint(
                    "editor-state",
                    serde_json::json!({
                        "history": h.editor.history(),
                        "dirty": h.editor.dirty(),
                        "selection": h.editor.selection,
                        "frames": app.frames,
                        "captures": { "two": two, "three": three, "top": top },
                    }),
                );
                if let Some(attach) = &app.evidence_attach {
                    let bytes = std::fs::read(attach).unwrap_or_default();
                    let parsed: Option<serde_json::Value> =
                        serde_json::from_slice(&bytes).ok();
                    record.checkpoint(
                        "attached-os-phase-record",
                        serde_json::json!({
                            "path": attach.display().to_string(),
                            "sha256": agp::renderer::capture::sha256_hex(&bytes),
                            "bytes": bytes.len(),
                            "schema": parsed.as_ref().and_then(|v| v.get("schema")).cloned(),
                            "passed": parsed.as_ref().and_then(|v| v.get("passed")).cloned(),
                        }),
                    );
                }
                record.set_tier_channel("record");
                if let Err(e) = record.write_json(&out) {
                    app.error = Some(format!("evidence record write failed: {e}"));
                }
            }
            None => {
                let mut record = autographics_auto_driver::m1_evidence::EvidenceRecord::new(
                    "authoring-editor",
                    "state-record",
                );
                record.fail("no host (project never opened)");
                let _ = record.write_json(&out);
            }
        }
    }
    if let Some(error) = app.error {
        eprintln!("{error}");
        std::process::exit(1)
    }
}
