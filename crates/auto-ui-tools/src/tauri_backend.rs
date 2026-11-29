//! Tauri Backend Generator (Plan 151 → PLAN-1073 real closure)
//!
//! Generates the in-process Rust backend crate a Tauri shell's commands call
//! into, from the project's Auto backend sources:
//!
//! ```text
//! <project>/src/back/{api.at, db.at, <companion>.at}
//!   → gen/back/rust/
//!       ├── Cargo.toml        package <name>-back (path deps only when used)
//!       ├── generation.json   receipt: inputs (fnv1a), endpoints, commands
//!       └── src/
//!           ├── lib.rs        module list
//!           ├── types.rs      contract types (serde; `int` → i64, as a2r emits)
//!           ├── api.rs        adapter: the `api::<fn>` the commands call
//!           ├── api_impl.rs   api.at transpiled (types promoted to crate::types)
//!           ├── db.rs         db.at transpiled (when present)
//!           └── <stem>.rs     companion modules
//! ```
//!
//! ## Wire (PLAN-1073)
//!
//! The Tauri shell (`gen/front/vue/src-tauri`) depends on this crate and
//! declares `use <lib_ident>::api;` (the adapter module), so `commands.rs` (auto-api-gen) calls
//! `api::<endpoint>` — that is the adapter in `api.rs`, whose signatures are
//! generated against the same IPC type mapping the commands use
//! (`auto_lang_core::api::targets::tauri::tauri_ipc_type`: `int` → `i32`,
//! `str` → `String`). The adapter converts each IPC argument to the shape the
//! transpiled implementation takes (`i32` → `i64`, `String` → `&str`, owned
//! record → `&Record`) and the result back. A shape it cannot bridge is a
//! named refusal before anything is written.
//!
//! ## Transaction
//!
//! The whole crate is planned in memory first. Only a complete plan reaches
//! the disk, staged into `gen/back/rust.pending` and swapped in; any parse,
//! transpile or shape failure leaves an existing `gen/back/rust` untouched
//! (failure keeps the old project).

use std::path::{Path, PathBuf};

use auto_val::AutoResult;

/// Module names the generator owns; a companion `<stem>.at` may not claim one.
const RESERVED_STEMS: &[&str] = &["types", "api", "api_impl", "db"];

/// A complete, not-yet-written backend crate.
#[derive(Debug, Clone)]
pub struct TauriBackendPlan {
    /// Cargo package name (also the dependency key in the shell's Cargo.toml).
    pub package_name: String,
    /// Rust identifier of the crate (`-` → `_`).
    pub lib_ident: String,
    /// `(path relative to the crate root, content)` in a stable order; the
    /// receipt `generation.json` is last.
    pub files: Vec<(String, String)>,
    /// Endpoints callable over IPC, in contract order (upload/file endpoints
    /// are answered by the commands themselves and have no adapter).
    pub commands: Vec<String>,
    /// Source inputs as `(file stem, fnv1a of content)`.
    pub input_hashes: Vec<(String, String)>,
}

/// Output directory of the backend crate for `root_dir`.
pub fn tauri_backend_dir(root_dir: &Path) -> PathBuf {
    root_dir.join("gen").join("back").join("rust")
}

/// Generate the Tauri backend crate for `root_dir`.
///
/// `Ok(None)`: the project declares no backend contract (no `api.at`) — no
/// crate is written and none is removed. `Ok(Some(plan))`: the plan was
/// written to [`tauri_backend_dir`]. Every failure is a named `Err` with the
/// previous crate untouched.
pub fn generate_tauri_backend(root_dir: &Path) -> AutoResult<Option<TauriBackendPlan>> {
    let Some(plan) = plan_tauri_backend(root_dir)? else {
        return Ok(None);
    };
    commit_plan(root_dir, &plan)?;
    Ok(Some(plan))
}

