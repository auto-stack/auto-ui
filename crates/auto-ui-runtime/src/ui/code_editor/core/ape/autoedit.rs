//! AutoEdit opts in explicitly. A generic CodeEditor, other desktop apps and
//! existing isolated AUTO_APE_ROOT sessions never inherit the editor bundle.
use super::{Catalog, Command, Host, PackageStore, Path};
use auto_ape::{Error, SourceRegistry, EDITOR_PARSER_POINT};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex, OnceLock,
};

static ENABLED: AtomicBool = AtomicBool::new(false);
const ASSETS: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/autoedit_resources.rs"));
static INDEX: OnceLock<Value> = OnceLock::new();

pub(super) fn activate() {
    ENABLED.store(true, Ordering::Release);
}

fn isolated() -> bool {
    std::env::var_os("AUTO_APE_ROOT").is_some_and(|s| !s.is_empty())
}
pub(super) fn host_location() -> Option<(PathBuf, Option<String>)> {
    if isolated() {
        return Some((
            PathBuf::from(std::env::var_os("AUTO_APE_ROOT")?),
            std::env::var("AUTO_APE_HOST")
                .ok()
                .filter(|s| !s.trim().is_empty()),
        ));
    }
    ENABLED
        .load(Ordering::Acquire)
        .then(|| (dirs::data_local_dir().map(|p| p.join("AutoEdit/ape"))))
        .flatten()
        .map(|root| (root, Some("autoedit".to_string())))
}

fn index() -> &'static Value {
    INDEX.get_or_init(|| {
        if isolated() {
            return Value::Null;
        }
        ASSETS
            .iter()
            .find(|(name, _)| *name == "manifest.json")
            .and_then(|(_, data)| serde_json::from_slice(data).ok())
            .unwrap_or(Value::Null)
    })
}
fn entries() -> &'static [Value] {
    index()["packages"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[])
}
pub(super) fn bundle_language(tag: &str) -> Option<&'static str> {
    let suffix = tag.strip_prefix("ape:")?;
    entries().iter().find(|row| {
        row["suffixes"].as_array().is_some_and(|a| a.iter().any(|s| s == suffix))
    }).and_then(|p| p["lsp"].as_str())
}

fn field<'a>(v: &'a Value, name: &str) -> &'a str {
    v[name].as_str().unwrap_or("")
}

pub(super) fn publish(h: &Host, catalog: &Catalog) {
    {
        let mut current = h.catalog.lock().unwrap();
        if current.revision() > catalog.revision() {
            return;
        }
        *current = catalog.clone();
    }
    super::reconcile_editor_lsp(catalog);
}

fn verified_asset(row: &Value) -> Result<(tempfile::NamedTempFile, auto_ape::Package), Error> {
    let id = field(row, "id");
    let publisher = field(index(), "publisher");
    let key = field(index(), "key_id");
    let bytes = ASSETS
        .iter()
        .find(|(name, _)| *name == field(row, "file"))
        .ok_or(Error::Integrity)?
        .1;
    if format!("{:x}", Sha256::digest(bytes)) != field(row, "sha256") {
        return Err(Error::Integrity);
    }
    let stage = tempfile::Builder::new().suffix(".apepkg").tempfile()?;
    fs::write(stage.path(), bytes)?;
    let pkg = auto_ape::store::inspect_apepkg(stage.path())?;
    if pkg.host() != Some("autoedit")
        || !pkg.permissions().is_empty()
        || pkg.id() != id
        || pkg.version() != field(row, "version")
        || pkg.publisher() != Some(publisher)
        || pkg.key_id() != Some(key)
        || !pkg
            .contributions()
            .iter()
            .any(|c| c.point == EDITOR_PARSER_POINT)
        || pkg
            .contributions()
            .iter()
            .any(|c| c.payload != auto_ape::Payload::Resource)
    {
        return Err(Error::Integrity);
    }
    let mut pinned = auto_ape::TrustConfig::default();
    pinned.add_publisher_key(publisher, key, field(index(), "public_key_hex"))?;
    pinned.verify_package(&pkg)?;
    Ok((stage, pkg))
}

