use serde_json::Value;
use std::cmp::Ordering;

pub fn truth(v: &Value) -> bool {
    auto_host_runtime::native_std::json_condition(v)
}
fn int(v: &Value) -> Result<i64, String> {
    v.as_i64().ok_or_else(|| "expected integer".into())
}
fn text(v: &Value) -> Result<&str, String> {
    v.as_str().ok_or_else(|| "expected string".into())
}
fn display(v: &Value) -> String {
    v.as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| v.to_string())
}
fn compare(a: &Value, b: &Value) -> Result<Ordering, String> {
    match (a, b) {
        (Value::String(x), Value::String(y)) => Ok(x.cmp(y)),
        (Value::Number(_), Value::Number(_)) => Ok(int(a)?.cmp(&int(b)?)),
        _ => Err("incompatible comparison".into()),
    }
}
fn at(v: &Value) -> Result<usize, String> {
    usize::try_from(int(v)?).map_err(|_| "negative index".into())
}
// Only the receiver is mutable. Snapshot keys and the RHS first in case
// the lowering reuses a slot as both an argument and the receiver.
fn assign(v: &mut Value, keys: &[Value], value: Value) -> Result<(), String> {
    let Some((k, rest)) = keys.split_first() else {
        *v = value;
        return Ok(());
    };
    match v {
        Value::Object(obj) if rest.is_empty() => {
            obj.insert(text(k)?.to_owned(), value);
            Ok(())
        }
        Value::Object(obj) => assign(obj.get_mut(text(k)?).ok_or("missing field")?, rest, value),
        Value::Array(items) => assign(
            items.get_mut(at(k)?).ok_or("invalid list index")?,
            rest,
            value,
        ),
        _ => Err("expected list or object".into()),
    }
}

// All mutations in eval target its first operand. A nested service frame
// must detach a borrowed argument before entering any of these operations.
pub(super) fn mutates_receiver(key: &str) -> bool {
    matches!(key, "op.set" | "method.push" | "method.pop" | "method.sort")
}