/// Plan the backend crate in memory (no writes).
pub fn plan_tauri_backend(root_dir: &Path) -> AutoResult<Option<TauriBackendPlan>> {
    use auto_api_gen::shared_generation as sg;

    let Some(api_file) = auto_lang_core::config::resolve_back_api(root_dir) else {
        return Ok(None);
    };
    let back_dir = api_file
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| root_dir.to_path_buf());
    let api_content = read(&api_file)?;

    // Strict gate: a contract that does not fully parse is refused by name.
    let Some(api_module) = sg::try_full_parse(&api_content) else {
        return Err(format!(
            "tauri.backend.api-parse: `{}` does not fully parse; fix the parse error (nothing was written)",
            api_file.display()
        )
        .into());
    };

    let mut input_hashes: Vec<(String, String)> = vec![("api".to_string(), hash(&api_content))];

    // api.at → api_impl.rs. `#[api(...)]` is HTTP metadata, not code.
    let stripped: String = api_content
        .lines()
        .filter(|l| !l.trim_start().starts_with("#[api"))
        .collect::<Vec<_>>()
        .join("\n");
    let api_impl = transpile("api_impl", &stripped, Some(&back_dir))?;
    let api_impl = promote(sg::post_process_companion_rs(api_impl), &api_module);
    let (api_impl, api_owned) = own_iterated_slice_params(&api_impl);

    // db.at → db.rs
    let db_file = back_dir.join("db.at");
    let (db, db_owned) = if db_file.exists() {
        let content = read(&db_file)?;
        input_hashes.push(("db".to_string(), hash(&content)));
        let (code, owned) = own_iterated_slice_params(&sg::post_process_db_rs(transpile(
            "db",
            &content,
            Some(&back_dir),
        )?));
        (Some(code), owned)
    } else {
        (None, Vec::new())
    };

    // companion *.at → <stem>.rs
    let mut companions: Vec<(String, String)> = Vec::new();
    let mut companion_owned: Vec<(String, String)> = Vec::new();
    for (stem, content) in companion_sources(&back_dir)? {
        input_hashes.push((stem.clone(), hash(&content)));
        let code = transpile(&stem, &content, Some(&back_dir))?;
        let (code, owned) =
            own_iterated_slice_params(&promote(sg::post_process_companion_rs(code), &api_module));
        companions.push((stem, code));
        companion_owned.extend(owned);
    }

    // A module delegating to another module's now-owned list parameter
    // passes `param.to_vec()`.
    let others_owned = |skip: &str| -> Vec<(String, String)> {
        let mut all = Vec::new();
        if skip != "api_impl" {
            all.extend(api_owned.iter().cloned());
        }
        if skip != "db" {
            all.extend(db_owned.iter().cloned());
        }
        all.extend(companion_owned.iter().cloned());
        all
    };
    let api_impl = forward_owned_slice_args(&api_impl, &others_owned("api_impl"));
    let db = db.map(|code| forward_owned_slice_args(&code, &others_owned("db")));
    let companions: Vec<(String, String)> = companions
        .into_iter()
        .map(|(stem, code)| {
            let code = forward_owned_slice_args(&code, &others_owned(&stem));
            (stem, code)
        })
        .collect();

    // F-1 (review): an enum, alias or fieldless contract type has no record
    // form — the type emitter would write an empty struct next to the real
    // definition. Refuse by name instead of producing a crate that fails
    // to compile.
    if let Some(t) = api_module
        .types
        .iter()
        .find(|t| t.alias_of.is_some() || t.fields.is_empty())
    {
        let kind = if t.alias_of.is_some() {
            "an alias"
        } else {
            "not a record with fields"
        };
        return Err(format!(
            "tauri.backend.type-shape: contract type `{}` is {kind}; only record types can cross Tauri IPC (nothing was written)",
            t.name
        )
        .into());
    }
    let package_name = auto_api_gen::api_gen::tauri_backend_package_name(root_dir);
    let lib_ident = auto_api_gen::api_gen::tauri_backend_lib_ident(root_dir);

    let mut files: Vec<(String, String)> = Vec::new();
    files.push(("src/types.rs".to_string(), emit_types(&api_module.types)));
    files.push(("src/api_impl.rs".to_string(), api_impl.clone()));
    if let Some(db) = db {
        files.push(("src/db.rs".to_string(), db));
    }
    for (stem, code) in &companions {
        files.push((format!("src/{stem}.rs"), code.clone()));
    }
    let (api_rs, commands) = emit_adapter(&api_impl, &api_module)?;
    files.push(("src/api.rs".to_string(), api_rs));

    let mut lib = String::from(
        "// Auto-generated by auto-ui-tools tauri_backend (PLAN-1073) — do not edit.\n",
    );
    for m in ["types", "api_impl", "api"] {
        lib.push_str("pub mod ");
        lib.push_str(m);
        lib.push_str(";\n");
    }
    if files.iter().any(|(p, _)| p == "src/db.rs") {
        lib.push_str("pub mod db;\n");
    }
    for (stem, _) in &companions {
        lib.push_str("pub mod ");
        lib.push_str(stem);
        lib.push_str(";\n");
    }
    files.push(("src/lib.rs".to_string(), lib));

    let joined: Vec<&str> = files.iter().map(|(_, c)| c.as_str()).collect();
    files.push((
        "Cargo.toml".to_string(),
        emit_cargo_toml(root_dir, &package_name, &lib_ident, &joined)?,
    ));

    let source_hashes: std::collections::BTreeMap<String, String> =
        input_hashes.iter().cloned().collect();
    let receipt = serde_json::to_string_pretty(&serde_json::json!({
        "schema_version": 1,
        "generator": concat!("auto-ui-tools/", env!("CARGO_PKG_VERSION"), " tauri_backend (PLAN-1073)"),
        "package_name": package_name,
        "lib_ident": lib_ident,
        "endpoints": api_module.endpoints.iter().map(|e| e.fn_name.clone()).collect::<Vec<_>>(),
        "commands": commands,
        "source_hashes": source_hashes,
    }))
    .map_err(|e| format!("tauri.backend.receipt: {e}"))?;
    files.push(("generation.json".to_string(), receipt + "\n"));

    Ok(Some(TauriBackendPlan {
        package_name,
        lib_ident,
        files,
        commands,
        input_hashes,
    }))
}

fn read(path: &Path) -> AutoResult<String> {
    std::fs::read_to_string(path)
        .map_err(|e| format!("tauri.backend.read: {}: {e}", path.display()).into())
}

fn hash(content: &str) -> String {
    format!("{:x}", auto_api_gen::api_gen::fnv1a(content.as_bytes()))
}

fn transpile(module: &str, content: &str, source_dir: Option<&Path>) -> AutoResult<String> {
    auto_api_gen::shared_generation::transpile_back_module_to_rs_with_proofs(
        module,
        content,
        source_dir.map(Path::to_path_buf),
    )
    .map(|(code, _)| code)
    .map_err(|e| format!("tauri.backend.transpile: {module}.at: {e}").into())
}

/// Contract-shaped structs defined inside a transpiled module become
/// re-exports of the single `crate::types` definition.
fn promote(code: String, api_module: &auto_lang_core::api::ApiModule) -> String {
    auto_api_gen::shared_generation::promote_api_types_in_companion(&code, &api_module.types)
}