// Fences can name any supported language, including after a live edit. Resolve
// their immutable programs on the parser worker, without installing unrelated
// plugins or granting any new capabilities in the user's profile.
pub(in super::super) fn injection_defaults(
    catalog: &Catalog,
) -> Vec<(
    String,
    std::sync::Arc<super::super::ape_parser::CachedApgBundle>,
)> {
    use super::super::ape_parser::{decode_bundle, CachedApgBundle};
    use std::sync::Arc;
    static BUNDLES: OnceLock<Vec<(String, String, Arc<CachedApgBundle>)>> = OnceLock::new();
    if !ENABLED.load(Ordering::Acquire) || isolated() {
        return Vec::new();
    }
    let defaults = BUNDLES.get_or_init(|| {
        entries()
            .iter()
            .filter_map(|row| {
                let (stage, _) = verified_asset(row).ok()?;
                let (c, b) = auto_ape::store::inspect_parser_bundles(stage.path())
                    .ok()?
                    .into_iter()
                    .next()?;
                let program = decode_bundle(b, &c)?;
                Some((field(row, "id").to_string(), c.language?, program))
            })
            .collect()
    });
    defaults
        .iter()
        .filter(|(id, _, _)| catalog.active_version(id).is_none())
        .map(|(_, lang, bundle)| (lang.clone(), Arc::clone(bundle)))
        .collect()
}

// Only read the immutable, executable-bound distribution. Never trust a
// manifest, key or package placed in the directory being edited.
fn provision(h: &Host, row: &Value, restore: bool) -> Result<(), Error> {
    static LOCK: Mutex<()> = Mutex::new(());
    let _guard = LOCK.lock().unwrap();
    let id = field(row, "id");
    let store = &h.store;
    let cat = store.catalog()?;
    let installed = cat.active_version(id).is_some();
    if installed && !restore {
        return Ok(());
    }
    let m = index();
    let publisher = field(m, "publisher");
    let key = field(m, "key_id");
    let public = field(m, "public_key_hex");
    let (stage, pkg) = verified_asset(row)?;
    super::super::ape_parser::validate_distribution(stage.path())?;
    let mut trust = store.trust_config()?;
    if let Some(existing) = trust
        .publishers
        .get(publisher)
        .and_then(|keys| keys.get(key))
    {
        if existing != public {
            return Err(Error::Trust("publisher key mismatch".into()));
        }
    } else {
        trust.add_publisher_key(publisher, key, public)?;
        trust.verify_package(&pkg)?;
        store.update_trust(|cfg| cfg.add_publisher_key(publisher, key, public))?;
    }
    let cat = store.catalog()?;
    let cmd = if installed {
        Command::Update(stage.path())
    } else {
        Command::Install(stage.path())
    };
    publish(h, &store.apply(cat.revision(), cmd)?);
    Ok(())
}

fn auto_profile(path: &Path) -> &'static str {
    if path
        .file_name()
        .is_some_and(|s| s.eq_ignore_ascii_case("pac.at"))
    {
        return "autoconfig";
    }
    // Only the small document header is needed for the shared .at extension.
    let mut head = Vec::new();
    if let Ok(f) = fs::File::open(path) {
        let _ = f.take(8192).read_to_end(&mut head);
    }
    let ui = String::from_utf8_lossy(&head).lines().any(|line| {
        let s = line.trim_start();
        [
            "widget ",
            "store ",
            "use editor_store",
            "use ui.",
            "use auto.ui",
            "use components.",
        ]
        .iter()
        .any(|prefix| s.starts_with(prefix))
    });
    if ui || path.components().any(|c| c.as_os_str() == "front") {
        "autoui"
    } else {
        "auto"
    }
}

fn chosen(
    row: &Value,
    name: &str,
    manual: &str,
    path: &Path,
) -> Option<(usize, String, String, String)> {
    let lang = field(row, "language");
    let suffixes = row["suffixes"].as_array()?;
    let primary = suffixes.first()?.as_str()?;
    let by_name = row["filenames"].as_array().is_some_and(|list| {
        list.iter().any(|v| {
            let s = v.as_str().unwrap_or("").to_ascii_lowercase();
            s.strip_suffix('*')
                .map_or(name == s, |prefix| name.starts_with(prefix))
        })
    });
    let mut ext = suffixes
        .iter()
        .filter_map(Value::as_str)
        .filter(|s| name.ends_with(*s))
        .max_by_key(|s| s.len());
    let mut rank = ext.map(str::len).unwrap_or(0);
    if by_name {
        rank = 1000;
    }
    if !manual.is_empty() {
        if lang == manual {
            ext = Some(primary);
            rank = 2000;
        } else if let Some(alias) = row["aliases"]
            .as_array()
            .and_then(|a| a.iter().find(|v| v["id"] == manual))
        {
            ext = alias["suffixes"][0].as_str();
            rank = 2000;
        } else {
            return None;
        }
    } else if name.ends_with(".at") && matches!(lang, "auto" | "autoui" | "autoconfig") {
        if lang != auto_profile(path) {
            return None;
        }
        rank = 1000;
        ext = Some(primary);
    }
    if rank == 0 {
        return None;
    }
    let ext = ext.unwrap_or(primary);
    let alias = row["aliases"].as_array().and_then(|list| {
        list.iter().find(|a| {
            a["suffixes"]
                .as_array()
                .is_some_and(|v| v.iter().any(|s| s == ext))
        })
    });
    let label = alias.unwrap_or(row);
    let id = alias.map(|a| field(a, "id")).unwrap_or(lang);
    Some((rank, ext.into(), id.into(), field(label, "display").into()))
}

