//! Native desktop bindings for the editor registry. Arguments are Rust
//! expressions. Evaluate each once and never grant a missing editor a
//! successful mutation.

pub fn append_runtime(code: &mut String) {
    append_required_runtime(code, &Default::default());
}

/// Static handlers live in AC, so their editor imports can be absent from
/// the native view text. Keep exactly one runtime for the view and the host.
pub fn append_required_runtime(code: &mut String, imports: &std::collections::HashSet<String>) {
    if (!imports.is_empty() || code.contains("__native_editor_ops::"))
        && !code.contains("mod __native_editor_ops {")
    {
        let anchor = code.contains("__native_editor_ops::schedule_anchor_reveal(")
            || code.contains("__native_editor_ops::cancel_anchor_reveal(")
            // The static editor host binds the whole table, including
            // anchor and outline slots even for plain text.
            || !imports.is_empty()
            || code.contains("__native_editor_ops::drain_anchor(");
        let outline = code.contains("__native_editor_ops::extract_outline(")
            || !imports.is_empty()
            || code.contains("__native_editor_ops::resolve_anchor(");
        let rich = code.contains("__native_editor_ops::rich_view(");
        code.push_str("\nmod __native_editor_ops {\n");
        code.push_str(include_str!("editor_bridge.rs"));
        if outline {
            code.push('\n');
            code.push_str(include_str!("editor_outline.rs"));
        }
        if anchor {
            code.push('\n');
            code.push_str(include_str!("editor_anchor.rs"));
        }
        if rich {
            code.push('\n');
            code.push_str(include_str!("editor_lossless.rs"));
        }
        code.push_str("\n}\n");
    }
}

pub(super) fn lower(name: &str, args: &[String]) -> Option<String> {
    // A string operand is borrowed for this call. Integer offsets are in
    // Unicode scalar values and can come from either i32 or i64 emitters.
    let operation = name.strip_prefix("code_editor_")?;
    if args.is_empty() && matches!(operation, "read_mode_copy" | "read_mode_select_all") {
        return Some(format!(
            "auto_ui_runtime::ui::autodown_editor::core::{operation}()"
        ));
    }
    let params = match operation {
        "parse_json" | "focus" | "get_selection" | "view_snapshot" => "s",
        "replace_range" => "siis",
        "replace_batch" => "ss",
        "set_find_highlights" | "view_restore" | "extract_outline" => "ssi",
        "resolve_anchor" => "ssis",
        "schedule_anchor_reveal" => "ississiiiis",
        "cancel_anchor_reveal" => "",
        "reveal_range" => "siib",
        _ => return None,
    };
    if params.len() != args.len() {
        return None;
    }
    let arguments = args
        .iter()
        .zip(params.bytes())
        .map(|(arg, formal)| match formal {
            b's' => format!("&({arg})"),
            b'i' => format!("i64::from({arg})"),
            b'b' => format!("({arg})"),
            _ => unreachable!(),
        })
        .collect::<Vec<_>>()
        .join(", ");
    Some(format!("__native_editor_ops::{operation}({arguments})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bindings_are_typed_and_only_present_when_needed() {
        let args = ["k()", "a()", "b()", "insert()"].map(str::to_string);
        let mut src = lower("code_editor_replace_range", &args).unwrap();
        assert_eq!(src,"__native_editor_ops::replace_range(&(k()), i64::from(a()), i64::from(b()), &(insert()))");
        assert_eq!(lower("code_editor_replace_range", &args[..3]), None);
        assert_eq!(lower("code_editor_invalid", &args), None);
        append_runtime(&mut src);
        append_runtime(&mut src);
        assert_eq!(src.matches("mod __native_editor_ops {").count(), 1);
        assert!(!src.contains("mod document_outline"));
        assert!(!src.contains("fn schedule_anchor_reveal("));
        let mut empty = String::new();
        append_runtime(&mut empty);
        assert_eq!(empty, "");
    }

    #[test]
    fn anchors_and_outlines_are_only_included_on_demand() {
        let mut outline = lower(
            "code_editor_extract_outline",
            &["s()", "fmt()", "rev()"].map(str::to_owned),
        )
        .unwrap();
        append_runtime(&mut outline);
        assert!(outline.contains("mod document_outline"));
        assert!(!outline.contains("fn schedule_anchor_reveal("));
        let mut anchor = lower("code_editor_cancel_anchor_reveal", &[]).unwrap();
        append_runtime(&mut anchor);
        assert!(anchor.contains("fn schedule_anchor_reveal("));
        assert_eq!(
            lower("code_editor_read_mode_copy", &[]).unwrap(),
            "auto_ui_runtime::ui::autodown_editor::core::read_mode_copy()"
        );
    }
}
