//! Resolve authored component packages before passing their source modules to AGE.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};

use ace_core::source::{
    age_component::{ComponentNode, ComponentScenario, ComponentViewItem},
    age_package::widget_tag_matches,
    ast::ExprKind,
    config_document::{parse_config_document, ConfigLine, ConfigPairValue},
    cst::FrontBudget,
    packages::{project_age_package_unit_skeleton, PackageModuleInput, PACKAGES_CAPABILITY},
};
use auto_host_runtime::{pac_declares_dep, pac_workspace_member_dir, resolve_module_path};
use auto_host_runtime::use_scanner::{scan_use_statements, UseStatement};
use auto_ui_dialect::ast::ExtImportKind;
use auto_ui_compiler::{
    aura::AuraNode,
    ui_gen::widget::{ComponentRegistry, LoadedPackage},
};

/// Prepare legacy widget modules for the checked AGE package compiler.
pub(super) fn normalize_package_module_placeholders(src: &str) -> String {
    // PLAN-1146：对象字面量里用作键的保留字（TagInput 载荷的 `tag: …`）改写成
    // 字符串键——AGE 文法的 `object-key` 收 ident 与字符串字面量，而保留字不是
    // ident；两形的键与值语义相同，线上 JSON 键名不变。放在链首：后面每一步
    // 都要先把源解析出来。
    let src = &quote_reserved_object_keys(src);
    let normalized = normalize_legacy_json_import(normalize_event_placeholders(src, true));
    // PLAN-118：依赖包模块的 canvas 场景合成名与 str/Str 注解同样归一
    // （app 走 prep 同一 pass；088 包的模块 fn 以 `str` 声明返回/局部）。
    let normalized = crate::ui::ace_source_prep::normalize_package_text_surface(&normalized);
    let normalized = crate::ui::ace_source_prep::normalize_package_scene_bindings(&normalized);
    // PLAN-1146（`packages/tag-input`）：局部列表存入模型字段后同一 handler 还要读的，
    // 先逐元素拷贝一份再存（受检面的转移语义不变）。
    crate::ui::ace_source_prep::copy_reused_list_stores(&normalized)
}

/// AGE 文法的保留字（`auto-source.at` 的 `literal` token，按字母序）。它们不能
/// 作 ident，因此不能作对象字面量的裸键。
const RESERVED_OBJECT_KEYS: &[&str] = &[
    "alias", "as", "await", "bool", "break", "byte", "catch", "const", "continue", "copy", "dep",
    "double", "else", "enum", "ext", "false", "finally", "float", "fn", "for", "go", "grid", "has",
    "hold", "if", "impl", "in", "int", "is", "let", "link", "loop", "mod", "move", "mut", "nil",
    "null", "outlet", "pac", "pub", "reply", "return", "routes", "shared", "spawn", "spec",
    "static", "super", "tag", "take", "task", "to", "true", "try", "type", "uint", "union", "use",
    "var", "view", "while", "with", "yield",
];

