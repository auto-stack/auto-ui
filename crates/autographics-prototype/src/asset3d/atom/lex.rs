//! Bounded lexical adapter for the static Atom parser. Preserve numbers out of
//! band because its integer representation is i32. The parser owns the AST.
use serde_json::Number;
use std::collections::BTreeSet;

const MAX_DEPTH: usize = 64;
const MAX_TOKENS: usize = 262_144;

struct Scope {
    end: char,
    keys: BTreeSet<String>,
}

enum Token {
    Mark(char),
    Text(String),
    Word(String),
    Number(Number),
}

#[derive(Clone, Copy, PartialEq)]
enum Previous {
    Mark(char),
    Bare,
    Value,
}

/// Return Atom source plus the exact numeric values addressed by its integer tokens.
pub(super) fn prepare(input: &str) -> Result<(String, Vec<Number>), String> {
    use Previous::{Bare, Mark, Value};
    if input.len() > 2 * 1024 * 1024 {
        return Err("Atom input exceeds 2 MiB".into());
    }
    let mut lex = Lexer { input, at: 0 };
    let mut out = String::with_capacity(input.len());
    let mut numbers = Vec::new();
    let mut stack: Vec<Scope> = Vec::new();
    let mut arguments = None;
    let mut previous = Mark(' ');
    for count in 0..=MAX_TOKENS {
        lex.space()?;
        let Some(ch) = lex.peek() else {
            if !stack.is_empty() {
                return Err(lex.error("unterminated group"));
            }
            if out.is_empty() {
                return Err(lex.error("empty document"));
            }
            return Ok((out, numbers));
        };
        if count == MAX_TOKENS {
            break;
        }
        let at = lex.at;
        let token = match ch {
            '{' | '}' | '[' | ']' | '(' | ')' | ',' | ':' => {
                lex.bump();
                Token::Mark(ch)
            }
            '"' | '\'' => Token::Text(lex.string(ch)?),
            '+' | '-' | '.' | '0'..='9' => Token::Number(lex.number()?),
            _ if ch.is_alphabetic() || matches!(ch, '_' | '$' | '\\') => Token::Word(lex.word()?),
            _ => return Err(lex.error("unexpected character in static data")),
        };
        let after = lex.at;
        lex.space()?;
        let next = lex.peek();
        let key = next == Some(':') && !matches!(token, Token::Mark(_));
        let starts = !matches!(token, Token::Mark(_)) || matches!(ch, '{' | '[');
        let body = ch == '{' && previous == Mark(')');
        let call = matches!(ch, '(' | '{') && previous == Bare;
        if ch == '(' && !call {
            return Err(lex.at_error(at, "expected a node name before '('"));
        }
        // Named arguments and body properties occupy a single property table.
        // The official parser stores every positional argument under "".
        if let Some(scope) = stack.last_mut() {
            if key {
                let name = match &token {
                    Token::Word(s) | Token::Text(s) => s,
                    _ => return Err(lex.at_error(at, "expected a string key")),
                };
                if !scope.keys.insert(name.clone()) {
                    return Err(lex.at_error(at, &format!("duplicate key '{name}'")));
                }
            } else if scope.end == ')'
                && starts
                && previous != Mark(':')
                && !call
                && !body
                && !scope.keys.insert(String::new())
            {
                return Err(lex.at_error(at, "multiple positional arguments in one node"));
            }
        }
        let args = arguments.take();
        previous = match token {
            Token::Mark(mark) => {
                match mark {
                    '(' | '[' | '{' => {
                        if stack.len() >= MAX_DEPTH {
                            return Err(lex.at_error(at, "nesting exceeds 64 levels"));
                        }
                        let end = match mark {
                            '(' => ')',
                            '[' => ']',
                            _ => '}',
                        };
                        let keys = if body {
                            args.unwrap_or_default()
                        } else {
                            BTreeSet::new()
                        };
                        stack.push(Scope { end, keys });
                    }
                    ')' | ']' | '}' => {
                        let scope = stack
                            .pop()
                            .filter(|s| s.end == mark)
                            .ok_or_else(|| lex.at_error(at, "unmatched closing delimiter"))?;
                        if mark == ')' {
                            arguments = Some(scope.keys);
                        }
                    }
                    _ => (),
                }
                out.push(mark);
                Mark(mark)
            }
            Token::Number(value) => {
                out.push_str(&numbers.len().to_string());
                numbers.push(value);
                Value
            }
            Token::Text(value) => {
                quote(&mut out, &value);
                Value
            }
            Token::Word(word) if key => {
                quote(&mut out, &word);
                Value
            }
            Token::Word(word) => {
                if matches!(word.as_str(), "NaN" | "Infinity" | "inf") || word.contains('$') {
                    return Err(lex.at_error(at, "invalid bare value"));
                }
                out.push_str(&word);
                if matches!(word.as_str(), "true" | "false" | "null" | "nil") {
                    Value
                } else {
                    Bare
                }
            }
        };
        if let Some(c) = next {
            let continuation =
                (previous == Bare && matches!(c, '(' | '{')) || (previous == Mark(')') && c == '{');
            if matches!(previous, Bare | Value | Mark(')' | ']' | '}'))
                && !continuation
                && !matches!(c, ',' | ':' | ')' | ']' | '}')
            {
                if lex.at == after {
                    return Err(lex.error("missing separator"));
                }
                out.push(',');
            }
        }
    }
    Err("Atom token budget exceeded".into())
}