fn resolve(h: &Host, r: &Value) -> Result<Value, Error> {
    let path = Path::new(field(r, "path"));
    let name = field(r, "path")
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let manual = field(r, "manual");
    let mut disabled = false;
    let mut best = None;
    let mut rank = 0;
    let mut conflict = false;
    let mut consider = |row: &Value, builtin: bool| {
        if let Some((priority, ext, id, display)) = chosen(row, &name, manual, path) {
            if priority == rank {
                conflict = true;
            }
            if priority > rank {
                rank = priority;
                conflict = false;
                best = Some((field(row, "id").to_string(), ext, id, display, builtin));
            }
        }
    };
    let catalog = h.catalog.lock().unwrap().clone();
    let active = catalog.select_all_for_point(EDITOR_PARSER_POINT)?;
    for row in entries() {
        if catalog.is_authorized(field(row, "id")) != Some(false) {
            consider(row, true);
        } else if chosen(row, &name, manual, path).is_some() {
            disabled = true;
        }
    }
    for (pkg, c, _) in &active {
        if entries().iter().any(|row| row["id"] == pkg.id()) {
            continue;
        }
        let Some(lang) = c.language.as_deref() else {
            continue;
        };
        let filenames = if lang == "dockerfile" {
            vec!["Dockerfile", "Dockerfile.*"]
        } else {
            vec![]
        };
        let aliases = if lang == "typescript" {
            json!([{"id":"javascript","display":"JavaScript","suffixes":[".js",".jsx"]}])
        } else {
            json!([])
        };
        consider(
            &json!({"id":pkg.id(),"language":lang,"suffixes":c.suffixes,"display":lang,"filenames":filenames,"aliases":aliases}),
            false,
        );
    }
    let plain = |reason: &str| json!({"tag":"plain","id":"plain","display":"纯文本","reason":reason,"revision":catalog.revision()});
    if manual == "plain" {
        return Ok(plain(""));
    }
    if conflict {
        return Ok(plain("多个语言包匹配，请选择语言"));
    }
    if let Some((pkg, ext, id, display, builtin)) = best {
        if builtin && catalog.active_version(&pkg).is_none() {
            if let Some(row) = entries().iter().find(|p| p["id"] == pkg) {
                provision(h, row, false)?;
            }
        }
        let cat = h.catalog.lock().unwrap();
        let matched = cat.select_contribution(EDITOR_PARSER_POINT, &ext)?;
        let Some((package, _, generation)) = matched else {
            return Ok(plain("语言包已停用"));
        };
        if package.id() != pkg {
            return Ok(plain("语言包冲突"));
        }
        return Ok(
            json!({"tag":format!("ape:{ext}"),"id":id,"display":display,"plugin_id":pkg,
            "generation":generation,"revision":cat.revision(),"reason":""}),
        );
    }
    if disabled {return Ok(plain("语言包已停用"));}
    // Legacy, explicitly managed syntax-v1 installations remain usable.
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| format!(".{e}"))
        .unwrap_or_default();
    if manual.is_empty() && !ext.is_empty() {
        for point in [auto_ape::SYNTAX_V2_POINT, auto_ape::OUTLINE_POINT] {
            if let Some((pkg, c, generation)) = catalog.select_contribution(point, &ext)? {
                let lang = c.language.as_deref().unwrap_or_else(||pkg.language());
                return Ok(json!({"tag":format!("ape:{ext}"),"id":lang,"display":lang,
                  "plugin_id":pkg.id(),"generation":generation,"revision":catalog.revision(),"reason":point}));
            }
        }
        if let Ok(Some((pkg, generation))) = catalog.select(&ext) {
            return Ok(
                json!({"tag":format!("ape:{ext}"),"id":pkg.language(),"display":pkg.language(),
                "plugin_id":pkg.id(),"generation":generation,"revision":catalog.revision(),"reason":"syntax/v1"}),
            );
        }
    }
    Ok(plain(if manual.is_empty() {
        ""
    } else {
        "语言包不可用"
    }))
}

