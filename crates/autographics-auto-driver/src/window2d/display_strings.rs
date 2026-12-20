//! Optional project translations for script-authored HUD strings and the item inspector.
//! Missing translations always fall back to the authored text.
use super::*;
use std::borrow::Cow;

fn entry<'a>(table: &'a I18nTable, key: &str) -> Option<&'a str> {
    table
        .tables
        .get(&table.active_locale)
        .and_then(|t| t.get(key))
        .or_else(|| {
            table
                .tables
                .get(&table.default_locale)
                .and_then(|t| t.get(key))
        })
        .map(String::as_str)
}

pub(super) fn value<'a>(table: &'a I18nTable, key: &str, fallback: &'a str) -> &'a str {
    entry(table, key).unwrap_or(fallback)
}

pub(super) fn compact(table: &I18nTable) -> bool {
    entry(table, "hud.compact_numbers") == Some("1")
}

/// Resolve the source exactly before expanding numeric fields. In particular,
/// the focus marker belongs to the widget and isn't part of a script's text.
pub(super) fn source<'a>(table: &'a I18nTable, raw: &'a str) -> Cow<'a, str> {
    const FOCUS: &str = "[color=#FFD166]>[/color] ";
    let plain = raw.strip_prefix(FOCUS).unwrap_or(raw);
    let Some(translated) = entry(table, &format!("literal.{plain}")) else {
        return Cow::Borrowed(raw);
    };
    if plain.len() != raw.len() {
        Cow::Owned(format!("{FOCUS}{translated}"))
    } else {
        Cow::Borrowed(translated)
    }
}

/// Translate once. Never recursively expand keys contributed by translations.
pub(super) fn translate(table: &I18nTable, s: &mut String) {
    let mut cursor = 0;
    while let Some(rel) = s[cursor..].find("{tr.") {
        let start = cursor + rel;
        let Some(end_rel) = s[start + 4..].find('}') else {
            break;
        };
        let end = start + 4 + end_rel;
        let val = table.tr(&s[start + 4..end]);
        s.replace_range(start..=end, &val);
        cursor = start + val.len();
    }
}

pub(super) fn item_name<'a>(table: &'a I18nTable, def: &'a ItemDef) -> &'a str {
    value(table, &format!("item.{}.name", def.id), &def.name)
}

pub(super) fn detail(
    table: &I18nTable,
    def: &ItemDef,
    stack: &ItemStack,
) -> (String, String, String, String, bool) {
    let name = item_name(table, def);
    let category = value(
        table,
        &format!("inventory.category.{}", def.category.key()),
        def.category.display_label(),
    );
    let quality = match stack.quality {
        ItemQuality::Normal => "",
        ItemQuality::Silver => value(table, "inventory.silver", "Silver"),
        ItemQuality::Gold => value(table, "inventory.gold", "Gold"),
        ItemQuality::Iridium => value(table, "inventory.iridium", "Iridium"),
    };
    let quality = if quality.is_empty() {
        String::new()
    } else {
        format!(" · {quality}")
    };
    let desc = value(
        table,
        &format!("item.{}.description", def.id),
        &def.description,
    );
    let price = (def.sell_price as f32 * stack.quality.price_multiplier()).round() as u32;
    let meta = format!(
        "[color=#6D5335]{category}{quality}  ×{}   ·   {price}g[/color]",
        stack.count
    );
    let stats = if def.is_consumable() {
        let (sta, hp) = def.effective_restore(stack.quality);
        let stamina = value(table, "inventory.stamina", "STA");
        let health = value(table, "inventory.health", "HP");
        let buff = def
            .consumable
            .as_ref()
            .and_then(|c| {
                let id = c.buff_kind.as_deref()?;
                let label = value(table, &format!("inventory.buff.{id}"), "");
                Some(format!("   {label} {:.0}s", c.buff_duration_sec))
            })
            .unwrap_or_default();
        format!("[color=#236450]+{sta} {stamina}[/color]   [color=#98392A]+{hp} {health}[/color][color=#6D5335]{buff}[/color]")
    } else {
        let label = if let Some(tk) = def.tool_kind.as_deref() {
            value(table, &format!("inventory.tool.{tk}"), category)
        } else {
            value(table, "inventory.ship", "Can be shipped")
        };
        format!("[color=#236450]{label}[/color]")
    };
    (
        format!("[b][color=#173E36]{name}[/color][/b]"),
        meta,
        stats,
        format!("[color=#432C1D]{desc}[/color]"),
        def.is_consumable(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn translated_actions_keep_focus_and_template_fields() {
        let mut table = I18nTable::new("en");
        table
            .load_json("en", r#"{"literal.Go":"Go now","day":"Day {day}"}"#)
            .unwrap();
        table
            .load_json("zh_CN", r#"{"literal.Go":"出发","day":"第{day}日"}"#)
            .unwrap();
        table.set_locale("zh_CN").unwrap();
        assert_eq!(
            source(&table, "[color=#FFD166]>[/color] Go"),
            "[color=#FFD166]>[/color] 出发"
        );
        assert_eq!(source(&table, "Back"), "Back");
        let mut s = "{tr.day} • {tr.day}".to_string();
        translate(&table, &mut s);
        assert_eq!(s, "第{day}日 • 第{day}日");
    }
}
