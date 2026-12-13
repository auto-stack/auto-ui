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

/// Inline icon reference parsed from `[img=key]` or `[img=key:WxH]`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InlineImgRef {
    pub key: String,
    pub width: f32,
    pub height: f32,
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
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub inline_img: Option<InlineImgRef>,
}

#[derive(Clone)]
struct StyleState {
    bold: bool,
    italic: bool,
    color: [f32; 4],
    effect: RichTextEffect,
    cps: f32,
    url: Option<String>,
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

/// Parses BBCode markup (`[b]`, `[i]`, `[color=#RRGGBB]`, `[wave]`, `[shake]`,
/// `[speed=N]`, `[url=meta]...[/url]`, `[img=key]` / `[img=key:WxH]`).
pub fn parse_bbcode(input: &str, default_color: [f32; 4], default_cps: f32) -> Vec<RichTextSpan> {
    let mut stack = vec![StyleState {
        bold: false,
        italic: false,
        color: default_color,
        effect: RichTextEffect::None,
        cps: default_cps.max(1.0),
        url: None,
    }];
    let mut spans = Vec::new();
    let mut rest = input;

    let push_text_span = |spans: &mut Vec<RichTextSpan>, st: &StyleState, text: String| {
        spans.push(RichTextSpan {
            text,
            bold: st.bold,
            italic: st.italic,
            color: st.color,
            effect: st.effect,
            chars_per_sec: st.cps,
            url: st.url.clone(),
            inline_img: None,
        });
    };

    while !rest.is_empty() {
        if let Some(open) = rest.find('[') {
            if open > 0 {
                let st = stack.last().unwrap();
                push_text_span(&mut spans, st, rest[..open].to_string());
            }
            if let Some(close_rel) = rest[open..].find(']') {
                let tag = &rest[open + 1..open + close_rel];
                rest = &rest[open + close_rel + 1..];
                let mut cur = stack.last().unwrap().clone();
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
                    "/b" | "/i" | "/wave" | "/shake" | "/color" | "/speed" | "/url" => {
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
                    _ if tag.starts_with("url=") => {
                        cur.url = Some(tag[4..].to_string());
                        stack.push(cur);
                    }
                    _ if tag.starts_with("img=") => {
                        let spec = &tag[4..];
                        let (key, width, height) = if let Some((k, dims)) = spec.split_once(':') {
                            if let Some((ws, hs)) = dims.split_once('x') {
                                let w = ws.parse::<f32>().unwrap_or(20.0).max(4.0);
                                let h = hs.parse::<f32>().unwrap_or(20.0).max(4.0);
                                (k.to_string(), w, h)
                            } else {
                                (k.to_string(), 20.0, 20.0)
                            }
                        } else {
                            (spec.to_string(), 20.0, 20.0)
                        };
                        spans.push(RichTextSpan {
                            text: "\u{FFFC}".to_string(),
                            bold: cur.bold,
                            italic: cur.italic,
                            color: cur.color,
                            effect: cur.effect,
                            chars_per_sec: cur.cps,
                            url: cur.url.clone(),
                            inline_img: Some(InlineImgRef { key, width, height }),
                        });
                    }
                    _ => {
                        push_text_span(&mut spans, &cur, format!("[{tag}]"));
                    }
                }
            } else {
                let st = stack.last().unwrap();
                push_text_span(&mut spans, st, rest.to_string());
                break;
            }
        } else {
            let st = stack.last().unwrap();
            push_text_span(&mut spans, st, rest.to_string());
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
                url: sp.url.clone(),
                inline_img: sp.inline_img.clone(),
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

    /// Singular/plural localization helper choosing `key_one` when `count == 1`, else `key_other`,
    /// replacing `{count}` and any extra `{key}` placeholders.
    pub fn tr_n(&self, key_one: &str, key_other: &str, count: i64, vars: &[(&str, &str)]) -> String {
        let key = if count == 1 { key_one } else { key_other };
        let count_str = count.to_string();
        let mut s = self.tr(key).replace("{count}", &count_str);
        for (k, v) in vars {
            s = s.replace(&format!("{{{k}}}"), v);
        }
        s
    }
}

/// One laid-out glyph ready for [`DynamicTextRenderer`].
#[derive(Clone, Debug, PartialEq)]
pub struct PositionedRichGlyph {
    pub ch: char,
    pub x: f32,
    pub y: f32,
    pub advance: f32,
    pub color: [f32; 4],
    pub bold: bool,
    pub italic: bool,
    pub effect: RichTextEffect,
    pub url: Option<String>,
    pub char_index: usize,
}

/// Positioned inline `[img]` quad rectangle (`[x, y, w, h]`).
#[derive(Clone, Debug, PartialEq)]
pub struct PositionedInlineImg {
    pub key: String,
    pub rect: [f32; 4],
}

/// Interactive hit-test box generated by `[url=...]...[/url]` spans (`[x, y, w, h]`).
#[derive(Clone, Debug, PartialEq)]
pub struct UrlHitRect {
    pub url: String,
    pub rect: [f32; 4],
}

/// Wrapped, styled output from [`layout_rich_text`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RichTextLayoutOutput {
    pub glyphs: Vec<PositionedRichGlyph>,
    pub images: Vec<PositionedInlineImg>,
    pub url_rects: Vec<UrlHitRect>,
    pub line_count: usize,
    pub total_height: f32,
}

impl RichTextLayoutOutput {
    pub fn hit_test_url(&self, pos: [f32; 2]) -> Option<&str> {
        for r in &self.url_rects {
            let [x, y, w, h] = r.rect;
            if pos[0] >= x && pos[0] <= x + w && pos[1] >= y && pos[1] <= y + h {
                return Some(r.url.as_str());
            }
        }
        None
    }
}

fn is_cjk_char(c: char) -> bool {
    let u = c as u32;
    (0x2E80..=0x9FFF).contains(&u)
        || (0xF900..=0xFAFF).contains(&u)
        || (0xFE30..=0xFE4F).contains(&u)
        || (0xFF00..=0xFFEF).contains(&u)
}

/// Lays out styled [`RichTextSpan`] runs into wrapped lines (ASCII word wrapping + CJK char wrapping),
/// animated `[wave]`/`[shake]` offsets, inline `[img]` quads, and clickable `[url]` hit rectangles.
pub fn layout_rich_text<F: FnMut(char) -> f32>(
    spans: &[RichTextSpan],
    origin: [f32; 2],
    max_width: f32,
    line_height: f32,
    elapsed_sec: f32,
    mut measure_char: F,
) -> RichTextLayoutOutput {
    let max_w = max_width.max(40.0);
    let line_h = line_height.max(10.0);

    #[derive(Clone)]
    enum TokenKind<'a> {
        Newline,
        Img(&'a InlineImgRef, &'a RichTextSpan),
        Word(&'a str, &'a RichTextSpan),
        CharChunk(char, &'a RichTextSpan),
    }

    let mut tokens: Vec<TokenKind<'_>> = Vec::new();
    for sp in spans {
        if let Some(img) = &sp.inline_img {
            tokens.push(TokenKind::Img(img, sp));
            continue;
        }
        for line_part in sp.text.split_inclusive('\n') {
            let has_nl = line_part.ends_with('\n');
            let body = line_part.strip_suffix('\n').unwrap_or(line_part);
            let mut word_start: Option<usize> = None;
            for (idx, ch) in body.char_indices() {
                if ch.is_whitespace() || is_cjk_char(ch) {
                    if let Some(ws) = word_start.take() {
                        tokens.push(TokenKind::Word(&body[ws..idx], sp));
                    }
                    tokens.push(TokenKind::CharChunk(ch, sp));
                } else if word_start.is_none() {
                    word_start = Some(idx);
                }
            }
            if let Some(ws) = word_start {
                tokens.push(TokenKind::Word(&body[ws..], sp));
            }
            if has_nl {
                tokens.push(TokenKind::Newline);
            }
        }
    }

    let mut out = RichTextLayoutOutput::default();
    let mut pen_x = 0.0f32;
    let mut line_idx = 0usize;
    let mut char_index = 0usize;

    let mut push_url_segment = |url: &Option<String>, x: f32, y: f32, w: f32, h: f32| {
        let Some(u) = url else { return; };
        if w <= 0.0 {
            return;
        }
        if let Some(last) = out.url_rects.last_mut() {
            if last.url == *u && (last.rect[1] - y).abs() < 1.0 {
                let right = (last.rect[0] + last.rect[2]).max(x + w);
                last.rect[0] = last.rect[0].min(x);
                last.rect[2] = right - last.rect[0];
                last.rect[3] = last.rect[3].max(h);
                return;
            }
        }
        out.url_rects.push(UrlHitRect {
            url: u.clone(),
            rect: [x, y, w, h],
        });
    };

    for tok in tokens {
        match tok {
            TokenKind::Newline => {
                pen_x = 0.0;
                line_idx += 1;
            }
            TokenKind::Img(img, sp) => {
                if pen_x > 0.0 && pen_x + img.width > max_w {
                    pen_x = 0.0;
                    line_idx += 1;
                }
                let x = origin[0] + pen_x;
                let y = origin[1] + line_idx as f32 * line_h + (line_h - img.height).max(0.0) * 0.25;
                out.images.push(PositionedInlineImg {
                    key: img.key.clone(),
                    rect: [x, y, img.width, img.height],
                });
                push_url_segment(&sp.url, x, origin[1] + line_idx as f32 * line_h, img.width, line_h);
                pen_x += img.width + 2.0;
                char_index += 1;
            }
            TokenKind::Word(word, sp) => {
                let mut w_total = 0.0f32;
                let mut widths = Vec::with_capacity(word.chars().count());
                for ch in word.chars() {
                    let adv = measure_char(ch);
                    w_total += adv;
                    widths.push((ch, adv));
                }
                if pen_x > 0.0 && pen_x + w_total > max_w {
                    pen_x = 0.0;
                    line_idx += 1;
                }
                let line_y = origin[1] + line_idx as f32 * line_h;
                for (ch, adv) in widths {
                    if pen_x > 0.0 && pen_x + adv > max_w {
                        pen_x = 0.0;
                        line_idx += 1;
                    }
                    let y_base = origin[1] + line_idx as f32 * line_h;
                    let (dx, dy) = match sp.effect {
                        RichTextEffect::Wave => {
                            (0.0, (elapsed_sec * 6.0 + char_index as f32 * 0.45).sin() * 2.5)
                        }
                        RichTextEffect::Shake => (
                            (elapsed_sec * 24.0 + char_index as f32 * 1.7).sin() * 1.4,
                            (elapsed_sec * 29.0 + char_index as f32 * 2.3).cos() * 1.4,
                        ),
                        RichTextEffect::None => (0.0, 0.0),
                    };
                    let gx = origin[0] + pen_x + dx;
                    let gy = y_base + dy;
                    out.glyphs.push(PositionedRichGlyph {
                        ch,
                        x: gx,
                        y: gy,
                        advance: adv,
                        color: sp.color,
                        bold: sp.bold,
                        italic: sp.italic,
                        effect: sp.effect,
                        url: sp.url.clone(),
                        char_index,
                    });
                    push_url_segment(&sp.url, origin[0] + pen_x, y_base, adv, line_h);
                    pen_x += adv;
                    char_index += 1;
                }
                let _ = line_y;
            }
            TokenKind::CharChunk(ch, sp) => {
                let adv = measure_char(ch);
                if ch == ' ' && pen_x == 0.0 {
                    char_index += 1;
                    continue;
                }
                if ch != ' ' && pen_x > 0.0 && pen_x + adv > max_w {
                    pen_x = 0.0;
                    line_idx += 1;
                }
                let y_base = origin[1] + line_idx as f32 * line_h;
                let (dx, dy) = match sp.effect {
                    RichTextEffect::Wave => {
                        (0.0, (elapsed_sec * 6.0 + char_index as f32 * 0.45).sin() * 2.5)
                    }
                    RichTextEffect::Shake => (
                        (elapsed_sec * 24.0 + char_index as f32 * 1.7).sin() * 1.4,
                        (elapsed_sec * 29.0 + char_index as f32 * 2.3).cos() * 1.4,
                    ),
                    RichTextEffect::None => (0.0, 0.0),
                };
                out.glyphs.push(PositionedRichGlyph {
                    ch,
                    x: origin[0] + pen_x + dx,
                    y: y_base + dy,
                    advance: adv,
                    color: sp.color,
                    bold: sp.bold,
                    italic: sp.italic,
                    effect: sp.effect,
                    url: sp.url.clone(),
                    char_index,
                });
                push_url_segment(&sp.url, origin[0] + pen_x, y_base, adv, line_h);
                pen_x += adv;
                char_index += 1;
            }
        }
    }

    out.line_count = if out.glyphs.is_empty() && out.images.is_empty() {
        0
    } else {
        line_idx + 1
    };
    out.total_height = out.line_count as f32 * line_h;
    out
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

    #[test]
    fn bbcode_url_and_img_parsing() {
        let spans = parse_bbcode(
            "See [img=coin:18x18] [url=quest:elder][color=#66CCFF]风栖任务[/color][/url]!",
            [1.0; 4],
            30.0,
        );
        assert_eq!(spans[1].inline_img.as_ref().unwrap().key, "coin");
        assert_eq!(spans[1].inline_img.as_ref().unwrap().width, 18.0);
        assert_eq!(spans[3].url.as_deref(), Some("quest:elder"));
        assert_eq!(spans[3].text, "风栖任务");
        assert!(spans[4].url.is_none());
    }

    #[test]
    fn richtext_layout_word_and_cjk_wrap() {
        let spans = parse_bbcode(
            "Welcome farmer! 风栖桃源春耕已经开始，请前往[url=quest:elder]村长广场[/url]报道。",
            [1.0; 4],
            30.0,
        );
        let layout = layout_rich_text(&spans, [20.0, 40.0], 220.0, 26.0, 0.25, |ch| {
            if is_cjk_char(ch) {
                20.0
            } else {
                10.0
            }
        });
        assert!(layout.line_count >= 2, "expected wrapped lines, got {}", layout.line_count);
        assert!(!layout.url_rects.is_empty());
        let first_url = &layout.url_rects[0];
        let hit = layout.hit_test_url([
            first_url.rect[0] + first_url.rect[2] * 0.5,
            first_url.rect[1] + first_url.rect[3] * 0.5,
        ]);
        assert_eq!(hit, Some("quest:elder"));
        assert!(layout.hit_test_url([0.0, 0.0]).is_none());
    }

    #[test]
    fn i18n_tr_n_pluralization() {
        let mut i18n = I18nTable::new("en");
        i18n.load_json(
            "en",
            r#"{"crop_one":"Harvested {count} {item}.","crop_other":"Harvested {count} {item}s."}"#,
        )
        .unwrap();
        assert_eq!(
            i18n.tr_n("crop_one", "crop_other", 1, &[("item", "turnip")]),
            "Harvested 1 turnip."
        );
        assert_eq!(
            i18n.tr_n("crop_one", "crop_other", 5, &[("item", "turnip")]),
            "Harvested 5 turnips."
        );
    }
}
