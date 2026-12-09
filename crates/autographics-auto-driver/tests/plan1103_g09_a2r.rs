//! PLAN-1103: G09 sprites/frame animation receipt oracles on the A2R world.
//!
//! Replays the atlas and character products (main/alt) on the real Play host
//! with GPU pixel probes and independent PNG expectations.

use std::io::Cursor;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use autographics_auto_driver::authoring::{
    host::Host,
    play::{Action, Frame, State},
    storage::Storage,
};
use glam::Vec2;
use png::{BitDepth, ColorType, Decoder};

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

fn frame(h: &Host) -> &Frame {
    h.play
        .as_ref()
        .and_then(|p| p.last.as_ref())
        .expect("accepted frame")
}

fn leaf(h: &Host) -> u64 {
    let ids: Vec<u64> = h
        .editor
        .document
        .objects
        .iter()
        .filter(|o| o.sprite.is_some())
        .map(|o| o.id)
        .collect();
    assert_eq!(ids.len(), 1, "one bound sprite leaf: {ids:?}");
    ids[0]
}

fn visual(h: &Host, id: u64) -> ([u32; 4], bool) {
    let v = frame(h)
        .sprites
        .as_ref()
        .and_then(|s| s.visual_for(id))
        .expect("sprite visual");
    (v.frame, v.flip)
}

fn nodes(h: &Host, id: u64) -> [f32; 3] {
    frame(h).nodes.get(&id).expect("node").translation
}

fn step(h: &mut Host, held: &[usize]) {
    h.play.as_mut().unwrap().resume().expect("resume");
    for action in 0..4 {
        h.play
            .as_mut()
            .unwrap()
            .char_key(action, held.contains(&action), false);
    }
    h.play
        .as_mut()
        .unwrap()
        .dispatch(Action::default())
        .expect("dispatch");
    h.pause_play("");
    settle(h);
    let p = h.play.as_ref().unwrap();
    assert!(p.error.is_none(), "tick error {:?}", p.error);
    assert!(matches!(p.state, State::Paused));
}

fn probe(h: &mut Host, xy: [f32; 2]) -> [u8; 4] {
    h.rt.probe_pixel(h.two, xy).expect("GPU pixel")
}

fn sprite_center_half(h: &Host, id: u64) -> (Vec2, Vec2) {
    let f = frame(h);
    let camera = f.camera.as_ref().expect("camera");
    let pos = f.nodes.get(&id).expect("node").translation;
    let point = Vec2::new(pos[0], pos[1]);
    let follow = camera.follow_center_2d(point).expect("follow");
    let center = camera.screen_2d(point, follow).expect("screen");
    let scale = camera.letterbox_2d().expect("letterbox").0;
    let object = f
        .document
        .objects
        .iter()
        .find(|o| o.id == id)
        .expect("object");
    (
        center,
        Vec2::new(
            object.scale[0] * scale.x * 0.5,
            object.scale[1] * scale.y * 0.5,
        ),
    )
}

fn side_pixels(h: &mut Host, id: u64) -> ([u8; 4], [u8; 4]) {
    let (center, half) = sprite_center_half(h, id);
    (
        probe(h, [center.x - half.x * 0.55, center.y]),
        probe(h, [center.x + half.x * 0.55, center.y]),
    )
}

fn cell_pixel(h: &mut Host, id: u64, sx: u32, sy: u32, flip: bool) -> [u8; 4] {
    let (center, half) = sprite_center_half(h, id);
    let shown = if flip { 31 - sx } else { sx };
    probe(
        h,
        [
            center.x + ((shown as f32 + 0.5) / 32.0 * 2.0 - 1.0) * half.x,
            center.y + ((sy as f32 + 0.5) / 32.0 * 2.0 - 1.0) * half.y,
        ],
    )
}

