//! PLAN-1103: G08 runtime camera 2d/3d receipt oracles on the A2R world.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use agp::host::surface_runtime::SurfaceContent;
use agp::render3d::{Camera3d, Projection};
use autographics_auto_driver::authoring::{host::Host, play::Action, storage::Storage};
use glam::{Mat4, Vec2, Vec3};

fn dir(tag: &str) -> PathBuf {
    PathBuf::from(format!("D:/autostack/plan-artifacts/plan-1103/dyn/{tag}"))
}

fn settle(h: &mut Host) {
    let end = Instant::now() + Duration::from_secs(31);
    while h.play.as_ref().map(|p| p.pending()).unwrap_or(false) {
        assert!(Instant::now() < end, "settle deadline");
        h.frame(None).expect("frame");
    }
}

fn start(tag: &str) -> Host {
    std::env::set_var("AUTO_UI_PLAY_A2R", "1");
    let base = dir(tag);
    let (doc, assets, code, _) =
        Storage::load_project(&base.join("scene.agscene"), &Default::default())
            .unwrap_or_else(|e| panic!("load {tag}: {e}"));
    let mut h = Host::with_project(doc, assets, code).expect("host");
    h.select_ac_play_modules(base.join("modules"))
        .expect("A2R modules");
    h.start_selected_play().expect("start");
    h.pause_play("");
    settle(&mut h);
    h
}

fn actor(h: &Host, id: u64) -> [f32; 3] {
    h.play
        .as_ref()
        .unwrap()
        .last
        .as_ref()
        .expect("frame")
        .objects
        .iter()
        .find(|o| o.id == id)
        .expect("actor")
        .translation
}

fn feed(h: &mut Host, held: i32) {
    for (action, bit) in [(0usize, 1), (1, 2), (2, 4), (3, 8), (4, 16)] {
        if held & bit != 0 {
            h.play.as_mut().unwrap().char_held_restore(action);
        } else if action < 4 {
            h.play.as_mut().unwrap().char_key(action, false, false);
        }
    }
}

fn tick(h: &mut Host, step: i32, held: i32) {
    h.play.as_mut().unwrap().resume().expect("resume");
    feed(h, held);
    h.play
        .as_mut()
        .unwrap()
        .dispatch(Action::default())
        .expect("dispatch");
    h.pause_play("");
    settle(h);
    let p = h.play.as_ref().unwrap();
    assert!(p.error.is_none(), "tick {step}: {:?}", p.error);
    assert_eq!(p.last.as_ref().expect("frame").tick, step, "tick identity");
}

fn doc_id(h: &Host) -> String {
    format!("{:?}", h.editor.document.document_id)
}

