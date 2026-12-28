use super::*;
use WorldPointer::*;

fn session() -> Window2dSession {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("age_browse_{}_{stamp}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    write_p10_meadow(&dir);
    fs::write(
        dir.join("pick.at"),
        r#"
pub fn pick(ctx str) str {
    if ctx.contains("event=tile_click:3,2;") { return "kv_add|expected|1" }
    return "kv_add|unexpected|1"
}
"#,
    )
    .unwrap();
    let doc = serde_json::json!({
        "schema":"age.game2d/2", "title":"browse", "tilemap":"map.json",
        "viewport":[600,400], "base_viewport":[600,400],
        "stretch_mode":"canvas_items", "stretch_aspect":"keep",
        "camera":{"left":0,"top":0,"width":6,"height":4},
        "player":{"spawn":[3,2],"atlas":"a","rect":[0,0,16,16],
                  "size":[1,1],"radius":0.25,"speed":0,"jump_impulse":0},
        "zones":{"area":{"tilemap":"map.json","spawn":[5,3.5],
                         "camera_bounds":[0,0,10,7],"browse_camera":true}},
        "ui_tree":{"skin":{"modals":["dialog"]},"root":{
            "id":"root","anchor":"full_rect","kind":{"type":"panel"},
            "children":[
                {"id":"shield","anchor":"center","min_size":[100,80],
                 "kind":{"type":"button","label":"Info","action_id":"info","disabled":true}},
                {"id":"dialog","visible":false,"kind":{"type":"panel"}}
            ]
        }},
        "auto_scripts":{"node_scripts":[
            {"node_name":"Map","script":"pick.at","on_tile_click":"pick"}
        ]}
    });
    fs::write(dir.join("project.json"), serde_json::to_vec(&doc).unwrap()).unwrap();
    let loaded = Window2dSession::load(&dir);
    fs::remove_dir_all(dir).unwrap();
    let mut s = loaded.unwrap();
    s.switch_zone("area", None).unwrap();
    s
}

fn cursor(x: f32, y: f32) -> WorldPointer {
    Move { position: [x, y] }
}

fn apply(s: &mut Window2dSession, inputs: &[WorldPointer]) {
    for event in inputs {
        s.world_pointer(*event).unwrap();
    }
}

fn rect(s: &Window2dSession) -> [f32; 4] {
    [s.cam.left, s.cam.top, s.cam.width, s.cam.height]
}

#[test]
fn browse_zoom_preserves_pick_and_visible_aspect() {
    let mut s = session();
    assert_eq!(rect(&s), [2., 1.5, 6., 4.]);
    s.world_resize([800, 400]);
    let initial = rect(&s);
    assert_eq!(initial, [1., 1.5, 8., 4.]);
    // 100px bars at both sides. The camera itself covers the whole target.
    for x in [99., 700.] {
        apply(&mut s, &[cursor(x, 100.), Wheel { lines: 1. }, LeftDown]);
        assert_eq!(rect(&s), initial);
    }
    apply(
        &mut s,
        &[cursor(230., 100.), LeftDown, Wheel { lines: 1. }, LeftDown],
    );
    assert!((s.cam.width - 6.4).abs() < 1e-5);
    assert!((s.cam.left + 230. / 800. * s.cam.width - 3.3).abs() < 1e-5);
    assert!((s.cam.top + 100. / 400. * s.cam.height - 2.5).abs() < 1e-5);
    assert_eq!(s.script_kv["expected"], "2");
    assert!(!s.script_kv.contains_key("unexpected"));
    s.world_resize([600, 600]);
    assert!((s.cam.width - 4.8).abs() < 1e-5);
    assert_eq!(s.cam.width, s.cam.height);
}

#[test]
fn browse_clamps_edges_and_resets_on_warp() {
    let mut s = session();
    let original = rect(&s);
    apply(
        &mut s,
        &[cursor(25., 25.), MiddleDown, cursor(575., 25.), MiddleUp],
    );
    assert_eq!(s.cam.left, 0.);
    apply(&mut s, &[MiddleDown, cursor(25., 25.), MiddleUp]);
    assert_eq!(s.cam.left + s.cam.width, 10.);
    apply(&mut s, &[MiddleDown, cursor(25., 375.), MiddleUp]);
    assert_eq!(s.cam.top, 0.);
    apply(&mut s, &[MiddleDown, cursor(25., 25.), MiddleUp]);
    assert_eq!(s.cam.top + s.cam.height, 7.);
    apply(&mut s, &[Wheel { lines: -100. }]);
    assert_eq!(rect(&s), [-1., -0.5, 12., 8.]);
    apply(&mut s, &[Wheel { lines: 100. }, MiddleDown]);
    assert_eq!(s.cam.width, 1.5);
    s.switch_zone("main", None).unwrap();
    assert!(!s.has_browse_camera());
    assert!(s.world_pointer(MiddleDown).is_err());
    assert_eq!(rect(&s), [0., 0., 6., 4.]);
    s.switch_zone("area", None).unwrap();
    apply(&mut s, &[Wheel { lines: 2. }, cursor(180., 120.)]);
    assert_eq!(rect(&s), original);
}

#[test]
fn browse_consumes_controls_and_cancels_interrupted_pan() {
    let mut s = session();
    let initial = rect(&s);
    // The disabled control still blocks a click, wheel, or coalesced motion.
    apply(
        &mut s,
        &[
            cursor(300., 200.),
            Wheel { lines: 1. },
            LeftDown,
            cursor(100., 200.),
            MiddleDown,
            cursor(500., 200.),
            cursor(450., 200.),
        ],
    );
    assert_eq!(rect(&s), initial);
    assert!(!s.script_kv.contains_key("unexpected"));
    for end in [Cancel, Leave, cursor(-1., 100.)] {
        apply(
            &mut s,
            &[cursor(50., 100.), MiddleDown, end, cursor(100., 100.)],
        );
        assert_eq!(rect(&s), initial);
    }
    apply(&mut s, &[MiddleDown]);
    s.world_resize([600, 400]);
    apply(&mut s, &[cursor(125., 100.)]);
    assert_eq!(rect(&s), initial);
    s.ui_tree.as_mut().unwrap().set_visible("dialog", true);
    apply(
        &mut s,
        &[MiddleDown, cursor(200., 100.), Wheel { lines: 1. }],
    );
    assert_eq!(rect(&s), initial);
    s.ui_tree.as_mut().unwrap().set_visible("dialog", false);
    apply(&mut s, &[MiddleDown, cursor(300., 100.), MiddleUp]);
    assert_eq!(rect(&s), [1., 1.5, 6., 4.]);
}
