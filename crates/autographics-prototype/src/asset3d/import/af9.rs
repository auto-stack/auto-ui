//! Decoder for the offline AGEFACE9 encoder (tools/human_m1/face_v9_size.py).
//! The payload starts with the *expanded* GLB header and JSON. Each buffer view
//! then carries a mode byte, optional MSB-first row mask, and byte planes.
use super::files::number;
use flate2::{Decompress, FlushDecompress, Status};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const MAGIC: &[u8] = b"AGEFACE9";
const LIMIT: usize = 128 << 20;
const HEADER: usize = 76;
const RAW: u8 = 0;
const COPY: u8 = 1;
const SHUFFLE: u8 = 2;
const MASK: u8 = 3;
const XOR: u8 = 4;
const XOR_MASK: u8 = 5;

struct View {
    start: usize,
    len: usize,
    stride: usize,
}

struct Layout {
    header: usize,
    length: usize,
    actor: String,
    views: Vec<View>,
}

fn word(bytes: &[u8], offset: usize) -> Result<usize, String> {
    let field = bytes.get(offset..offset + 4).ok_or("short AF9 header")?;
    Ok(u32::from_le_bytes(field.try_into().unwrap()) as usize)
}

fn layout(bytes: &[u8]) -> Result<Layout, String> {
    let length = word(bytes, 8)?;
    let size = word(bytes, 12)?;
    if &bytes[..4] != b"glTF"
        || word(bytes, 4)? != 2
        || word(bytes, 16)? != 0x4e4f534a
        || length > LIMIT
        || size > 1 << 20
        || size % 4 != 0
    {
        return Err("invalid AF9 GLB header".into());
    }
    let header = 28 + size;
    let bin = word(bytes, header - 8)?;
    if word(bytes, header - 4)? != 0x004e4942 || length.checked_sub(header) != Some(bin) {
        return Err("invalid AF9 BIN length".into());
    }
    let doc: Value = serde_json::from_slice(&bytes[20..20 + size]).map_err(|e| e.to_string())?;
    if doc["buffers"] != json!([{"byteLength":bin}]) {
        return Err("AF9 requires one embedded buffer".into());
    }
    let actor = doc["nodes"][0]["name"]
        .as_str()
        .ok_or("missing AF9 actor")?
        .to_owned();
    let views = doc["bufferViews"].as_array().ok_or("missing AF9 views")?;
    let acc = doc["accessors"].as_array().ok_or("missing AF9 accessors")?;
    if views.is_empty() || views.len() > 16384 || acc.len() > views.len() {
        return Err("invalid AF9 view count".into());
    }
    let mut widths = vec![0; views.len()];
    for a in acc {
        let idx = number(&a["bufferView"])?;
        let component = match number(&a["componentType"])? {
            5126 | 5125 => 4,
            5121 => 1,
            _ => return Err("unknown AF9 component".into()),
        };
        let stride: usize = component
            * match a["type"].as_str() {
                Some("SCALAR") => 1,
                Some("VEC2") => 2,
                Some("VEC3") => 3,
                Some("VEC4") => 4,
                Some("MAT4") => 16,
                _ => return Err("unknown AF9 accessor type".into()),
            };
        if idx >= views.len()
            || widths[idx] != 0
            || a.get("sparse").is_some()
            || a.get("byteOffset").map_or(Ok(0), number)? != 0
            || number(&a["count"])?.checked_mul(stride) != Some(number(&views[idx]["byteLength"])?)
        {
            return Err("expected individually packed AF9 accessors".into());
        }
        widths[idx] = stride;
    }
    let mut rows = Vec::with_capacity(views.len());
    let mut start = header;
    for (v, width) in views.iter().zip(widths) {
        let size = number(&v["byteLength"])?;
        if number(&v["buffer"])? != 0
            || v.get("byteStride").is_some()
            || v.get("byteOffset").map_or(Ok(0), number)? != start - header
            || size == 0
            || size > length - start
        {
            return Err("invalid AF9 view span".into());
        }
        let len = size.next_multiple_of(4);
        let stride = if size == len { width } else { 0 };
        rows.push(View { start, len, stride });
        start += len;
        if start > length {
            return Err("truncated AF9 padding".into());
        }
    }
    if start != length {
        return Err("incomplete AF9 view coverage".into());
    }
    Ok(Layout {
        header,
        length,
        actor,
        views: rows,
    })
}