#[test]
fn p1103_g08_2d_camera_a2r() {
    let mut h = start("g08-2d-main");
    let cam = h
        .play
        .as_ref()
        .unwrap()
        .camera_frame()
        .expect("tick0 camera")
        .clone();
    assert_eq!(cam.rect, [0.0, -4.0, 30.0, 12.0], "declared rect");
    assert_eq!(cam.view, [12.0, 8.0], "declared view");
    let c0 = cam.follow_center_2d(Vec2::new(2.0, 1.0)).unwrap();
    assert!(
        (c0.x - 6.0).abs() < 1e-5 && (c0.y - 1.0).abs() < 1e-5,
        "tick0 clamp {c0:?}"
    );
    let (scale, content, bars) = cam.letterbox_2d().unwrap();
    assert!(
        (scale.x - 47.5).abs() < 1e-3
            && (content.x - 570.0).abs() < 1e-3
            && (content.y - 380.0).abs() < 1e-3
            && (bars.x - 115.0).abs() < 1e-3,
        "letterbox scale={scale:?} content={content:?} bars={bars:?}"
    );

    let mut within = true;
    let mut same_tick = true;
    for step in 1..=60 {
        tick(&mut h, step, 2); // right (action 1)
        let f = h.play.as_ref().unwrap().last.as_ref().unwrap().clone();
        let a = f.objects.iter().find(|o| o.id == 1).unwrap().translation;
        let cam = f.camera.clone().expect("camera rides the same tick");
        let center = cam.follow_center_2d(Vec2::new(a[0], a[1])).unwrap();
        if (center.x - a[0].clamp(6.0, 24.0)).abs() > 1e-5 {
            within = false;
        }
        if cam.tick != f.tick {
            same_tick = false;
        }
    }
    assert!(within, "follow center stays within clamp");
    assert!(same_tick, "camera and frame share the tick");
    let cmds = match h.rt.content(h.two) {
        Some(SurfaceContent::Game2d(g)) => g.commands.len(),
        _ => 0,
    };
    let (_, png, w, ht) =
        h.rt.capture(h.two, "plan1103-g08-2d")
            .unwrap_or_else(|| panic!("capture"));
    assert!(
        w > 0 && ht > 0 && png.len() > 3_000 && cmds > 3,
        "png {w}x{ht} bytes={} cmds={cmds}",
        png.len()
    );

    // Paused dispatch and a neutral step do not move; Stop restores the doc.
    let p0 = actor(&h, 1);
    h.play
        .as_mut()
        .unwrap()
        .dispatch(Action::default())
        .expect("paused dispatch");
    settle(&mut h);
    let p1 = actor(&h, 1);
    tick(&mut h, 62, 0);
    let p2 = actor(&h, 1);
    let before = doc_id(&h);
    h.stop_play();
    h.frame(None).expect("stop frame");
    assert!(
        p0 == p1 && p1 == p2,
        "paused/neutral no motion: {p0:?} {p1:?} {p2:?}"
    );
    assert_eq!(doc_id(&h), before, "stop restores the document");

    // Alt configuration projects genuinely differently.
    let mut ha = start("g08-2d-alt");
    let cam = ha
        .play
        .as_ref()
        .unwrap()
        .camera_frame()
        .expect("alt camera")
        .clone();
    assert_eq!(cam.rect, [4.0, -2.0, 26.0, 10.0]);
    assert_eq!(cam.view, [8.0, 6.0]);
    let (scale_a, content_a, bars_a) = cam.letterbox_2d().unwrap();
    let want_w = 380.0 * 8.0 / 6.0;
    let center_a = cam.follow_center_2d(Vec2::new(2.0, 1.0)).unwrap();
    assert!(
        (content_a.x - want_w).abs() < 1e-2
            && (scale_a.x - 380.0 / 6.0).abs() < 1e-3
            && (center_a.x - 8.0).abs() < 1e-5
            && (center_a.y - 1.0).abs() < 1e-5,
        "alt projection content={content_a:?} scale={scale_a:?} center={center_a:?}"
    );
    assert!(
        (bars_a.x - 115.0).abs() > 5.0 && (bars_a.x - (800.0 - content_a.x) / 2.0).abs() < 1e-2,
        "alt bars differ from main: {}",
        bars_a.x
    );
    ha.stop_play();
}

fn scene_vp(h: &Host) -> Mat4 {
    match h.rt.content(h.three) {
        Some(SurfaceContent::Scene3d(c)) => c.view_proj,
        _ => panic!("3D scene content"),
    }
}

fn expected_vp(yaw: f32, pitch: f32, dist: f32, pos: Vec3, ortho: Option<f32>) -> Mat4 {
    let (sy, cy) = yaw.to_radians().sin_cos();
    let (sp, cp) = pitch.to_radians().sin_cos();
    let projection = match ortho {
        Some(size) => Projection::Orthographic {
            size,
            aspect: 2.0,
            near: 0.05,
            far: 256.0,
        },
        None => Projection::Perspective {
            fov_y_deg: 60.0,
            aspect: 2.0,
            near: 0.05,
            far: 256.0,
        },
    };
    Camera3d {
        eye: pos + Vec3::new(sy * cp, sp, cy * cp) * dist,
        target: pos,
        up: Vec3::Y,
        projection,
    }
    .view_proj()
}

fn actor3(h: &Host) -> Vec3 {
    let f = h.play.as_ref().unwrap().last.as_ref().unwrap();
    Vec3::from(
        f.objects
            .iter()
            .find(|o| o.name == "Main/hero/body")
            .expect("actor row")
            .translation,
    )
}