/// a2r types a `[]T` parameter as `&[T]` but iterates it as `for x in &param`
/// (`&&[T]` is not an iterator — E0277). Where a function iterates a slice
/// parameter, the parameter becomes an owned `Vec<T>`. Returns the rewritten
/// code and the `(function, parameter)` pairs that were owned, so delegating
/// callers can be aligned by [`forward_owned_slice_args`]. Mechanical,
/// signature-local, and limited to parameters the body actually iterates by
/// reference.
fn own_iterated_slice_params(code: &str) -> (String, Vec<(String, String)>) {
    let mut out = code.to_string();
    let mut owned = Vec::new();
    let mut scanned = 0usize;
    while let Some(rel) = out[scanned..].find("\npub fn ") {
        let sig_start = scanned + rel + 1;
        let open = match out[sig_start..].find('(') {
            Some(i) => sig_start + i,
            None => break,
        };
        let bytes = out.as_bytes();
        let (mut depth, mut i) = (0i32, open);
        while i < bytes.len() {
            match bytes[i] {
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let params = &out[open + 1..i];
        let body_end = out[i..].find("\n}\n").map(|e| i + e);
        let mut edited = params.to_string();
        for part in split_top_level(params) {
            let Some((name, ty)) = part.trim().split_once(':') else {
                continue;
            };
            let (name, ty) = (name.trim(), ty.trim());
            let Some(inner) = ty.strip_prefix("&[").and_then(|s| s.strip_suffix(']')) else {
                continue;
            };
            let iterated = body_end.is_some_and(|end| {
                let body = &out[i..end];
                ["in &", "in &mut "].iter().any(|kw| {
                    body.contains(&format!("{kw}{name} {{"))
                        || body.contains(&format!("{kw}{name})"))
                })
            });
            if iterated {
                edited = edited.replace(&format!("{name}: {ty}"), &format!("{name}: Vec<{inner}>"));
                owned.push((fn_name(&out[sig_start..open]), name.to_string()));
            }
        }
        if edited != params {
            out.replace_range(open + 1..i, &edited);
        }
        scanned = sig_start + 4;
    }
    (out, owned)
}

/// Function name of a signature fragment `pub fn name(`.
fn fn_name(sig: &str) -> String {
    sig.trim_start_matches("pub fn ")
        .split('(')
        .next()
        .unwrap_or("")
        .trim()
        .to_string()
}

/// Align delegating callers with slice parameters another module now owns:
/// a call `f(.., p, ..)` to an owned `(f, p)` whose argument is the bare
/// parameter name passes `p.to_vec()`.
fn forward_owned_slice_args(code: &str, owned: &[(String, String)]) -> String {
    if owned.is_empty() {
        return code.to_string();
    }
    let mut out = code.to_string();
    for (f, p) in owned {
        let needle = format!("{f}(");
        let mut scanned = 0usize;
        while let Some(hit) = out[scanned..].find(&needle) {
            let call = scanned + hit;
            // Skip the definition itself (`fn f(`).
            let is_def = out[..call].trim_end().ends_with("fn");
            let open = call + needle.len() - 1;
            let bytes = out.as_bytes();
            let (mut depth, mut i) = (0i32, open);
            while i < bytes.len() {
                match bytes[i] {
                    b'(' | b'<' | b'[' => depth += 1,
                    b')' | b'>' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
            if i >= bytes.len() {
                break;
            }
            let args = &out[open + 1..i];
            let rewritten = split_top_level(args)
                .into_iter()
                .map(|a| {
                    if a.trim() == p.as_str() {
                        format!("{p}.to_vec()")
                    } else {
                        a.to_string()
                    }
                })
                .collect::<Vec<_>>()
                .join(",");
            if !is_def && rewritten != args {
                out.replace_range(open + 1..i, &rewritten);
            }
            scanned = open + 1;
        }
    }
    out
}

fn companion_sources(back_dir: &Path) -> AutoResult<Vec<(String, String)>> {
    let mut stems: Vec<String> = std::fs::read_dir(back_dir)
        .map_err(|e| format!("tauri.backend.read-dir: {}: {e}", back_dir.display()))?
        .flatten()
        .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("at"))
        .filter_map(|e| {
            e.path()
                .file_stem()
                .and_then(|s| s.to_str())
                .map(str::to_string)
        })
        .filter(|stem| stem != "api" && stem != "db")
        .collect();
    stems.sort();
    let mut out = Vec::new();
    for stem in stems {
        if RESERVED_STEMS.contains(&stem.as_str()) {
            return Err(format!(
                "tauri.backend.module-reserved: `{stem}.at` claims the generator-owned module `{stem}`; rename the file (nothing was written)"
            )
            .into());
        }
        if !is_rust_ident(&stem) {
            return Err(format!(
                "tauri.backend.module-name: `{stem}.at` is not a valid Rust module name; rename the file (nothing was written)"
            )
            .into());
        }
        out.push((stem.clone(), read(&back_dir.join(format!("{stem}.at")))?));
    }
    Ok(out)
}

fn is_rust_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !matches!(
            s,
            "as" | "break"
                | "const"
                | "continue"
                | "crate"
                | "dyn"
                | "else"
                | "enum"
                | "extern"
                | "false"
                | "fn"
                | "for"
                | "if"
                | "impl"
                | "in"
                | "let"
                | "loop"
                | "match"
                | "mod"
                | "move"
                | "mut"
                | "pub"
                | "ref"
                | "return"
                | "self"
                | "Self"
                | "static"
                | "struct"
                | "super"
                | "trait"
                | "true"
                | "type"
                | "unsafe"
                | "use"
                | "where"
                | "while"
        )
}

/// Storage type of a contract field — the a2r view (`int` → `i64`), so the
/// struct the transpiled bodies construct is the struct IPC serializes.
fn backend_type(ty: &str) -> String {
    let ty = ty.trim();
    if let Some(inner) = ty.strip_prefix('?') {
        return format!("Option<{}>", backend_type(inner));
    }
    if let Some(inner) = ty.strip_suffix('?') {
        return format!("Option<{}>", backend_type(inner));
    }
    match ty {
        "int" => "i64".to_string(),
        "str" => "String".to_string(),
        "bool" => "bool".to_string(),
        "float" => "f64".to_string(),
        "any" => "serde_json::Value".to_string(),
        s if s.starts_with('[') => {
            let inner = s.trim_start_matches(|c: char| c == '[' || c == ']' || c.is_numeric());
            format!("Vec<{}>", backend_type(inner))
        }
        s if s.starts_with('(') && s.ends_with(')') => {
            let inner = &s[1..s.len() - 1];
            let (mut parts, mut depth, mut last) = (Vec::new(), 0i32, 0usize);
            for (i, c) in inner.char_indices() {
                match c {
                    '(' | '[' | '{' => depth += 1,
                    ')' | ']' | '}' => depth -= 1,
                    ',' if depth == 0 => {
                        parts.push(backend_type(&inner[last..i]));
                        last = i + 1;
                    }
                    _ => {}
                }
            }
            parts.push(backend_type(&inner[last..]));
            format!("({})", parts.join(", "))
        }
        s => s.to_string(),
    }
}

fn emit_types(types: &[auto_lang_core::api::ApiType]) -> String {
    let mut out = String::from("use serde::{Deserialize, Serialize};\n\n");
    for t in types {
        if let Some(doc) = &t.doc {
            for line in doc.lines() {
                out.push_str("/// ");
                out.push_str(line);
                out.push('\n');
            }
        }
        out.push_str("#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]\n");
        out.push_str(&format!("pub struct {} {{\n", t.name));
        for f in &t.fields {
            let ty = backend_type(&f.ty);
            if f.optional && !ty.starts_with("Option<") {
                out.push_str("    #[serde(default, skip_serializing_if = \"Option::is_none\")]\n");
                out.push_str(&format!("    pub {}: Option<{}>,\n", f.name, ty));
            } else {
                out.push_str(&format!("    pub {}: {},\n", f.name, ty));
            }
        }
        out.push_str("}\n\n");
    }
    out
}

/// Path dependency on an Auto crate, relative to the generated crate.
fn path_dep(crate_dir: &Path, lang_root: &Option<PathBuf>, rel: &str) -> Option<String> {
    let dir = lang_root.as_ref()?.join(rel);
    dir.is_dir()
        .then(|| auto_api_gen::rust_workspace::compute_relative_path(crate_dir, &dir))
}

fn emit_cargo_toml(
    root_dir: &Path,
    package_name: &str,
    lib_ident: &str,
    code: &[&str],
) -> AutoResult<String> {
    let crate_dir = tauri_backend_dir(root_dir);
    let lang_root = auto_api_gen::rust_workspace::find_lang_repo_root(root_dir);
    let uses = |needle: &str| code.iter().any(|c| c.contains(needle));

    let mut deps = String::new();
    deps.push_str("serde = { version = \"1\", features = [\"derive\"] }\n");
    deps.push_str("serde_json = \"1\"\n");
    if uses("once_cell::") {
        deps.push_str("once_cell = \"1\"\n");
    }
    // Stream adapters and a2r's `~Stream` bodies are `futures::Stream`.
    if uses("futures::") {
        deps.push_str("futures = \"0.3\"\n");
    }
    // a2r wraps `yield` generator bodies (`~Stream<T>`) in `async_stream::stream!`.
    if uses("async_stream::") {
        deps.push_str("async-stream = \"0.3\"\n");
    }
    if uses("tokio::") {
        deps.push_str(
            "tokio = { version = \"1\", features = [\"rt\", \"sync\", \"time\", \"macros\"] }\n",
        );
    }
    // Runtime crates only when the transpiled code actually references them.
    for (needle, dep, rel) in [
        ("a2r_std", "a2r-std", "crates/a2r-std"),
        ("auto_lang::", "auto-lang", "crates/auto-lang"),
        (
            "auto_lang_core::",
            "auto-lang-core",
            "crates/auto-lang-core",
        ),
        (
            "auto_media_core::",
            "auto-media-core",
            "crates/auto-media-core",
        ),
    ] {
        if uses(needle) {
            let path = path_dep(&crate_dir, &lang_root, rel).ok_or_else(|| {
                format!(
                    "tauri.backend.runtime-dep: generated code uses `{needle}` but the Auto language repository was not located from `{}` (nothing was written)",
                    root_dir.display()
                )
            })?;
            deps.push_str(&format!("{dep} = {{ path = \"{path}\" }}\n"));
        }
    }

    Ok(format!(
        "[package]\nname = \"{package_name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[lib]\nname = \"{lib_ident}\"\npath = \"src/lib.rs\"\n\n[dependencies]\n{deps}\n# Standalone crate: never a member of an enclosing workspace.\n[workspace]\n"
    ))
}

/// Signature of a transpiled `pub fn name(params) -> Ret {`.
fn find_signature(code: &str, name: &str) -> Option<(Vec<(String, String)>, String)> {
    let needle = format!("pub fn {name}(");
    let start = code.find(&needle)?;
    // Must begin a line: `x.pub fn` is not a definition.
    if code[..start].chars().next_back().is_some_and(|c| c != '\n') {
        return None;
    }
    let params_open = start + needle.len() - 1;
    let bytes = code.as_bytes();
    let (mut depth, mut i) = (0i32, params_open);
    while i < bytes.len() {
        match bytes[i] {
            b'(' | b'<' | b'[' => depth += 1,
            b')' | b'>' | b']' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            _ => {}
        }
        i += 1;
    }
    if i >= bytes.len() {
        return None;
    }
    let params_text = &code[params_open + 1..i];
    let rest = &code[i + 1..];
    let brace = rest.find('{')?;
    let ret = rest[..brace]
        .trim()
        .trim_start_matches("->")
        .trim()
        .to_string();
    let mut params = Vec::new();
    for part in split_top_level(params_text) {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (pname, ptype) = part.split_once(':')?;
        params.push((pname.trim().to_string(), ptype.trim().to_string()));
    }
    Some((params, ret))
}

fn split_top_level(s: &str) -> Vec<&str> {
    let (mut out, mut depth, mut last) = (Vec::new(), 0i32, 0usize);
    for (i, c) in s.char_indices() {
        match c {
            '(' | '<' | '[' => depth += 1,
            ')' | '>' | ']' => depth -= 1,
            ',' if depth == 0 => {
                out.push(&s[last..i]);
                last = i + 1;
            }
            _ => {}
        }
    }
    out.push(&s[last..]);
    out
}

/// Inner type of `Vec<T>` / `&[T]`; `"\0"` (never a real type) otherwise.
fn vec_inner(ty: &str) -> &str {
    ty.strip_prefix("Vec<")
        .or_else(|| ty.strip_prefix("&["))
        .and_then(|s| s.strip_suffix('>').or_else(|| s.strip_suffix(']')))
        .unwrap_or("\0")
}

fn is_int(ty: &str) -> bool {
    matches!(
        ty,
        "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64"
    )
}

/// Expression turning an IPC argument into the implementation's parameter.
fn adapt_arg(
    name: &str,
    ipc_ty: &str,
    impl_ty: &str,
    optional: bool,
    default: Option<&str>,
) -> Result<String, String> {
    if optional {
        let base = ipc_ty
            .strip_prefix("Option<")
            .and_then(|s| s.strip_suffix('>'))
            .unwrap_or(ipc_ty);
        if impl_ty == ipc_ty {
            return Ok(name.to_string());
        }
        // `Option<i32>` → `Option<i64>`: map the width, keep the option.
        if let (Some(i), Some(c)) = (
            impl_ty
                .strip_prefix("Option<")
                .and_then(|s| s.strip_suffix('>')),
            ipc_ty
                .strip_prefix("Option<")
                .and_then(|s| s.strip_suffix('>')),
        ) {
            if is_int(i) && is_int(c) {
                return Ok(format!("{name}.map(|v| v as {i})"));
            }
        }
        let fallback = match default {
            Some(d) if !d.is_empty() => d.to_string(),
            Some(_) => "Default::default()".to_string(),
            None => {
                return Err(format!(
                "optional parameter `{name}` has no default value to unwrap for the implementation"
            ))
            }
        };
        let value = format!("{name}.unwrap_or({fallback})");
        return adapt_arg(&value, base, impl_ty, false, None);
    }
    if impl_ty == ipc_ty {
        return Ok(name.to_string());
    }
    match (impl_ty, ipc_ty) {
        (i, "String") if i == "&str" => Ok(format!("{name}.as_str()")),
        (i, c) if is_int(i) && is_int(c) => Ok(format!("{name} as {i}")),
        ("f64", "f32") | ("f32", "f64") => Ok(format!("{name} as {impl_ty}")),
        // Owned IPC record/list → borrowed implementation parameter.
        (i, c) if i.strip_prefix('&') == Some(c) => Ok(format!("&{name}")),
        // List of a different integer width: widen/narrow the elements (the
        // same element type is a plain move or borrow, below).
        (i, c)
            if c.starts_with("Vec<")
                && (i.starts_with("&[") || i.starts_with("&Vec<") || i.starts_with("Vec<"))
                && vec_inner(c) != vec_inner(i)
                && is_int(vec_inner(c))
                && is_int(vec_inner(i)) =>
        {
            let inner = vec_inner(i);
            if i.starts_with('&') {
                Ok(format!(
                    "&{name}.iter().copied().map(|v| v as {inner}).collect::<Vec<{inner}>>()"
                ))
            } else {
                Ok(format!(
                    "{name}.into_iter().map(|v| v as {inner}).collect::<Vec<{inner}>>()"
                ))
            }
        }
        (i, c) if i.starts_with("&[") && c.starts_with("Vec<") && vec_inner(i) == vec_inner(c) => {
            Ok(format!("&{name}"))
        }
        _ => Err(format!(
            "parameter `{name}`: IPC type `{ipc_ty}` cannot be bridged to the implementation's `{impl_ty}`"
        )),
    }
}

/// Inner type of `Option<T>`.
fn option_inner(ty: &str) -> Option<&str> {
    ty.strip_prefix("Option<").and_then(|s| s.strip_suffix('>'))
}

/// Expression turning the implementation's result into the IPC return type.
fn adapt_ret(expr: &str, ipc_ty: &str, impl_ty: &str) -> Result<String, String> {
    if ipc_ty == impl_ty {
        return Ok(expr.to_string());
    }
    match (impl_ty, ipc_ty) {
        (i, c) if is_int(i) && is_int(c) => Ok(format!("({expr}) as {c}")),
        ("&str", "String") => Ok(format!("({expr}).to_string()")),
        ("f64", "f32") | ("f32", "f64") => Ok(format!("({expr}) as {ipc_ty}")),
        (i, c)
            if i.starts_with("Vec<")
                && c.starts_with("Vec<")
                && is_int(vec_inner(i))
                && is_int(vec_inner(c)) =>
        {
            Ok(format!(
                "({expr}).into_iter().map(|v| v as {}).collect()",
                vec_inner(c)
            ))
        }
        (i, c)
            if option_inner(i)
                .zip(option_inner(c))
                .is_some_and(|(i, c)| is_int(i) && is_int(c)) =>
        {
            Ok(format!(
                "({expr}).map(|v| v as {})",
                option_inner(c).unwrap()
            ))
        }
        _ => Err(format!(
            "implementation returns `{impl_ty}` but the command returns `{ipc_ty}`"
        )),
    }
}

/// Item type of a transpiled stream source (`impl futures::Stream<Item = T>`
/// or `impl Stream<Item = T>`); `None` when the return type is not a stream.
fn stream_source_item(impl_ret: &str) -> Option<String> {
    let t = impl_ret.trim();
    let t = t.strip_prefix("impl ")?.trim_start();
    let t = t.strip_prefix("futures::").unwrap_or(t).trim_start();
    let t = t.strip_prefix("Stream<Item = ")?.trim();
    let t = t.trim_end_matches("+ Send").trim_end();
    Some(t.strip_suffix('>')?.trim().to_string())
}

fn stream_item(return_type: &str) -> Option<&str> {
    // The extractor records `~Stream<Note>` as `Stream<Note>`; accept both.
    let t = return_type.trim().trim_start_matches('~');
    for prefix in ["Stream<", "Iter<"] {
        if let Some(inner) = t.strip_prefix(prefix) {
            return Some(inner.strip_suffix('>').unwrap_or(inner).trim());
        }
    }
    None
}

/// The adapter module and the list of IPC-callable commands.
fn emit_adapter(
    api_impl: &str,
    api_module: &auto_lang_core::api::ApiModule,
) -> AutoResult<(String, Vec<String>)> {
    use auto_lang_core::api::contract::ResponseKind;
    use auto_lang_core::api::targets::tauri::tauri_ipc_type;

    let mut out = String::from(
        "// Auto-generated by auto-ui-tools tauri_backend (PLAN-1073) — do not edit.\n// IPC-shaped entry points: what the Tauri commands call.\nuse crate::api_impl;\n",
    );
    if !api_module.types.is_empty() {
        out.push_str("use crate::types::*;\n");
    }
    let mut commands = Vec::new();

    for ep in &api_module.endpoints {
        if ep.response == ResponseKind::Upload || ep.response == ResponseKind::File {
            continue;
        }
        let context = format!("tauri.backend.adapter: endpoint `{}`", ep.fn_name);
        let Some((impl_params, impl_ret)) = find_signature(api_impl, &ep.fn_name) else {
            return Err(format!(
                "{context}: the transpiled api module has no `pub fn {}` (nothing was written)",
                ep.fn_name
            )
            .into());
        };
        if impl_params.len() != ep.params.len() {
            return Err(format!(
                "{context}: the contract declares {} parameter(s) but the transpiled function takes {}",
                ep.params.len(),
                impl_params.len()
            )
            .into());
        }

        let mut sig_params = Vec::new();
        let mut args = Vec::new();
        for (p, (iname, ity)) in ep.params.iter().zip(&impl_params) {
            if iname != &p.name {
                return Err(format!(
                    "{context}: contract parameter `{}` is `{iname}` in the transpiled function",
                    p.name
                )
                .into());
            }
            let ipc_ty = tauri_ipc_type(&p.ty);
            let sig_ty = if p.optional {
                format!("Option<{ipc_ty}>")
            } else {
                ipc_ty.clone()
            };
            args.push(
                adapt_arg(&p.name, &sig_ty, ity, p.optional, p.default.as_deref())
                    .map_err(|e| format!("{context}: {e}"))?,
            );
            sig_params.push(format!("{}: {}", p.name, sig_ty));
        }
        let call = format!("api_impl::{}({})", ep.fn_name, args.join(", "));
        let ipc_ret = tauri_ipc_type(&ep.return_type);

        if ep.response == ResponseKind::Stream {
            let item_ty = tauri_ipc_type(stream_item(&ep.return_type).ok_or_else(|| {
                format!(
                    "{context}: stream return type `{}` has no element type",
                    ep.return_type
                )
            })?);
            // a2r emits `~Stream<T>` as `impl futures::Stream<Item = T>`; a
            // plain `Vec<T>` source is wrapped in `futures::stream::iter`.
            let source_item = stream_source_item(&impl_ret);
            let body = match (&source_item, impl_ret.strip_prefix("Vec<")) {
                (Some(x), _) if x == &item_ty => call,
                (Some(x), _) => {
                    let mapped = adapt_ret("v", &item_ty, x)
                        .map_err(|e| format!("{context}: {e}"))?;
                    format!("futures::StreamExt::map({call}, |v| {mapped})")
                }
                (None, Some(vec)) => {
                    let inner = vec.strip_suffix('>').ok_or_else(|| {
                        format!("{context}: malformed stream source `{impl_ret}`")
                    })?;
                    let mapped = adapt_ret("v", &item_ty, inner)
                        .map_err(|e| format!("{context}: {e}"))?;
                    format!("futures::stream::iter({call}.into_iter().map(|v| {mapped}))")
                }
                (None, None) => {
                    return Err(format!(
                        "{context}: the transpiled function returns `{impl_ret}`; only a stream or a `Vec<Item>` source is bridged (nothing was written)"
                    )
                    .into())
                }
            };
            out.push_str(&format!(
                "/// Yields the items the Tauri command streams to its Channel.\npub fn {name}({sig}) -> impl futures::Stream<Item = {item_ty}> + Send {{\n    {body}\n}}\n\n",
                name = ep.fn_name,
                sig = sig_params.join(", "),
            ));
        } else {
            let (ret_sig, body) = if impl_ret.is_empty() || impl_ret == "()" {
                (String::new(), call)
            } else {
                let body =
                    adapt_ret(&call, &ipc_ret, &impl_ret).map_err(|e| format!("{context}: {e}"))?;
                (format!(" -> {ipc_ret}"), body)
            };
            out.push_str(&format!(
                "pub fn {name}({sig}){ret_sig} {{\n    {body}\n}}\n\n",
                name = ep.fn_name,
                sig = sig_params.join(", "),
            ));
        }
        commands.push(ep.fn_name.clone());
    }

    Ok((out, commands))
}

/// Stage the plan and swap it in; an existing crate survives every failure.
fn commit_plan(root_dir: &Path, plan: &TauriBackendPlan) -> AutoResult<()> {
    let crate_dir = tauri_backend_dir(root_dir);
    let parent = crate_dir
        .parent()
        .ok_or_else(|| {
            format!(
                "tauri.backend.commit: `{}` has no parent",
                crate_dir.display()
            )
        })?
        .to_path_buf();
    let pending = parent.join("rust.pending");
    let retired = parent.join(format!("rust.old-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&retired);

    std::fs::create_dir_all(&parent)
        .map_err(|e| format!("tauri.backend.commit: create {}: {e}", parent.display()))?;
    // A leftover stage from an interrupted run is never trusted.
    let _ = std::fs::remove_dir_all(&pending);
    std::fs::create_dir_all(pending.join("src"))
        .map_err(|e| format!("tauri.backend.commit: create stage: {e}"))?;
    let stage_err = |e: std::io::Error| {
        let _ = std::fs::remove_dir_all(&pending);
        format!("tauri.backend.commit: write stage: {e}")
    };
    for (rel, content) in &plan.files {
        let path = pending.join(rel);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(stage_err)?;
        }
        std::fs::write(&path, content).map_err(stage_err)?;
    }

    let had_old = crate_dir.exists();
    if had_old {
        std::fs::rename(&crate_dir, &retired).map_err(|e| {
            let _ = std::fs::remove_dir_all(&pending);
            format!("tauri.backend.commit: retire old crate: {e}")
        })?;
    }
    if let Err(e) = std::fs::rename(&pending, &crate_dir) {
        if had_old {
            std::fs::rename(&retired, &crate_dir).map_err(|e2| {
                format!(
                    "tauri.backend.commit: swap failed ({e}) AND the old crate could not be restored ({e2}); it is kept at {}",
                    retired.display()
                )
            })?;
        }
        let _ = std::fs::remove_dir_all(&pending);
        return Err(format!("tauri.backend.commit: swap failed: {e}").into());
    }
    let _ = std::fs::remove_dir_all(&retired);

    // Generated cargo builds share the workspace target directory.
    if let Err(e) = auto_api_gen::rust_workspace::write_shared_cargo_config(root_dir, "back") {
        eprintln!("  ⚠ tauri backend: shared cargo target not configured: {e}");
    }
    println!(
        "  ✓ Generated Tauri backend crate: {} ({} command(s))",
        crate_dir.display(),
        plan.commands.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan1073_backend_type_matches_a2r_storage_view() {
        assert_eq!(backend_type("int"), "i64");
        assert_eq!(backend_type("str"), "String");
        assert_eq!(backend_type("?Todo"), "Option<Todo>");
        assert_eq!(backend_type("[]Todo"), "Vec<Todo>");
        assert_eq!(backend_type("[3]int"), "Vec<i64>");
        assert_eq!(backend_type("(str, int)"), "(String, i64)");
    }

    #[test]
    fn plan1073_adapt_arg_and_ret_bridge_ipc_to_implementation() {
        assert_eq!(
            adapt_arg("text", "String", "&str", false, None).unwrap(),
            "text.as_str()"
        );
        assert_eq!(
            adapt_arg("id", "i32", "i64", false, None).unwrap(),
            "id as i64"
        );
        assert_eq!(
            adapt_arg("req", "Req", "&Req", false, None).unwrap(),
            "&req"
        );
        assert_eq!(adapt_arg("n", "i32", "i32", false, None).unwrap(), "n");
        // List elements follow the integer-width conversion; the list itself
        // is borrowed when the implementation takes a slice.
        assert_eq!(
            adapt_arg("xs", "Vec<i32>", "&[i64]", false, None).unwrap(),
            "&xs.iter().copied().map(|v| v as i64).collect::<Vec<i64>>()"
        );
        assert_eq!(
            adapt_arg("xs", "Vec<i64>", "&[i64]", false, None).unwrap(),
            "&xs"
        );
        assert_eq!(
            adapt_arg("xs", "Vec<i32>", "Vec<i64>", false, None).unwrap(),
            "xs.into_iter().map(|v| v as i64).collect::<Vec<i64>>()"
        );
        assert!(adapt_arg("xs", "Vec<String>", "&[i64]", false, None).is_err());
        assert_eq!(
            adapt_arg("done", "Option<bool>", "bool", true, Some("false")).unwrap(),
            "done.unwrap_or(false)"
        );
        assert!(adapt_arg("x", "i32", "String", false, None).is_err());
        assert!(adapt_arg("x", "Option<bool>", "bool", true, None).is_err());
        assert_eq!(adapt_ret("f()", "i32", "i64").unwrap(), "(f()) as i32");
        assert_eq!(
            adapt_ret("f()", "String", "&str").unwrap(),
            "(f()).to_string()"
        );
        assert!(adapt_ret("f()", "Vec<A>", "Vec<B>").is_err());
    }

    #[test]
    fn plan1073_find_signature_reads_transpiled_functions() {
        let code = "pub fn a(x: i64, y: &str) -> Vec<Todo> {\n    todo!()\n}\npub fn b() {\n}\n";
        let (p, r) = find_signature(code, "a").unwrap();
        assert_eq!(
            p,
            vec![
                ("x".to_string(), "i64".to_string()),
                ("y".to_string(), "&str".to_string())
            ]
        );
        assert_eq!(r, "Vec<Todo>");
        assert_eq!(find_signature(code, "b").unwrap(), (vec![], String::new()));
        assert!(find_signature(code, "c").is_none());
        assert!(find_signature("let z = q.pub fn a() {}", "a").is_none());
    }

    #[test]
    fn plan1073_stream_sources_are_recognized() {
        assert_eq!(
            stream_source_item("impl futures::Stream<Item = Note>").as_deref(),
            Some("Note")
        );
        assert_eq!(
            stream_source_item("impl Stream<Item = i64> + Send").as_deref(),
            Some("i64")
        );
        assert_eq!(stream_source_item("Vec<Note>"), None);
        assert_eq!(stream_source_item("~Stream<Note>"), None);
        assert_eq!(stream_item("~Stream<Note>"), Some("Note"));
        assert_eq!(stream_item("Stream<Note>"), Some("Note"));
    }

    #[test]
    fn plan1073_companion_stems_are_validated() {
        assert!(is_rust_ident("repository"));
        assert!(is_rust_ident("_priv"));
        assert!(!is_rust_ident("2fast"));
        assert!(!is_rust_ident("my-mod"));
        assert!(!is_rust_ident("type"));
        // Reserved names are valid idents refused by the generator itself.
        assert!(RESERVED_STEMS.contains(&"types") && is_rust_ident("types"));
    }
}

// ---------------------------------------------------------------------------
// Tauri shell wiring (PLAN-1073)
// ---------------------------------------------------------------------------

/// Marker in the capability description identifying a generator-owned file.
const CAPABILITY_MARKER: &str = "auto-ui-tools tauri_backend (PLAN-1073)";

/// Commands registered by a generated `commands.rs`, in `generate_handler!`
/// order.
pub(crate) fn registered_commands(commands_rs: &str) -> Vec<String> {
    let Some(open) = commands_rs.find("generate_handler![") else {
        return Vec::new();
    };
    let rest = &commands_rs[open + "generate_handler![".len()..];
    let Some(close) = rest.find(']') else {
        return Vec::new();
    };
    rest[..close]
        .split(',')
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_string)
        .collect()
}

/// `src-tauri/Cargo.toml` with the backend crate as a path dependency. Any
/// dependency line left by the pre-1073 wiring (`../../rust`,
/// `../../../back/rust` — neither resolved to the generated crate) is
/// dropped, so re-wiring an existing shell converges to one line.
pub(crate) fn shell_cargo_dependency(
    cargo_toml: &str,
    package_name: &str,
    rel_path: &str,
    needs_futures: bool,
) -> Result<String, String> {
    let mut out = String::with_capacity(cargo_toml.len() + 64);
    let mut inserted = false;
    for line in cargo_toml.split_inclusive('\n') {
        let is_backend = line.trim_start().starts_with(&format!("{package_name} = "))
            || line.contains("path = \"../../rust\"")
            || line.contains("path = \"../../../back/rust\"");
        if is_backend {
            continue;
        }
        out.push_str(line);
        if !inserted && line.trim() == "[dependencies]" {
            out.push_str(&format!("{package_name} = {{ path = \"{rel_path}\" }}\n"));
            // Stream commands consume the adapter with `futures::StreamExt`.
            if needs_futures && !cargo_toml.lines().any(|l| l.starts_with("futures = ")) {
                out.push_str("futures = \"0.3\"\n");
            }
            inserted = true;
        }
    }
    if !inserted {
        return Err("tauri.shell.cargo: src-tauri/Cargo.toml has no [dependencies] section".into());
    }
    Ok(out)
}

/// `src-tauri/src/lib.rs` with the commands module registered and the backend
/// crate bound to the name the commands call (`api::<fn>`).
pub(crate) fn shell_lib_rs(lib_rs: &str, lib_ident: &str) -> String {
    let mut body = lib_rs.to_string();
    if !body.contains("mod commands;") {
        body = format!("mod commands;\nuse {lib_ident}::api;\n\n{body}");
    }
    // An earlier wiring bound the crate root under the name `api`; the
    // adapter lives in its `api` module.
    body = body.replace(
        &format!("use {lib_ident} as api;"),
        &format!("use {lib_ident}::api;"),
    );
    if !body.contains("commands::register_commands(") {
        body = body.replace(
            "tauri::Builder::default()",
            "commands::register_commands(tauri::Builder::default())",
        );
    }
    body
}

/// `src-tauri/build.rs` declaring the app command permissions Tauri's ACL
/// checks at runtime. Without the manifest every command is refused; with it,
/// a command is allowed only where a capability grants `allow-<command>`.
pub(crate) fn shell_build_rs(commands: &[String]) -> String {
    let list = commands
        .iter()
        .map(|c| format!("{c:?}"))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "fn main() {{\n    tauri_build::try_build(\n        tauri_build::Attributes::new().app_manifest(\n            tauri_build::AppManifest::new().commands(&[{list}]),\n        ),\n    )\n    .expect(\"tauri-build\");\n}}\n"
    )
}

/// `src-tauri/capabilities/default.json` granting window `main` the core
/// defaults and exactly the registered commands. A generator-owned file is
/// regenerated; a user-authored one keeps its content and gains only the
/// missing `allow-<command>` grants.
pub(crate) fn shell_capability(
    existing: Option<&str>,
    commands: &[String],
) -> Result<String, String> {
    // A generator-owned file is regenerated (a command removed from the
    // contract loses its grant); a user-authored one only gains grants.
    let existing = existing.filter(|text| !text.contains(CAPABILITY_MARKER));
    let mut value: serde_json::Value = match existing {
        Some(text) => serde_json::from_str(text)
            .map_err(|e| format!("tauri.shell.capability: default.json is not valid JSON: {e}"))?,
        None => serde_json::json!({
            "$schema": "../gen/schemas/desktop-schema.json",
            "identifier": "default",
            "description": format!(
                "{CAPABILITY_MARKER}: window `main` may use the core defaults and the contract commands"
            ),
            "windows": ["main"],
            "permissions": ["core:default"],
        }),
    };
    let Some(perms) = value.get_mut("permissions").and_then(|p| p.as_array_mut()) else {
        return Err("tauri.shell.capability: default.json has no `permissions` array".into());
    };
    for command in commands {
        // tauri-build derives the permission id with `_` -> `-` (an identifier
        // may not contain underscores).
        let grant = format!("allow-{}", command.replace('_', "-"));
        if !perms.iter().any(|p| p.as_str() == Some(grant.as_str())) {
            perms.push(serde_json::Value::String(grant));
        }
    }
    serde_json::to_string_pretty(&value).map_err(|e| e.to_string())
}

/// Outcome of wiring the shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellWiring {
    pub package_name: String,
    pub lib_ident: String,
    pub commands: Vec<String>,
}

fn write_if_changed(path: &Path, content: &str) -> AutoResult<bool> {
    if std::fs::read_to_string(path).is_ok_and(|old| old == content) {
        return Ok(false);
    }
    std::fs::write(path, content)
        .map(|_| true)
        .map_err(|e| format!("tauri.shell.write: {}: {e}", path.display()).into())
}

/// Wire the initialized Tauri shell (`gen/front/vue/src-tauri`) to the
/// generated backend: dependency, `api` binding, command permissions and the
/// capability. `Ok(None)`: the project has no generated `commands.rs` (no
/// backend contract) — the shell stays as `tauri init` wrote it.
pub fn wire_tauri_shell(root_dir: &Path) -> AutoResult<Option<ShellWiring>> {
    let tauri_dir = root_dir
        .join("gen")
        .join("front")
        .join("vue")
        .join("src-tauri");
    let commands_path = tauri_dir.join("src").join("commands.rs");
    let Ok(commands_rs) = std::fs::read_to_string(&commands_path) else {
        return Ok(None);
    };
    let commands = registered_commands(&commands_rs);
    if commands.is_empty() {
        return Ok(None);
    }
    let package_name = auto_api_gen::api_gen::tauri_backend_package_name(root_dir);
    let lib_ident = auto_api_gen::api_gen::tauri_backend_lib_ident(root_dir);

    let backend_dir = tauri_backend_dir(root_dir);
    if !backend_dir.join("Cargo.toml").is_file() {
        return Err(format!(
            "tauri.shell.backend-missing: commands.rs calls `{lib_ident}` but `{}` has no crate; the backend generation failed (see the error above)",
            backend_dir.display()
        )
        .into());
    }
    let rel = auto_api_gen::rust_workspace::compute_relative_path(&tauri_dir, &backend_dir);

    // Everything is computed before the first write.
    let cargo_path = tauri_dir.join("Cargo.toml");
    let cargo = std::fs::read_to_string(&cargo_path)
        .map_err(|e| format!("tauri.shell.cargo: read {}: {e}", cargo_path.display()))?;
    let cargo = shell_cargo_dependency(
        &cargo,
        &package_name,
        &rel,
        commands_rs.contains("use futures::StreamExt;"),
    )
    .map_err(|e| format!("{e} ({})", cargo_path.display()))?;

    let lib_path = tauri_dir.join("src").join("lib.rs");
    let lib = std::fs::read_to_string(&lib_path)
        .map_err(|e| format!("tauri.shell.lib: read {}: {e}", lib_path.display()))?;
    let lib = shell_lib_rs(&lib, &lib_ident);

    let build = shell_build_rs(&commands);

    let cap_path = tauri_dir.join("capabilities").join("default.json");
    let existing = match std::fs::read_to_string(&cap_path) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            return Err(format!("tauri.shell.capability: read {}: {e}", cap_path.display()).into())
        }
    };
    let capability = shell_capability(existing.as_deref(), &commands)
        .map_err(|e| format!("{e} ({})", cap_path.display()))?;

    write_if_changed(&cargo_path, &cargo)?;
    write_if_changed(&lib_path, &lib)?;
    write_if_changed(&tauri_dir.join("build.rs"), &build)?;
    std::fs::create_dir_all(cap_path.parent().unwrap())
        .map_err(|e| format!("tauri.shell.capability: create dir: {e}"))?;
    write_if_changed(&cap_path, &capability)?;

    println!(
        "  ✓ Tauri shell wired to `{package_name}`: {} command(s) registered and granted to window `main`",
        commands.len()
    );
    Ok(Some(ShellWiring {
        package_name,
        lib_ident,
        commands,
    }))
}

