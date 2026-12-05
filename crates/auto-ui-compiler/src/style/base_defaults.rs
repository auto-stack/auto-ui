//! PLAN-132：受检产品入口的基础控件默认样式——单一事实源。
//!
//! 设计语义：ACE Vue 受检渲染器（`ace_package_sfc::checked_widget_view.js`）
//! 与 AGE/AV Iced 投影（`ace_node_desktop::package_view` 与 `widgets`）此前
//! 各自手写默认值（h1：Vue 无 / Iced `text-2xl font-semibold`；代码块：Vue
//! 无 / Iced `font-mono bg-muted p-2`），两端观感分叉。本表把"未写
//! style/class 时每个标签得到什么"收敛到一处：Iced 臂经 [`super::Style::parse`]
//! 消费同一类串，Vue 臂经 [`render_defaults_js`] 注入生成物。
//!
//! 取值来源：Design 22（`docs/design/autoui/base-styles-and-visual-parity.md`
//! §2 排版、§3 表单、§4 容器）与旧 Vue 生成器的现行实值（`ui_gen::vue`
//! `style_helpers` 的 row/col `gap-4`、`text|p` muted）。按钮 variant/size
//! 复用 [`super::variants`]（PLAN-571/080：裸按钮 chromeless）。
//!
//! 具名偏离（相对 Design 22 §2）：①标题色取 `text-foreground` 而非
//! `text-primary`。Auto 官方主题浅色档 `primary` 对背景只有 4.23:1，达不到
//! PLAN-132 AC-08 的 4.5:1；用户指定的旧版参考图里标题也是正文色。
//! ②标题不带 `mb-*`/`mt-*` 外边距：两端的垂直间距都由所在列的默认间距承担；
//! Iced 的文本元素不支持边距类（带上会丢字号），保留外边距会让同一行里
//! Vue 与 Iced 的标题错行。
//!
//! 消费方改动须同步更新 `docs/specs/ui/ace-base-style-parity.md` 的清单。

use std::collections::BTreeMap;

/// 一个标签在未写 `style`/`class` 时得到的默认类串。
pub struct TagDefault {
    pub tag: &'static str,
    pub classes: &'static str,
}

/// 基础控件的默认类表。顺序即清单顺序；`tag` 唯一（测试钉住）。
pub const TAG_DEFAULTS: &[TagDefault] = &[
    // —— 排版（Design 22 §2；标题色见模块注记的具名偏离）——
    TagDefault { tag: "h1", classes: "text-4xl font-bold tracking-tight text-foreground" },
    TagDefault { tag: "h2", classes: "text-3xl font-bold tracking-tight text-foreground" },
    TagDefault { tag: "h3", classes: "text-xl font-semibold text-foreground" },
    TagDefault { tag: "h4", classes: "text-lg font-semibold text-foreground" },
    TagDefault { tag: "h5", classes: "text-base font-semibold text-foreground" },
    TagDefault { tag: "h6", classes: "text-sm font-semibold text-foreground" },
    TagDefault { tag: "p", classes: "text-base leading-7 text-muted-foreground" },
    TagDefault { tag: "text", classes: "text-base leading-7 text-muted-foreground" },
    TagDefault { tag: "label", classes: "text-sm font-medium leading-none" },
    // —— 代码块：圆角边框 + muted 底（AC-08 默认边框可见）——
    TagDefault { tag: "codeblock", classes: "rounded-md border bg-muted p-4 font-mono text-sm text-foreground" },
    // —— 布局（Design 22 §4：row/col 默认 gap-4）——
    TagDefault { tag: "row", classes: "flex flex-row gap-4" },
    TagDefault { tag: "col", classes: "flex flex-col gap-4" },
    TagDefault { tag: "grid", classes: "grid gap-4" },
    // —— 表单（Design 22 §3）——
    TagDefault { tag: "input", classes: "w-full border border-input bg-background rounded-md px-3 py-2 text-sm text-foreground" },
    TagDefault { tag: "textarea", classes: "w-full border border-input bg-background rounded-md px-3 py-2 text-sm text-foreground min-h-20" },
    // 原生控件的选中色/进度填充用 accent-color 接到主题主色（浏览器默认是系统蓝/
    // 系统绿，与 Iced 自绘控件对不上）。
    TagDefault { tag: "checkbox", classes: "h-4 w-4 rounded border border-primary accent-primary" },
    TagDefault { tag: "slider", classes: "w-full accent-primary" },
    // —— 容器与展示 ——
    TagDefault { tag: "card", classes: "rounded-lg border bg-card p-4" },
    // 预览卡：示例区双向居中、留白充足（旧版参考：触发按钮位于预览区中央）。
    TagDefault { tag: "preview-card", classes: "flex flex-col items-center justify-center rounded-md border p-10 min-h-24" },
    TagDefault { tag: "separator", classes: "w-full h-px bg-border" },
    TagDefault { tag: "badge", classes: "inline-flex items-center rounded-full border px-2.5 py-0.5 text-xs font-semibold" },
    TagDefault { tag: "progress", classes: "h-2 w-full overflow-hidden rounded-full bg-primary/20 accent-primary" },
    // —— 表格：整表圆角边框，单元格内边距 + 下分隔线，表头 muted 底 ——
    TagDefault { tag: "table", classes: "w-full border rounded-md" },
    TagDefault { tag: "tr", classes: "flex flex-row" },
    TagDefault { tag: "th", classes: "text-sm font-medium text-left p-2 border-b bg-muted" },
    TagDefault { tag: "td", classes: "text-sm text-left p-2 border-b" },
    // —— PLAN-136：两端缺项的默认分支（承接 PLAN-132 r4 的计划外裁定）。
    // 结构控件（popover/tabs/tooltip）的默认行只覆盖外观；布局仍由既有投影
    // 承担（组件面 `widgets.rs` 的 overlay/tabs、包面 `package_view`）。——
    TagDefault { tag: "select", classes: "w-full border border-input bg-background rounded-md px-3 py-2 text-sm text-foreground" },
    TagDefault { tag: "switch", classes: "inline-flex items-center rounded-full border border-input bg-input px-3 py-1 text-sm text-foreground" },
    TagDefault { tag: "radio", classes: "h-4 w-4 rounded-full border border-primary accent-primary" },
    TagDefault { tag: "a", classes: "text-primary underline" },
    TagDefault { tag: "ul", classes: "flex flex-col gap-1 pl-6 list-disc" },
    TagDefault { tag: "popover", classes: "rounded-md border bg-background p-4 shadow-md text-foreground" },
    TagDefault { tag: "tabs", classes: "flex flex-col gap-2" },
    TagDefault { tag: "tooltip", classes: "rounded-md border bg-background px-3 py-1.5 text-xs text-foreground shadow-md" },
];