#[test]
fn p1103_g08_3d_orbit_a2r() {
    let mut h = start("g08-3d-main");
    let cam = h
        .play
        .as_ref()
        .unwrap()
        .camera_frame()
        .expect("tick0 camera3d")
        .clone();
    assert_eq!(cam.yaw, 0.0);
    assert!((cam.pitch - 45.0).abs() < 1e-4);
    assert!((cam.distance - 8.0).abs() < 1e-4);
    assert_eq!(cam.projection, 0);
    let pos0 = actor3(&h);
    assert_eq!(
        scene_vp(&h),
        expected_vp(0.0, 45.0, 8.0, pos0, None),
        "tick0 VP identity"
    );

    let mut prev = pos0;
    let mut walk_ok = true;
    for step in 1..=10 {
        tick(&mut h, step, 4); // forward (action 2)
        let pos = actor3(&h);
        walk_ok &= (pos.z - prev.z).abs() > 1e-4;
        walk_ok &= scene_vp(&h) == expected_vp(0.0, 45.0, 8.0, pos, None);
        prev = pos;
    }
    assert!(walk_ok, "forward motion + co-published VP identity");

    let (_, png_a, _, _) =
        h.rt.capture(h.three, "plan1103-g08-3d-yaw0")
            .unwrap_or_else(|| panic!("capture"));
    h.play.as_mut().unwrap().resume().expect("resume");
    h.play.as_mut().unwrap().cam_drag(90.0, 0.0);
    h.play
        .as_mut()
        .unwrap()
        .dispatch(Action::default())
        .expect("dispatch");
    h.pause_play("");
    settle(&mut h);
    let pos90 = actor3(&h);
    assert_eq!(
        scene_vp(&h),
        expected_vp(90.0, 45.0, 8.0, pos90, None),
        "yaw90 VP"
    );
    tick(&mut h, 12, 4);
    let after = actor3(&h);
    assert!(
        after[0] - pos90[0] > 0.05 && (after[2] - pos90[2]).abs() < 1e-3,
        "forward rotates to +x: dx={} dz={}",
        after[0] - pos90[0],
        after[2] - pos90[2]
    );
    let (_, png_b, _, _) =
        h.rt.capture(h.three, "plan1103-g08-3d-yaw90")
            .unwrap_or_else(|| panic!("capture"));
    assert_ne!(png_a, png_b, "orbit changes pixels");
}

#[test]
fn p1103_g08_3d_zoom_lifecycle_a2r() {
    let mut h = start("g08-3d-main");
    let pos0 = actor3(&h);
    // Paused zoom is dropped.
    h.play.as_mut().unwrap().cam_zoom(-8.0);
    tick(&mut h, 1, 0);
    let dist = h.play.as_ref().unwrap().camera_frame().unwrap().distance;
    assert!((dist - 8.0).abs() < 1e-4, "paused zoom dropped: {dist}");
    // Running zoom clamps at the ceiling.
    h.play.as_mut().unwrap().resume().expect("resume");
    h.play.as_mut().unwrap().cam_zoom(-8.0);
    h.play
        .as_mut()
        .unwrap()
        .dispatch(Action::default())
        .expect("dispatch");
    h.pause_play("");
    settle(&mut h);
    let dist = h.play.as_ref().unwrap().camera_frame().unwrap().distance;
    let want = (8.0 * 1.1f32.powf(8.0)).clamp(4.0, 12.0);
    assert!((dist - want).abs() < 1e-4, "zoom clamp {dist} want {want}");
    // Stop restores, fresh run starts at the original position.
    let before = doc_id(&h);
    h.stop_play();
    h.frame(None).expect("stop frame");
    assert_eq!(doc_id(&h), before, "stop restores document");

    let h = start("g08-3d-main");
    let fresh = actor3(&h);
    assert!(
        (fresh[0] - pos0.x).abs() < 1e-4 && (fresh[2] - pos0.z).abs() < 1e-4,
        "fresh run at {fresh:?} vs {pos0:?}"
    );
}

