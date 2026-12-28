use super::{write_p10_meadow, Window2dSession};
use serde_json::{json, Value};
use std::{
    fs,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

fn fixture(run: impl FnOnce(&Path, Value)) {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("age_zones_{}_{}", std::process::id(), stamp));
    fs::create_dir(&dir).unwrap();
    write_p10_meadow(&dir);
    fs::write(dir.join("broken.json"), b"{").unwrap();
    let doc = json!({
        "schema": "age.game2d/2", "title": "Zones", "tilemap": "map.json",
        "camera": {"left": 0, "top": 0, "width": 5, "height": 3},
        "player": {"spawn": [1, 2], "atlas": "a", "rect": [0, 0, 16, 16],
                   "size": [1, 1], "radius": 0.25, "speed": 4, "jump_impulse": 9},
        "zones": {
            "broken": {"optional": true, "tilemap": "broken.json"},
            "good": {"optional": true, "tilemap": "map.json", "spawn": [5, 3]}
        }
    });
    run(&dir, doc);
    fs::remove_dir_all(dir).unwrap();
}

fn load(dir: &Path, doc: &Value) -> Result<Window2dSession, String> {
    fs::write(dir.join("project.json"), serde_json::to_vec(doc).unwrap()).unwrap();
    Window2dSession::load(dir)
}

#[test]
fn optional_zone_reports_both_outcomes_to_auto() {
    fixture(|dir, mut doc| {
        fs::write(
            dir.join("route.at"),
            r#"
pub fn enter(ctx str) Str {
    if ctx.contains("event=ui_action:retry;") { return "try_warp_zone|good" }
    return "try_warp_zone|broken"
}

pub fn result_of_warp(ctx str) Str {
    if ctx.contains("event=signal:zone_failed;") {
        if ctx.contains(";zone=main;") { return "kv_set|status|stayed" }
    }
    if ctx.contains("event=signal:zone_entered;") {
        if ctx.contains(";zone=good;") { return "kv_set|status|arrived" }
    }
    return "kv_set|status|unexpected"
}
"#,
        )
        .unwrap();
        doc["auto_scripts"] = json!({"node_scripts": [{
            "node_name": "Menu", "script": "route.at",
            "on_ui_action": "enter", "on_signal": "result_of_warp"
        }]});
        let mut s = load(dir, &doc).unwrap();
        s.dispatch_ui_action("open").unwrap();
        assert_eq!(s.script_kv["status"], "stayed");
        assert_eq!(s.current_map, "main");
        assert_eq!(s.visited_zones.len(), 1);
        assert!(!s.zone_maps.contains_key("broken"));
        s.dispatch_ui_action("retry").unwrap();
        assert_eq!(s.script_kv["status"], "arrived");
        assert_eq!(s.current_map, "good");
        assert_eq!(s.active_player_pos(), Some([5.0, 3.0]));
        assert_eq!(s.script_error_count, 0);
    });
}

#[test]
fn optional_zone_rejects_bad_cells_before_publishing_any_map() {
    fixture(|dir, doc| {
        let mut bad: Value =
            serde_json::from_slice(&fs::read(dir.join("map.json")).unwrap()).unwrap();
        bad["layers"][0]["cells"][0]["tile_id"] = json!(404);
        fs::write(dir.join("broken.json"), serde_json::to_vec(&bad).unwrap()).unwrap();
        let mut s = load(dir, &doc).unwrap();
        assert!(s
            .switch_zone("broken", None)
            .unwrap_err()
            .contains("broken.json"));
        assert!(!s.zone_props.contains_key("broken"));
        assert_eq!(s.map.get_tile(0, 0, 0).unwrap().tile_id, 1);
        s.switch_zone("good", None).unwrap();
        s.switch_zone("main", None).unwrap();
        assert_eq!(s.active_player_pos(), Some([1.0, 2.0]));
    });
}