struct Image {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

fn decode(path: &PathBuf) -> Image {
    let bytes = std::fs::read(path).expect("png bytes");
    let decoder = Decoder::new(Cursor::new(bytes));
    let mut reader = decoder.read_info().expect("png info");
    let mut buffer = vec![0; reader.output_buffer_size().expect("png size")];
    let info = reader.next_frame(&mut buffer).expect("png frame");
    assert_eq!(info.color_type, ColorType::Rgba);
    assert_eq!(info.bit_depth, BitDepth::Eight);
    buffer.truncate(info.buffer_size());
    Image {
        width: info.width,
        height: info.height,
        rgba: buffer,
    }
}

fn pixel(image: &Image, x: u32, y: u32) -> [u8; 4] {
    let at = ((y * image.width + x) * 4) as usize;
    image.rgba[at..at + 4].try_into().unwrap()
}

fn srgb_decode(v: u8) -> f64 {
    let c = f64::from(v) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn srgb_encode(v: f64) -> u8 {
    let c = if v <= 0.0031308 {
        12.92 * v
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    };
    (c.mul_add(255.0, 0.5).floor() as i32).clamp(0, 255) as u8
}

fn composite(src: [u8; 4], dst: [u8; 4]) -> [u8; 4] {
    let alpha = f64::from(src[3]) / 255.0;
    [
        srgb_encode(srgb_decode(src[0]) * alpha + srgb_decode(dst[0]) * (1.0 - alpha)),
        srgb_encode(srgb_decode(src[1]) * alpha + srgb_decode(dst[1]) * (1.0 - alpha)),
        srgb_encode(srgb_decode(src[2]) * alpha + srgb_decode(dst[2]) * (1.0 - alpha)),
        255,
    ]
}

fn near(actual: [u8; 4], expected: [u8; 4], tolerance: u8) -> bool {
    actual
        .iter()
        .zip(expected)
        .all(|(a, e)| a.abs_diff(e) <= tolerance)
}

fn atlas_png(tag: &str) -> PathBuf {
    dir(tag)
        .join("assets")
        .join("95a08525ebe48c2423f04ecb8105965109c5a1c6b55fb6d15c154f3338a5bbb1.png")
}

fn character_png(tag: &str) -> PathBuf {
    dir(tag)
        .join("assets")
        .join("8fde96f66bf875ec06cfe7058348cd572c469413381e8204b1cd5973058998df.png")
}

#[test]
fn p1103_g09_atlas_a2r() {
    let mut h = start("g09-atlas-main");
    let id = leaf(&h);
    let initial = visual(&h, id);
    step(&mut h, &[]);
    step(&mut h, &[0]);
    let (main_frame, main_flip) = visual(&h, id);
    let (center, half) = sprite_center_half(&h, id);
    let capture = capture_image(&mut h, "plan1103-g09-atlas-main");
    let sample = |lx: f32, ly: f32| {
        pixel(
            &capture,
            lx.clamp(0.0, capture.width as f32 - 1.0) as u32,
            ly.clamp(0.0, capture.height as f32 - 1.0) as u32,
        )
    };
    let left = sample(center.x - half.x * 0.55, center.y);
    let right = sample(center.x + half.x * 0.55, center.y);
    let border = sample(center.x - half.x * 0.90, center.y);
    let image = decode(&atlas_png("g09-atlas-main"));
    let alpha_source = pixel(&image, 32 + 21, 21);
    let alpha_expected = composite(alpha_source, [0, 0, 0, 255]);
    let shown = 31 - 21;
    let alpha_gpu = sample(
        center.x + ((shown as f32 + 0.5) / 32.0 * 2.0 - 1.0) * half.x,
        center.y + ((21.0 + 0.5) / 32.0 * 2.0 - 1.0) * half.y,
    );
    assert_eq!(initial, ([0, 0, 32, 32], false), "initial");
    assert_eq!(main_frame, [32, 0, 32, 32], "main frame");
    assert!(main_flip, "main flip");
    assert_eq!(left, [28, 176, 204, 255], "left pixels");
    assert_eq!(right, [246, 104, 32, 255], "right pixels");
    assert_eq!(
        border,
        [0, 0, 0, 255],
        "transparent border reveals underlay"
    );
    assert_eq!(alpha_source, [255, 255, 255, 128], "alpha source");
    assert!(
        near(alpha_gpu, alpha_expected, 3),
        "alpha gpu {alpha_gpu:?} want {alpha_expected:?}"
    );

    let mut alt = start("g09-atlas-alt");
    let alt_id = leaf(&alt);
    step(&mut alt, &[]);
    step(&mut alt, &[0]);
    let (alt_frame, alt_flip) = visual(&alt, alt_id);
    let (alt_left, alt_right) = side_pixels(&mut alt, alt_id);
    assert_eq!(alt_frame, [64, 0, 32, 32], "alt frame");
    assert!(alt_flip, "alt flip");
    assert_eq!(alt_left, [132, 56, 214, 255], "alt left");
    assert_eq!(alt_right, [224, 52, 126, 255], "alt right");

    // Pause / neutral Step / Stop defaults / fresh Run.
    let mut lc = start("g09-atlas-main");
    let lc_id = leaf(&lc);
    let before = frame(&lc).tick;
    for _ in 0..5 {
        lc.frame(None).expect("paused frame");
    }
    let paused_still = frame(&lc).tick;
    lc.play.as_mut().unwrap().single_step().expect("step");
    settle(&mut lc);
    let after_step = frame(&lc).tick;
    assert_eq!(before, 0);
    assert_eq!(paused_still, before);
    assert_eq!(after_step, before + 1);
    lc.stop_play();
    let scene_default = lc
        .editor
        .document
        .objects
        .iter()
        .find(|o| o.id == lc_id)
        .and_then(|o| o.sprite.as_ref())
        .map(|s| (s.frame, s.flip));
    assert_eq!(scene_default, Some(([0, 0, 32, 32], false)));
    let reopened = start("g09-atlas-main");
    assert_eq!(frame(&reopened).tick, 0);
    assert_eq!(visual(&reopened, leaf(&reopened)), ([0, 0, 32, 32], false));
}

const IDLE_POINTS: &[(u32, u32)] = &[(16, 9), (19, 9), (16, 18), (8, 20), (23, 20)];
const RUN_A_POINTS: &[(u32, u32)] = &[(16, 9), (19, 9), (16, 18), (25, 18), (8, 20)];
const RUN_B_POINTS: &[(u32, u32)] = &[(16, 9), (19, 9), (16, 18), (4, 19), (23, 20)];
const JUMP_POINTS: &[(u32, u32)] = &[(16, 9), (19, 9), (16, 18), (3, 8), (28, 8)];
const FALL_POINTS: &[(u32, u32)] = &[(16, 9), (19, 9), (16, 18), (4, 23), (27, 23)];

fn decode_bytes(bytes: &[u8]) -> Image {
    let decoder = Decoder::new(Cursor::new(bytes));
    let mut reader = decoder.read_info().expect("png info");
    let mut buffer = vec![0; reader.output_buffer_size().expect("png size")];
    let info = reader.next_frame(&mut buffer).expect("png frame");
    buffer.truncate(info.buffer_size());
    Image {
        width: info.width,
        height: info.height,
        rgba: buffer,
    }
}

fn capture_image(h: &mut Host, tag: &str) -> Image {
    let (_, bytes, _, _) = h.rt.capture(h.two, tag).expect("capture");
    decode_bytes(&bytes)
}

fn pose_observation(h: &Host, image: &Image, id: u64, points: &[(u32, u32)]) -> Vec<[u8; 4]> {
    let flip = visual(h, id).1;
    let (center, half) = sprite_center_half(h, id);
    points
        .iter()
        .map(|&(x, y)| {
            let shown = if flip { 31 - x } else { x };
            let lx = center.x + ((shown as f32 + 0.5) / 32.0 * 2.0 - 1.0) * half.x;
            let ly = center.y + ((y as f32 + 0.5) / 32.0 * 2.0 - 1.0) * half.y;
            let px = lx.clamp(0.0, image.width as f32 - 1.0) as u32;
            let py = ly.clamp(0.0, image.height as f32 - 1.0) as u32;
            pixel(image, px, py)
        })
        .collect()
}

fn pose_matches(
    h: &Host,
    image: &Image,
    sheet: &Image,
    id: u64,
    frame_x: u32,
    points: &[(u32, u32)],
) -> bool {
    let background = pixel(image, 10, 10);
    let actual = pose_observation(h, image, id, points);
    actual
        .iter()
        .zip(points)
        .all(|(a, &(x, y))| near(*a, composite(pixel(sheet, frame_x + x, y), background), 3))
}

fn character_rows(tag: &str, ticks: usize) -> Vec<([u32; 4], bool, [f32; 3])> {
    let mut h = start(tag);
    let id = leaf(&h);
    step(&mut h, &[]);
    let mut rows = Vec::new();
    for _ in 0..ticks {
        step(&mut h, &[1]);
        rows.push((visual(&h, id).0, visual(&h, id).1, nodes(&h, id)));
    }
    h.stop_play();
    rows
}

#[test]
fn p1103_g09_character_motion_a2r() {
    let sheet = decode(&character_png("g09-character-main"));
    let mut h = start("g09-character-main");
    let id = leaf(&h);
    let initial = visual(&h, id);
    h.play.as_mut().unwrap().single_step().expect("idle step");
    settle(&mut h);
    let idle = (visual(&h, id).0, visual(&h, id).1, nodes(&h, id));
    let idle_tick = frame(&h).tick;
    let idle_img = capture_image(&mut h, "plan1103-g09-idle");
    let idle_ok = pose_matches(&h, &idle_img, &sheet, id, 0, IDLE_POINTS);
    let _stale_idle = pose_observation(&h, &idle_img, id, RUN_A_POINTS);
    for _ in 0..5 {
        h.frame(None).expect("paused frame");
    }
    let paused_tick = frame(&h).tick;
    step(&mut h, &[1]);
    let right1 = (visual(&h, id).0, visual(&h, id).1, nodes(&h, id));
    let run_b_img = capture_image(&mut h, "plan1103-g09-run-b");
    let run_b_ok = pose_matches(&h, &run_b_img, &sheet, id, 64, RUN_B_POINTS);
    step(&mut h, &[1]);
    let right2 = (visual(&h, id).0, visual(&h, id).1, nodes(&h, id));
    let run_a_img = capture_image(&mut h, "plan1103-g09-run-a");
    let run_a_ok = pose_matches(&h, &run_a_img, &sheet, id, 32, RUN_A_POINTS);
    step(&mut h, &[0]);
    let left = (visual(&h, id).0, visual(&h, id).1, nodes(&h, id));
    let left_img = capture_image(&mut h, "plan1103-g09-left");
    let left_points = if left.0[0] == 64 {
        RUN_B_POINTS
    } else {
        RUN_A_POINTS
    };
    let left_frame = if left.0[0] == 64 { 64 } else { 32 };
    let left_ok = pose_matches(&h, &left_img, &sheet, id, left_frame, left_points);
    let idle_before = left.2[0];
    step(&mut h, &[]);
    let idling = (visual(&h, id).0, visual(&h, id).1, nodes(&h, id));
    let left_idle_img = capture_image(&mut h, "plan1103-g09-left-idle");
    let left_idle_ok = pose_matches(&h, &left_idle_img, &sheet, id, 0, IDLE_POINTS);
    assert_eq!(initial, ([0, 0, 32, 32], false));
    assert_eq!(idle.0, [0, 0, 32, 32]);
    assert!((idle.2[1] - 0.0).abs() < 0.01);
    assert!(right1.2[0] > idle.2[0] && right1.0 == [64, 0, 32, 32] && !right1.1);
    assert!(right2.2[0] > right1.2[0] && right2.0 == [32, 0, 32, 32] && !right2.1);
    assert!(left.2[0] < right2.2[0] && left.1 && [32, 64].contains(&left.0[0]));
    assert!((idling.2[0] - idle_before).abs() < 1e-4 && idling.0 == [0, 0, 32, 32] && idling.1);
    assert_eq!(paused_tick, idle_tick, "paused no tick");

    assert!(idle_ok, "idle pixels");
    assert!(run_b_ok, "run-b pixels");
    assert!(run_a_ok, "run-a pixels");
    assert!(left_ok, "left pixels");
    assert!(left_idle_ok, "left-idle pixels");
    // Reusing the idle capture as run-a must mismatch.
    let bg = pixel(&idle_img, 10, 10);
    let reused = pose_observation(&h, &idle_img, id, RUN_A_POINTS);
    let matches = reused
        .iter()
        .zip(RUN_A_POINTS)
        .all(|(a, &(x, y))| near(*a, composite(pixel(&sheet, 32 + x, y), bg), 3));
    assert!(!matches, "reused idle capture is not run-a");

    // Jump / fall / land.
    step(&mut h, &[1, 2]);
    let jump = (visual(&h, id).0, visual(&h, id).1, nodes(&h, id));
    let jump_img = capture_image(&mut h, "plan1103-g09-jump");
    let mut falling = None;
    for _ in 0..80 {
        step(&mut h, &[]);
        let v = visual(&h, id);
        if v.0 == [128, 0, 32, 32] {
            falling = Some((v.0, v.1, nodes(&h, id)));
            break;
        }
    }
    let fall = falling.expect("fall pose");
    let fall_img = capture_image(&mut h, "plan1103-g09-fall");
    let mut landed = None;
    for _ in 0..100 {
        step(&mut h, &[]);
        let v = visual(&h, id);
        let p = nodes(&h, id);
        if v.0 == [0, 0, 32, 32] && (p[1] - 0.0).abs() < 0.02 {
            landed = Some((v.0, v.1, p));
            break;
        }
    }
    let landing = landed.expect("landing pose");
    let land_img = capture_image(&mut h, "plan1103-g09-land");
    assert!(jump.0 == [96, 0, 32, 32] && jump.2[1] > idling.2[1]);
    assert!(fall.0 == [128, 0, 32, 32]);
    assert!(landing.0 == [0, 0, 32, 32] && (landing.2[1] - 0.0).abs() < 0.02);
    assert!(
        pose_matches(&h, &jump_img, &sheet, id, 96, JUMP_POINTS),
        "jump pixels"
    );
    assert!(
        pose_matches(&h, &fall_img, &sheet, id, 128, FALL_POINTS),
        "fall pixels"
    );
    assert!(
        pose_matches(&h, &land_img, &sheet, id, 0, IDLE_POINTS),
        "land pixels"
    );
}

#[test]
fn p1103_g09_character_camera_lifecycle_alt_a2r() {
    let mut h = start("g09-character-main");
    let id = leaf(&h);
    let cam = frame(&h).camera.as_ref().expect("camera").clone();
    assert_eq!(cam.target_id, id);
    assert_eq!(cam.view, [12.0, 8.0]);
    assert_eq!(cam.rect, [0.0, -4.0, 30.0, 12.0]);
    let p = nodes(&h, id);
    let follow = cam.follow_center_2d(Vec2::new(p[0], p[1])).expect("follow");
    let screen = cam
        .screen_2d(Vec2::new(p[0], p[1]), follow)
        .expect("screen");
    assert!(screen.x.is_finite() && screen.y.is_finite());
    assert!((115.0..=685.0).contains(&screen.x) && (0.0..=380.0).contains(&screen.y));
    for _ in 0..120 {
        step(&mut h, &[1]);
    }
    let blocked = nodes(&h, id)[0];
    assert!(blocked < 4.0, "right movement stopped at x={blocked}");
    h.stop_play();

    // Neutral Step keeps tick; Stop default; fresh Run tick0/default.
    let mut lc = start("g09-character-main");
    let lc_id = leaf(&lc);
    let tick0 = frame(&lc).tick;
    let default = visual(&lc, lc_id);
    lc.stop_play();
    assert_eq!(tick0, 0);
    assert_eq!(default, ([0, 0, 32, 32], false));
    let scene_default = lc
        .editor
        .document
        .objects
        .iter()
        .find(|o| o.id == lc_id)
        .and_then(|o| o.sprite.as_ref())
        .map(|s| (s.frame, s.flip));
    assert_eq!(scene_default, Some(([0, 0, 32, 32], false)));
    let reopened = start("g09-character-main");
    assert_eq!(frame(&reopened).tick, 0);
    assert_eq!(visual(&reopened, leaf(&reopened)), ([0, 0, 32, 32], false));

    // main/alt: identical fixed-tick motion, cadence-only frame difference.
    let main_rows = character_rows("g09-character-main", 3);
    let alt_rows = character_rows("g09-character-alt", 3);
    for (a, b) in main_rows.iter().zip(&alt_rows) {
        assert!((a.2[0] - b.2[0]).abs() < 1e-5 && (a.2[1] - b.2[1]).abs() < 1e-5);
    }
    assert_eq!(main_rows[1].0, [32, 0, 32, 32]);
    assert_eq!(alt_rows[1].0, [64, 0, 32, 32]);
}

fn start_mutated_path(base: &std::path::Path, tag: &str, world: &str) -> Host {
    use autographics_auto_driver::authoring::behavior::{Api, SourceSnapshot};
    use autographics_auto_driver::authoring::play::Play;
    use sha2::{Digest, Sha256};
    use std::path::Path;

    let scene0 = std::fs::read_to_string(base.join("scene.agscene")).expect("scene");
    let old_sha = scene0
        .split("\"sha256\": \"")
        .nth(1)
        .and_then(|r| r.split('"').next())
        .expect("sha")
        .to_string();
    let old_world = std::fs::read_to_string(base.join("world.at")).expect("world");
    let sha = format!("{:x}", Sha256::digest(world.as_bytes()));
    let scene = scene0.replace(&old_sha, &sha).replace(
        &format!("\"byte_length\": {}", old_world.len()),
        &format!("\"byte_length\": {}", world.len()),
    );
    let tmp = dir("..").join(format!("g09-mut-{tag}"));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(tmp.join("scripts")).unwrap();
    std::fs::copy(base.join("assets"), tmp.join("assets")).ok();
    std::fs::write(tmp.join("scene.agscene"), &scene).unwrap();
    std::fs::write(tmp.join("scripts").join(format!("{sha}.at")), world).unwrap();
    let snap = SourceSnapshot::from_bytes_for(
        Path::new("g09-mutant.at"),
        world.as_bytes().to_vec(),
        Api::Sprites2V1,
    )
    .expect("admission");
    Play::prebuild_a2r(&snap, &tmp.join("modules")).expect("A2R build");
    std::fs::create_dir_all(tmp.join("assets")).ok();
    for entry in std::fs::read_dir(base.join("assets")).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), tmp.join("assets").join(entry.file_name())).unwrap();
    }
    std::env::set_var("AUTO_UI_PLAY_A2R", "1");
    let (doc, assets, code, _) =
        Storage::load_project(&tmp.join("scene.agscene"), &Default::default())
            .expect("load mutant");
    let mut h = Host::with_project(doc, assets, code).expect("host");
    h.select_ac_play_modules(tmp.join("modules"))
        .expect("modules");
    h.start_selected_play().expect("start");
    h.pause_play("");
    settle(&mut h);
    h
}

