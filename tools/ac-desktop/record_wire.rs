// Record arguments use packed little-endian fields in declaration order,
// unlike offset-based state images. No pointer survives dispatch.
enum Wire {
    Int,
    Wide,
    Bool,
    Float,
    Text,
    List(&'static Wire),
    Struct(&'static [(&'static str, Wire)]),
}

fn encode_record(value: &Value, schema: &Wire) -> Result<Vec<u8>> {
    fn size(out: &mut Vec<u8>, n: usize) -> Result<()> {
        out.extend_from_slice(
            &i32::try_from(n)
                .map_err(|_| "oversized record member")?
                .to_le_bytes(),
        );
        Ok(())
    }
    fn put(out: &mut Vec<u8>, value: &Value, ty: &Wire) -> Result<()> {
        match ty {
            Wire::Int => {
                let n = value
                    .as_i64()
                    .and_then(|v| i32::try_from(v).ok())
                    .ok_or("expected int")?;
                out.extend_from_slice(&n.to_le_bytes());
            }
            Wire::Wide => {
                out.extend_from_slice(&value.as_i64().ok_or("expected i64")?.to_le_bytes());
            }
            Wire::Bool => {
                let n = i32::from(value.as_bool().ok_or("expected bool")?);
                out.extend_from_slice(&n.to_le_bytes());
            }
            Wire::Float => out.extend_from_slice(&float_bits(value)?.to_le_bytes()),
            Wire::Text => {
                let s = value.as_str().ok_or("expected text")?;
                size(out, s.len())?;
                out.extend_from_slice(s.as_bytes());
            }
            Wire::List(elem) => {
                let rows = value.as_array().ok_or("expected list")?;
                size(out, rows.len())?;
                for row in rows {
                    put(out, row, elem)?;
                }
            }
            Wire::Struct(fields) => {
                let row = value.as_object().ok_or("expected record")?;
                if row.len() != fields.len() {
                    return Err("unexpected record field count".into());
                }
                for (key, kind) in *fields {
                    put(
                        out,
                        row.get(*key)
                            .ok_or_else(|| format!("missing field {key}"))?,
                        kind,
                    )?;
                }
            }
        }
        if out.len() > 64 << 20 {
            return Err("oversized record frame".into());
        }
        Ok(())
    }
    let mut out = Vec::new();
    put(&mut out, value, schema)?;
    Ok(out)
}
