use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path};

use agp::gameplay3d::racing::SplitMix64;

const RIVAL_CAR_SEED_SALT: u64 = 0xCA75_0000_0000_0001;

/// Parses a strict `let <ident> = model3d.glb("<path>")` line (whitespace-tolerant).
/// Returns `(binding_ident, quote_inner_start, quote_inner_end)` byte offsets in `line`.
fn parse_glb_binding_line(line: &str) -> Option<(&str, usize, usize)> {
    let no_cr = line.strip_suffix('\r').unwrap_or(line);
    let trimmed_start = no_cr.len() - no_cr.trim_start().len();
    let rest = no_cr[trimmed_start..].trim_end();
    let after_let = rest.strip_prefix("let")?;
    if !after_let.starts_with(char::is_whitespace) {
        return None;
    }
    let after_let_ws = after_let.trim_start();
    let eq_pos = after_let_ws.find('=')?;
    let ident = after_let_ws[..eq_pos].trim_end();
    if ident.is_empty() || !ident.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return None;
    }
    let rhs = after_let_ws[eq_pos + 1..].trim_start();
    let after_fn = rhs.strip_prefix("model3d.glb")?;
    let after_open = after_fn.trim_start().strip_prefix('(')?.trim_start();
    let quoted = after_open.strip_prefix('"')?;
    let close_quote = quoted.find('"')?;
    let after_close = quoted[close_quote + 1..].trim_start();
    if after_close != ")" {
        return None;
    }
    let path_start = quoted.as_ptr() as usize - line.as_ptr() as usize;
    let path_end = path_start + close_quote;
    Some((ident, path_start, path_end))
}

fn validate_overlay_glb_path(asset_root: &Path, relative: &str) -> Result<(), String> {
    if relative.is_empty() {
        return Err("resource overlay: empty GLB path".into());
    }
    let rel = Path::new(relative);
    if rel.is_absolute()
        || rel
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err(format!("resource overlay: invalid relative path {relative:?}"));
    }
    let is_glb = rel
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("glb"));
    if !is_glb {
        return Err(format!("resource overlay: expected .glb path, got {relative:?}"));
    }
    let canon_root = asset_root
        .canonicalize()
        .map_err(|e| format!("resource overlay: asset root {}: {e}", asset_root.display()))?;
    let candidate = asset_root.join(rel);
    if !candidate.is_file() {
        return Err(format!(
            "resource overlay: missing asset {:?} under {}",
            relative,
            asset_root.display()
        ));
    }
    let canon_asset = candidate
        .canonicalize()
        .map_err(|e| format!("resource overlay: {relative:?}: {e}"))?;
    if !canon_asset.starts_with(&canon_root) {
        return Err(format!("resource overlay: path escapes asset root {relative:?}"));
    }
    Ok(())
}

/// Strictly parses and rewrites `let <name> = model3d.glb("<path>")` declarations in the
/// `resources` module before compilation / mounting across AV, AC, and A2R.
pub(super) fn apply_resource_overlay(
    modules: &mut [(String, String)],
    overrides: &BTreeMap<String, String>,
    asset_root: &Path,
) -> Result<(), String> {
    if overrides.is_empty() {
        return Ok(());
    }
    for path in overrides.values() {
        validate_overlay_glb_path(asset_root, path)?;
    }

    let Some((_, res_src)) = modules.iter_mut().find(|(id, _)| id == "resources") else {
        return Err("resource overlay: missing `resources` module".into());
    };

    let mut matched = BTreeSet::<String>::new();
    let mut out = String::with_capacity(res_src.len() + overrides.len() * 24);
    for segment in res_src.split_inclusive('\n') {
        let (line_body, newline) = if let Some(s) = segment.strip_suffix('\n') {
            (s, "\n")
        } else {
            (segment, "")
        };
        if let Some((ident, p_start, p_end)) = parse_glb_binding_line(line_body) {
            if let Some(replacement) = overrides.get(ident) {
                matched.insert(ident.to_owned());
                out.push_str(&line_body[..p_start]);
                out.push_str(replacement);
                out.push_str(&line_body[p_end..]);
                out.push_str(newline);
                continue;
            }
        }
        out.push_str(line_body);
        out.push_str(newline);
    }

    for binding in overrides.keys() {
        if !matched.contains(binding) {
            return Err(format!("resource overlay: unknown binding `{binding}` in resources.at"));
        }
    }

    *res_src = out;
    Ok(())
}