fn start_mutated_from(base_tag: &str, tag: &str, world: &str) -> Host {
    start_mutated_path(&dir(base_tag), tag, world)
}

fn start_mutated(tag: &str, world: &str) -> Host {
    start_mutated_from("g09-character-main", tag, world)
}

#[test]
fn p1103_g09_character_wrong_air_negative_a2r() {
    let base = std::fs::read_to_string(dir("g09-character-main").join("world.at")).unwrap();
    let mutated = base.replace("player_pose[i] = 3", "player_pose[i] = 1");
    let mut h = start_mutated("wrong-air", &mutated);
    let id = leaf(&h);
    step(&mut h, &[]);
    step(&mut h, &[2]);
    let (frame_rect, flip) = visual(&h, id);
    assert_eq!(frame_rect, [32, 0, 32, 32], "wrong-air run frame");
    let _ = flip;
    let img = capture_image(&mut h, "plan1103-g09-wrong-air");
    let sheet = decode(&character_png("g09-character-main"));
    let matches_jump = pose_matches(&h, &img, &sheet, id, 96, JUMP_POINTS);
    assert!(!matches_jump, "wrong-air must not match the jump sheet");
    h.stop_play();
}

#[test]
fn p1103_g09_character_budget_a2r() {
    let base = std::fs::read_to_string(dir("g09-character-main").join("world.at")).unwrap();
    let one = base.replace(
        " let jp = ag_action_pressed(2)",
        " let pad1 = ag_action_held(3)\n let jp = ag_action_pressed(2)",
    );
    let two = one.replace(
        " let jp = ag_action_pressed(2)",
        " let pad2 = ag_action_held(3)\n let jp = ag_action_pressed(2)",
    );
    let mut pass = start_mutated("budget32", &one);
    step(&mut pass, &[]);
    let err32 = pass.play.as_ref().and_then(|p| p.error.clone());
    assert!(err32.is_none(), "32-credit tick error {err32:?}");
    pass.stop_play();

    let mut fail = start_mutated("budget33", &two);
    fail.play.as_mut().unwrap().resume().expect("resume");
    for action in 0..4 {
        fail.play.as_mut().unwrap().char_key(action, false, false);
    }
    fail.play
        .as_mut()
        .unwrap()
        .dispatch(Action::default())
        .expect("dispatch");
    fail.pause_play("");
    settle(&mut fail);
    let err33 = fail
        .play
        .as_ref()
        .and_then(|p| p.error.clone())
        .unwrap_or_default();
    assert!(
        err33.contains("10") || err33.contains("QueryBudget") || err33.contains("budget"),
        "33-credit error {err33:?}"
    );
    fail.stop_play();
}

