//! Native AC service intrinsics. The host runtime owns filesystem semantics,
//! including atomic version checks. This module only converts service frames.
use auto_host_runtime::native_std::{self, diff, env, fs, http, json, re, time};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};

fn text(v: &Value) -> Result<&str, String> {
    v.as_str().ok_or_else(|| "expected text".into())
}
fn int(v: &Value) -> Result<i64, String> {
    v.as_i64().ok_or_else(|| "expected integer".into())
}
fn size(v: &Value) -> Result<usize, String> {
    usize::try_from(int(v)?).map_err(|_| "expected nonnegative size".into())
}

// A transfer is an opaque value in a dynamically typed service frame. Retain
// only live transfers, never serialize a native pointer. Sequential handles
// allow repeated terminal queries without keeping finished downloads alive.
#[derive(Default)]
struct Downloads {
    last: u64,
    active: BTreeMap<u64, http::FileTransfer>,
}

fn downloads() -> Result<std::sync::MutexGuard<'static, Downloads>, String> {
    static REGISTRY: OnceLock<Mutex<Downloads>> = OnceLock::new();
    REGISTRY
        .get_or_init(Default::default)
        .lock()
        .map_err(|_| "transfer registry unavailable".into())
}

#[cfg(test)]
fn invoke(name: &str, args: &[Value]) -> Result<Value, String> {
    invoke_refs(name, &args.iter().collect::<Vec<_>>())
}