#[cfg(test)]
mod shell_tests {
    use super::*;

    const CARGO: &str = "[package]\nname = \"app\"\n\n[dependencies]\nserde_json = \"1.0\"\ntauri = { version = \"2.13.0\" }\n";

    #[test]
    fn plan1073_shell_cargo_dependency_replaces_stale_pre_1073_lines() {
        let wired =
            shell_cargo_dependency(CARGO, "todo-back", "../../../back/rust", false).unwrap();
        assert!(
            wired.contains(
                "\n[dependencies]\ntodo-back = { path = \"../../../back/rust\" }\nserde_json"
            ),
            "{wired}"
        );
        // Re-wiring drops the pre-1073 unresolved path and converges.
        let stale = wired.replace(
            "todo-back = { path = \"../../../back/rust\" }",
            "api-server = { path = \"../../rust\" }",
        );
        let again =
            shell_cargo_dependency(&stale, "todo-back", "../../../back/rust", false).unwrap();
        assert_eq!(again, wired);
        assert!(!again.contains("../../rust\""));
        assert!(shell_cargo_dependency("[package]\n", "x", "y", false).is_err());
        // Stream commands need `futures`; added once, never duplicated.
        let streaming =
            shell_cargo_dependency(CARGO, "todo-back", "../../../back/rust", true).unwrap();
        assert_eq!(
            streaming.matches("futures = \"0.3\"").count(),
            1,
            "{streaming}"
        );
        assert_eq!(
            shell_cargo_dependency(&streaming, "todo-back", "../../../back/rust", true).unwrap(),
            streaming
        );
    }