fn languages(h: &Host) -> Value {
    let cat = h.catalog.lock().unwrap();
    let mut choices = std::collections::BTreeMap::new();
    for p in entries() {
        let id = field(p, "id");
        let enabled = cat.is_authorized(id).unwrap_or(true);
        let mut add = |v: &Value, lang: &str| {
            choices.insert(
                lang.to_owned(),
                json!({"lang":lang,"id":id,"title":field(v,"display"),"enabled":enabled}),
            );
        };
        add(p, field(p, "language"));
        if let Some(a) = p["aliases"].as_array() {
            for alias in a {
                add(alias, field(alias, "id"));
            }
        }
    }
    for (pkg, c, _) in cat
        .select_all_for_point(EDITOR_PARSER_POINT)
        .unwrap_or_default()
    {
        if let Some(lang) = c.language {
            choices
                .entry(lang.clone())
                .or_insert_with(|| json!({"lang":lang,"title":lang,"id":pkg.id(),"enabled":true}));
        }
    }
    let installed: Vec<_> = cat
        .summaries()
        .iter()
        .map(|s| json!({"id":s.id,"enabled":s.authorized,"version":s.active_version,"builtin":entries().iter().any(|p| p["id"]==s.id),"pending":s.pending_version.is_some(),"permissions":s.pending_new_permissions.join(", ")}))
        .collect();
    json!({"ok":true,"languages":choices.into_values().collect::<Vec<_>>(),"installed":installed,"revision":cat.revision()})
}

