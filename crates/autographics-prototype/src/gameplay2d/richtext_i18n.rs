//! BBCode RichText parser & typewriter label state + I18n localization table (`W2D-9`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Text animation modifier parsed from BBCode (`[wave]`, `[shake]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RichTextEffect {
    #[default]
    None,
    Wave,
    Shake,
}

/// One styled span produced by [`parse_bbcode`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RichTextSpan {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub color: [f32; 4],
    pub effect: RichTextEffect,
    pub chars_per_sec: f32,
}

#[derive(Clone, Copy)]
struct StyleState {
    bold: bool,
    italic: bool,
    color: [f32; 4],
    effect: RichTextEffect,
    cps: f32,
}

fn parse_hex_color(hex: &str) -> Option<[f32; 4]> {
    let h = hex.strip_prefix('#').unwrap_or(hex);
    if h.len() != 6 && h.len() != 8 {
        return None;
    }
    let r = u8::from_str_radix(&h[0..2], 16).ok()? as f32 / 255.0;
    let g = u8::from_str_radix(&h[2..4], 16).ok()? as f32 / 255.0;
    let b = u8::from_str_radix(&h[4..6], 16).ok()? as f32 / 255.0;
    let a = if h.len() == 8 {
        u8::from_str_radix(&h[6..8], 16).ok()? as f32 / 255.0
    } else {
        1.0
    };
    Some([r, g, b, a])
}

/// Parses BBCode markup (`[b]`, `[i]`, `[color=#RRGGBB]`, `[wave]`, `[shake]`, `[speed=N]`).
pub fn parse_bbcode(input: &str, default_color: [f32; 4], default_cps: f32) -> Vec<RichTextSpan> {
    let mut stack = vec![StyleState {
        bold: false,
        italic: false,
        color: default_color,
        effect: RichTextEffect::None,
        cps: default_cps.max(1.0),
    }];
    let mut spans = Vec::new();
    let mut rest = input;

    while !rest.is_empty() {
        if let Some(open) = rest.find('[') {
            if open > 0 {
                let st = *stack.last().unwrap();
                spans.push(RichTextSpan {
                    text: rest[..open].to_string(),
                    bold: st.bold,
                    italic: st.italic,
                    color: st.color,
                    effect: st.effect,
                    chars_per_sec: st.cps,
                });
            }
            if let Some(close_rel) = rest[open..].find(']') {
                let tag = &rest[open + 1..open + close_rel];
                rest = &rest[open + close_rel + 1..];
                let mut cur = *stack.last().unwrap();
                match tag {
                    "b" => {
                        cur.bold = true;
                        stack.push(cur);
                    }
                    "i" => {
                        cur.italic = true;
                        stack.push(cur);
                    }
                    "wave" => {
                        cur.effect = RichTextEffect::Wave;
                        stack.push(cur);
                    }
                    "shake" => {
                        cur.effect = RichTextEffect::Shake;
                        stack.push(cur);
                    }
                    "/b" | "/i" | "/wave" | "/shake" | "/color" | "/speed" => {
                        if stack.len() > 1 {
                            stack.pop();
                        }
                    }
                    _ if tag.starts_with("color=") => {
                        if let Some(c) = parse_hex_color(&tag[6..]) {
                            cur.color = c;
                            stack.push(cur);
                        }
                    }
                    _ if tag.starts_with("speed=") => {
                        if let Ok(v) = tag[6..].parse::<f32>() {
                            cur.cps = v.max(1.0);
                            stack.push(cur);
                        }
                    }
                    _ => {
                        spans.push(RichTextSpan {
                            text: format!("[{tag}]"),
                            bold: cur.bold,
                            italic: cur.italic,
                            color: cur.color,
                            effect: cur.effect,
                            chars_per_sec: cur.cps,
                        });
                    }
                }
            } else {
                let st = *stack.last().unwrap();
                spans.push(RichTextSpan {
                    text: rest.to_string(),
                    bold: st.bold,
                    italic: st.italic,
                    color: st.color,
                    effect: st.effect,
                    chars_per_sec: st.cps,
                });
                break;
            }
        } else {
            let st = *stack.last().unwrap();
            spans.push(RichTextSpan {
                text: rest.to_string(),
                bold: st.bold,
                italic: st.italic,
                color: st.color,
                effect: st.effect,
                chars_per_sec: st.cps,
            });
            break;
        }
    }
    spans
}

/// Stateful typewriter + BBCode RichText presenter (`RichTextLabel`).
#[derive(Clone, Debug, PartialEq)]
pub struct RichTextLabelState {
    pub raw: String,
    pub spans: Vec<RichTextSpan>,
    pub visible_chars: f32,
    pub total_chars: usize,
    pub elapsed: f32,
    pub default_color: [f32; 4],
    pub default_cps: f32,
}

impl RichTextLabelState {
    pub fn new(raw: impl Into<String>, default_color: [f32; 4], default_cps: f32) -> Self {
        let mut s = Self {
            raw: String::new(),
            spans: Vec::new(),
            visible_chars: 0.0,
            total_chars: 0,
            elapsed: 0.0,
            default_color,
            default_cps: default_cps.max(1.0),
        };
        s.set_text(raw);
        s
    }

    pub fn set_text(&mut self, raw: impl Into<String>) {
        self.raw = raw.into();
        self.spans = parse_bbcode(&self.raw, self.default_color, self.default_cps);
        self.total_chars = self.spans.iter().map(|sp| sp.text.chars().count()).sum();
        self.visible_chars = 0.0;
        self.elapsed = 0.0;
    }