/// Deterministically selects `count` rival car IDs from `roster` excluding `player`,
/// deduplicated while `count <= roster.len().saturating_sub(1)` and wrapping beyond.
pub(super) fn assign_rival_cars(
    roster: &[String],
    player: &str,
    count: usize,
    seed: u64,
) -> Vec<String> {
    if count == 0 || roster.is_empty() {
        return Vec::new();
    }
    let mut pool: Vec<String> = roster
        .iter()
        .filter(|id| id.as_str() != player)
        .cloned()
        .collect();
    if pool.is_empty() {
        pool = roster.to_vec();
    }
    let mut rng = SplitMix64::new(seed ^ RIVAL_CAR_SEED_SALT);
    for i in (1..pool.len()).rev() {
        let j = rng.below(i + 1);
        pool.swap(i, j);
    }
    (0..count).map(|k| pool[k % pool.len()].clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_asset_dir(tag: &str, files: &[&str]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("age_overlay_test_{tag}"));
        let _ = std::fs::remove_dir_all(&dir);
        for rel in files {
            let full = dir.join(rel);
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            std::fs::write(&full, b"glb").unwrap();
        }
        dir
    }

    #[test]
    fn overlay_replaces_declared_bindings_and_preserves_other_lines() {
        let dir = temp_asset_dir(
            "replace",
            &["assets/cars/laferrari.glb", "assets/cars/laferrari-wheel.glb"],
        );
        let original = concat!(
            "// keep comment\n",
            "  let racer = model3d.glb(\"assets/coral-arrow.glb\")\r\n",
            "let racer_wheel = model3d.glb( \"assets/wheel.glb\" )\n",
            "let track = model3d.glb(\"assets/coast.glb\")\n",
        );
        let mut modules = vec![
            ("main".into(), "fn main() {}".into()),
            ("resources".into(), original.to_owned()),
        ];
        let mut overrides = BTreeMap::new();
        overrides.insert("racer".into(), "assets/cars/laferrari.glb".into());
        overrides.insert("racer_wheel".into(), "assets/cars/laferrari-wheel.glb".into());

        apply_resource_overlay(&mut modules, &overrides, &dir).unwrap();
        let updated = &modules[1].1;
        let expected = concat!(
            "// keep comment\n",
            "  let racer = model3d.glb(\"assets/cars/laferrari.glb\")\r\n",
            "let racer_wheel = model3d.glb( \"assets/cars/laferrari-wheel.glb\" )\n",
            "let track = model3d.glb(\"assets/coast.glb\")\n",
        );
        assert_eq!(updated, expected);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn overlay_rejects_unknown_binding_and_traversal() {
        let dir = temp_asset_dir("errors", &["assets/cars/a.glb", "assets/cars/a.png"]);
        let mut modules = vec![(
            "resources".into(),
            "let racer = model3d.glb(\"assets/coral-arrow.glb\")\n".into(),
        )];

        let mut unknown = BTreeMap::new();
        unknown.insert("missing_binding".into(), "assets/cars/a.glb".into());
        let err = apply_resource_overlay(&mut modules, &unknown, &dir).unwrap_err();
        assert!(err.contains("unknown binding"), "{err}");

        let mut traversal = BTreeMap::new();
        traversal.insert("racer".into(), "../escape.glb".into());
        let err = apply_resource_overlay(&mut modules, &traversal, &dir).unwrap_err();
        assert!(err.contains("invalid relative path"), "{err}");

        let mut non_glb = BTreeMap::new();
        non_glb.insert("racer".into(), "assets/cars/a.png".into());
        let err = apply_resource_overlay(&mut modules, &non_glb, &dir).unwrap_err();
        assert!(err.contains(".glb"), "{err}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn assign_rival_cars_is_deterministic_unique_and_excludes_player() {
        let roster: Vec<String> = vec![
            "coral_arrow",
            "laferrari",
            "lambo_aventador_svj",
            "bugatti_veyron",
            "yangwang_u9_xtreme",
            "xiaomi_su7_ultra",
            "porsche_918",
            "mclaren_p1",
            "koenigsegg_jesko",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();

        let a = assign_rival_cars(&roster, "laferrari", 5, 7);
        let b = assign_rival_cars(&roster, "laferrari", 5, 7);
        assert_eq!(a, b);
        assert_eq!(a.len(), 5);
        assert!(!a.contains(&"laferrari".to_owned()));
        let unique_a: BTreeSet<&String> = a.iter().collect();
        assert_eq!(unique_a.len(), 5);

        let full = assign_rival_cars(&roster, "coral_arrow", 8, 42);
        let unique_full: BTreeSet<&String> = full.iter().collect();
        assert_eq!(unique_full.len(), 8);
        assert!(!unique_full.contains(&"coral_arrow".to_owned()));

        let c = assign_rival_cars(&roster, "laferrari", 5, 99);
        assert_ne!(a, c);
    }
}