fn quote(out: &mut String, value: &str) {
    out.push('"');
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
    out.push('"');
}

struct Lexer<'a> {
    input: &'a str,
    at: usize,
}

impl Lexer<'_> {
    fn rest(&self) -> &str {
        &self.input[self.at..]
    }
    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }
    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += c.len_utf8();
        Some(c)
    }
    fn at_error(&self, at: usize, message: &str) -> String {
        let prefix = &self.input[..at];
        let line = 1 + prefix.matches('\n').count();
        let col = 1 + prefix.rsplit('\n').next().unwrap_or("").chars().count();
        format!("Atom {line}:{col}: {message}")
    }
    fn error(&self, message: &str) -> String {
        self.at_error(self.at, message)
    }

    fn space(&mut self) -> Result<(), String> {
        loop {
            if self
                .peek()
                .is_some_and(|c| c.is_whitespace() || c == '\u{feff}')
            {
                self.bump();
            } else if self.rest().starts_with("//") {
                self.at += self
                    .rest()
                    .find(['\n', '\r', '\u{2028}', '\u{2029}'])
                    .unwrap_or(self.rest().len());
            } else if self.rest().starts_with("/*") {
                let size = self.rest()[2..]
                    .find("*/")
                    .ok_or_else(|| self.error("unterminated block comment"))?;
                self.at += size + 4;
            } else {
                return Ok(());
            }
        }
    }

    fn hex(&mut self, n: usize) -> Result<u32, String> {
        let mut v = 0;
        for _ in 0..n {
            let d = self
                .bump()
                .and_then(|c| c.to_digit(16))
                .ok_or_else(|| self.error("invalid hex escape"))?;
            v = v * 16 + d;
        }
        Ok(v)
    }
    fn unicode(&mut self) -> Result<char, String> {
        let mut code = self.hex(4)?;
        if (0xd800..=0xdbff).contains(&code) {
            if !self.rest().starts_with("\\u") {
                return Err(self.error("missing low surrogate"));
            }
            self.at += 2;
            let low = self.hex(4)?;
            if !(0xdc00..=0xdfff).contains(&low) {
                return Err(self.error("invalid low surrogate"));
            }
            code = 0x10000 + ((code - 0xd800) << 10) + (low - 0xdc00);
        }
        char::from_u32(code).ok_or_else(|| self.error("invalid Unicode scalar"))
    }
    fn string(&mut self, delimiter: char) -> Result<String, String> {
        self.bump();
        let mut text = String::new();
        while let Some(c) = self.bump() {
            if c == delimiter {
                return Ok(text);
            }
            if c == '\\' {
                let escaped = match self.bump() {
                    Some(c @ ('\'' | '"' | '\\' | '/')) => c,
                    Some('n') => '\n',
                    Some('t') => '\t',
                    Some('r') => '\r',
                    Some('b') => '\x08',
                    Some('v') => '\x0b',
                    Some('f') => '\x0c',
                    Some('0') if !self.peek().is_some_and(|c| c.is_ascii_digit()) => '\0',
                    Some('x') => self.hex(2)? as u8 as char,
                    Some('u') => self.unicode()?,
                    Some('\r') => {
                        if self.peek() == Some('\n') {
                            self.bump();
                        }
                        continue;
                    }
                    Some('\n' | '\u{2028}' | '\u{2029}') => continue,
                    _ => return Err(self.error("invalid string escape")),
                };
                text.push(escaped);
            } else if c == '\n' || c == '\r' {
                return Err(self.error("unescaped newline in string"));
            } else {
                text.push(c);
            }
        }
        Err(self.error("unterminated string"))
    }
    fn word(&mut self) -> Result<String, String> {
        let mut text = String::new();
        while let Some(c) = self.peek() {
            let escaped = c == '\\';
            let value = if escaped {
                if !self.rest().starts_with("\\u") {
                    return Err(self.error("invalid identifier escape"));
                }
                self.at += 2;
                self.unicode()?
            } else {
                c
            };
            if !value.is_alphabetic()
                && !matches!(value, '_' | '$')
                && (text.is_empty() || !(value.is_alphanumeric() || value == '-'))
            {
                if escaped {
                    return Err(self.error("invalid escaped identifier"));
                }
                break;
            }
            if !escaped {
                self.bump();
            }
            text.push(value);
        }
        Ok(text)
    }
    fn number(&mut self) -> Result<Number, String> {
        let start = self.at;
        while self
            .peek()
            .is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        {
            self.bump();
        }
        let raw = &self.input[start..self.at];
        // Retain identical rounding and signed zero for the canonical JSON path.
        if let Ok(n) = serde_json::from_str::<Number>(raw) {
            return Ok(n);
        }
        let digits = raw.strip_prefix(['+', '-']).unwrap_or(raw);
        let invalid = || self.at_error(start, "invalid or non-finite number");
        if let Some(hex) = digits
            .strip_prefix("0x")
            .or_else(|| digits.strip_prefix("0X"))
        {
            if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(invalid());
            }
            let n = u64::from_str_radix(hex, 16).map_err(|_| invalid())?;
            return if raw.starts_with('-') {
                i64::try_from(-i128::from(n))
                    .map(Number::from)
                    .map_err(|_| invalid())
            } else {
                Ok(n.into())
            };
        }
        if digits.starts_with(['+', '-'])
            || (digits.starts_with('0') && digits.as_bytes().get(1).is_some_and(u8::is_ascii_digit))
        {
            return Err(invalid());
        }
        if raw.contains(['.', 'e', 'E']) {
            Number::from_f64(raw.parse().map_err(|_| invalid())?).ok_or_else(invalid)
        } else if raw.starts_with('-') {
            raw.parse::<i64>().map(Number::from).map_err(|_| invalid())
        } else {
            digits
                .parse::<u64>()
                .map(Number::from)
                .map_err(|_| invalid())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_literals_and_comments() {
        let src = r#"world(version:1) {
            // braces inside comments do not close the node }
            seed:0xFFFFFFFF
            a: [+.5 -0X10 1. -.25e+1, 12345678901234567,]
            entity(a) { type: model } /* hi */ entity('b') {}
        }"#;
        let (text, numbers) = prepare(src).unwrap();
        assert_eq!(
            text,
            r#"world("version":0){"seed":1,"a":[2,3,4,5,6,],entity(a){"type":model},entity("b"){}}"#
        );
        assert_eq!(numbers[0].as_u64(), Some(1));
        assert_eq!(numbers[1].as_u64(), Some(u32::MAX as u64));
        assert_eq!(numbers[2].as_f64(), Some(0.5));
        assert_eq!(numbers[3].as_i64(), Some(-16));
        assert_eq!(numbers[4].as_f64(), Some(1.0));
        assert_eq!(numbers[5].as_f64(), Some(-2.5));
        assert_eq!(numbers[6].as_u64(), Some(12_345_678_901_234_567));
        for raw in ["-0", "0.1168047233161283", "1e-29", "4.100000000000001"] {
            assert_eq!(
                prepare(raw).unwrap().1[0],
                serde_json::from_str::<Number>(raw).unwrap()
            );
        }
        assert_eq!(prepare("{'':1}").unwrap().0, r#"{"":0}"#);
    }

    #[test]
    fn decode_then_requote_strings_for_atom() {
        let src = r#"{\u0061:'\x41\u4e2d\ud83d\ude80\/\'"' b:"// literal\n\t\"\\"
            '中文': 'first\
second'}"#;
        let (text, nums) = prepare(src).unwrap();
        assert!(nums.is_empty());
        assert_eq!(
            text,
            r#"{"a":"A中🚀/'\"","b":"// literal\n\t\"\\","中文":"firstsecond"}"#
        );
    }

    #[test]
    fn reject_lossy_duplicates_before_parser_insertion() {
        for s in [
            r#"{a:1,"\u0061":2}"#,
            r#"n(foo:3){'foo':4}"#,
            r#"n(\u0061:1, a:2)"#,
            r#"n("one",tag:ok,'two')"#,
            r#"n(one) { "": 2 }"#,
            r#"n([1],{k:true})"#,
        ] {
            assert!(prepare(s).is_err(), "{s}");
        }
        assert!(prepare("n(x:1) { child(x:2) {} child(x:3) {} }").is_ok());
    }

    #[test]
    fn malformed_input_and_depth_limit() {
        for s in [
            "{x:1+2}",
            "{x:1 + 2}",
            "{x:++1}",
            "[0x]",
            "[01]",
            "[NaN]",
            "[Infinity]",
            "[-Infinity]",
            "[1e999]",
            "[1.2.3]",
            "[2u32]",
            "/* no end",
            "{} /*",
            "{x:#{y}}",
            "{x:(a)}",
            r#"["\ud800"]"#,
            r#"['\uDC00']"#,
            r#"['\xGG']"#,
            r#"['\uD800\u0000']"#,
            r#"['a'1]"#,
            "[}",
            "n(1",
            "n {",
        ] {
            assert!(prepare(s).is_err(), "{s}");
        }
        let deep = |n| format!("{}0{}", "[".repeat(n), "]".repeat(n));
        assert!(prepare(&deep(64)).is_ok());
        assert!(prepare(&deep(65)).is_err());
    }
}