/// 未写 `style`/`class` 的标签的默认类串；不在表内的标签返回 `None`。
pub fn tag_default(tag: &str) -> Option<&'static str> {
    TAG_DEFAULTS.iter().find(|row| row.tag == tag).map(|row| row.classes)
}

/// 键盘焦点环（PLAN-132 AC-05）。可聚焦的控件在 `:focus-visible` 时显示主题
/// `ring` 色的两像素环，并去掉浏览器默认轮廓——默认轮廓是近黑的 1px
/// `outline: auto`，深色主题下落在深底上几乎不可见。只在键盘聚焦时出现，
/// 鼠标点击不显示（与组件库 Button/Input 的焦点合同一致）。
pub const FOCUS_RING: &str = "focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background";

/// 自带焦点环的标签：按钮与表单控件。
const FOCUSABLE: [&str; 7] = ["button", "input", "textarea", "checkbox", "slider", "select", "radio"];

/// 标签的焦点环类串；不聚焦的标签返回 `None`。
pub fn focus_ring(tag: &str) -> Option<&'static str> {
    FOCUSABLE.contains(&tag).then_some(FOCUS_RING)
}

/// 受检渲染器消费的形态：`{"button": "…", …}`（合法 JS 对象字面量）。
pub fn focus_ring_js() -> String {
    let mut out = String::from("{");
    for (index, tag) in FOCUSABLE.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str(&format!("
  {}: {}", js_string(tag), js_string(FOCUS_RING)));
    }
    out.push_str("
}");
    out
}

/// `button` 的默认类串：variant preset + size preset（PLAN-571/080 单一事实源）。
/// 裸按钮（无 variant/size）得到空串——外观完全归显式类。
pub fn button_default(variant: &str, size: &str) -> String {
    let preset = super::variants::button_variant_preset(variant);
    // 带 variant 的按钮不写 `size` 时取组件库的默认尺寸（h-10 px-4，shadcn
    // Button 的 default size）；裸按钮（无 variant）保持无尺寸预设。
    let default_sized = !preset.is_empty() && size.is_empty();
    let size_preset = if variant == "icon" && size.is_empty() {
        ""
    } else if default_sized {
        super::variants::button_size_preset("default")
    } else {
        super::variants::button_size_preset(size)
    };
    [preset, size_preset].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Vue 受检渲染器消费的形态：`{"tag": "classes", …}`（合法 JS 对象字面量）。
pub fn render_defaults_js() -> String {
    let rows: BTreeMap<&str, &str> = TAG_DEFAULTS.iter().map(|row| (row.tag, row.classes)).collect();
    let mut out = String::from("{");
    for (index, (tag, classes)) in rows.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str(&format!("\n  {}: {}", js_string(tag), js_string(classes)));
    }
    out.push_str("\n}");
    out
}

/// 类串里声明的 gap（逻辑像素），如 `gap-4` → 16；未声明返回 `None`。
/// Iced 的行/列没有 class 驱动的 gap，投影时转为 builder 的 `spacing`。
pub fn gap_px(classes: &str) -> Option<f32> {
    let token = classes.split_whitespace().find_map(|class| class.strip_prefix("gap-"))?;
    match token {
        "0" => Some(0.0),
        "px" => Some(1.0),
        "0.5" => Some(2.0),
        "1" => Some(4.0),
        "1.5" => Some(6.0),
        "2" => Some(8.0),
        "2.5" => Some(10.0),
        "3" => Some(12.0),
        "4" => Some(16.0),
        "5" => Some(20.0),
        "6" => Some(24.0),
        "8" => Some(32.0),
        _ => None,
    }
}

fn js_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_are_unique_and_non_empty() {
        let mut seen = std::collections::BTreeSet::new();
        for row in TAG_DEFAULTS {
            assert!(seen.insert(row.tag), "duplicate tag default `{}`", row.tag);
            assert!(!row.classes.trim().is_empty(), "empty default for `{}`", row.tag);
            assert_eq!(tag_default(row.tag), Some(row.classes));
        }
        assert_eq!(tag_default("button"), None, "buttons take variant presets, not a tag default");
        assert_eq!(tag_default("unknown-tag"), None);
    }

    /// 每一行都要能被 Iced 的类解析器消费，且没有类被静默丢弃——否则两端
    /// 又各说各话。
    #[test]
    fn every_row_survives_iced_style_parse() {
        for row in TAG_DEFAULTS {
            let (style, dropped) = super::super::Style::parse_reported(row.classes);
            let dropped: Vec<&str> = dropped.iter().map(String::as_str).collect();
            let parsed_all = style.classes.len() == row.classes.split_whitespace().count();
            assert!(dropped.is_empty() && parsed_all, "{}: dropped {dropped:?} from `{}`", row.tag, row.classes);
        }
    }

    #[test]
    fn focus_ring_covers_the_focusable_controls_only() {
        for tag in ["button", "input", "textarea", "checkbox", "slider", "select", "radio"] {
            let ring = super::focus_ring(tag).expect("a focusable tag owns a focus ring");
            assert!(ring.contains("focus-visible:ring-2 focus-visible:ring-ring"));
        }
        for tag in ["h1", "col", "card", "codeblock", "badge"] {
            assert_eq!(super::focus_ring(tag), None, "{tag} is not focusable");
        }
        assert_eq!(super::focus_ring_js().matches(super::FOCUS_RING).count(), 7, "one row per focusable tag");
    }

    #[test]
    fn focus_ring_js_has_no_double_commas() {
        let js = super::focus_ring_js();
        assert!(!js.contains(",,"), "focus_ring_js emitted double comma:\n{js}");
        assert!(js.starts_with('{') && js.ends_with('}'));
        assert_eq!(js.matches("focus-visible:outline-none").count(), super::FOCUSABLE.len());
        assert_eq!(js.matches("\",\"").count() + js.matches("\",\n").count(), super::FOCUSABLE.len() - 1);
    }

    #[test]
    fn button_default_follows_variant_table() {
        assert_eq!(button_default("", ""), "");
        assert_eq!(
            button_default("primary", ""),
            format!("{} h-10 px-4", super::super::variants::button_variant_preset("primary"))
        );
        assert_eq!(button_default("", "sm"), "h-9 px-3");
        assert_eq!(button_default("icon", ""), "h-7 w-7 px-0 py-0");
        assert_eq!(button_default("icon", "lg"), "h-7 w-7 px-0 py-0 h-11 px-8");
        assert!(button_default("outline", "default").starts_with("border border-input"));
    }

    #[test]
    fn defaults_js_is_a_plain_object_of_strings() {
        let js = render_defaults_js();
        assert!(js.starts_with('{') && js.ends_with('}'));
        assert!(js.contains("\n  \"h1\": \"text-4xl font-bold tracking-tight text-foreground\","));
        assert!(js.contains("\"codeblock\": \"rounded-md border bg-muted"));
        assert!(!js.contains("\\u"), "ascii-only defaults");
    }

    /// PLAN-136（AC-01）：PLAN-132 r4 列为计划外的八个缺项标签各有且仅有一行
    /// 默认规则；`table` 按计划 §10 的默认裁定不纳入。
    #[test]
    fn plan136_gap_tags_each_own_one_default_row() {
        for tag in ["select", "switch", "radio", "a", "ul", "popover", "tabs", "tooltip"] {
            assert_eq!(TAG_DEFAULTS.iter().filter(|row| row.tag == tag).count(), 1, "{tag} needs exactly one default row");
        }
        assert!(tag_default("select").unwrap().contains("border border-input"), "select shares the input chrome");
        assert!(tag_default("a").unwrap().contains("text-primary"), "links read in the accent color");
        assert!(tag_default("ul").unwrap().contains("pl-6"), "lists keep room for markers");
    }

    #[test]
    fn gap_px_reads_tailwind_scale() {
        assert_eq!(gap_px("flex flex-row gap-4"), Some(16.0));
        assert_eq!(gap_px("grid gap-2"), Some(8.0));
        assert_eq!(gap_px("grid"), None);
        assert_eq!(gap_px("w-full"), None);
    }
}