    #[test]
    fn plan1073_shell_lib_rs_registers_commands_once() {
        let init = "pub fn run() {\n  tauri::Builder::default()\n    .run(tauri::generate_context!())\n}\n";
        let wired = shell_lib_rs(init, "todo_back");
        assert!(
            wired.starts_with("mod commands;\nuse todo_back::api;\n\npub fn run() {"),
            "{wired}"
        );
        assert!(wired.contains("commands::register_commands(tauri::Builder::default())"));
        // Re-wiring an already wired lib.rs is a no-op.
        assert_eq!(shell_lib_rs(&wired, "todo_back"), wired);
    }

    #[test]
    fn plan1073_shell_build_rs_and_capability_follow_the_registered_commands() {
        let commands_rs = "// x\npub fn register_commands(b: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {\n    b.invoke_handler(tauri::generate_handler![list_todos, create_todo,])\n}\n";
        let commands = registered_commands(commands_rs);
        assert_eq!(commands, vec!["list_todos", "create_todo"]);
        assert!(registered_commands("fn main() {}").is_empty());

        let build = shell_build_rs(&commands);
        assert!(
            build.contains(".commands(&[\"list_todos\", \"create_todo\"])"),
            "{build}"
        );

        let cap = shell_capability(None, &commands).unwrap();
        assert!(cap.contains("\"core:default\""), "{cap}");
        assert!(
            cap.contains("\"allow-list-todos\"") && cap.contains("\"allow-create-todo\""),
            "{cap}"
        );
        assert!(cap.contains("\"main\""), "{cap}");

        // A user-authored capability keeps its content and gains the grants.
        let user = r#"{"identifier":"default","windows":["main","other"],"permissions":["core:default","opengl:default"]}"#;
        let merged = shell_capability(Some(user), &commands).unwrap();
        assert!(
            merged.contains("\"other\"") && merged.contains("opengl:default"),
            "{merged}"
        );
        assert!(merged.contains("allow-create-todo"), "{merged}");
        assert_eq!(shell_capability(Some(user), &commands).unwrap(), merged);
        assert!(shell_capability(Some("{"), &commands).is_err());
        assert!(shell_capability(Some("{\"permissions\": 1}"), &commands).is_err());
    }
}

