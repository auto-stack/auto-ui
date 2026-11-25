//! PLAN-120：`actions` 条目的 `enabled_if` / `checked_if` 对合并根状态求值。
//!
//! 支持字段读（`.store.x`、`.x`、`x`）、整数与布尔字面量、比较、`&&`/`||`/`!`
//! 与括号。式子先编译成 [`Condition`]：Iced 直接求值，Vue 运行时拿同一棵树的
//! 序列化形。读不到的字段或认不出的式子返回 `None`，调用方按禁用处理。

use super::ace_actions::Registry;
use serde::Serialize;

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

    fn number(&self) -> Option<f64> {
        match self {
            Self::Int(value) => Some(f64::from(*value)),
            Self::Bool(value) => Some(f64::from(*value)),
            Self::Str(_) => None,
        }
    }
}

/// 条件的结构树。`Field` 的名字已去掉 `store.` 前缀与开头的点。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Condition {
    Field { name: String },
    Int { value: i32 },
    Bool { value: bool },
    Not { operand: Box<Condition> },
    And { left: Box<Condition>, right: Box<Condition> },
    Or { left: Box<Condition>, right: Box<Condition> },
    Compare { op: &'static str, left: Box<Condition>, right: Box<Condition> },
}

impl Condition {
    fn evaluate(&self, field: &impl Fn(&str) -> Option<Value>) -> Option<Value> {
        Some(match self {
            Self::Field { name } => (field)(name)?,
            Self::Int { value } => Value::Int(*value),
            Self::Bool { value } => Value::Bool(*value),
            Self::Not { operand } => Value::Bool(!operand.evaluate(field)?.truth()?),
            Self::And { left, right } => Value::Bool(left.evaluate(field)?.truth()? && right.evaluate(field)?.truth()?),
            Self::Or { left, right } => Value::Bool(left.evaluate(field)?.truth()? || right.evaluate(field)?.truth()?),
            Self::Compare { op, left, right } => {
                let left = left.evaluate(field)?;
                let right = right.evaluate(field)?;
                match (left.number(), right.number()) {
                    (Some(left), Some(right)) => Value::Bool(match *op {
                        "==" => left == right,
                        "!=" => left != right,
                        ">" => left > right,
                        ">=" => left >= right,
                        "<" => left < right,
                        "<=" => left <= right,
                        _ => return None,
                    }),
                    // 数值与字符串不可比；相等性只对同类有意义。
                    (None, None) if matches!(*op, "==" | "!=") && std::mem::discriminant(&left) == std::mem::discriminant(&right) => {
                        Value::Bool((left == right) == (*op == "=="))
                    }
                    _ => return None,
                }
            }
        })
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

fn field_name(name: &str) -> String {
    name.trim_start_matches("store.").trim_start_matches('.').to_string()
}

struct Parser<'a> {
    tokens: &'a [Token],
    at: usize,
}

impl Parser<'_> {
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

    fn or(&mut self) -> Option<Condition> {
        let mut left = self.and()?;
        while self.eat("||") {
            let right = self.and()?;
            left = Condition::Or { left: Box::new(left), right: Box::new(right) };
        }
        Some(left)
    }

    fn and(&mut self) -> Option<Condition> {
        let mut left = self.compare()?;
        while self.eat("&&") {
            let right = self.compare()?;
            left = Condition::And { left: Box::new(left), right: Box::new(right) };
        }
        Some(left)
    }

    fn compare(&mut self) -> Option<Condition> {
        let left = self.unary()?;
        let op = match self.peek() {
            Some(Token::Op(op)) if matches!(*op, ">" | ">=" | "<" | "<=" | "==" | "!=") => *op,
            _ => return Some(left),
        };
        self.at += 1;
        let right = self.unary()?;
        Some(Condition::Compare { op, left: Box::new(left), right: Box::new(right) })
    }

    fn unary(&mut self) -> Option<Condition> {
        if self.eat("!") {
            return Some(Condition::Not { operand: Box::new(self.unary()?) });
        }
        self.atom()
    }

    fn atom(&mut self) -> Option<Condition> {
        match self.peek()? {
            Token::Int(value) => {
                let value = *value;
                self.at += 1;
                Some(Condition::Int { value })
            }
            Token::Bool(value) => {
                let value = *value;
                self.at += 1;
                Some(Condition::Bool { value })
            }
            Token::Field(name) => {
                let name = field_name(name);
                self.at += 1;
                Some(Condition::Field { name })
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

/// 把条件文本编译成结构树；认不出时返回 `None`。
pub(crate) fn compile(expression: &str) -> Option<Condition> {
    let tokens = tokenize(expression)?;
    let mut parser = Parser { tokens: &tokens, at: 0 };
    let condition = parser.or()?;
    (parser.at == tokens.len()).then_some(condition)
}

/// 求值为布尔；读不到字段或认不出时返回 `None`。
pub(crate) fn evaluate(expression: &str, field: &impl Fn(&str) -> Option<Value>) -> Option<bool> {
    compile(expression)?.evaluate(field)?.truth()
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
        assert_eq!(evaluate(".console_open == 1", &field), Some(true));
        assert_eq!(evaluate(".title_active == 0", &field), None, "a string never compares with a number");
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

    /// 编译结果可序列化给 Vue 运行时，字段名已归一。
    #[test]
    fn p120_conditions_serialize_for_the_vue_runtime() {
        let condition = compile(".store.tab_count > 0 && !.open").unwrap();
        assert_eq!(
            serde_json::to_string(&condition).unwrap(),
            r#"{"kind":"and","left":{"kind":"compare","op":">","left":{"kind":"field","name":"tab_count"},"right":{"kind":"int","value":0}},"right":{"kind":"not","operand":{"kind":"field","name":"open"}}}"#
        );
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