fn take<'a>(data: &mut &'a [u8], n: usize) -> Result<&'a [u8], String> {
    let (field, rest) = data.split_at_checked(n).ok_or("truncated AF9 view")?;
    *data = rest;
    Ok(field)
}

fn decode_row(data: &mut &[u8], out: &mut [u8], stride: usize, base: &[u8]) -> Result<(), String> {
    let mode = take(data, 1)?[0];
    match mode {
        RAW => out.copy_from_slice(take(data, out.len())?),
        COPY if base.len() == out.len() => out.copy_from_slice(base),
        SHUFFLE | MASK | XOR | XOR_MASK if stride > 0 => {
            let rows = out.len() / stride;
            let mask = if matches!(mode, MASK | XOR_MASK) {
                take(data, rows.div_ceil(8))?
            } else {
                &[][..]
            };
            let enabled = |row: usize| mask.is_empty() || mask[row / 8] & (128 >> (row % 8)) != 0;
            let n = if mask.is_empty() {
                rows
            } else {
                (0..rows).filter(|&i| enabled(i)).count()
            };
            let planes = take(data, n * stride)?;
            let mut i = 0;
            for (r, values) in out.chunks_exact_mut(stride).enumerate() {
                if enabled(r) {
                    for (j, x) in values.iter_mut().enumerate() {
                        *x = planes[j * n + i];
                    }
                    i += 1;
                }
            }
            if matches!(mode, XOR | XOR_MASK) {
                if base.is_empty() {
                    return Err("AF9 row requires a matching template".into());
                }
                for (value, prev) in out.iter_mut().zip(base) {
                    *value ^= *prev;
                }
            }
        }
        _ => return Err("invalid AF9 mode or missing template data".into()),
    }
    Ok(())
}