#[test]
fn p1103_g09_atlas_flip_control_a2r() {
    let base = std::fs::read_to_string(dir("g09-atlas-main").join("world.at")).unwrap();
    let mutated = base.replace("atlassprite_facing[i])", "0)");
    assert_ne!(mutated, base);
    let mut h = start_mutated_from("g09-atlas-main", "atlas-flip0", &mutated);
    let id = leaf(&h);
    step(&mut h, &[]);
    step(&mut h, &[0]);
    let (frame_rect, flip) = visual(&h, id);
    let (left, right) = side_pixels(&mut h, id);
    assert_eq!(frame_rect, [32, 0, 32, 32]);
    assert!(!flip, "fixed flip=0 control");
    assert_eq!(left, [246, 104, 32, 255], "control left");
    assert_eq!(right, [28, 176, 204, 255], "control right");
    h.stop_play();
}

#[test]
fn p1103_g09_atlas_alpha_negative_a2r() {
    use autographics_auto_driver::authoring::behavior::{Api, SourceSnapshot};
    use autographics_auto_driver::authoring::play::Play;
    use png::{BitDepth, ColorType, Encoder};
    use sha2::{Digest, Sha256};
    use std::path::Path;

    let base = dir("g09-atlas-main");
    let tmp = dir("..").join("g09-alpha-opaque");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(tmp.join("assets")).unwrap();
    std::fs::create_dir_all(tmp.join("scripts")).unwrap();
    for entry in std::fs::read_dir(base.join("assets")).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), tmp.join("assets").join(entry.file_name())).unwrap();
    }
    let old_name = "95a08525ebe48c2423f04ecb8105965109c5a1c6b55fb6d15c154f3338a5bbb1.png";
    let old_path = tmp.join("assets").join(old_name);
    let mut image = decode(&old_path);
    for y in 20..24 {
        for x in 0..image.width {
            if (4..28).contains(&(x % 32)) {
                let at = ((y * image.width + x) * 4 + 3) as usize;
                if image.rgba[at] == 128 {
                    image.rgba[at] = 255;
                }
            }
        }
    }
    let mut bytes = Vec::new();
    {
        let mut enc = Encoder::new(&mut bytes, image.width, image.height);
        enc.set_color(ColorType::Rgba);
        enc.set_depth(BitDepth::Eight);
        let mut w = enc.write_header().unwrap();
        w.write_image_data(&image.rgba).unwrap();
    }
    let new_sha = format!("{:x}", Sha256::digest(&bytes));
    let new_name = format!("{new_sha}.png");
    std::fs::write(tmp.join("assets").join(&new_name), &bytes).unwrap();
    std::fs::remove_file(&old_path).unwrap();
    let scene0 = std::fs::read_to_string(base.join("scene.agscene")).unwrap();
    let mut doc: serde_json::Value = serde_json::from_str(&scene0).unwrap();
    doc["assets"][0]["sha256"] = serde_json::json!(new_sha);
    doc["assets"][0]["name"] = serde_json::json!(new_name);
    doc["assets"][0]["byte_length"] = serde_json::json!(bytes.len());
    for object in doc["objects"].as_array_mut().unwrap() {
        if object["sprite"].is_object() {
            object["sprite"]["asset"] = serde_json::json!(format!("sha256:{new_sha}"));
        }
    }
    std::fs::write(
        tmp.join("scene.agscene"),
        serde_json::to_vec_pretty(&doc).unwrap(),
    )
    .unwrap();
    for entry in std::fs::read_dir(base.join("scripts")).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), tmp.join("scripts").join(entry.file_name())).unwrap();
    }
    let world = std::fs::read_to_string(base.join("world.at")).unwrap();
    let snap = SourceSnapshot::from_bytes_for(
        Path::new("g09-alpha.at"),
        world.as_bytes().to_vec(),
        Api::Sprites2V1,
    )
    .expect("admission");
    Play::prebuild_a2r(&snap, &tmp.join("modules")).expect("build");
    std::env::set_var("AUTO_UI_PLAY_A2R", "1");
    let (doc, assets, code, _) =
        Storage::load_project(&tmp.join("scene.agscene"), &Default::default()).expect("load");
    let mut h = Host::with_project(doc, assets, code).expect("host");
    h.select_ac_play_modules(tmp.join("modules"))
        .expect("modules");
    h.start_selected_play().expect("start");
    h.pause_play("");
    settle(&mut h);
    let id = leaf(&h);
    step(&mut h, &[]);
    step(&mut h, &[0]);
    let opaque = cell_pixel(&mut h, id, 21, 21, true);
    assert_eq!(
        opaque,
        [255, 255, 255, 255],
        "opaque alpha control GPU pixel"
    );
    h.stop_play();
}

