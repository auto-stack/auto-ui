//! Patch the authored fields only. Unrelated project data retains its exact
//! spelling, whitespace and order, even when several maps are saved together.
use crate::window2d::{Environment2d, Game2dProjectDoc, Shadow2d};
use serde::Deserialize;
use serde_json::value::RawValue;
use std::{collections::BTreeMap, fs, io::Write, path::Path};

/// Keys are map and original index in the active props array. Prop IDs need
/// not be unique. The disk snapshot is checked before replacing the file.
pub(super) type PropChanges = BTreeMap<String, BTreeMap<usize, (bool, Option<Shadow2d>)>>;

#[derive(Deserialize)]
struct Targets<'a> {
    initial_map: Option<String>,
    #[serde(default, borrow)]
    zones: BTreeMap<String, &'a RawValue>,
    #[serde(default, borrow)]
    props: Vec<&'a RawValue>,
}

fn patch_config(
    original: &str,
    pending: &BTreeMap<String, Environment2d>,
    props: &PropChanges,
) -> Result<String, String> {
    let root: Targets = serde_json::from_str(original).map_err(|e| e.to_string())?;
    let initial = root.initial_map.as_deref().unwrap_or("main");
    let zone_object = |zone: &str| match root.zones.get(zone) {
        Some(obj) => Ok(obj.get()),
        None if zone == initial => Ok(original.trim()),
        None => Err(format!("Unknown zone {zone}")),
    };
    // RawValue slices below all borrow the original input. Accumulate edits
    // in those coordinates and apply in reverse, so offsets stay valid.
    let offset = |s: &str| s.as_ptr() as usize - original.as_ptr() as usize;
    let nl = if original.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut edits = Vec::new();
    let mut patch_fields = |obj: &str, indent: &str, updates: &[(&str, Option<String>)]| {
        let fields: BTreeMap<String, &RawValue> =
            serde_json::from_str(obj).map_err(|e| e.to_string())?;
        let multiline = obj.contains('\n');
        let prefix = if multiline {
            format!("{nl}{indent}")
        } else {
            String::new()
        };
        let mut additions = Vec::new();
        for (name, value) in updates {
            let old = fields.get(*name).map(|v| v.get());
            if let Some(json) = value {
                let formatted = json.replace('\n', &prefix);
                if let Some(old) = old {
                    let start = offset(old);
                    edits.push((start, start + old.len(), formatted));
                } else {
                    additions.push(format!("\"{name}\": {formatted}"));
                }
            } else if let Some(old) = old {
                // Removing an override also removes its key and one comma.
                // Neighbouring values delimit the key even if it was escaped.
                let start = offset(old);
                let end = start + old.len();
                let previous = fields
                    .values()
                    .map(|v| offset(v.get()) + v.get().len())
                    .filter(|&p| p <= start)
                    .max();
                let (from, to) = if let Some(prev) = previous {
                    (prev, end)
                } else {
                    let next = original[end..offset(obj) + obj.len()].trim_start();
                    let next = next.strip_prefix(',').unwrap_or(next);
                    (offset(obj) + 1, offset(next))
                };
                edits.push((from, to, String::new()));
            }
        }
        if !additions.is_empty() {
            let pos = offset(obj) + obj[..obj.len() - 1].trim_end().len();
            let sep = if fields.is_empty() { "" } else { "," };
            let joined = additions.join(&format!(",{prefix}"));
            edits.push((pos, pos, format!("{sep}{prefix}{joined}")));
        }
        Ok::<(), String>(())
    };
    for (zone, config) in pending {
        let obj = zone_object(zone)?;
        let indent = if root.zones.contains_key(zone) {
            "      "
        } else {
            "  "
        };
        let json = serde_json::to_string_pretty(config).map_err(|e| e.to_string())?;
        patch_fields(obj, indent, &[("environment", Some(json))])?;
    }
    for (zone, changes) in props {
        // Match Window2dSession::load: nonempty root props take precedence
        // on the initial map, even if its zone has another props array.
        let nested;
        let (objects, indent) = if zone == initial && !root.props.is_empty() {
            (&root.props, "      ")
        } else {
            nested =
                serde_json::from_str::<Targets>(zone_object(zone)?).map_err(|e| e.to_string())?;
            (&nested.props, "          ")
        };
        for (&index, (casts, shadow)) in changes {
            let obj = objects
                .get(index)
                .ok_or_else(|| format!("Unknown prop {zone}[{index}]"))?;
            let json = shadow
                .as_ref()
                .map(serde_json::to_string_pretty)
                .transpose()
                .map_err(|e| e.to_string())?;
            patch_fields(
                obj.get(),
                indent,
                &[
                    ("cast_sun_shadow", Some(casts.to_string())),
                    ("shadow", json),
                ],
            )?;
        }
    }
    edits.sort_by_key(|e| e.0);
    let mut result = original.to_owned();
    for (start, end, json) in edits.into_iter().rev() {
        result.replace_range(start..end, &json);
    }
    Ok(result)
}

