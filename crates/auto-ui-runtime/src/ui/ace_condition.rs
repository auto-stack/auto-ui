//! PLAN-120：`actions` 条目的 `enabled_if` / `checked_if` 对合并根状态求值。
//!
//! 支持字段读（`.store.x`、`.x`、`x`）、整数与布尔字面量、比较、`&&`/`||`/`!`
//! 与括号。读不到的字段或认不出的式子返回 `None`，调用方按禁用处理。

use super::ace_actions::Registry;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Value {
    Int(i32),
    Bool(bool),
    Str(String),
}

impl Value {
    fn truth(&self) -> Option<bool> {
        match self {
            Self::Int(value) => Some(*value != 0),
            Self::Bool(value) => Some(*value),
            Self::Str(_) => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Field(String),
    Int(i32),
    Bool(bool),
    Op(&'static str),
}

fn ident(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn tokenize(expression: &str) -> Option<Vec<Token>> {
    let bytes = expression.as_bytes();
    let (mut tokens, mut i) = (Vec::new(), 0);
    while i < bytes.len() {
        let two = bytes.get(i + 2..).is_some(); // 仅用于界定切片长度
        let _ = two;
        match bytes[i] {
            b' ' | b'\t' | b'\n' | b'\r' => i += 1,
            b'&' if bytes.get(i + 1) == Some(&b'&') => {
                tokens.push(Token::Op("&&"));
                i += 2;
            }
            b'|' if bytes.get(i + 1) == Some(&b'|') => {
                tokens.push(Token::Op("||"));
                i += 2;
            }
            b'>' | b'<' | b'!' | b'=' => {
                let doubled = bytes.get(i + 1) == Some(&b'=');
                let op: &'static str = match (bytes[i], doubled) {
                    (b'>', true) => ">=",
                    (b'>', false) => ">",
                    (b'<', true) => "<=",
                    (b'<', false) => "<",
                    (b'=', true) => "==",
                    (b'!', true) => "!=",
                    (b'!', false) => "!",
                    _ => return None,
                };
                tokens.push(Token::Op(op));
                i += usize::from(doubled) + 1;
            }
            b'(' => {
                tokens.push(Token::Op("("));
                i += 1;
            }
            b')' => {
                tokens.push(Token::Op(")"));
                i += 1;
            }
            b'.' => {
                let start = i + 1;
                i = start;
                while i < bytes.len() && (ident(bytes[i]) || bytes[i] == b'.') {
                    i += 1;
                }
                if i == start {
                    return None;
                }
                tokens.push(Token::Field(expression[start..i].to_string()));
            }
            byte if byte.is_ascii_digit() => {
                let start = i;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
                tokens.push(Token::Int(expression[start..i].parse().ok()?));
            }
            byte if ident(byte) => {
                let start = i;
                while i < bytes.len() && ident(bytes[i]) {
                    i += 1;
                }
                match &expression[start..i] {
                    "true" => tokens.push(Token::Bool(true)),
                    "false" => tokens.push(Token::Bool(false)),
                    name => tokens.push(Token::Field(name.to_string())),
                }
            }
            _ => return None,
        }
    }
    Some(tokens)
}

struct Parser<'a, F> {
    tokens: &'a [Token],
    at: usize,
    field: &'a F,
}

impl<F: Fn(&str) -> Option<Value>> Parser<'_, F> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }

    fn eat(&mut self, op: &'static str) -> bool {
        if self.peek() == Some(&Token::Op(op)) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn or(&mut self) -> Option<Value> {
        let mut left = self.and()?;
        while self.eat("||") {
            let right = self.and()?;
            left = Value::Bool(left.truth()? || right.truth()?);
        }
        Some(left)
    }

    fn and(&mut self) -> Option<Value> {
        let mut left = self.compare()?;
        while self.eat("&&") {
            let right = self.compare()?;
            left = Value::Bool(left.truth()? && right.truth()?);
        }
        Some(left)
    }

    fn compare(&mut self) -> Option<Value> {
        let left = self.unary()?;
        let op = match self.peek() {
            Some(Token::Op(op)) if matches!(*op, ">" | ">=" | "<" | "<=" | "==" | "!=") => *op,
            _ => return Some(left),
        };
        self.at += 1;
        let right = self.unary()?;
        // 两侧同类才可比：数值对数值（布尔按 0/1），或字符串对字符串。
        let (left, right) = match (&left, &right) {
            (Value::Int(left), Value::Int(right)) => (*left as f64, *right as f64),
            (Value::Bool(left), Value::Bool(right)) => (f64::from(*left), f64::from(*right)),
            (Value::Int(left), Value::Bool(right)) | (Value::Bool(right), Value::Int(left)) => {
                (*left as f64, f64::from(*right))
            }
            _ => {
                return match op {
                    "==" => Some(Value::Bool(left == right)),
                    "!=" => Some(Value::Bool(left != right)),
                    _ => None,
                };
            }
        };
        Some(Value::Bool(match op {
            "==" => left == right,
            "!=" => left != right,
            ">" => left > right,
            ">=" => left >= right,
            "<" => left < right,
            "<=" => left <= right,
            _ => return None,
        }))
    }

    fn unary(&mut self) -> Option<Value> {
        if self.eat("!") {
            return Some(Value::Bool(!self.unary()?.truth()?));
        }
        self.atom()
    }

    fn atom(&mut self) -> Option<Value> {
        match self.peek()? {
            Token::Int(value) => {
                let value = *value;
                self.at += 1;
                Some(Value::Int(value))
            }
            Token::Bool(value) => {
                let value = *value;
                self.at += 1;
                Some(Value::Bool(value))
            }
            Token::Field(name) => {
                let name = name.clone();
                self.at += 1;
                (self.field)(&name)
            }
            Token::Op("(") => {
                self.at += 1;
                let value = self.or()?;
                self.eat(")");
                Some(value)
            }
            Token::Op(_) => None,
        }
    }
}

/// 求值为布尔；读不到字段或认不出时返回 `None`。
pub(crate) fn evaluate(expression: &str, field: &impl Fn(&str) -> Option<Value>) -> Option<bool> {
    let tokens = tokenize(expression)?;
    let mut parser = Parser { tokens: &tokens, at: 0, field };
    let value = parser.or()?;
    if parser.at != tokens.len() {
        return None;
    }
    value.truth()
}

/// 动作当前是否可派发：所有指向该 handler 的条目里，凡声明了 `enabled_if`
/// 的都必须为真；读不到字段按禁用。没有条件的动作恒为真。
pub(crate) fn action_enabled(registry: &Registry, handler: &str, field: &impl Fn(&str) -> Option<Value>) -> bool {
    registry.actions.iter().filter(|action| action.handler == handler).all(|action| {
        action.enabled_if.as_deref().map_or(true, |condition| evaluate(condition, field) == Some(true))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(name: &str) -> Option<Value> {
        match name {
            "store.tab_count" | "tab_count" => Some(Value::Int(2)),
            "console_open" => Some(Value::Bool(true)),
            "title_active" => Some(Value::Str("main.at".into())),
            _ => None,
        }
    }
    #[test]
    fn p120_conditions_compare_fields_with_literals() {
        assert_eq!(evaluate(".store.tab_count > 0", &field), Some(true));
        assert_eq!(evaluate(".tab_count > 2", &field), Some(false));
        assert_eq!(evaluate("tab_count >= 2", &field), Some(true));
        assert_eq!(evaluate(".console_open", &field), Some(true));
        assert_eq!(evaluate("!console_open", &field), Some(false));
        assert_eq!(evaluate(".console_open == true", &field), Some(true));
    }

    /// 041 的真实写法：`.store.edits > 0`、`.store.console_open`。
    #[test]
    fn p120_conditions_combine_with_and_or_and_parentheses() {
        assert_eq!(evaluate(".store.tab_count > 0 && !console_open", &field), Some(false));
        assert_eq!(evaluate("tab_count > 1 || console_open", &field), Some(true));
        assert_eq!(evaluate("(tab_count > 0 || console_open) && tab_count < 2", &field), Some(false));
    }

    /// 读不到的字段、认不出的式子按禁用：不能把失败当成可用。
    #[test]
    fn p120_conditions_fail_closed() {
        assert_eq!(evaluate(".missing > 0", &field), None);
        assert_eq!(evaluate(".tab_count > ", &field), None);
        assert_eq!(evaluate(".tab_count > 0)", &field), None);
        assert_eq!(evaluate(".title_active", &field), None);
    }

    #[test]
    fn p120_action_enabled_follows_every_entry_for_the_handler() {
        let registry = super::super::ace_actions::parse(
            "action (id: \"a\", handler: .Act, enabled_if: \".tab_count > 0\")\n\
             action (id: \"b\", handler: .Act, enabled_if: \".tab_count > 5\")\n\
             action (id: \"c\", handler: .Free)\n\
             action (id: \"d\", handler: .Gone, enabled_if: \".missing\")\n",
        );
        assert!(!action_enabled(&registry, "Act", &field));
        assert!(action_enabled(&registry, "Free", &field));
        assert!(!action_enabled(&registry, "Gone", &field));
    }
}