/// 把对象字面量**顶层**的保留字键改写成字符串键：`{ tag: x }` → `{ "tag": x }`。
///
/// 只认对象字面量的开花括号（前一个非空白字符是 `( = , : [ ? & |` 之一，或前一个
/// 词是 `return`，或位于源首）；块花括号（`if c { … }`、`fn f() { … }`）不满足。
/// 字符串字面量与行注释原样跳过；嵌套在值里的对象字面量不递归。不是保留字的键
/// 与已经是字符串的键不动。
pub(super) fn quote_reserved_object_keys(src: &str) -> String {
    if !src.contains('{') {
        return src.to_string();
    }
    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len() + 32);
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            let start = i;
            i += 1;
            while i < bytes.len() && bytes[i] != b'"' {
                // An escape steps over the escaped character (it may be multi-byte).
                i += if bytes[i] == b'\\' {
                    1 + src[i + 1..].chars().next().map_or(0, char::len_utf8)
                } else {
                    src[i..].chars().next().map_or(1, char::len_utf8)
                };
            }
            i = (i + 1).min(bytes.len());
            out.push_str(&src[start..i]);
            continue;
        }
        if bytes[i..].starts_with(b"//") {
            let end = src[i..].find('\n').map_or(src.len(), |p| i + p);
            out.push_str(&src[i..end]);
            i = end;
            continue;
        }
        if bytes[i] == b'{' && opens_object_literal(src, i) {
            if let Some(end) = object_literal_end(src, i) {
                out.push('{');
                out.push_str(&quote_top_level_keys(&src[i + 1..end]));
                out.push('}');
                i = end + 1;
                continue;
            }
        }
        let ch = src[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn opens_object_literal(src: &str, open: usize) -> bool {
    let before = src[..open].trim_end();
    match before.chars().next_back() {
        None => true,
        Some(c) => {
            matches!(c, '(' | '=' | ',' | ':' | '[' | '?' | '&' | '|') || before.ends_with("return")
        }
    }
}

/// 从 `open`（指向 `{`）找配平的 `}`；跳过字符串字面量（含转义）与行注释。
fn object_literal_end(src: &str, open: usize) -> Option<usize> {
    let bytes = src.as_bytes();
    let mut depth = 0i32;
    let mut i = open;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                i += 1;
                while i < bytes.len() && bytes[i] != b'"' {
                    // An escape steps over the escaped character (it may be multi-byte).
                    i += if bytes[i] == b'\\' {
                        1 + src[i + 1..].chars().next().map_or(0, char::len_utf8)
                    } else {
                        src[i..].chars().next().map_or(1, char::len_utf8)
                    };
                }
            }
            b'/' if bytes[i..].starts_with(b"//") => {
                i += src[i..].find('\n').unwrap_or(src.len() - i);
                continue;
            }
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// 对象字面量体内深度为零的各个 `key: value` 段：段首的保留字键加引号。
fn quote_top_level_keys(inner: &str) -> String {
    let is_ident = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = String::with_capacity(inner.len());
    let mut depth = 0i32;
    let mut at_field_start = true;
    let mut i = 0usize;
    while i < inner.len() {
        let ch = inner[i..].chars().next().unwrap();
        if ch == '"' {
            let start = i;
            i += 1;
            while i < inner.len() && !inner[i..].starts_with('"') {
                i += if inner[i..].starts_with('\\') {
                    1 + inner[i + 1..].chars().next().map_or(0, char::len_utf8)
                } else {
                    inner[i..].chars().next().map_or(1, char::len_utf8)
                };
            }
            i = (i + 1).min(inner.len());
            out.push_str(&inner[start..i]);
            continue;
        }
        if inner[i..].starts_with("//") {
            let end = inner[i..].find('\n').map_or(inner.len(), |p| i + p);
            out.push_str(&inner[i..end]);
            i = end;
            continue;
        }
        match ch {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            _ => {}
        }
        if at_field_start && depth == 0 && !ch.is_whitespace() {
            at_field_start = false;
            if is_ident(ch) && !ch.is_ascii_digit() {
                let start = i;
                let mut j = i + ch.len_utf8();
                while inner[j..].chars().next().is_some_and(is_ident) {
                    j += inner[j..].chars().next().unwrap().len_utf8();
                }
                let word = &inner[start..j];
                let key = inner[j..].trim_start().starts_with(':');
                if key && RESERVED_OBJECT_KEYS.contains(&word) {
                    out.push('"');
                    out.push_str(word);
                    out.push('"');
                } else {
                    out.push_str(word);
                }
                i = j;
                continue;
            }
        }
        if depth == 0 && ch == ',' {
            at_field_start = true;
        }
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

#[cfg(test)]
mod reserved_key_tests {
    use super::quote_reserved_object_keys;

    #[test]
    fn plan1146_reserved_keys_in_object_literals_are_quoted() {
        let src = "let wire = json.stringify({\n    seq: .seq, action: \"add\", tag: clean,\n    tags: arr\n})\n";
        assert_eq!(
            quote_reserved_object_keys(src),
            "let wire = json.stringify({\n    seq: .seq, action: \"add\", \"tag\": clean,\n    tags: arr\n})\n"
        );
        assert_eq!(
            quote_reserved_object_keys("emit({type: 1, \"tag\": 2, view: 3})"),
            "emit({\"type\": 1, \"tag\": 2, \"view\": 3})"
        );
    }

    #[test]
    fn plan1146_blocks_strings_and_plain_keys_are_untouched() {
        let src = "if tag == 1 { let type = 2 }\nlet s = \"tag: 1\"\n// tag: x\nlet r = { tags: 1, tagx: 2 }\n";
        assert_eq!(quote_reserved_object_keys(src), src);
        // 嵌套在值里的对象字面量不递归（保守）。
        let nested = "let r = { a: { tag: 1 }, b: 2 }\n";
        assert_eq!(quote_reserved_object_keys(nested), nested);
    }

    #[test]
    fn plan1146_keys_inside_nested_values_are_not_touched() {
        let src = "let r = { a: f(tag, { type: 1 }), tag: 2 }\n";
        assert_eq!(
            quote_reserved_object_keys(src),
            "let r = { a: f(tag, { type: 1 }), \"tag\": 2 }\n"
        );
    }

    #[test]
    fn plan1146_an_escaped_multibyte_character_inside_a_string_is_skipped_whole() {
        // 029 的真实源：字符串里反斜杠后跟多字节字符；按 2 字节前进会切在字符中间。
        let src = "let s = \"a\\全b: 1\"\nlet r = { tag: 2 }\n";
        assert_eq!(
            quote_reserved_object_keys(src),
            "let s = \"a\\全b: 1\"\nlet r = { \"tag\": 2 }\n"
        );
    }
}
/// PLAN-118：VM 轨组件包的模块 `fn` 不写 `pub`（VM 包面不区分可见性），而
/// AGE 包面要求跨模块导入符号必须 public（`source.module-private`）。装配依赖
/// 包模块时做**可见性提升**：只改顶层 `fn` 声明为 `pub fn`，不动嵌套 fn、
/// 不动 `pub fn`、不动函数体——语义零变化，只是让既有跨模块导入可绑定。
/// 仅对依赖包模块源使用；app 源不经过本函数。
pub(super) fn promote_module_fns_to_public(src: &str) -> String {
    if !src
        .lines()
        .any(|line| line.starts_with("fn ") || line.starts_with("type "))
    {
        return src.to_string();
    }
    let mut out = String::with_capacity(src.len() + 64);
    for line in src.split_inclusive('\n') {
        if line.starts_with("fn ") || line.starts_with("type ") {
            out.push_str("pub ");
        }
        out.push_str(line);
    }
    out
}

pub(super) fn normalize_legacy_json_import(mut source: String) -> String {
    if !source.contains("auto.json") {
        return source;
    }
    let Ok(syntax) = super::ace_route::package_syntax(&source) else {
        // PLAN-1135: a page that binds a Store does not parse on its own here
        // (the Store is resolved by the package load, not by this unit parse).
        // A bare import line carries no alias or re-export, so it is the same
        // import the walk below blanks.
        let mut rest = source.as_str();
        let mut out = String::with_capacity(source.len());
        while let Some(at) = rest.find('\n') {
            let (line, tail) = rest.split_at(at + 1);
            let body = line.trim_end_matches(['\r', '\n']);
            if body.trim_end() == "use auto.json" && body.len() == "use auto.json".len() {
                out.extend(std::iter::repeat(' ').take(body.len()));
                out.push_str(&line[body.len()..]);
            } else {
                out.push_str(line);
            }
            rest = tail;
        }
        out.push_str(rest);
        return out;
    };
    // AGE resolves the VM's bare JSON namespace through its checked value
    // primitives. An import of std.json would shadow those with text helpers.
    for import in syntax.imports {
        if import.path == ["auto", "json"] && import.alias.is_none() && !import.reexport {
            let span = import.span.start..import.span.end;
            let blank: String = source[span.clone()]
                .bytes()
                .map(|byte| match byte {
                    b'\r' => '\r',
                    b'\n' => '\n',
                    _ => ' ',
                })
                .collect();
            source.replace_range(span, &blank);
        }
    }
    source
}

pub(super) fn normalize_event_placeholders(src: &str, preserve_child_event: bool) -> String {
    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len());
    let mut i = 0usize;
    let mut in_str = false;
    let mut escaped = false;
    let mut in_comment = false;

    while i < bytes.len() {
        let b = bytes[i];
        if in_comment {
            let ch = src[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
            if b == b'\n' {
                in_comment = false;
            }
            continue;
        }
        if in_str {
            let ch = src[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            out.push_str("//");
            i += 2;
            in_comment = true;
            continue;
        }
        if b == b'"' {
            out.push('"');
            i += 1;
            in_str = true;
            continue;
        }
        if src[i..].starts_with("$event") {
            let end = i + "$event".len();
            if preserve_child_event && src[end..].trim_start().starts_with(')') {
                out.push_str("$event");
            } else {
                out.push_str("nevent");
            }
            i = end;
            continue;
        }
        if b == b'$' && bytes.get(i + 1).is_some_and(u8::is_ascii_digit) {
            out.push('n');
            out.push(bytes[i + 1] as char);
            i += 2;
            continue;
        }
        let ch = src[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

pub(super) fn append_widget_packages(
    source_path: &Path,
    source: &str,
    candidates: &[ComponentNode],
    units: &mut Vec<PackageModuleInput>,
) -> Result<BTreeMap<String, PathBuf>, String> {
    let parent = source_path.parent().unwrap_or_else(|| Path::new("."));
    let mut pkg_dirs: BTreeMap<PathBuf, String> = BTreeMap::new();
    let source_paths =
        append_widget_packages_for_unit(source_path, source, candidates, units, &mut pkg_dirs)?;
    append_project_dependencies(parent, units, &pkg_dirs)?;
    Ok(source_paths)
}

pub(super) fn append_widget_packages_for_unit(
    source_path: &Path,
    source: &str,
    candidates: &[ComponentNode],
    units: &mut Vec<PackageModuleInput>,
    pkg_dirs: &mut BTreeMap<PathBuf, String>,
) -> Result<BTreeMap<String, PathBuf>, String> {
    let parent = source_path.parent().unwrap_or_else(|| Path::new("."));
    let package_name = units.first().map(|u| u.package.as_str()).unwrap_or("app");
    let imports = active_uses(source, Some((package_name, units.as_slice())))?;
    let mut registry = ComponentRegistry::new();
    let mut source_paths = BTreeMap::new();
    let mut pending = VecDeque::new();
    for node in candidates {
        if node.package_imports.is_empty() {
            continue;
        }
        let mut tags = BTreeSet::new();
        collect_tags(&node.view.tree, &mut tags);
        for (_, items) in &node.view.named_trees {
            collect_tags(items, &mut tags);
        }
        for import in &node.package_imports {
            pending.push_back(PackageRequest {
                name: import.package.name.clone(),
                directory: parent.join(&import.directory),
                tags: tags.clone(),
                imports: imports.clone(),
            });
        }
    }
    while let Some(request) = pending.pop_front() {
        let name = &request.name;
        if let Ok(canon) = std::fs::canonicalize(&request.directory) {
            pkg_dirs.entry(canon).or_insert_with(|| name.clone());
        }
        // PLAN-120：只有清单、没有控件源的包是被显式声明过的空包（041 的
        // `official`）。它不提供控件，但要让包名可用，这样未落进它的标签
        // 按普通元素处理，而不是报“缺少包”。
        let has_sources = std::fs::read_dir(&request.directory)
            .map_err(|error| format!("ace.widget.package: {name}: {error}"))?
            .filter_map(|entry| entry.ok())
            .any(|entry| {
                let path = entry.path();
                path.extension().is_some_and(|ext| ext == "at")
                    && path.file_name().is_some_and(|file| file != "package.at")
            });
        if !has_sources {
            let version = project_package_version(&request.directory).unwrap_or_else(|| "0.0.0".into());
            if !units.iter().any(|unit| unit.package == *name) {
                units.push(PackageModuleInput::component_manifest(name.clone(), version));
            }
            continue;
        }
        let package = registry
            .load_package(&request.directory, Path::new("."))
            .map_err(|error| format!("ace.widget.package: {name}: {error}"))?;
        if package.manifest.name != *name && package.manifest.name.replace('-', "_") != *name {
            return Err(format!(
                "ace.widget.package-identity: requested `{name}` from {:?}, found `{}`",
                package.dir, package.manifest.name
            ));
        }
        append_package_sources(package, &request, units, &mut source_paths, &mut pending)?;
    }
    Ok(source_paths)
}

struct PackageRequest {
    name: String,
    directory: PathBuf,
    tags: BTreeSet<String>,
    imports: Vec<UseStatement>,
}

pub(super) fn append_project_dependencies(
    root: &Path,
    units: &mut Vec<PackageModuleInput>,
    pkg_dirs: &BTreeMap<PathBuf, String>,
) -> Result<(), String> {
    append_project_dependencies_in(root, units, pkg_dirs, None)
}

pub(super) fn append_project_dependencies_in(
    root: &Path,
    units: &mut Vec<PackageModuleInput>,
    pkg_dirs: &BTreeMap<PathBuf, String>,
    cache_dir: Option<&Path>,
) -> Result<(), String> {
    let caps = [PACKAGES_CAPABILITY.to_string()];
    let mut known: BTreeSet<_> = units
        .iter()
        .map(|unit| (unit.package.clone(), unit.id.clone()))
        .collect();
    let mut roots = vec![root.to_path_buf(); units.len()];
    let mut index = 0;
    while index < units.len() {
        let base = roots[index].clone();
        if !units[index].source.contains("use") {
            index += 1;
            continue;
        }
        let scanned = scan_use_statements(&units[index].source);
        let cur_pkg = &units[index].package;
        let has_unknown_import = scanned.iter().any(|stmt| {
            let m = stmt.module.as_str();
            // scan_use_statements treats a widget's one-line
            // `use { package: … from "…" }` as a module named "{ package".
            // Component imports were just handled by the checked package
            // registry. They cannot name project modules.
            if m.strip_prefix('{').is_some_and(|tail| tail.trim() == "package")
                || m == "back.api" || m.starts_with("std.") || m.starts_with("auto.")
            {
                return false;
            }
            let unknown = if let Some((pkg, mod_id)) = m.split_once('.') {
                !known.contains(&(pkg.to_string(), mod_id.to_string()))
            } else {
                !known.contains(&(cur_pkg.clone(), m.to_string()))
            };
            if unknown && std::env::var_os("AUTO_AV_CACHE_DIAG").is_some() {
                eprintln!("[ace-project] checking imports of {cur_pkg}::{} for {m}", units[index].id);
            }
            unknown
        });
        if !has_unknown_import {
            index += 1;
            continue;
        }
        let relevant = super::ace_route::relevant_units_for(&units[index], units);
        let unit = &units[index];
        let imports = super::ace_package_bridge::cache::active_project_imports(
            cache_dir, unit, &relevant, &caps, &scanned, || {
                let syntax = project_age_package_unit_skeleton(
                    &unit.source,
                    &unit.package,
                    &relevant,
                    &caps,
                    FrontBudget::WORK_OWNED_64MIB,
                ).ok()?;
                Some(syntax.imports.iter()
                    .filter(|import| import.reexport || syntax.referenced.contains(import.bound_name()))
                    // Only the module path is needed for dependency
                    // discovery. Symbol resolution remains in the compiler.
                    .filter_map(|import| import.path.split_last().map(|(_, module)| module.to_vec()))
                    .collect())
            },
        );
        index += 1;
        let Some(imports) = imports else {
            // The package compiler owns any source diagnostics, including
            // deferred failures in an otherwise usable style module.
            continue;
        };
        for import in &imports {
            // PLAN-120（T-14）：模块路径可多于两段（041 的
            // `use bps.navigation.filetree.tree_util: toggle_id`）——首段是包名，
            // 符号已移除，余下各段拼成点分模块 id（与 VM use 扫描器同义）。
            let Some((package, tail)) = import.split_first() else {
                continue;
            };
            // PLAN-1190（027 `components/collection_items.at` `use fs_util: is_image_ext`）：
            // 同目录兄弟模块单段导入（`tail.is_empty()` 且 `<base>/<name>.at` 存在）
            // 归属当前单元所在包，与多段路径导入走同一装载与版本解析。
            if tail.is_empty() {
                let sibling_path = base.join(format!("{package}.at"));
                if sibling_path.is_file() {
                    let cur_pkg = units[index - 1].package.clone();
                    let key = (cur_pkg.clone(), package.clone());
                    if !known.contains(&key) {
                        let source = crate::ui::ace_package_bridge::cache::read_watched_string(&sibling_path).map_err(|error| {
                            format!(
                                "ace.widget.project-dependency: {}: {error}",
                                sibling_path.display()
                            )
                        })?;
                        let source = promote_module_fns_to_public(
                            &normalize_package_module_placeholders(&source),
                        );
                        let dir = sibling_path.parent().expect("resolved module has a directory");
                        let version = project_package_version(dir).unwrap_or_else(|| "1.0.0".into());
                        known.insert(key);
                        roots.push(dir.to_path_buf());
                        units.push(PackageModuleInput {
                            package: cur_pkg,
                            version,
                            id: package.clone(),
                            source,
                            provider: None,
                        });
                    }
                    continue;
                }
            }
            let module = tail.join(".");
            let key = (package.clone(), module.clone());
            if known.contains(&key) {
                continue;
            }
            // PLAN-132：`use components.tree_util: …`（路径 `components.tree_util.mark`，
            // 绑定键 `components::tree_util`）是同仓兄弟模块。VM 轨对它按“导入者目录 →
            // 父目录”直探、不设 dep 门。此处同规则，但只对**解析落在本前端目录树内**
            // 的模块免门（stdlib、`back.api`、路径依赖各有自己的通道，仍按 pac 声明把关）。
            let sibling_module = tail.len() == 1
                && base.ancestors().find_map(|dir| dir.join("app.at").is_file().then_some(dir))
                    .is_some_and(|front| {
                        resolve_module_path(&base, &format!("{package}.{module}"))
                            .is_some_and(|path| path.starts_with(&front))
                    });
            if !sibling_module {
                let declared = base.ancestors().any(|parent| {
                    crate::ui::ace_package_bridge::cache::read_watched_string(parent.join("pac.at")).is_ok_and(|manifest| {
                        pac_declares_dep(&manifest, package)
                            || pac_workspace_member_dir(&manifest, package).is_some()
                    })
                });
                if !declared {
                    continue;
                }
            }
            let Some(path) = resolve_module_path(&base, &format!("{package}.{module}")) else {
                continue;
            };
            let dir = path.parent().expect("resolved module has a directory");
            // PLAN-1190 (T-06 `treeview`): when a page writes both
            // `use components.tree_util: TreeNode` and
            // `use { package: official from "../components" }`, both resolve
            // to the same canonical directory. Alias the page's import to the
            // already-loaded package name instead of loading a second copy
            // with distinct nominal record identities (`components::tree_util::TreeNode`
            // vs `official::tree_util::TreeNode`).
            let canonical_pkg = std::fs::canonicalize(dir)
                .ok()
                .and_then(|canon| pkg_dirs.get(&canon))
                .cloned();
            if let Some(existing_pkg) = canonical_pkg.filter(|p| p != package) {
                let from_prefix = format!("use {package}.{module}");
                let to_prefix = format!("use {existing_pkg}.{module}");
                units[index - 1].source = units[index - 1].source.replace(&from_prefix, &to_prefix);
                let existing_key = (existing_pkg.clone(), module.clone());
                if known.contains(&existing_key) {
                    continue;
                }
                let source = crate::ui::ace_package_bridge::cache::read_watched_string(&path).map_err(|error| {
                    format!("ace.widget.project-dependency: {}: {error}", path.display())
                })?;
                let source =
                    promote_module_fns_to_public(&normalize_package_module_placeholders(&source));
                let version = project_package_version(dir).unwrap_or_else(|| "1.0.0".into());
                known.insert(existing_key);
                roots.push(dir.to_path_buf());
                units.push(PackageModuleInput {
                    package: existing_pkg,
                    version,
                    id: module.clone(),
                    source,
                    provider: None,
                });
                continue;
            }
            let source = crate::ui::ace_package_bridge::cache::read_watched_string(&path)
                .map_err(|error| format!("ace.widget.project-dependency: {}: {error}", path.display()))?;
            let source = promote_module_fns_to_public(&normalize_package_module_placeholders(&source));
            let version = if sibling_module {
                project_package_version(dir).unwrap_or_else(|| "1.0.0".into())
            } else {
                project_package_version(dir).ok_or_else(|| {
                    format!("ace.widget.project-dependency: no version in the manifest for `{package}::{module}`")
                })?
            };
            known.insert(key);
            roots.push(dir.to_path_buf());
            units.push(PackageModuleInput {
                package: package.clone(),
                version,
                id: module.clone(),
                source,
                provider: None,
            });
        }
    }
    Ok(())
}

fn project_package_version(dir: &Path) -> Option<String> {
    let manifest = dir
        .ancestors()
        .find_map(|path| crate::ui::ace_package_bridge::cache::read_watched_string(path.join("pac.at")).ok())?;
    parse_config_document(&manifest).ok()?.lines.into_iter().find_map(|line| {
        let ConfigLine::Pair(pair) = line else { return None };
        if pair.key.name != "version" { return None; }
        let ConfigPairValue::Expr(expr) = pair.value else { return None };
        let ExprKind::StrLit(version) = &expr.kind else { return None };
        Some(version.clone())
    })
}

fn collect_tags(items: &[ComponentViewItem], tags: &mut BTreeSet<String>) {
    let mut pending: Vec<_> = items.iter().collect();
    while let Some(item) = pending.pop() {
        match item {
            ComponentViewItem::Element(element) => {
                tags.insert(element.tag.clone());
                pending.extend(&element.items);
            }
            ComponentViewItem::For(iteration) => pending.extend(&iteration.items),
            ComponentViewItem::Cond(cond) => {
                pending.extend(&cond.then_items);
                pending.extend(&cond.else_items);
            }
            ComponentViewItem::Text(_) | ComponentViewItem::Entry(_) => {}
        }
    }
}

fn collect_aura_tags(view: &AuraNode, tags: &mut BTreeSet<String>) {
    let mut pending = vec![view];
    while let Some(item) = pending.pop() {
        match item {
            AuraNode::Element { tag, children, .. }
            | AuraNode::Component {
                name: tag,
                children,
                ..
            } => {
                tags.insert(tag.clone());
                pending.extend(children);
            }
            AuraNode::ForLoop { body, .. } | AuraNode::MemoBlock { body, .. } => {
                pending.extend(body)
            }
            AuraNode::Conditional {
                then_body,
                else_body,
                ..
            } => {
                pending.extend(then_body);
                pending.extend(else_body.iter().flatten());
            }
            AuraNode::Link { children, .. } => pending.extend(children),
            AuraNode::Text(_) | AuraNode::Outlet { .. } => {}
        }
    }
}

fn append_package_sources(
    package: &LoadedPackage,
    request: &PackageRequest,
    units: &mut Vec<PackageModuleInput>,
    source_paths: &mut BTreeMap<String, PathBuf>,
    nested: &mut VecDeque<PackageRequest>,
) -> Result<(), String> {
    let pac_at = package.dir.join("pac.at");
    if pac_at.is_file() {
        crate::ui::ace_package_bridge::cache::record_watched_file(&pac_at);
    }
    let import_name = &request.name;
    let mut pending = BTreeSet::new();
    enqueue_widgets(package, &request.tags, &mut pending)?;
    enqueue_modules(package, import_name, &request.imports, false, &mut pending);
    if pending.is_empty() && !units.iter().any(|unit| unit.package == *import_name) {
        // The manifest has been resolved and checked even when the selected
        // view has no active references to this package's source modules.
        units.push(PackageModuleInput::component_manifest(
            import_name.clone(), package.manifest.version.clone(),
        ));
    }
    let mut resolved = BTreeSet::new();
    let mut source_units = Vec::new();
    while let Some(path) = pending.pop_first() {
        if !resolved.insert(path.clone()) {
            continue;
        }
        let canonical = path
            .canonicalize()
            .map_err(|error| format!("ace.widget.module: {}: {error}", path.display()))?;
        if canonical.parent() != Some(package.dir.as_path()) {
            return Err(format!(
                "ace.widget.module: {} leaves the component package",
                path.display()
            ));
        }
        let id = path
            .file_stem()
            .and_then(|id| id.to_str())
            .ok_or_else(|| format!("ace.widget.module: invalid module path {}", path.display()))?;
        let key = format!("{import_name}::{id}");
        if let Some(previous) = source_paths.get(&key) {
            if previous != &canonical {
                return Err(format!("ace.widget.module-identity: conflicting paths for `{key}`"));
            }
            continue;
        }
        let source = crate::ui::ace_package_bridge::cache::read_watched_string(&canonical)
            .map_err(|error| format!("ace.widget.module: {}: {error}", path.display()))?;
        let source = promote_module_fns_to_public(&normalize_package_module_placeholders(&source));
        source_paths.insert(key, canonical);
        let imports = active_uses(&source, Some((import_name.as_str(), units.as_slice())))?;
        for (decl, widget) in &package.full_widgets {
            if package.widget_sources[&widget.name].contains(&path) {
                let mut child_tags = BTreeSet::new();
                collect_aura_tags(&widget.view_tree, &mut child_tags);
                for (_, view) in &widget.named_views {
                    collect_aura_tags(view, &mut child_tags);
                }
                enqueue_widgets(package, &child_tags, &mut pending)?;
                for import in decl.ext_imports.iter().filter(|import| matches!(import.kind, ExtImportKind::Package)) {
                    for name in &import.symbols {
                        nested.push_back(PackageRequest {
                            name: name.as_str().to_owned(),
                            directory: package.dir.join(import.path.as_str()),
                            tags: child_tags.clone(),
                            imports: imports.clone(),
                        });
                    }
                }
            }
        }
        enqueue_modules(package, import_name, &imports, true, &mut pending);
        source_units.push(PackageModuleInput {
            package: import_name.clone(),
            version: package.manifest.version.clone(),
            id: id.to_string(),
            source,
            provider: None,
        });
    }
    for unit in source_units {
        if let Some(existing) = units
            .iter()
            .find(|existing| existing.package == unit.package && existing.id == unit.id)
        {
            if existing.version != unit.version || existing.source != unit.source {
                return Err(format!(
                    "ace.widget.module-identity: conflicting source for `{}::{}`",
                    unit.package, unit.id
                ));
            }
        } else {
            units.push(unit);
        }
    }
    Ok(())
}

fn active_uses(
    source: &str,
    scope: Option<(&str, &[PackageModuleInput])>,
) -> Result<Vec<UseStatement>, String> {
    let mut imports = scan_use_statements(source);
    if source.contains("Env") && source.contains("track") {
        let syntax = match scope {
            Some((package, units)) => project_age_package_unit_skeleton(
                source,
                package,
                units,
                &[PACKAGES_CAPABILITY.to_string()],
                FrontBudget::WORK_OWNED_64MIB,
            )
            .map_err(|diagnostics| {
                diagnostics
                    .into_iter()
                    .map(|d| format!("{}: {}", d.code, d.message))
                    .collect::<Vec<_>>()
                    .join(", ")
            })?,
            None => super::ace_route::package_syntax(source)?,
        };
        // Use the checked compiler's reachability after host guards have been
        // specialized. Leave namespace and wildcard imports to bind normally.
        imports.retain(|import| {
            import.is_pub || import.is_wildcard || import.items.is_empty()
                || import.items.iter().any(|item| {
                    !item.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
                        || syntax.referenced.contains(item)
                })
        });
    }
    Ok(imports)
}

fn enqueue_modules(
    package: &LoadedPackage,
    import_name: &str,
    imports: &[UseStatement],
    from_inside_package: bool,
    pending: &mut BTreeSet<PathBuf>,
) {
    let directory_name = package.dir.file_name().and_then(|name| name.to_str());
    for import in imports {
        let module = match import.module.split_once('.') {
            Some((prefix, module)) if prefix == import_name
                || prefix == package.manifest.name
                || Some(prefix) == directory_name
                || (from_inside_package && prefix.is_empty()) => module,
            None if from_inside_package => &import.module,
            _ => continue,
        };
        if module.is_empty() || !module.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
            continue;
        }
        let dependency = package.dir.join(format!("{module}.at"));
        if dependency.is_file() {
            pending.insert(dependency);
        }
    }
}

fn enqueue_widgets(
    package: &LoadedPackage,
    tags: &BTreeSet<String>,
    pending: &mut BTreeSet<PathBuf>,
) -> Result<(), String> {
    for tag in tags {
        for (name, sources) in package.widget_sources.iter()
            .filter(|(name, _)| widget_tag_matches(tag, name))
        {
            if sources.len() != 1 {
                return Err(format!(
                    "ace.widget.ambiguous: `{name}` has {} declarations in `{}`",
                    sources.len(),
                    package.manifest.name
                ));
            }
            pending.insert(sources[0].clone());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checked_widget_modules_use_age_json_values() {
        use ace_core::source::{
            age_component::ScenarioOp, age_h0::LegacyWidgetAlias,
            age_package::compile_age_package_with_scenario,
        };

        let authored = r#"use auto.json
widget App {
    msg { Load }
    model { var ready bool = false }
    on {
        .Load -> {
            let parsed = json.parse("{\"ok\":true}")
            .ready = parsed.ok ?? false
        }
    }
    view { text "use auto.json" {} }
}"#;
        let source = normalize_package_module_placeholders(authored);
        assert_eq!(source.len(), authored.len());
        assert_eq!(source.split_once('\n').unwrap().1, authored.split_once('\n').unwrap().1);
        let unit = PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id: "main".into(),
            source,
            provider: None,
        };
        let scenario = ComponentScenario {
            instances: 1,
            ops: vec![ScenarioOp::Send { instance: 0, msg: "Load".into() }],
        };
        compile_age_package_with_scenario(
            &[unit], "app::main", LegacyWidgetAlias::Accept,
            &[PACKAGES_CAPABILITY.to_string()], &scenario,
        ).expect("legacy JSON value calls should resolve in a checked package");

        let stdlib = authored.replace("use auto.json\n", "use std.json\n");
        assert_eq!(normalize_package_module_placeholders(&stdlib), stdlib);
    }

    #[test]
    fn tree_view_checked_helpers_preserve_unicode_ids_and_navigation() {
        use ace_core::source::{
            age_component::ComponentScenario,
            age_h0::LegacyWidgetAlias,
            age_package::compile_age_package_with_scenario,
        };

        let app = r#"
use tree_view.tree_view_util: tv_duplicate_id, tv_count_rows, tv_derive_rows, tv_focus_id, tv_visible_parent, tv_struct_parent, tv_repair_focus
fn verdict() Str {
    var nodes List = []
    nodes.push({id: "田|🌅!", children: []})
    nodes.push({id: "田!1🌅!0", children: []})
    nodes.push({id: "🌅", children: []})
    if tv_duplicate_id(nodes) != "" { return "distinct IDs were rejected" }
    nodes.push({id: "田|🌅!", children: []})
    return tv_duplicate_id(nodes)
}
fn navigation() Str {
    var children List = []
    children.push({id: "照片|🌅", label: "照片.png", children: [], kind: "file", icon: "", is_leaf: true, badge: ""})
    var nodes List = []
    nodes.push({id: "root", label: "Root", children: children, kind: "dir", icon: "", is_leaf: false, badge: ""})
    var expanded List = []
    expanded.push("root")
    var empty List = []
    if tv_count_rows(nodes, expanded, empty) != 2 { return "incorrect reachable count" }
    var rows List = tv_derive_rows(nodes, expanded, "照片|🌅", empty, empty, empty, 1, true, false)
    if rows.len() != 2 { return "incorrect row count" }
    let parent_empty bool = rows[0].empty
    let child_empty bool = rows[1].empty
    let child_depth int = rows[1].depth
    if parent_empty || child_empty || child_depth != 1 { return "incorrect ordinary row shape" }
    let empty_rows List = tv_derive_rows(empty, empty, "", empty, empty, empty, -1, true, false)
    if empty_rows.len() != 1 { return "missing empty row" }
    let sentinel_empty bool = empty_rows[0].empty
    let sentinel_depth int = empty_rows[0].depth
    if !sentinel_empty || sentinel_depth != 0 { return "incorrect empty row shape" }
    if tv_repair_focus(rows, nodes, expanded, "照片|🌅", 0) != 1 { return "incorrect focus" }
    return tv_focus_id(rows, 1) + "/" + tv_visible_parent(nodes, expanded, "照片|🌅") + "/" + tv_struct_parent(nodes, "照片|🌅")
}
widget App {
    view {
        text verdict() {}
        text navigation() {}
    }
}
"#;
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../packages/tree-view/tree_view_util.at");
        let units = [
            PackageModuleInput {
                package: "app".into(), version: "1.0.0".into(), id: "app".into(),
                source: app.into(), provider: None,
            },
            PackageModuleInput {
                package: "tree_view".into(), version: "0.1.0".into(),
                id: "tree_view_util".into(), provider: None,
                source: std::fs::read_to_string(path).expect("authored TreeView utility"),
            },
        ];
        let checked = compile_age_package_with_scenario(
            &units, "app::app", LegacyWidgetAlias::Accept,
            &[PACKAGES_CAPABILITY.to_string()],
            &ComponentScenario { instances: 1, ops: Vec::new() },
        ).expect("bind the authored TreeView helpers");
        let observed = ace_av::age_package::observe_age_package(&checked, 1)
            .expect("execute TreeView duplicate detection through AV");
        assert_eq!(observed.components[0].instance_texts, [vec!["田|🌅!", "照片|🌅/root/root"]]);
    }

    #[test]
    fn asset_browser_checked_record_validation_preserves_exact_ids() {
        use ace_core::source::{
            age_component::ComponentScenario,
            age_h0::LegacyWidgetAlias,
            age_package::compile_age_package_with_scenario,
        };

        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages");
        let app = r#"
use asset_browser.asset_browser_util: ab_check_records, ab_find_index
fn verdict() Str {
    var records List = []
    records.push({ id: "a|b!日", revision: "r1" })
    records.push({ id: "a!1b!0日", revision: "r1" })
    if ab_check_records(records) != "" { return "distinct IDs were rejected" }
    if ab_find_index(records, "a!1b!0日") != 1 { return "incorrect index" }
    if ab_find_index(records, "missing") != -1 { return "unexpected index" }
    records.push({ id: "a|b!日", revision: "r2" })
    return ab_check_records(records).to(Str)
}
widget App { view { text verdict() {} } }
"#;
        let units = [
            PackageModuleInput {
                package: "app".into(), version: "1.0.0".into(), id: "app".into(),
                source: app.into(), provider: None,
            },
            PackageModuleInput {
                package: "asset_browser".into(), version: "0.1.0".into(),
                id: "asset_browser_util".into(),
                source: std::fs::read_to_string(root.join("asset-browser/asset_browser_util.at"))
                    .expect("authored AssetBrowser utility"),
                provider: None,
            },
            PackageModuleInput {
                package: "collection_view".into(), version: "0.1.0".into(),
                id: "collection_schema".into(),
                source: std::fs::read_to_string(root.join("collection-view/collection_schema.at"))
                    .expect("authored CollectionView schema"),
                provider: None,
            },
        ];
        let checked = compile_age_package_with_scenario(
            &units, "app::app", LegacyWidgetAlias::Accept,
            &[PACKAGES_CAPABILITY.to_string()],
            &ComponentScenario { instances: 1, ops: Vec::new() },
        ).expect("check the original package modules and record validation fixture");
        let observed = ace_av::age_package::observe_age_package(&checked, 1)
            .expect("execute the package utility through AV");
        assert_eq!(observed.components[0].instance_texts, [vec!["a|b!日"]]);
    }

    /// PLAN-132：两段式 `use components.tree_util: …`（绑定键 `components::tree_util`）
    /// 是同仓兄弟模块，按 VM 同规则“导入者目录 → 父目录”直探、不设 dep 门。
    /// Gallery 的 `components/filetree.at` 以此到达 `src/front/components/tree_util.at`。
    #[test]
    fn two_segment_sibling_module_joins_the_package_units_without_a_dep_declaration() {
        let tmp = tempfile::tempdir().expect("scratch project");
        let front = tmp.path().join("src/front");
        let components = front.join("components");
        std::fs::create_dir_all(&components).expect("components dir");
        std::fs::write(front.join("app.at"), "widget App { view { text \"a\" {} } }
").expect("front root");
        // No `dep components` line: the module is local to the project.
        std::fs::write(tmp.path().join("pac.at"), "name: \"gallery\"\nversion: \"1.0.0\"\n")
            .expect("manifest with a version");
        std::fs::write(
            components.join("filetree.at"),
            "use components.tree_util: mark\nwidget FileTree { view { text mark(\"a\") {} } }\n",
        )
        .expect("importer");
        // The unit's own directory is the walk root: the resolver reaches the module
        // through the parent (`src/front/components/tree_util.at`), inside the front
        // root that holds `app.at`, as the VM does.
        let root = components.clone();
        let mut units = vec![PackageModuleInput {
            package: "official".into(),
            version: "1.0.0".into(),
            id: "filetree".into(),
            source: std::fs::read_to_string(components.join("filetree.at")).expect("importer source"),
            provider: None,
        }];
        // The sibling module is absent: nothing is invented.
        append_project_dependencies(&root, &mut units, &BTreeMap::new()).expect("dependency walk");
        assert_eq!(units.len(), 1, "an unresolved sibling module adds no unit");

        std::fs::write(
            components.join("tree_util.at"),
            "pub fn mark(id str) str { return id + \"!\" }\n",
        )
        .expect("sibling module in the parent of the importer");
        append_project_dependencies(&root, &mut units, &BTreeMap::new()).expect("dependency walk");
        let found = units
            .iter()
            .find(|unit| unit.package == "components" && unit.id == "tree_util")
            .expect("the two-segment sibling module joins the package units");
        assert_eq!(found.version, "1.0.0");
        assert!(found.source.contains("pub fn mark"));
    }

    #[test]
    fn root_app_loads_two_segment_sibling_module_without_package_use() {
        let tmp = tempfile::tempdir().expect("scratch solitaire-like project");
        let front = tmp.path().join("src/front");
        let components = front.join("components");
        std::fs::create_dir_all(&components).expect("components dir");
        let app_src = "use components.card_face: CardFace\nwidget App { view { CardFace {} } }\n";
        let app_path = front.join("app.at");
        std::fs::write(&app_path, app_src).expect("app.at");
        std::fs::write(
            components.join("card_face.at"),
            "widget CardFace { view { text \"A\" {} } }\n",
        )
        .expect("card_face.at");
        let mut units = vec![PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id: "app".into(),
            source: app_src.into(),
            provider: None,
        }];
        let candidates = super::super::ace_route::package_candidates(app_src).expect("candidates");
        append_widget_packages(&app_path, app_src, &candidates, &mut units)
            .expect("append_widget_packages loads sibling module without package use");
        let found = units
            .iter()
            .find(|unit| unit.package == "components" && unit.id == "card_face")
            .expect("components::card_face loaded");
        assert_eq!(found.version, "1.0.0");
        assert!(found.source.contains("widget CardFace"));
    }

    #[test]
    fn photo_gallery_loads_asset_browser_dependencies() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ui/029-photo-gallery");
        let path = root.join("src/front/app.at");
        let source = std::fs::read_to_string(&path).expect("photo gallery source");
        let prepared = crate::ui::ace_source_prep::prepare_component_source(&root, &source)
            .expect("photo gallery source preparation");
        let source = normalize_package_module_placeholders(&prepared.source);
        let candidates = super::super::ace_route::package_candidates(&source)
            .expect("prepared package syntax");
        let mut units = vec![PackageModuleInput {
            package: "app".into(),
            id: "app".into(),
            version: "1.0.0".into(),
            source: source.clone(),
            provider: None,
        }];
        append_widget_packages(&path, &source, &candidates, &mut units)
            .expect("widget package discovery");

        for (package, module) in [
            ("asset_browser", "asset_browser"),
            ("tree_view", "tree_view"),
            ("pagination", "pagination_control"),
            ("collection_view", "collection_view"),
            ("image_viewer", "image_viewport"),
        ] {
            assert_eq!(
                units.iter().filter(|unit| unit.package == package && unit.id == module).count(),
                1,
                "expected one `{package}::{module}` source unit"
            );
        }
    }

    /// PLAN-118：VM 轨组件包的模块 `fn` 装配期提升为 `pub fn`（跨模块导入
    /// 可绑定）；只动顶层声明，嵌套/已 pub 的声明不变。
    #[test]
    fn plan118_promotes_only_top_level_module_fns() {
        let source = "fn helper() int { return 1 }\npub fn shown() int { return 2 }\nwidget W {\n    fn inner() int { return 3 }\n    view { text \"x\" {} }\n}\n";
        let promoted = promote_module_fns_to_public(source);
        assert_eq!(promoted.matches("pub fn helper(").count(), 1);
        assert_eq!(promoted.matches("pub fn shown(").count(), 1);
        assert!(!promoted.contains("pub pub fn"));
        assert!(promoted.contains("    fn inner() int"));
        // 无顶层 fn 的源逐字节不变。
        let plain = "use auto.json\nwidget W { view { text \"x\" {} } }\n";
        assert_eq!(promote_module_fns_to_public(plain), plain);
    }

    #[test]
    fn plan064_promotes_top_level_module_types_without_touching_indented_or_pub() {
        let source = "type Row {\n    id int\n    type: \"password\"\n}\npub type PublicRow {\n    id int\n}\nwidget W {\n    type Inner {}\n    view { text \"x\" {} }\n}\ntype: \"prop\"\n";
        let promoted = promote_module_fns_to_public(source);
        assert_eq!(promoted.matches("pub type Row {").count(), 1);
        assert_eq!(promoted.matches("pub type PublicRow {").count(), 1);
        assert!(!promoted.contains("pub pub type"));
        assert!(promoted.contains("    type Inner {}"));
        assert!(promoted.contains("    type: \"password\""));
        assert!(promoted.contains("\ntype: \"prop\"\n"));
    }

    #[test]
    fn append_widget_packages_loads_sibling_module_when_store_is_imported() {
        let dir = tempfile::tempdir().expect("temp dir");
        let front = dir.path().join("src/front");
        let components = front.join("components");
        std::fs::create_dir_all(&components).expect("mkdir components");
        std::fs::write(
            dir.path().join("pac.at"),
            "name: \"solitaire\"\nversion: \"0.1.0\"\nscene: \"ui\"\n",
        )
        .expect("write pac.at");
        std::fs::write(
            components.join("card_suit.at"),
            "widget CardSuit(suit: str = \"\") {\n    view { text .suit {} }\n}\n",
        )
        .expect("write card_suit.at");
        std::fs::write(
            components.join("court_badge.at"),
            "widget CourtBadge(badge: str = \"\") {\n    view { text .badge {} }\n}\n",
        )
        .expect("write court_badge.at");
        std::fs::write(
            components.join("card_face.at"),
            "use card_suit: CardSuit\nuse court_badge: CourtBadge\n\nwidget CardFace(suit: str = \"\") {\n    view {\n        row {\n            CardSuit (suit: .suit) {}\n            CourtBadge (badge: \"K\") {}\n        }\n    }\n}\n",
        )
        .expect("write card_face.at");
        let store_src = "store KlondikeStore {\n    msg { Init }\n    model {\n        var label str = \"ok\"\n    }\n    on {\n        .Init -> { .label = \"ready\" }\n    }\n}\n";
        let app_src = "use klondike_store: KlondikeStore\nuse components.card_face: CardFace\n\nwidget App {\n    view {\n        col {\n            text .store.label {}\n            CardFace (suit: \"spade\") {}\n        }\n    }\n}\n";
        let app_path = front.join("app.at");
        std::fs::write(&app_path, app_src).expect("write app.at");
        let mut units = vec![
            PackageModuleInput {
                package: "app".into(),
                version: "1.0.0".into(),
                id: "app".into(),
                source: app_src.into(),
                provider: None,
            },
            PackageModuleInput {
                package: "app".into(),
                version: "1.0.0".into(),
                id: "klondike_store".into(),
                source: store_src.into(),
                provider: None,
            },
        ];
        let candidates = super::super::ace_route::route_candidates(&units[0], &units)
            .expect("route candidates with sibling store");
        append_widget_packages(&app_path, app_src, &candidates, &mut units)
            .expect("append_widget_packages loads sibling module with store context");
        for id in ["card_face", "card_suit", "court_badge"] {
            assert!(
                units.iter().any(|unit| unit.package == "components" && unit.id == id),
                "expected components::{id} to be loaded"
            );
        }
    }

    #[test]
    fn active_uses_projects_store_imports_when_scope_is_given() {
        let store_src = "store ChatStore {\n    msg { RefreshTick }\n    model { var ok bool = true }\n    on {\n        .RefreshTick -> { .ok = true }\n    }\n}\n";
        let app_src = "use chat_store: ChatStore\nuse ui.card: Card\n\nwidget App {\n    msg { Init }\n    view { Card {} }\n    on {\n        .Init -> {\n            store.ok = Env.track() == \"vue\"\n        }\n    }\n}\n";
        assert!(
            active_uses(app_src, None).is_err(),
            "without store scope, Env.track() reachability parse should fail on store.*"
        );
        let units = vec![
            PackageModuleInput {
                package: "app".into(),
                version: "1.0.0".into(),
                id: "app".into(),
                source: app_src.into(),
                provider: None,
            },
            PackageModuleInput {
                package: "app".into(),
                version: "1.0.0".into(),
                id: "chat_store".into(),
                source: store_src.into(),
                provider: None,
            },
        ];
        let uses = active_uses(app_src, Some(("app", units.as_slice())))
            .expect("with store scope, active_uses should project imported Store");
        assert!(uses.iter().any(|u| u.module == "ui.card"));
    }
}