// Fetch only on explicit user action. Trust roots live under the user store,
// never in the opened repository. Pin the digest shown by the UI on install.
fn market(store: PackageStore, req: Value) -> Result<Value, Error> {
    let root = store.root();
    let mut registry = SourceRegistry::load(root)?;
    let mut sources = registry.sources.clone();
    sources.sort_by_key(|s| std::cmp::Reverse(s.priority));
    if sources.is_empty() {
        return Err(Error::Resource(
            "尚未配置已信任的市场源 remote_sources.json".into(),
        ));
    }
    let mut entries = Vec::new();
    let id = field(&req, "id");
    for s in sources {
        if !id.is_empty() && s.id != field(&req, "source") {
            continue;
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let cat = auto_ape::fetch_and_verify_tuf_catalog(&mut registry, &s.id, &s.url, now)?;
        registry.save(root)?;
        for entry in cat.entries {
            if entry.point != EDITOR_PARSER_POINT
                && entry.point != auto_ape::SYNTAX_V2_POINT
                && entry.point != auto_ape::LANG_LSP_POINT
            {
                continue;
            }
            if id.is_empty() {
                entries.push(json!({"id":entry.id,"version":entry.version,"digest":entry.digest,"source":s.id,"point":entry.point}));
            } else if entry.id == id
                && entry.digest == field(&req, "digest")
                && entry.version == field(&req, "version")
            {
                let before = store.catalog()?;
                auto_ape::validate_marketplace_url(&entry.payload_path)?;
                let mut data = Vec::new();
                let agent = ureq::AgentBuilder::new()
                    .redirects(0)
                    .timeout(std::time::Duration::from_secs(8))
                    .build();
                agent
                    .get(&entry.payload_path)
                    .call()
                    .map_err(|e| Error::Resource(e.to_string()))?
                    .into_reader()
                    .take(256 * 1024 + 1)
                    .read_to_end(&mut data)?;
                if data.len() > 256 * 1024 || format!("{:x}", Sha256::digest(&data)) != entry.digest
                {
                    return Err(Error::Integrity);
                }
                let stage = tempfile::Builder::new().suffix(".apepkg").tempfile()?;
                fs::write(stage.path(), data)?;
                let pkg = auto_ape::store::inspect_apepkg(stage.path())?;
                if pkg.id() != id
                    || pkg.version() != entry.version
                    || pkg.host() != Some("autoedit")
                    || pkg.signature().is_none()
                    || pkg.publisher() != entry.publisher.as_deref()
                    || !pkg.contributions().iter().any(|c| c.point == entry.point)
                    || pkg
                        .permissions()
                        .iter()
                        .any(|p| p != "process.lsp" || entry.point != auto_ape::LANG_LSP_POINT)
                {
                    return Err(Error::Integrity);
                }
                validate_language_package(stage.path(), &pkg)?;
                let cmd = if before.active_version(id).is_some() {
                    Command::Update(stage.path())
                } else {
                    Command::Install(stage.path())
                };
                let after = store.apply(before.revision(), cmd)?;
                return Ok(json!({"ok":true,"id":id,"revision":after.revision()}));
            }
        }
    }
    if !id.is_empty() {
        return Err(Error::Conflict("市场内容已变更，请刷新".into()));
    }
    Ok(json!({"ok":true,"entries":entries}))
}

// Both market and side-load must validate the exact archive before publishing it.
fn validate_language_package(path: &Path, pkg: &auto_ape::Package) -> Result<(), Error> {
    if pkg.signature().is_none()
        || pkg.host() != Some("autoedit")
        || pkg.contributions().iter().any(|c| {
            !matches!(
                c.point.as_str(),
                EDITOR_PARSER_POINT
                    | auto_ape::SYNTAX_V2_POINT
                    | auto_ape::LANG_LSP_POINT
                    | auto_ape::FOLDING_POINT
                    | auto_ape::OUTLINE_POINT
            ) || c.payload != auto_ape::Payload::Resource
        })
        || pkg.permissions().iter().any(|p| {
            p != "process.lsp"
                || !pkg
                    .contributions()
                    .iter()
                    .any(|c| c.point == auto_ape::LANG_LSP_POINT)
        })
    {
        return Err(Error::Integrity);
    }
    super::super::ape_parser::validate_distribution(path)
}

fn manage(h: &Host, req: &Value) -> Result<Value, Error> {
    let id = field(req, "id");
    let before = h.store.catalog()?;
    let cmd = match field(req, "cmd") {
        "revoke" => Command::Revoke(id),
        "authorize" => Command::Authorize(id),
        "rollback" => Command::Rollback(id),
        "uninstall" => Command::Uninstall(id),
        "approve" => Command::ApproveUpdate(id),
        "restore" => {
            let row = entries()
                .iter()
                .find(|p| p["id"] == id)
                .ok_or_else(|| Error::Resource("没有随附版本".into()))?;
            provision(h, row, true)?;
            return Ok(json!({"ok":true}));
        }
        "local" => {
            // Open a bounded, immutable copy so a file replacement cannot race validation.
            let mut bytes = Vec::new();
            fs::File::open(field(req, "path"))?
                .take(2 * 1024 * 1024 + 1)
                .read_to_end(&mut bytes)?;
            if bytes.len() > 2 * 1024 * 1024 {
                return Err(Error::Budget("language package"));
            }
            let tmp = tempfile::Builder::new().suffix(".apepkg").tempfile()?;
            fs::write(tmp.path(), bytes)?;
            let pkg = auto_ape::store::inspect_apepkg(tmp.path())?;
            validate_language_package(tmp.path(), &pkg)?;
            let cmd = if before.active_version(pkg.id()).is_some() {
                Command::Update(tmp.path())
            } else {
                Command::Install(tmp.path())
            };
            publish(h, &h.store.apply(before.revision(), cmd)?);
            return Ok(json!({"ok":true}));
        }
        _ => return Err(Error::Manifest("未知语言包操作".into())),
    };
    publish(h, &h.store.apply(before.revision(), cmd)?);
    Ok(json!({"ok":true}))
}

static MARKET: Mutex<Option<std::sync::mpsc::Receiver<Result<Value, Error>>>> = Mutex::new(None);
fn run(h: &Host, op: &str, req: &Value) -> Result<String, Error> {
    let key = field(req, "key");
    let data = match op {
        "autoedit.init" | "languages" => languages(h),
        "manage" => manage(h, req)?,
        "resolve" => {
            let mut v = resolve(h, req).unwrap_or_else(|e| {
                json!({
                    "tag":"plain", "id":"plain", "display":"纯文本", "reason":e.to_string(),
                    "revision":h.catalog.lock().unwrap().revision()
                })
            });
            let obj = v.as_object_mut().unwrap();
            obj.entry("plugin_id").or_insert(json!(""));
            obj.entry("generation").or_insert(json!(0));
            v
        }
        "paint" => {
            let mut result = super::paint::paint_summary(key);
            if !result.is_object() {
                result = json!({});
            }
            result["catalog"] = json!(h.catalog.lock().unwrap().revision());
            let obj = result.as_object_mut().unwrap();
            obj.entry("plugin_id").or_insert(json!(""));
            for name in ["start_line", "end_line", "token_count"] {
                obj.entry(name).or_insert(json!(0));
            }
            result
        }
        "revision" => json!({"revision":h.catalog.lock().unwrap().revision()}),
        "restore" => {
            let row = entries()
                .iter()
                .find(|p| p["id"] == req["id"])
                .ok_or_else(|| Error::Resource("没有随附版本".into()))?;
            provision(h, row, true)?;
            languages(h)
        }
        "market" => {
            let mut slot = MARKET.lock().unwrap();
            if slot.is_some() {
                return Err(Error::Conflict("市场请求处理中".into()));
            }
            let (tx, rx) = std::sync::mpsc::channel();
            let store = h.store.clone();
            let request = req.clone();
            std::thread::Builder::new()
                .name("autoedit-market".into())
                .spawn(move || {
                    let _ = tx.send(market(store, request));
                })?;
            *slot = Some(rx);
            json!({"pending":true})
        }
        "market.poll" => {
            let mut slot = MARKET.lock().unwrap();
            let Some(rx) = slot.as_ref() else {
                return Err(Error::Resource("没有市场请求".into()));
            };
            match rx.try_recv() {
                Ok(value) => {
                    *slot = None;
                    let v = value?;
                    publish(h, &h.store.catalog()?);
                    v
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => json!({"pending":true}),
                Err(_) => {
                    *slot = None;
                    return Err(Error::Resource("市场连接中断".into()));
                }
            }
        }
        _ => unreachable!(),
    };
    Ok(data.to_string())
}
pub(super) fn handle(h: &Host, op: &str, req: &Value) -> Option<Result<String, Error>> {
    if !matches!(
        op,
        "autoedit.init"
            | "manage"
            | "languages"
            | "resolve"
            | "revision"
            | "paint"
            | "market"
            | "market.poll"
            | "restore"
    ) {
        return None;
    }
    let result = run(h, op, req);
    if matches!(op, "market" | "market.poll" | "manage") {
        // Checked frontends require total records even during pending/error frames.
        let mut v: Value = match result {
            Ok(raw) => serde_json::from_str(&raw).unwrap(),
            Err(e) => json!({"ok":false,"error":e.to_string()}),
        };
        let obj = v.as_object_mut().unwrap();
        obj.entry("error").or_insert(json!(""));
        obj.entry("pending").or_insert(json!(false));
        obj.entry("entries").or_insert(json!([]));
        obj.entry("id").or_insert(json!(""));
        return Some(Ok(v.to_string()));
    }
    Some(result)
}

/// Validate the binary's resources without creating an APE host, trusting
/// publishers, or writing to the profile (also suitable for --self-check).
pub fn check_autoedit_distribution() -> Result<usize, String> {
    let manifest: Value = serde_json::from_slice(
        ASSETS
            .iter()
            .find(|(name, _)| *name == "manifest.json")
            .ok_or("missing AutoEdit language manifest")?
            .1,
    )
    .map_err(|e| e.to_string())?;
    let packages = manifest["packages"]
        .as_array()
        .ok_or("invalid language manifest")?;
    if packages.is_empty() || ASSETS.len() != packages.len() + 1 {
        return Err("incomplete AutoEdit language bundle".into());
    }
    let mut names = std::collections::BTreeSet::new();
    let mut ids = std::collections::BTreeSet::new();
    for p in packages {
        let name = field(p, "file");
        let bytes = ASSETS
            .iter()
            .find(|(n, _)| *n == name)
            .ok_or_else(|| format!("missing language package {name}"))?
            .1;
        if !name.ends_with(".apepkg")
            || !names.insert(name)
            || !ids.insert(field(p, "id"))
            || format!("{:x}", Sha256::digest(bytes)) != field(p, "sha256")
        {
            return Err(format!("invalid language package {name}"));
        }
    }
    Ok(packages.len())
}