pub(super) fn unpack(packet: &[u8], base: Option<&[u8]>) -> Result<Vec<u8>, String> {
    if packet.len() <= HEADER || packet.len() > LIMIT || &packet[..8] != MAGIC {
        return Err("invalid AF9 archive".into());
    }
    let signature: [u8; 32] = base.map_or([0; 32], |b| Sha256::digest(b).into());
    if packet[8..40] != signature {
        return Err("AF9 template hash mismatch or missing base".into());
    }
    let length = word(packet, 72)?;
    if !(28..=LIMIT).contains(&length) {
        return Err("invalid AF9 payload length".into());
    }
    // A one-byte sentinel detects an underestimated decoded length. Require a
    // complete stream and consume its trailer, including the zlib checksum.
    let mut payload = vec![0; length + 1];
    let mut codec = Decompress::new(true);
    let state = codec
        .decompress(&packet[HEADER..], &mut payload, FlushDecompress::Finish)
        .map_err(|e| format!("corrupt AF9 stream: {e}"))?;
    if state != Status::StreamEnd
        || codec.total_out() != length as u64
        || codec.total_in() != (packet.len() - HEADER) as u64
    {
        return Err("AF9 stream length mismatch".into());
    }
    let mut data = &payload[..length];
    let plan = layout(data)?;
    let template = base.map(layout).transpose()?;
    if let (Some(t), Some(b)) = (&template, base) {
        if t.length != b.len() || t.actor != plan.actor {
            return Err("wrong AF9 base geometry".into());
        }
    }
    let mut blob = vec![0; plan.length];
    blob[..plan.header].copy_from_slice(take(&mut data, plan.header)?);
    for (i, v) in plan.views.iter().enumerate() {
        let prev = match (template.as_ref().and_then(|t| t.views.get(i)), base) {
            (Some(w), Some(bytes)) if w.stride == v.stride => {
                &bytes[w.start..w.start + v.len.min(w.len)]
            }
            _ => &[],
        };
        decode_row(
            &mut data,
            &mut blob[v.start..v.start + v.len],
            v.stride,
            prev,
        )?;
    }
    if !data.is_empty() || Sha256::digest(&blob)[..] != packet[40..72] {
        return Err("AF9 reconstructed GLB hash mismatch or extra data".into());
    }
    Ok(blob)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{write::ZlibEncoder, Compression};
    use std::io::Write;

    fn fixture() -> Vec<u8> {
        let mut doc = serde_json::to_vec(&json!({
            "nodes":[{"name":"f1"}],"buffers":[{"byteLength":8}],
            "accessors":[{"bufferView":0,"count":2,"componentType":5121,"type":"VEC4"}],
            "bufferViews":[{"buffer":0,"byteLength":8}]
        }))
        .unwrap();
        doc.resize(doc.len().next_multiple_of(4), b' ');
        let mut data = b"glTF".to_vec();
        for field in [2, 36 + doc.len() as u32, doc.len() as u32, 0x4e4f534a] {
            data.extend(field.to_le_bytes());
        }
        data.extend(doc);
        data.extend(8u32.to_le_bytes());
        data.extend(0x004e4942u32.to_le_bytes());
        data.extend([0, 0, 0, 0, 5, 6, 7, 8]);
        data
    }

    fn packet(blob: &[u8], view: &[u8], base: Option<&[u8]>) -> Vec<u8> {
        let mut data = MAGIC.to_vec();
        data.extend(base.map_or([0u8; 32], |v| Sha256::digest(v).into()));
        data.extend(Sha256::digest(blob));
        data.extend(((blob.len() - 8 + view.len()) as u32).to_le_bytes());
        let mut stream = ZlibEncoder::new(data, Compression::fast());
        stream.write_all(&blob[..blob.len() - 8]).unwrap();
        stream.write_all(view).unwrap();
        stream.finish().unwrap()
    }

    #[test]
    fn standalone_and_delta_recover_exact_rows() {
        let model = fixture();
        for codes in [
            &[RAW, 0, 0, 0, 0, 5, 6, 7, 8][..],
            &[SHUFFLE, 0, 5, 0, 6, 0, 7, 0, 8],
            &[MASK, 0x40, 5, 6, 7, 8],
        ] {
            assert_eq!(unpack(&packet(&model, codes, None), None).unwrap(), model);
        }
        let copy = packet(&model, &[COPY], Some(&model));
        assert_eq!(unpack(&copy, Some(&model)).unwrap(), model);
        let mut variant = model.clone();
        *variant.last_mut().unwrap() = 10;
        for codes in [
            &[XOR, 0, 0, 0, 0, 0, 0, 0, 2][..],
            &[XOR_MASK, 0x40, 0, 0, 0, 2],
        ] {
            let delta = packet(&variant, codes, Some(&model));
            assert_eq!(unpack(&delta, Some(&model)).unwrap(), variant);
            assert!(unpack(&delta, None).is_err());
            assert!(unpack(&delta, Some(&variant)).is_err());
        }
    }

    #[test]
    fn reject_noncanonical_streams_and_bad_views() {
        let model = fixture();
        let valid = packet(&model, &[MASK, 0x40, 5, 6, 7, 8], None);
        for i in 0..valid.len() {
            assert!(unpack(&valid[..i], None).is_err());
        }
        let mut extra = valid.clone();
        extra.push(0);
        assert!(unpack(&extra, None).is_err());
        let mut bad_len = valid.clone();
        bad_len[72..76].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(unpack(&bad_len, None).is_err());
        for codes in [
            &[COPY][..],
            &[MASK, 0x80, 5, 6, 7, 8],
            &[MASK, 0xc0, 5],
            &[7],
            &[MASK, 0x40, 5, 6, 7, 8, 0],
        ] {
            assert!(unpack(&packet(&model, codes, None), None).is_err());
        }
    }
}