pub fn eval(key: &str, values: &mut [Value], ids: &[u32]) -> Result<Value, String> {
    if ids.iter().any(|&i| i as usize >= values.len()) {
        return Err(format!("{key}: invalid frame slot"));
    }
    if ids.is_empty() {
        return crate::service_io::invoke_refs(key, &[]);
    }
    let a = ids[0] as usize;
    let b = ids.get(1).copied().unwrap_or(ids[0]) as usize;
    let x = &values[a];
    let y = &values[b];
    let s = |i: usize| text(&values[ids[i] as usize]);
    let n = |i: usize| int(&values[ids[i] as usize]);
    Ok(match (key, ids.len()) {
        ("op.set", 3..=5) => {
            let keys: Vec<_> = ids[1..ids.len() - 1]
                .iter()
                .map(|&i| values[i as usize].clone())
                .collect();
            let val = values[*ids.last().unwrap() as usize].clone();
            assign(&mut values[a], &keys, val)?;
            Value::Null
        }
        ("op.field" | "op.index", 2) => match x {
            Value::Object(map) => map.get(s(1)?).cloned().unwrap_or(Value::Null),
            Value::Array(items) => items.get(at(y)?).ok_or("invalid list index")?.clone(),
            Value::String(v) => v
                .chars()
                .nth(at(y)?)
                .ok_or("invalid text index")?
                .to_string()
                .into(),
            _ => return Err(format!("{key}: invalid receiver")),
        },
        ("op.Not", 1) => (!truth(x)).into(),
        ("op.Neg", 1) => int(x)?.wrapping_neg().into(),
        ("op.Eq", 2) => (x == y).into(),
        ("op.Ne", 2) => (x != y).into(),
        ("op.Gt", 2) => compare(x, y)?.is_gt().into(),
        ("op.Ge", 2) => compare(x, y)?.is_ge().into(),
        ("op.Lt", 2) => compare(x, y)?.is_lt().into(),
        ("op.Le", 2) => compare(x, y)?.is_le().into(),
        ("op.Add", 2) if x.is_string() || y.is_string() => {
            if x.is_null() || y.is_null() {
                return Err("cannot concatenate null".into());
            }
            (display(x) + &display(y)).into()
        }
        ("op.Add", 2) => n(0)?.wrapping_add(n(1)?).into(),
        ("op.Sub", 2) => n(0)?.wrapping_sub(n(1)?).into(),
        ("op.Mul", 2) => n(0)?.wrapping_mul(n(1)?).into(),
        ("op.Div", 2) => n(0)?
            .checked_div(n(1)?)
            .ok_or("invalid integer division")?
            .into(),
        ("op.Rem", 2) => n(0)?
            .checked_rem(n(1)?)
            .ok_or("invalid integer remainder")?
            .into(),
        ("List.new", 1) if x.is_array() => x.clone(),
        ("List.new", 1) => return Err("List.new expects a list".into()),
        ("method.len", 1) => match x {
            Value::Array(v) => v.len().into(),
            Value::String(v) => v.chars().count().into(),
            Value::Object(v) => v.len().into(),
            _ => return Err("expected list or text".into()),
        },
        ("method.push", 2) => {
            let item = y.clone();
            values[a]
                .as_array_mut()
                .ok_or("push expects list")?
                .push(item);
            Value::Null
        }
        ("method.pop", 1) => values[a]
            .as_array_mut()
            .ok_or("pop expects list")?
            .pop()
            .unwrap_or(Value::Null),
        ("method.sort", 1) => {
            let items = values[a].as_array_mut().ok_or("sort expects list")?;
            if let Some(first) = items.first() {
                for v in items.iter() {
                    compare(first, v)?;
                }
            }
            items.sort_by(|x, y| compare(x, y).unwrap());
            Value::Null
        }
        ("method.byte_len", 1) => s(0)?.len().into(),
        ("method.str", 1) => display(x).into(),
        ("method.to_codepoint", 1) => int(x)?.into(),
        ("method.char_at", 2) => {
            let i = i32::try_from(n(1)?).unwrap_or(-1);
            auto_host_runtime::native_std::str::char_at(s(0)?, i).into()
        }
        ("method.contains", 2) if x.is_array() => x.as_array().unwrap().contains(y).into(),
        ("method.contains", 2) => s(0)?.contains(s(1)?).into(),
        ("method.starts_with", 2) => s(0)?.starts_with(s(1)?).into(),
        ("method.ends_with", 2) => s(0)?.ends_with(s(1)?).into(),
        ("method.trim", 1) => s(0)?.trim().into(),
        ("method.lower", 1) => s(0)?.to_lowercase().into(),
        // find and sub use UTF-8 offsets paired with byte_len. The desktop
        // slice and substr methods instead use Unicode scalar offsets.
        ("method.find", 2) => auto_host_runtime::native_std::str_find(s(0)?, s(1)?).into(),
        ("method.sub", 3) if x.is_string() => {
            auto_host_runtime::native_std::str::str_slice(s(0)?, n(1)?, n(2)?).into()
        }
        ("method.split", 2) => s(0)?
            .split(s(1)?)
            .map(Value::from)
            .collect::<Vec<_>>()
            .into(),
        ("method.replace", 3) => s(0)?.replace(s(1)?, s(2)?).into(),
        ("method.substr" | "method.sub" | "method.slice", 3) => {
            let start = n(1)?.max(0) as usize;
            let end = n(2)?.max(0) as usize;
            let count = if key == "method.substr" {
                end
            } else {
                end.saturating_sub(start)
            };
            match x {
                Value::String(v) => v.chars().skip(start).take(count).collect::<String>().into(),
                Value::Array(v) => v
                    .iter()
                    .skip(start)
                    .take(count)
                    .cloned()
                    .collect::<Vec<_>>()
                    .into(),
                _ => return Err("invalid slice".into()),
            }
        }
        _ => {
            // Materialize references only. Indices are checked above and
            // can alias or occur in any order. All current service calls
            // fit the inline array, including the five-slot forms.
            let mut args = [&Value::Null; 5];
            if ids.len() > args.len() {
                let refs: Vec<_> = ids.iter().map(|&i| &values[i as usize]).collect();
                return crate::service_io::invoke_refs(key, &refs);
            }
            for (arg, &i) in args.iter_mut().zip(ids) {
                *arg = &values[i as usize];
            }
            return crate::service_io::invoke_refs(key, &args[..ids.len()]);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn intrinsic_arguments_can_alias_without_moving_values() {
        let mut frame = [json!("title"), Value::Null, json!({"title": ["中文", 1]})];
        let before = frame.clone();
        let output = eval("json.get", &mut frame, &[2, 0]).unwrap();
        assert_eq!(output, json!(["中文", 1]));
        assert!(eval("json.get", &mut frame, &[2, 2]).is_err());
        assert!(eval("json.get", &mut frame, &[2, 3]).is_err());
        assert_eq!(frame, before);
    }

    #[test]
    fn unicode_byte_and_scalar_indices_do_not_mix() {
        let mut frame = [json!("中文🙂abc"), json!("ab"), json!(2), json!(4)];
        assert_eq!(eval("method.byte_len", &mut frame, &[0]).unwrap(), 13);
        assert_eq!(eval("method.len", &mut frame, &[0]).unwrap(), 6);
        assert_eq!(
            eval("method.char_at", &mut frame, &[0, 2]).unwrap(),
            0x1f642
        );
        assert_eq!(eval("method.to_codepoint", &mut frame, &[3]).unwrap(), 4);
        assert_eq!(eval("method.slice", &mut frame, &[0, 2, 3]).unwrap(), "🙂a");
        assert_eq!(
            eval("method.substr", &mut frame, &[0, 2, 3]).unwrap(),
            "🙂abc"
        );
        frame[2] = eval("method.find", &mut frame, &[0, 1]).unwrap();
        assert_eq!(frame[2], 10);
        frame[3] = json!(12);
        assert_eq!(eval("method.sub", &mut frame, &[0, 2, 3]).unwrap(), "ab");
        assert_eq!(eval("method.char_at", &mut frame, &[0, 3]).unwrap(), 0);
    }

    #[test]
    fn list_and_record_writes_remain_in_the_current_frame() {
        let mut frame = [
            json!([{"count":0}]),
            json!(0),
            json!("count"),
            json!(7),
            Value::Null,
        ];
        frame[4] = eval("List.new", &mut frame, &[0]).unwrap();
        eval("op.set", &mut frame, &[4, 1, 2, 3]).unwrap();
        assert_eq!(frame[0], json!([{"count":0}]));
        assert_eq!(frame[4], json!([{"count":7}]));
        frame[1] = eval("op.index", &mut frame, &[4, 1]).unwrap();
        assert_eq!(eval("op.field", &mut frame, &[1, 2]).unwrap(), 7);
        eval("op.set", &mut frame, &[1, 2, 2]).unwrap();
        assert_eq!(frame[1], json!({"count":"count"}));
        frame[0] = json!(["b", "a"]);
        eval("method.push", &mut frame, &[0, 2]).unwrap();
        eval("method.sort", &mut frame, &[0]).unwrap();
        assert_eq!(eval("method.pop", &mut frame, &[0]).unwrap(), "count");
        assert_eq!(frame[0], json!(["a", "b"]));
    }

    #[test]
    fn checks_frame_bounds_and_operator_types_before_mutation() {
        let mut frame = [json!(6), json!(2), json!(0), json!("中文")];
        assert_eq!(eval("op.Div", &mut frame, &[0, 1]).unwrap(), 3);
        assert_eq!(eval("op.Div", &mut frame, &[1, 0]).unwrap(), 0);
        assert!(eval("op.Rem", &mut frame, &[0, 2]).is_err());
        assert!(eval("op.index", &mut frame, &[3, u32::MAX]).is_err());
        assert!(eval("method.push", &mut frame, &[3, 1]).is_err());
        assert_eq!(eval("op.Add", &mut frame, &[3, 1]).unwrap(), "中文2");
        assert_eq!(eval("json.as_string", &mut frame, &[3]).unwrap(), "中文");
        assert!(
            truth(&json!([])) && truth(&json!("")) && !truth(&json!(0)) && !truth(&Value::Null)
        );
        assert!(eval("missing", &mut frame, &[0]).is_err());
        assert_eq!(frame, [json!(6), json!(2), json!(0), json!("中文")]);
    }
}