#[test]
fn p1103_g08_3d_alt_a2r() {
    let h = start("g08-3d-main-alt");
    let cam = h
        .play
        .as_ref()
        .unwrap()
        .camera_frame()
        .expect("alt camera3d")
        .clone();
    assert!((cam.distance - 6.0).abs() < 1e-4);
    assert!((cam.pitch - 30.0).abs() < 1e-4);
    assert!(cam.ortho_size > 0.0, "ortho size {}", cam.ortho_size);
    let pos = actor3(&h);
    assert_eq!(
        scene_vp(&h),
        expected_vp(0.0, 30.0, 6.0, pos, Some(16.0)),
        "alt ortho VP"
    );
}

#[test]
fn p1103_g08_3d_world_axis_negative_a2r() {
    use autographics_auto_driver::authoring::behavior::{Api, SourceSnapshot};
    use autographics_auto_driver::authoring::play::Play;
    use sha2::{Digest, Sha256};
    use std::path::Path;

    let base = dir("g08-3d-main");
    let scene_text = std::fs::read_to_string(base.join("scene.agscene")).unwrap();
    let pristine = std::fs::read_to_string(base.join("world.at")).unwrap();
    let mut mutated = pristine.clone();
    for (pat, rep) in [
        ("let fx = ag_cam3_forward_x()", "let fx = 0.0"),
        ("let fz = ag_cam3_forward_z()", "let fz =  -1.0"),
        ("let rx = ag_cam3_right_x()", "let rx = 1.0"),
        ("let rz = ag_cam3_right_z()", "let rz = 0.0"),
    ] {
        mutated = mutated.replace(pat, rep);
    }
    assert_ne!(mutated, pristine, "world-axis mutation is effective");
    let sha = format!("{:x}", Sha256::digest(mutated.as_bytes()));
    let old_sha = scene_text
        .split("\"sha256\": \"")
        .nth(1)
        .and_then(|r| r.split('"').next())
        .unwrap()
        .to_string();
    let old_len = pristine.len();
    let scene = scene_text.replace(&old_sha, &sha).replace(
        &format!("\"byte_length\": {old_len}"),
        &format!("\"byte_length\": {}", mutated.len()),
    );
    let tmp = PathBuf::from("D:/autostack/plan-artifacts/plan-1103/g08-neg-world-axis");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(tmp.join("scripts")).unwrap();
    std::fs::write(tmp.join("scene.agscene"), &scene).unwrap();
    std::fs::write(tmp.join("scripts").join(format!("{sha}.at")), &mutated).unwrap();

    let snap = SourceSnapshot::from_bytes_for(
        Path::new("g08-world-axis.at"),
        mutated.clone().into_bytes(),
        Api::Camera3V1,
    )
    .expect("admission");
    Play::prebuild_a2r(&snap, &tmp.join("modules")).expect("A2R build");

    std::env::set_var("AUTO_UI_PLAY_A2R", "1");
    let (doc, assets, code, _) =
        Storage::load_project(&tmp.join("scene.agscene"), &Default::default()).expect("load");
    let mut h = Host::with_project(doc, assets, code).expect("host");
    h.select_ac_play_modules(tmp.join("modules"))
        .expect("modules");
    h.start_selected_play().expect("start");
    h.pause_play("");
    settle(&mut h);
    h.play.as_mut().unwrap().resume().expect("resume");
    h.play.as_mut().unwrap().cam_drag(90.0, 0.0);
    h.play
        .as_mut()
        .unwrap()
        .dispatch(Action::default())
        .expect("dispatch");
    h.pause_play("");
    settle(&mut h);
    let before = actor3(&h);
    tick(&mut h, 2, 4);
    let after = actor3(&h);
    assert!(
        after[2] - before[2] > 0.05 && (after[0] - before[0]).abs() < 1e-3,
        "world-axis source keeps +z across orbit: dz={} dx={}",
        after[2] - before[2],
        after[0] - before[0]
    );
    h.stop_play();
}

#[test]
fn p1103_g08_3d_lifecycle_a2r() {
    let mut h = start("g08-3d-main");
    let spawn = actor3(&h);
    h.stop_play();
    h.frame(None).expect("stop frame");
    for cycle in 0..20 {
        h.start_selected_play().expect("fresh");
        h.pause_play("");
        settle(&mut h);
        assert_eq!(actor3(&h), spawn, "cycle {cycle} fresh spawn");
        h.stop_play();
        h.frame(None).expect("stop frame");
    }
}