#[test]
fn optional_zone_never_masks_required_or_initial_map_errors() {
    fixture(|dir, mut doc| {
        doc["zones"]["broken"]
            .as_object_mut()
            .unwrap()
            .remove("optional");
        let err = load(dir, &doc).err().unwrap();
        assert!(err.contains("tilemap_v2.format"), "{err}");
        doc["zones"]["broken"]["optional"] = json!(true);
        doc["initial_map"] = json!("broken");
        let err = load(dir, &doc).err().unwrap();
        assert!(err.contains("tilemap_v2.format"), "{err}");
    });
}

#[test]
fn optional_zone_rejects_unsafe_paths_even_for_nested_assets() {
    fixture(|dir, mut doc| {
        doc["zones"]["broken"]["tilemap"] = json!("../map.json");
        assert!(load(dir, &doc).err().unwrap().contains("unsafe tilemap"));
        doc["zones"]["broken"]["tilemap"] = json!("broken.json");
        fs::write(dir.join("broken.json"), br#"{"tileset":"../tileset.json"}"#).unwrap();
        assert!(load(dir, &doc).err().unwrap().contains("unsafe tileset"));
    });
}

#[test]
fn failed_collider_preserves_active_map_camera_and_destination() {
    fixture(|dir, mut doc| {
        doc["zones"]["broken"] = json!({
            "tilemap": "map.json", "spawn": [4, 4],
            "props": [{"id":"block", "atlas":"a", "rect":[0,0,16,16],
                       "world_pos":[3,2], "size":[1,1], "foot_y":3, "autobump":"invalid"}]
        });
        let mut s = load(dir, &doc).unwrap();
        s.switch_zone("good", None).unwrap();
        s.cam.left = 1.25;
        let visits = s.visited_zones.clone();
        let before = s.active_player_pos();
        let err = s.switch_zone("broken", None).unwrap_err();
        assert!(err.contains("unknown autobump mode"), "{err}");
        assert_eq!(s.current_map, "good");
        assert_eq!(s.active_player_pos(), before);
        assert_eq!(s.cam.left, 1.25);
        assert_eq!(s.visited_zones, visits);
        assert!(s.props.is_empty() && s.zone_maps.contains_key("broken"));
        s.zone_props.get_mut("broken").unwrap()[0].autobump = None;
        s.switch_zone("broken", None).unwrap();
        assert_eq!(s.active_player_pos(), Some([4.0, 4.0]));
        assert_eq!(s.props[0].id, "block");
    });
}

#[test]
fn browse_zone_requires_nonempty_bounds_and_exclusive_camera() {
    fixture(|dir, mut doc| {
        doc["zones"]["good"]["browse_camera"] = json!(true);
        let err = load(dir, &doc).err().unwrap();
        assert!(err.contains("browse_camera"), "{err}");
        doc["zones"]["good"]["camera_bounds"] = json!([1, 0, 1, 8]);
        let err = load(dir, &doc).err().unwrap();
        assert!(err.contains("browse_camera"), "{err}");
        doc["zones"]["good"]["camera_bounds"] = json!([0, 0, 10, 7]);
        doc["camera_fx"] = json!({});
        let err = load(dir, &doc).err().unwrap();
        assert!(err.contains("browse_camera"), "{err}");
        doc["camera_fx"] = Value::Null;
        let mut s = load(dir, &doc).unwrap();
        s.switch_zone("good", None).unwrap();
        assert!(s.has_browse_camera());
    });
}

#[test]
fn optional_zone_keeps_budget_and_dependency_errors_fatal() {
    fixture(|dir, doc| {
        let path = dir.join("broken.json");
        let limit = agp::render2d::tileset::MAX_TILESET_JSON_BYTES;
        fs::write(&path, vec![b' '; limit + 1]).unwrap();
        let err = load(dir, &doc).err().unwrap();
        assert!(err.contains("tilemap_v2.budget"), "{err}");
        fs::write(path, br#"{"tileset":"unavailable.json"}"#).unwrap();
        let err = load(dir, &doc).err().unwrap();
        assert!(err.contains("unavailable.json"), "{err}");
    });
}