pub(super) fn save_config(
    root: &Path,
    original: &str,
    pending: &BTreeMap<String, Environment2d>,
    props: &PropChanges,
) -> Result<String, String> {
    let updated = patch_config(original, pending, props)?;
    serde_json::from_str::<Game2dProjectDoc>(&updated)
        .map_err(|e| format!("Invalid project: {e}"))?;
    let path = root.join("project.json");
    let temp = root.join(format!(".project-env-{}.tmp", std::process::id()));
    let mut file = fs::File::create_new(&temp).map_err(|e| e.to_string())?;
    let result = (|| {
        file.write_all(updated.as_bytes())
            .and_then(|_| file.sync_all())
            .map_err(|e| e.to_string())?;
        drop(file);
        if fs::read_to_string(&path).map_err(|e| e.to_string())? != original {
            return Err(
                "project.json changed on disk. Reopen the project before saving.".to_string(),
            );
        }
        fs::rename(&temp, &path).map_err(|e| e.to_string())
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result.map(|_| updated)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn simultaneous_edits_follow_runtime_prop_sources_and_preserve_other_text() {
        let original = r#"{
  "initial_map":"farm",
  "props":[{"id":"tree","cast_sun_shadow":false}],
  "zones":{
    "farm":{"props":[{"id":"different"}]},
    "town":{
      "props":[
        {"id":"tree","texture":"a\/b","value":1.2300},
        {"id":"tree","shadow":{"opacity":0.1}}
      ]
    }
  }
}"#
        .replace('\n', "\r\n");
        let custom = Shadow2d {
            opacity: 0.73,
            ..Shadow2d::default()
        };
        let config = Environment2d::default();
        let result = patch_config(
            &original,
            &BTreeMap::from([("farm".into(), config.clone())]),
            &PropChanges::from([
                ("farm".into(), BTreeMap::from([(0, (true, Some(custom)))])),
                ("town".into(), BTreeMap::from([(1, (false, Some(custom)))])),
            ]),
        )
        .unwrap();
        let project: Value = serde_json::from_str(&result).unwrap();
        assert_eq!(project["props"][0]["cast_sun_shadow"], true);
        for prop in [&project["props"][0], &project["zones"]["town"]["props"][1]] {
            assert_eq!(
                serde_json::from_value::<Shadow2d>(prop["shadow"].clone()).unwrap(),
                custom
            );
        }
        assert_eq!(
            serde_json::from_value::<Environment2d>(
                project["zones"]["farm"]["environment"].clone()
            )
            .unwrap(),
            config
        );
        assert!(project["zones"]["town"].get("environment").is_none());
        assert!(result.contains(r#"{"id":"different"}"#));
        assert!(result.contains(r#"{"id":"tree","texture":"a\/b","value":1.2300}"#));
        assert!(!result.replace("\r\n", "").contains('\n'));
    }

    #[test]
    fn clear_overrides_in_any_field_order_on_unzoned_map() {
        let original = r#"{"props":[
            {"shadow":{"length":0.6},"id":"a"},
            {"id":"b","shadow":{},"cast_sun_shadow":false},
            {"id":"c","cast_sun_shadow":true,"shadow":{}},
            {"id":"d","shadow":{}}
        ]}"#;
        let changes = PropChanges::from([(
            "main".into(),
            BTreeMap::from([
                (0, (false, None)),
                (1, (true, None)),
                (2, (false, None)),
                (3, (true, None)),
            ]),
        )]);
        let result = patch_config(original, &BTreeMap::new(), &changes).unwrap();
        let project: Value = serde_json::from_str(&result).unwrap();
        for (i, id) in ["a", "b", "c", "d"].into_iter().enumerate() {
            let prop = &project["props"][i];
            assert_eq!(prop["id"], id);
            assert_eq!(prop["cast_sun_shadow"], i % 2 == 1);
            assert!(prop.get("shadow").is_none());
        }
        assert_eq!(
            patch_config(&result, &BTreeMap::new(), &changes).unwrap(),
            result
        );
    }

    #[test]
    fn empty_root_props_fall_back_to_initial_zone_and_bad_indices_fail() {
        let original = r#"{"props":[],"zones":{"main":{"props":[{"id":"house"}]}}}"#;
        let patch = |zone: &str, idx: usize| {
            patch_config(
                original,
                &BTreeMap::new(),
                &PropChanges::from([(
                    zone.into(),
                    BTreeMap::from([(idx, (true, Some(Shadow2d::default())))]),
                )]),
            )
        };
        let result = patch("main", 0).unwrap();
        let project: Value = serde_json::from_str(&result).unwrap();
        assert_eq!(
            project["zones"]["main"]["props"][0]["cast_sun_shadow"],
            true
        );
        assert_eq!(project["props"], serde_json::json!([]));
        assert!(patch("main", 1).is_err());
        assert!(patch("unknown", 0).is_err());
    }
}