// Services never hold references after returning. The caller can forward
// file bodies and nested JSON directly from its checked argument slots.
pub(super) fn invoke_refs(name: &str, args: &[&Value]) -> Result<Value, String> {
    Ok(match (name, args) {
        // GENERATED SIDECAR IMPORTS
        ("Env.get" | "env.get", [key]) => env::get(text(key)?).into(),
        ("Env.set" | "env.set", [key, val]) => {
            let (k, v) = (text(key)?, text(val)?);
            if k.is_empty() || k.contains(['=', '\0']) || v.contains('\0') {
                return Err("invalid environment key or value".into());
            }
            env::set(k, v);
            Value::Null
        }
        ("File.exists" | "fs.exists", [p]) => fs::exists(text(p)?).into(),
        ("File.is_dir" | "fs.is_dir", [p]) => fs::is_dir(text(p)?).into(),
        ("File.read_text" | "fs.read_text", [p]) => fs::read_text(text(p)?).into(),
        ("File.read_text_range", [p, start, limit]) => {
            fs::read_text_range(text(p)?, size(start)?, size(limit)?).into()
        }
        ("File.write_text" | "fs.write_text", [p, body]) => {
            fs::write_text(text(p)?, text(body)?).into()
        }
        ("File.read_bytes", [p]) => Value::Array(fs::read_bytes_list(text(p)?)),
        ("File.write_bytes", [p, data]) => fs::write_bytes_json(text(p)?, data).into(),
        ("File.create_dir" | "fs.create_dir", [p]) => fs::create_dir(text(p)?).into(),
        ("File.copy", [src, dst]) => fs::copy(text(src)?, text(dst)?).into(),
        ("File.size" | "fs.size", [p]) => fs::size(text(p)?).into(),
        ("fs.metadata", [p]) => fs::metadata(text(p)?).into(),
        ("fs.file_size", [p]) => fs::file_size(text(p)?).into(),
        ("fs.tree", [p, depth]) => {
            let n = i32::try_from(int(depth)?).map_err(|_| "tree depth out of range")?;
            fs::tree(text(p)?, n).into()
        }
        ("fs.copy_recursive", [src, dst]) => fs::copy_recursive(text(src)?, text(dst)?).into(),
        ("fs.delete", [p]) => fs::delete(text(p)?).into(),
        ("fs.remove_dir", [p]) => fs::remove_dir(text(p)?).into(),
        ("fs.remove_dir_all", [p]) => fs::remove_dir_all(text(p)?).into(),
        ("fs.list_dir", [p]) => fs::list_dir(text(p)?).into(),
        ("fs.dir_names", [p]) => fs::dir_names(text(p)?).into(),
        ("fs.read_dir", [p]) => fs::read_dir(text(p)?).into(),
        ("fs.rename", [src, dst]) => fs::rename(text(src)?, text(dst)?).into(),
        ("fs.mkdir_all", [p]) => fs::mkdir_all(text(p)?).into(),
        ("fs.canonical", [p]) => fs::canonical(text(p)?).into(),
        ("fs.file_identity", [p]) => fs::file_identity(text(p)?).into(),
        ("fs.mtime", [p]) => fs::mtime(text(p)?).into(),
        ("fs.b64_inspect", [s]) => fs::b64_inspect(text(s)?).into(),
        ("fs.read_file_b64", [p]) => fs::read_file_b64(text(p)?).into(),
        ("fs.write_b64_exclusive", [p, data]) => {
            fs::write_b64_exclusive(text(p)?, text(data)?).into()
        }
        ("fs.versioned_read", [p]) => fs::versioned_read(text(p)?).into(),
        ("fs.versioned_write", [p, expected, body, mode]) => {
            fs::versioned_write(text(p)?, text(expected)?, text(body)?, text(mode)?).into()
        }
        ("Hash.file_sha256", [p]) => native_std::hash::file_sha256(text(p)?).into(),
        ("Regex.test", [s, pattern]) => re::test(text(s)?, text(pattern)?).into(),
        ("Regex.replace", [s, pattern, replacement, flags]) => {
            re::replace(text(s)?, text(pattern)?, text(replacement)?, text(flags)?).into()
        }
        ("diff_dirs", [a, b]) => diff::diff_dirs(text(a)?, text(b)?).into(),
        ("diff_files", [a, b, ctx]) => diff::diff_files(text(a)?, text(b)?, int(ctx)?).into(),
        ("diff_files_window", [a, b, ctx, offset, limit]) => {
            diff::diff_files_window(text(a)?, text(b)?, int(ctx)?, int(offset)?, int(limit)?).into()
        }
        ("diff_snapshots", [a, b]) => diff::diff_snapshots(text(a)?, text(b)?).into(),
        ("json.encode" | "json.from_value", [v]) => json::encode(v).into(),
        ("json.parse" | "json.to_value", [v]) => json::parse(text(v)?),
        ("json.get", [v, key]) => json::get(v, text(key)?).clone(),
        ("json.get_at", [v, index]) => match usize::try_from(int(index)?) {
            Ok(i) => json::get_at(v, i).clone(),
            Err(_) => Value::Null,
        },
        ("json.len", [v]) => json::len(v).into(),
        ("json.as_int", [v]) => json::as_int(v).into(),
        ("json.as_string", [v]) => json::as_string(v).into(),
        ("str.uuid", []) => native_std::uuid().into(),
        ("time.local_clock_json", []) => time::local_clock_json().into(),
        ("time.local_timestamp", []) => time::local_timestamp().into(),
        ("time.now_ms", []) => time::now_ms().into(),
        ("time.now_sec", []) => time::now_sec().into(),
        ("time.sleep_ms", [duration]) => {
            time::sleep_ms(u64::try_from(int(duration)?).map_err(|_| "negative duration")?);
            Value::Null
        }
        ("http.get", [url]) => {
            let reply = http::get(text(url)?);
            http::set_last_status(reply.status_code() as i32);
            serde_json::json!({"body": reply.body(), "status": reply.status_code()})
        }
        ("method.body", [response]) => {
            text(response.get("body").ok_or("expected HTTP response")?)?.into()
        }
        ("http.post_json", [url, body]) => http::post_json(text(url)?, text(body)?).into(),
        ("http.post_bearer", [url, body, token]) => {
            let (status, result) = http::post_bearer_sync(text(url)?, text(body)?, text(token)?);
            http::set_last_status(status);
            result.into()
        }
        ("http.last_status", []) => http::last_status().into(),
        ("http.transfer_download", [url, path, options]) => {
            let transfer = http::transfer_download(text(url)?, text(path)?, text(options)?);
            let mut slots = downloads()?;
            slots.active.retain(|_, item| !item.is_terminal());
            let id = slots
                .last
                .checked_add(1)
                .ok_or("transfer handle overflow")?;
            slots.last = id;
            slots.active.insert(id, transfer);
            serde_json::json!({"ac.download": id})
        }
        ("method.is_terminal", [handle]) => {
            let id = handle
                .get("ac.download")
                .and_then(Value::as_u64)
                .ok_or("expected transfer")?;
            let mut slots = downloads()?;
            if id == 0 || id > slots.last {
                return Err("unknown transfer".into());
            }
            if slots
                .active
                .get(&id)
                .is_some_and(|item| !item.is_terminal())
            {
                return Ok(false.into());
            }
            slots.active.remove(&id);
            true.into()
        }
        _ => return Err(format!("unsupported AC service call {name}/{}", args.len())),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::PathBuf;

    struct Workspace(PathBuf);
    impl Workspace {
        fn new() -> Self {
            let base = std::env::temp_dir().join(format!("ac-service-{}", native_std::uuid()));
            std::fs::create_dir(&base).unwrap();
            Self(base)
        }
        fn file(&self, name: &str) -> Value {
            self.0.join(name).to_str().unwrap().into()
        }
    }
    impl Drop for Workspace {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    fn edit_io_uses_range_and_byte_frames() {
        let dir = Workspace::new();
        let p = dir.file("中文.txt");
        let q = dir.file("copied.txt");
        let body = "甲乙🙂\n";
        invoke("File.write_text", &[p.clone(), body.into()]).unwrap();
        assert_eq!(invoke("File.read_text", &[p.clone()]).unwrap(), body);
        let range = invoke("File.read_text_range", &[p.clone(), 0.into(), 6.into()]).unwrap();
        assert_eq!(invoke("json.parse", &[range]).unwrap()["text"], "甲乙");
        let bytes = invoke("File.read_bytes", &[p.clone()]).unwrap();
        invoke("File.write_bytes", &[q.clone(), bytes]).unwrap();
        assert_eq!(invoke("File.read_text", &[q.clone()]).unwrap(), body);
        assert_eq!(
            invoke("File.write_bytes", &[q.clone(), Value::Null]).unwrap(),
            -1
        );
        assert_eq!(invoke("File.read_text", &[q.clone()]).unwrap(), body);
        let diff = invoke("diff_files_window", &[p, q, 1.into(), 0.into(), 5.into()]).unwrap();
        assert!(invoke("json.parse", &[diff]).unwrap().is_object());
        let rows = invoke("fs.list_dir", &[dir.file("")]).unwrap();
        assert_eq!(
            invoke("json.to_value", &[rows])
                .unwrap()
                .as_array()
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn jade_rejects_stale_version_without_touching_external_edits() {
        let dir = Workspace::new();
        let p = dir.file("hello.ad");
        let new = invoke(
            "fs.versioned_write",
            &[p.clone(), "".into(), "draft".into(), "create".into()],
        )
        .unwrap();
        assert!(new.as_str().unwrap().starts_with("saved\n"), "{new}");
        let read = invoke("fs.versioned_read", &[p.clone()]).unwrap();
        let version = read.as_str().unwrap().lines().nth(1).unwrap();
        invoke("File.write_text", &[p.clone(), "external".into()]).unwrap();
        let response = invoke(
            "fs.versioned_write",
            &[p.clone(), version.into(), "mine".into(), "replace".into()],
        )
        .unwrap();
        assert!(
            response.as_str().unwrap().starts_with("conflict\n"),
            "{response}"
        );
        assert_eq!(invoke("fs.read_text", &[p]).unwrap(), "external");
    }

    #[test]
    fn native_values_and_malformed_frames() {
        let data = json!({"days":[1,2,3]});
        let raw = invoke("json.from_value", &[data.clone()]).unwrap();
        assert_eq!(invoke("json.parse", &[raw]).unwrap(), data);
        assert_eq!(
            invoke("json.get_at", &[data["days"].clone(), 1.into()]).unwrap(),
            2
        );
        assert_eq!(
            invoke(
                "Regex.replace",
                &["a a".into(), "a".into(), "甲".into(), "g".into()]
            )
            .unwrap(),
            "甲 甲"
        );
        assert_eq!(
            invoke("method.body", &[json!({"body":"response"})]).unwrap(),
            "response"
        );
        assert!(invoke("http.transfer_download", &[]).is_err());
        assert!(invoke("method.is_terminal", &[json!({"ac.download":0})]).is_err());
        assert!(invoke("File.write_text", &[false.into(), "x".into()]).is_err());
        assert!(invoke("File.write_text", &[]).is_err());
        assert!(invoke("unknown", &[]).is_err());
    }
}
