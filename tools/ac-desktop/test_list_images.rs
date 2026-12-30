// Compiled alongside an emitted ac_root.rs by test_emit_root.py.
#[cfg(test)]
mod list_images {
    use super::*;
    use std::cell::Cell;

    struct Data {
        rows: Vec<String>,
        calls: Cell<usize>,
    }

    unsafe extern "system" fn count(p: i64, out: i64, _: i32, _: i64) -> i32 {
        let data = &*(p as *const Data);
        std::ptr::write_unaligned(out as *mut i32, data.rows.len() as i32);
        4
    }

    unsafe extern "system" fn element(p: i64, i: i32, out: i64, cap: i32, _: i64) -> i32 {
        let data = &*(p as *const Data);
        let row = &data.rows[i as usize];
        data.calls.set(data.calls.get() + 1);
        let len = row.len() as i32;
        if len > cap {
            return -len;
        }
        std::ptr::copy_nonoverlapping(row.as_ptr(), out as *mut u8, row.len());
        len
    }

    fn project(images: &mut ListImages, data: &Data, full: bool, changed: bool, calls: usize) {
        let kind = Kind::List(element, Element::Text);
        let update = images
            .changed(0, data as *const _ as i64, count, &kind, full)
            .unwrap();
        assert_eq!(update, changed.then(|| serde_json::json!(data.rows)));
        assert_eq!(data.calls.replace(0), calls);
    }

    #[test]
    fn hints_do_not_hide_edits_or_reordering() {
        let mut images = ListImages::default();
        let mut data = Data {
            rows: vec!["中".repeat(30), "x".into()],
            calls: Cell::new(0),
        };
        project(&mut images, &data, true, true, 3);
        project(&mut images, &data, false, false, 2);
        data.rows[0] = "文".repeat(30);
        project(&mut images, &data, false, true, 2);
        data.rows.reverse();
        project(&mut images, &data, false, true, 3);
        project(&mut images, &data, true, true, 2);
        data.rows.truncate(1);
        project(&mut images, &data, false, true, 1);
        data.rows.push("y".repeat(65537));
        project(&mut images, &data, false, true, 3);
        project(&mut images, &data, false, false, 3);
        data.rows.clear();
        project(&mut images, &data, false, true, 0);
    }

    #[test]
    fn optional_header_is_distinct_from_an_empty_text_item() {
        let kind = Kind::Optional(element, Element::Text);
        for (rows, expected, calls) in [
            (vec![], Some(Value::Null), 0),
            (vec![""], Some(Value::String(String::new())), 1),
            (vec!["a", "b"], None, 0),
        ] {
            let data = Data {
                rows: rows.into_iter().map(String::from).collect(),
                calls: Cell::new(0),
            };
            let value = read(&data as *const _ as i64, count, &kind);
            assert_eq!(value.ok(), expected);
            assert_eq!(data.calls.get(), calls);
        }
    }

    #[test]
    fn nested_lists_read_only_serialized_arrays_in_tail_order() {
        let fields: Members = &[("tags", Member::List), ("name", Member::Text)];
        let image = |tags: &[u8]| {
            // The raw Cell and string pointer are deliberately invalid.
            let mut bytes = vec![0xff; 32];
            for item in [tags, "文".as_bytes()] {
                bytes.extend_from_slice(&(item.len() as u32).to_le_bytes());
                bytes.extend_from_slice(item);
            }
            bytes
        };
        let good = image(br#"[{"key":42}]"#);
        assert_eq!(
            record(&good, 32, fields).unwrap(),
            serde_json::json!({"tags": [{"key": 42}], "name": "文"})
        );
        for end in 0..good.len() {
            assert!(record(&good[..end], 32, fields).is_err());
        }
        for invalid in ["{}", "null", "1", "[", "[] extra", ""] {
            assert!(record(&image(invalid.as_bytes()), 32, fields).is_err());
        }
        assert!(record(&image(&[0xff]), 32, fields).is_err());
    }

    #[test]
    fn short_or_inconsistent_retry_is_an_error() {
        for n in [i32::MIN, -4, -3, 5] {
            assert!(append(&mut vec![], 4, |_, _, _| n).is_err());
        }
        assert!(append(&mut vec![], 4, |_, cap, _| if cap == 4 { -7 } else { 6 }).is_err());
    }
}