#[cfg(test)]
mod repair_tests {
    use super::*;

    /// Review F-1/F-2/F-3 closures.
    #[test]
    fn plan1073_review_repairs_bridging_capability_and_type_shape() {
        assert_eq!(
            adapt_ret("f()", "Vec<i32>", "Vec<i64>").unwrap(),
            "(f()).into_iter().map(|v| v as i32).collect()"
        );
        assert_eq!(
            adapt_arg("n", "Option<i32>", "Option<i64>", true, None).unwrap(),
            "n.map(|v| v as i64)"
        );
        assert!(adapt_ret("f()", "Vec<String>", "Vec<i64>").is_err());
        // A generator-owned capability is regenerated: a command removed from
        // the contract loses its grant.
        let owned = shell_capability(None, &["list_notes".into(), "rename_note".into()]).unwrap();
        let regenerated = shell_capability(Some(&owned), &["list_notes".into()]).unwrap();
        assert!(regenerated.contains("allow-list-notes"), "{regenerated}");
        assert!(!regenerated.contains("allow-rename-note"), "{regenerated}");
        // A user-authored capability still only gains grants.
        let user = r#"{"identifier":"default","windows":["main"],"permissions":["core:default","allow-rename-note"]}"#;
        let merged = shell_capability(Some(user), &["list_notes".into()]).unwrap();
        assert!(merged.contains("allow-rename-note") && merged.contains("allow-list-notes"));
    }
}
