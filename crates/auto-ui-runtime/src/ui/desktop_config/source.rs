//! The settings daemon and desktop both read static Atom. AtomParser does not
//! expose spans, so retain the source offsets of root property values as well.
//! Field names, values and their insertion order come from the parsed node.

use std::io;
use std::ops::Range;
use std::path::Path;
use std::sync::LazyLock;

use auto_atom::{Atom, AtomParser};
use auto_val::{AtomSource, Node, Value};
use regex::Regex;

use super::{config_from_root, DesktopConfig};

// Keep the punctuation separate so dropping an optional field preserves
// comments between its tokens. Only the value span is used for replacements.
struct Field {
    key: Range<usize>,
    colon: Range<usize>,
    value: Range<usize>,
    comma: Option<Range<usize>>,
}

pub(super) struct ConfigFile {
    text: String,
    root: Node,
    // First token after each root-level colon, in Node's insertion order.
    // Only scalar values can be edited this way.
    fields: Vec<Field>,
    close: usize,
}

fn invalid(reason: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason.to_owned())
}

// Keep quoted strings and comments opaque, including escaped delimiters.
// The last alternative matches a single punctuation or invalid character.
// AtomParser, below, checks the grammar of the entire document.
static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?xs)
        //[^\n]* | \#[^\n]* | /\* .*? \*/
        | "(?:[^"\\]|\\.)*" | '(?:[^'\\]|\\.)*'
        | \s+ | [_\p{Alphabetic}][_\p{Alphabetic}\p{Number}-]*
        | [+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[Ee][+-]?[0-9]+)?
        | ."#,
    )
    .unwrap()
});

impl ConfigFile {
    pub(super) fn from_text(text: String) -> io::Result<Self> {
        let mut source = String::with_capacity(text.len());
        let mut depth = 0usize;
        let mut close = None;
        let mut fields = Vec::new();
        let mut previous = 0..0;
        let mut pending: Option<(Range<usize>, Range<usize>)> = None;
        for token in TOKEN.find_iter(&text) {
            let raw = token.as_str();
            if raw.starts_with('#') || raw.starts_with("//") || raw.starts_with("/*") {
                // Legacy # comments are desktop-specific. Never rewrite the file.
                source.push(' ');
                continue;
            }
            if raw.starts_with(char::is_whitespace) {
                source.push_str(raw);
                continue;
            }
            if matches!(raw, "\"" | "'" | "/") {
                return Err(invalid("unclosed config string or comment"));
            }

            let field = pending.take().map(|(key, colon)| {
                let name = &text[key.clone()];
                fields.push(Field {
                    key,
                    colon,
                    value: token.range(),
                    comma: None,
                });
                name
            });
            match raw {
                "{" | "[" | "(" => depth += 1,
                "}" | "]" | ")" => {
                    depth = depth
                        .checked_sub(1)
                        .ok_or_else(|| invalid("unexpected delimiter"))?;
                    if depth == 0 && raw == "}" {
                        close = Some(token.start());
                    }
                }
                ":" if depth == 1 => pending = Some((previous.clone(), token.range())),
                "," if depth == 1 => {
                    if let Some(last) = fields.last_mut().filter(|f| f.value == previous) {
                        last.comma = Some(token.range());
                    }
                }
                _ => {}
            }
            previous = token.range();

            if raw.starts_with('\'') {
                // Older hand-written configs also accepted single-quoted literals.
                let literal = raw[1..raw.len() - 1].replace("\\'", "'");
                source.push_str(&Value::str(literal).to_at_source());
            } else if field == Some("theme_rev")
                && raw.parse::<u64>().is_ok_and(|r| r > i32::MAX as u64)
            {
                // Static Atom integers are i32, the persisted revision is u64.
                source.push_str(&Value::str(raw).to_at_source());
            } else {
                source.push_str(raw);
            }
        }
        if depth != 0
            || !source
                .trim_start()
                .strip_prefix("desktop")
                .is_some_and(|s| s.trim_start().starts_with('{'))
        {
            return Err(invalid("expected a complete desktop block"));
        }
        let Atom::Node(root) = AtomParser::parse(&source).map_err(|e| invalid(&e.to_string()))?
        else {
            return Err(invalid("invalid desktop config"));
        };
        Ok(Self {
            text,
            root,
            fields,
            close: close.ok_or_else(|| invalid("missing desktop block"))?,
        })
    }

    pub(super) fn read(path: &Path) -> io::Result<Self> {
        Self::from_text(std::fs::read_to_string(path)?)
    }

    pub(super) fn config(&self) -> DesktopConfig {
        config_from_root(&self.root)
    }

    /// Preserve even comments between key, colon and value. Check the full
    /// resulting tree against the requested change before the atomic write.
    pub(super) fn update(mut self, edits: &[(&str, Option<Value>)]) -> io::Result<String> {
        if self.fields.len() != self.root.body_props_iter().count() {
            // Node folds duplicate keys. Never guess which source value to edit.
            return Err(invalid("ambiguous desktop config fields"));
        }
        let newline = if self.text.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let mut insert = String::new();
        let mut replacements = Vec::new();
        let mut expected = self.root.props_clone();
        for (key, value) in edits {
            let existing = self
                .root
                .body_props_iter()
                .enumerate()
                .find(|(_, (k, _))| k.name() == Some(*key));
            if let Some((index, (_, old))) = existing {
                if matches!(old, Value::Node(_) | Value::Obj(_) | Value::Array(_)) {
                    return Err(invalid("expected a scalar config field"));
                }
                let field = &self.fields[index];
                if let Some(value) = value {
                    if old != value {
                        replacements.push((field.value.clone(), value.to_at_source()));
                    }
                } else {
                    for range in [&field.key, &field.colon, &field.value]
                        .into_iter()
                        .chain(field.comma.iter())
                    {
                        replacements.push((range.clone(), String::new()));
                    }
                }
            } else if let Some(value) = value {
                if insert.is_empty() && !self.text[..self.close].ends_with('\n') {
                    insert.push_str(newline);
                }
                insert.push_str(&format!("    {key} : {}{newline}", value.to_at_source()));
            }
            if let Some(value) = value {
                expected.set(*key, value.clone());
            } else {
                expected.remove(*key);
            }
        }
        self.text.insert_str(self.close, &insert);
        replacements.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
        for (range, literal) in replacements {
            self.text.replace_range(range, &literal);
        }
        let checked = Self::from_text(self.text)?;
        if checked.root.props_clone() != expected
            || !checked.root.kids_iter().eq(self.root.kids_iter())
        {
            return Err(invalid("config edit would change unrelated fields"));
        }
        Ok(checked.text)
    }
}
