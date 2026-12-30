// One strict object decoder for all static service routes. Do not deserialize
// through Value first: an object map would silently discard duplicate keys.
use serde::de::{DeserializeSeed, Deserializer, Error, MapAccess, Visitor};
use serde_json::Value;

#[derive(Clone, Copy)]
enum Param {
    Str,
    Int,
    Bool,
    Any,
}
type Schema = &'static [(&'static str, Param)];

struct Key(Schema);
impl<'de> DeserializeSeed<'de> for Key {
    type Value = usize;
    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<usize, D::Error> {
        deserializer.deserialize_identifier(self)
    }
}
impl<'de> Visitor<'de> for Key {
    type Value = usize;
    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("an API parameter")
    }
    fn visit_str<E: Error>(self, name: &str) -> Result<usize, E> {
        self.0
            .iter()
            .position(|(key, _)| name == *key)
            .ok_or_else(|| E::custom("unknown API parameter"))
    }
}

struct Body(Schema);
impl<'de> Visitor<'de> for Body {
    type Value = Vec<Value>;
    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a complete API request object")
    }
    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Vec<Value>, M::Error> {
        let mut slots = vec![None; self.0.len()];
        while let Some(i) = map.next_key_seed(Key(self.0))? {
            if slots[i].is_some() {
                return Err(M::Error::custom("duplicate API parameter"));
            }
            slots[i] = Some(match self.0[i].1 {
                Param::Str => Value::String(map.next_value()?),
                Param::Int => Value::from(map.next_value::<i64>()?),
                Param::Bool => Value::Bool(map.next_value()?),
                Param::Any => map.next_value()?,
            });
        }
        slots
            .into_iter()
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| M::Error::custom("missing API parameter"))
    }
}

#[inline(never)]
fn post_args(query: &str, payload: &str, schema: Schema) -> Result<Vec<Value>, i32> {
    if !query.is_empty() {
        return Err(FRAME);
    }
    let mut de = serde_json::Deserializer::from_str(payload);
    let args = (&mut de).deserialize_map(Body(schema)).map_err(|_| FRAME)?;
    de.end().map_err(|_| FRAME)?;
    Ok(args)
}

#[cfg(test)]
mod service_body_tests {
    use super::*;
    use serde_json::json;
    const FIELDS: Schema = &[
        ("text", Param::Str),
        ("count", Param::Int),
        ("done", Param::Bool),
        ("content", Param::Any),
    ];

    #[test]
    fn preserves_declared_order_unicode_and_null_values() {
        let raw =
            r#"{"done":false,"count":-9223372036854775808,"te\u0078t":"中😀","content":null}"#;
        let ordered = post_args("", raw, FIELDS).unwrap();
        assert_eq!(
            ordered,
            [json!("中😀"), json!(i64::MIN), json!(false), Value::Null]
        );
        assert!(post_args("extra=1", raw, FIELDS).is_err());
        assert!(post_args("", "{} ", &[]).unwrap().is_empty());
        assert_eq!(
            post_args("", r#"{"x":[{"a":null}]}"#, &[("x", Param::Any)]).unwrap(),
            [json!([{"a":null}])]
        );
    }

    #[test]
    fn rejects_duplicate_unknown_missing_and_wrong_types() {
        for raw in [
            r#"{"text":"a","text":"b","count":1,"done":true,"content":[]}"#,
            r#"{"text":"a","co\u0075nt":1,"count":1,"done":true,"content":[]}"#,
            r#"{"text":"a","count":1,"done":true,"content":[],"extra":0}"#,
            r#"{"text":"a","count":1,"done":false}"#,
            r#"{"text":"a","count":1.0,"done":true,"content":[]}"#,
            r#"{"text":"a","count":9223372036854775808,"done":true,"content":[]}"#,
            r#"{"text":"a","count":1,"done":0,"content":[]}"#,
            r#"{"text":null,"count":1,"done":true,"content":[]}"#,
            r#"{"text":"a","count":1,"done":true,"content":[]}{}"#,
            r#"["a",1,true,null]"#,
        ] {
            assert_eq!(post_args("", raw, FIELDS), Err(FRAME), "{raw}");
        }
        assert_eq!(post_args("", "[]", &[]), Err(FRAME));
    }
}