    pub fn step(&mut self, dt: f32) {
        let dt = dt.max(0.0);
        self.elapsed += dt;
        let cur_cps = self.current_span_cps();
        self.visible_chars = (self.visible_chars + cur_cps * dt).min(self.total_chars as f32);
    }

    fn current_span_cps(&self) -> f32 {
        let target = self.visible_chars.floor() as usize;
        let mut acc = 0usize;
        for sp in &self.spans {
            let len = sp.text.chars().count();
            if target < acc + len {
                return sp.chars_per_sec;
            }
            acc += len;
        }
        self.default_cps
    }

    pub fn skip(&mut self) {
        self.visible_chars = self.total_chars as f32;
    }

    pub fn is_complete(&self) -> bool {
        self.visible_chars.floor() as usize >= self.total_chars
    }

    pub fn visible_count(&self) -> usize {
        (self.visible_chars.floor() as usize).min(self.total_chars)
    }

    pub fn visible_spans(&self) -> Vec<RichTextSpan> {
        let mut rem = self.visible_count();
        let mut out = Vec::new();
        for sp in &self.spans {
            if rem == 0 {
                break;
            }
            let take: String = sp.text.chars().take(rem).collect();
            let count = take.chars().count();
            rem = rem.saturating_sub(count);
            out.push(RichTextSpan {
                text: take,
                bold: sp.bold,
                italic: sp.italic,
                color: sp.color,
                effect: sp.effect,
                chars_per_sec: sp.chars_per_sec,
            });
        }
        out
    }

    pub fn visible_text(&self) -> String {
        self.visible_spans().into_iter().map(|s| s.text).collect()
    }
}

/// Multi-locale string lookup table with placeholder formatting & default fallback (`en` / `zh_CN`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct I18nTable {
    pub default_locale: String,
    pub active_locale: String,
    pub tables: BTreeMap<String, BTreeMap<String, String>>,
}

impl Default for I18nTable {
    fn default() -> Self {
        Self::new("en")
    }
}

impl I18nTable {
    pub fn new(default_locale: impl Into<String>) -> Self {
        let def = default_locale.into();
        Self {
            active_locale: def.clone(),
            default_locale: def,
            tables: BTreeMap::new(),
        }
    }

    pub fn load_locale(&mut self, locale: impl Into<String>, entries: BTreeMap<String, String>) {
        self.tables.insert(locale.into(), entries);
    }

    pub fn load_json(&mut self, locale: impl Into<String>, json: &str) -> Result<(), String> {
        let entries: BTreeMap<String, String> =
            serde_json::from_str(json).map_err(|e| format!("i18n json: {e}"))?;
        self.load_locale(locale, entries);
        Ok(())
    }

    pub fn set_locale(&mut self, locale: impl Into<String>) -> Result<(), String> {
        let loc = locale.into();
        if !self.tables.contains_key(&loc) {
            return Err(format!("i18n: unknown locale {loc:?}"));
        }
        self.active_locale = loc;
        Ok(())
    }

    pub fn tr(&self, key: &str) -> String {
        if let Some(tbl) = self.tables.get(&self.active_locale) {
            if let Some(v) = tbl.get(key) {
                return v.clone();
            }
        }
        if let Some(tbl) = self.tables.get(&self.default_locale) {
            if let Some(v) = tbl.get(key) {
                return v.clone();
            }
        }
        key.to_string()
    }

    pub fn tr_fmt(&self, key: &str, vars: &[(&str, &str)]) -> String {
        let mut s = self.tr(key);
        for (k, v) in vars {
            s = s.replace(&format!("{{{k}}}"), v);
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bbcode_parses_bold_color_and_wave_spans() {
        let spans = parse_bbcode(
            "Hello [b][color=#FFCC44]WindRest[/color][/b] [wave]Haven[/wave]!",
            [1.0; 4],
            30.0,
        );
        assert_eq!(spans[0].text, "Hello ");
        assert!(spans[1].bold && spans[1].color[0] > 0.99 && spans[1].color[1] > 0.75);
        assert_eq!(spans[3].effect, RichTextEffect::Wave);
        assert_eq!(spans[4].text, "!");
    }

    #[test]
    fn richtext_typewriter_steps_respect_speed_and_skip() {
        let mut lbl = RichTextLabelState::new("Hi [speed=60]World[/speed]", [1.0; 4], 10.0);
        assert_eq!(lbl.total_chars, 8);
        assert!(!lbl.is_complete());
        lbl.step(0.3);
        assert_eq!(lbl.visible_count(), 3);
        lbl.step(0.05);
        assert_eq!(lbl.visible_count(), 6);
        lbl.skip();
        assert!(lbl.is_complete());
        assert_eq!(lbl.visible_text(), "Hi World");
    }

    #[test]
    fn i18n_switches_locale_formats_vars_and_falls_back() {
        let mut i18n = I18nTable::new("en");
        i18n.load_json(
            "en",
            r#"{"greet":"Welcome, {name}!","only_en":"Fallback line"}"#,
        )
        .unwrap();
        i18n.load_json("zh_CN", r#"{"greet":"欢迎来到风栖桃源，{name}！"}"#)
            .unwrap();
        assert_eq!(i18n.tr_fmt("greet", &[("name", "Farmer")]), "Welcome, Farmer!");

        i18n.set_locale("zh_CN").unwrap();
        assert_eq!(i18n.tr_fmt("greet", &[("name", "农夫")]), "欢迎来到风栖桃源，农夫！");
        assert_eq!(i18n.tr("only_en"), "Fallback line");
        assert_eq!(i18n.tr("missing.key"), "missing.key");
    }
}