#[test]
fn p1103_g09_atlas_slot_a2r() {
    let base = PathBuf::from("D:/autostack/plan-artifacts/plan-1103/g09-slot-product");
    let world = std::fs::read_to_string(base.join("world.at")).unwrap();
    let mut h = start_mutated_path(&base, "atlas-slot", &world);
    let id = leaf(&h);
    step(&mut h, &[]);
    let f1 = frame(&h);
    let slot1 = f1.instances.as_ref().and_then(|x| x.get(0)).expect("slot");
    let visual1 = f1
        .sprites
        .as_ref()
        .and_then(|x| x.slot_visual(0))
        .expect("slot visual")
        .visual
        .clone();
    let generation1 = slot1.generation;
    step(&mut h, &[]);
    let f2 = frame(&h);
    let slot2 = f2
        .instances
        .as_ref()
        .and_then(|x| x.get(0))
        .expect("slot 2");
    let visual2 = f2
        .sprites
        .as_ref()
        .and_then(|x| x.slot_visual(0))
        .expect("slot visual 2")
        .visual
        .clone();
    let generation2 = slot2.generation;
    assert_eq!(generation1, 1);
    assert_eq!(visual1.frame, [64, 0, 32, 32]);
    assert!(visual1.flip);
    assert_eq!(generation2, 2);
    assert_eq!(visual2.frame, [0, 0, 32, 32]);
    assert!(!visual2.flip);
    let accepted = frame(&h).tick;

    // Third tick writes the stale handle: named fault 33, last good kept.
    let _ = id;
    h.play.as_mut().unwrap().resume().expect("resume");
    for action in 0..4 {
        h.play.as_mut().unwrap().char_key(action, false, false);
    }
    h.play
        .as_mut()
        .unwrap()
        .dispatch(Action::default())
        .expect("dispatch");
    h.pause_play("");
    settle(&mut h);
    let err = h
        .play
        .as_ref()
        .and_then(|p| p.error.clone())
        .unwrap_or_default();
    assert!(err.contains("33"), "stale handle error {err:?}");
    assert_eq!(frame(&h).tick, accepted, "last accepted tick kept");
    let kept = frame(&h)
        .sprites
        .as_ref()
        .and_then(|s| s.slot_visual(0))
        .map(|v| v.visual.clone());
    assert_eq!(kept, Some(visual2), "tick-2 visual kept");
}
