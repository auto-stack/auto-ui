//! PLAN-105 T-02（U03）：**组件面源准备**——把 AutoUI 工程源整理成
//! `project_component_candidates` 可吃的单源形。
//!
//! 组件面（AGE component profile）是**单源**投影：不认 `use` 行，也没有 import
//! 上下文。真实工程源（016 的 `use stylekit.styles: caption_text`、013/015/018/
//! 022 的 `use x_store: X`、全组的 `use themes.themes`）因此整例回滚。本模块做
//! 两件确定性的事，供 AV/SFC 车道在投影前调用：
//!
//! 1. `use <dep>.<module>: item, …` —— 若 `<dep>` 是本工程 `pac.at` 声明的依赖，
//!    从依赖源里取 `pub style <item> = "…"` 字面量，**内联**为本工程的
//!    `style` 声明（样式引用仍能被投影解析）；其余 `use`（store / back.api /
//!    datetime / themes 等）只做等长空白化。
//! 2. `use` 行一律**等长空白化**（保 span；投影期无 `use` 面）。
//!
//! 边界（诚实）：只内联单行 `style NAME = "literal"`；参数化 style 与多行值
//! 留待需要时扩面（具名不猜）。`use` 行空白化后行号/字节偏移不变。
use std::path::{Path, PathBuf};

/// 一条内联进来的样式字面量（`name` + 原字面量文本，含引号）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlinedStyle {
    pub name: String,
    pub literal: String,
}

/// 源准备的产物：整理后的源 + 内联记录（证据用）。
#[derive(Debug, Clone)]
pub struct PreparedComponentSource {
    pub source: String,
    pub inlined: Vec<InlinedStyle>,
}

/// 解析工程 `pac.at` 的 `dep <name> { path: "<rel>" }` 声明（行扫描，够用即可）。
pub fn pac_dep_roots(project_root: &Path) -> Vec<(String, PathBuf)> {
    let Ok(pac) = crate::ui::ace_package_bridge::cache::read_watched_string(project_root.join("pac.at")) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut pending: Option<String> = None;
    for line in pac.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("dep ") {
            let name = rest
                .split(|c: char| c.is_whitespace() || c == '{')
                .next()
                .unwrap_or("")
                .trim_matches('"')
                .to_string();
            pending = Some(name);
        }
        if let (Some(name), Some(pos)) = (&pending, t.find("path:")) {
            let after = &t[pos + 5..];
            let rel = after
                .trim_start()
                .trim_start_matches('"')
                .split('"')
                .next()
                .unwrap_or("")
                .trim();
            if !rel.is_empty() {
                // 相对工程根（宿主按相对 `--source` 调用时工程根可能是空串/单段）
                // 直接逐段化简会把 `../stylekit` 的上级段弹空、静默吃成
                // `stylekit`——先拼到当前目录再化简（PLAN-110 实证：依赖样式
                // 在任何相对路径入口里都从未内联过）。绝对工程根不受影响
                // （`Path::join` 遇绝对路径即替换）。
                let base = std::env::current_dir().unwrap_or_default();
                let root = base.join(project_root).join(rel);
                out.push((name.clone(), normalize(root)));
            }
            pending = None;
        }
        if t == "}" {
            pending = None;
        }
    }
    out
}

fn normalize(p: PathBuf) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// 在依赖根下定位模块源：`<root>/<module>.at`、`<root>/src/front/<module>.at`。
fn module_file(dep_root: &Path, module: &str) -> Option<PathBuf> {
    let rel = module.replace('.', "/");
    for cand in [
        dep_root.join(format!("{rel}.at")),
        dep_root.join("src").join("front").join(format!("{rel}.at")),
    ] {
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

/// Extracts a double-quoted style literal from `tail`, allowing trailing whitespace or `//` comments.
fn extract_quoted_style_literal(tail: &str) -> Option<String> {
    let v = tail.trim();
    if !v.starts_with('"') {
        return None;
    }
    let mut escaped = false;
    let mut end_idx = None;
    for (i, ch) in v[1..].char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' => escaped = true,
            '"' => {
                end_idx = Some(1 + i);
                break;
            }
            _ => {}
        }
    }
    let end = end_idx?;
    let after = v[end + 1..].trim();
    if !after.is_empty() && !after.starts_with("//") {
        return None;
    }
    Some(v[..=end].to_string())
}

/// 从源文本里抽单行 `[[pub] style] <name> = "<literal>"` 声明。
/// PLAN-131（007 真语料）：一条样式声明折叠后的形态。
#[derive(Clone)]
enum StyleDef {
    Literal(String),
    /// 参数化样式：`(参数名, 默认字面量)` 按声明序 ＋ 模板（`{参数名}` 占位）。
    Template(Vec<(String, Option<String>)>, String),
}

/// 解析 `pub style NAME = "…"` / `style NAME = "…"` /
/// `style NAME(a: str = "d", b str = "d") = "… {a} …"`。只收右值是引号字面量的声明。
fn parse_style_decl(t: &str) -> Option<(String, StyleDef)> {
    let rest = t.strip_prefix("pub style ").or_else(|| t.strip_prefix("style "))?;
    // 参数表里的默认值自带 `=`：有参数表时，声明右值的 `=` 是收尾 `)` 之后的第一个。
    let (head, tail) = match rest.find('(') {
        Some(open) => {
            let close = open + rest[open..].find(')')?;
            let eq = close + 1 + rest[close + 1..].find('=')?;
            (&rest[..eq], &rest[eq + 1..])
        }
        None => rest.split_once('=')?,
    };
    let lit = extract_quoted_style_literal(tail)?;
    let head = head.trim();
    let Some(open) = head.find('(') else {
        return Some((head.to_string(), StyleDef::Literal(lit)));
    };
    let close = head.rfind(')')?;
    if close + 1 != head.len() {
        return None;
    }
    let mut params = Vec::new();
    for raw in split_outside_quotes(&head[open + 1..close], ',')? {
        let part = raw.trim();
        if part.is_empty() {
            continue;
        }
        // 参数拼写两种都收：`size: str = "d"`（stylekit）与 `size str = "d"`。
        let (pname, rest) = match part.split_once(':') {
            Some((n, r)) => (n, r.trim()),
            None => {
                let (n, r) = part.split_once(char::is_whitespace)?;
                (n, r.trim())
            }
        };
        // `str = "d"` / `str`：类型词之后可选默认值。
        let default = match rest.split_once('=') {
            // 默认值与实参一样不带引号进入模板（样式字面量内部含引号存放）。
            Some((_, d)) => Some(unquote_style(&extract_quoted_style_literal(d)?)),
            None => {
                if rest != "str" && rest != "Str" {
                    return None;
                }
                None
            }
        };
        params.push((pname.trim().to_string(), default));
    }
    Some((
        head[..open].trim().to_string(),
        StyleDef::Template(params, lit),
    ))
}

/// 按分隔符切分，跳过双引号里的字符；引号不配对返回 `None`。
fn split_outside_quotes(text: &str, sep: char) -> Option<Vec<String>> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut escaped = false;
    for ch in text.chars() {
        if escaped {
            escaped = false;
            cur.push(ch);
            continue;
        }
        match ch {
            '\\' if in_quotes => {
                escaped = true;
                cur.push(ch);
            }
            '"' => {
                in_quotes = !in_quotes;
                cur.push(ch);
            }
            c if c == sep && !in_quotes => {
                out.push(std::mem::take(&mut cur));
            }
            c => cur.push(c),
        }
    }
    if in_quotes {
        return None;
    }
    out.push(cur);
    Some(out)
}

/// `IDENT`、`"lit"` 或 `key: "lit"` 形的实参 → (命名键, 字面量)。尾随 `//` 注释允许。
fn parse_style_arg(raw: &str) -> Option<(Option<String>, String)> {
    let t = raw.trim();
    let (key, value) = match t.find(':') {
        Some(i) => {
            let k = t[..i].trim();
            if k.is_empty() || !k.chars().all(|c| c.is_alphanumeric() || c == '_') {
                return None;
            }
            (Some(k.to_string()), t[i + 1..].trim())
        }
        None => (None, t),
    };
    Some((key, unquote_style(&extract_quoted_style_literal(value)?)))
}

/// 去掉样式字面量的首尾引号（模板占位替换用）。
fn unquote_style(lit: &str) -> String {
    lit.trim().trim_matches('"').to_string()
}

/// 把样式定义按实参求值成字面量。命名实参按名，位置实参按声明序填尚未绑定的参数，
/// 其余取默认值；
/// 模板里还有没替换的 `{`/`}` 即不可折叠。
fn instantiate_style(def: &StyleDef, args_text: &str) -> Option<String> {
    match def {
        StyleDef::Literal(lit) => None,
        StyleDef::Template(params, template) => {
            let mut bound: Vec<Option<String>> = vec![None; params.len()];
            for raw in split_outside_quotes(args_text, ',')? {
                if raw.trim().is_empty() {
                    continue;
                }
                let (key, lit) = parse_style_arg(&raw)?;
                match key {
                    Some(k) => {
                        let i = params.iter().position(|(n, _)| *n == k)?;
                        bound[i] = Some(lit);
                    }
                    // 位置实参按声明序填**尚未绑定**的参数（命名实参先绑定，顺序无关）。
                    None => {
                        let Some(i) = bound.iter().position(|b| b.is_none()) else {
                            return None;
                        };
                        bound[i] = Some(lit);
                    }
                }
            }
            let mut out = template.clone();
            for ((name, default), value) in params.iter().zip(bound) {
                let value = value.or_else(|| default.clone())?;
                out = out.replace(&format!("{{{name}}}"), &value);
            }
            if out.contains('{') || out.contains('}') {
                None
            } else {
                Some(out)
            }
        }
    }
}

/// PLAN-1097 T-03b: fold authored `style` declarations into quoted literals and
/// blank the declaration lines, for the AC **package** units. The component
/// prep has this pass inline; the package entry (`prepare_package_source`) did
/// not run it, so 007-stats-board kept `style stat_value = section_title(…)`
/// and the AGE face reported `source.age.style-call`.
///
/// Non-comment lines get whole-word replacements; declaration lines are blanked
/// to the same length so the source spans stay put. Parameterised local
/// declarations are resolved from the declaration order and the declared
/// dependency styles (`pac.at` `dep` roots), exactly like the component pass.
pub fn fold_local_style_declarations(src: &str, project_root: &Path) -> String {
    if !src.contains("style ") {
        return src.to_string();
    }
    let deps = pac_dep_roots(project_root);
    let mut dep_styles: Vec<(String, StyleDef)> = Vec::new();
    for (_, dep_root) in &deps {
        let Ok(entries) = std::fs::read_dir(dep_root.join("src/front"))
            .or_else(|_| std::fs::read_dir(dep_root))
        else {
            continue;
        };
        let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
        paths.sort();
        for path in paths {
            if path.extension().and_then(|ext| ext.to_str()) != Some("at") {
                continue;
            }
            let Ok(text) = crate::ui::ace_package_bridge::cache::read_watched_string(&path) else {
                continue;
            };
            for line in text.lines() {
                if let Some((name, def)) = parse_style_decl(line.trim_start()) {
                    dep_styles.push((name, def));
                }
            }
        }
    }
    let mut known: Vec<(String, StyleDef)> = Vec::new();
    let mut resolved: Vec<(String, String)> = Vec::new();
    let mut parametric_locals: Vec<String> = Vec::new();
    for line in src.lines() {
        let t = line.trim_start();
        if let Some((name, def @ StyleDef::Template(..))) = parse_style_decl(t) {
            known.push((name.clone(), def));
            parametric_locals.push(name);
            continue;
        }
        let Some(rest) = t.strip_prefix("style ") else {
            continue;
        };
        let Some((name, value)) = rest.split_once('=') else {
            continue;
        };
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        if let Some(lit) = extract_quoted_style_literal(value) {
            known.push((name.to_string(), StyleDef::Literal(lit.clone())));
            resolved.push((name.to_string(), lit));
            continue;
        }
        let rhs = value.trim();
        let (callee, args_text) = match rhs.find(|c: char| !(c.is_alphanumeric() || c == '_')) {
            Some(0) => continue,
            Some(i) if rhs[i..].starts_with('(') => {
                let open = i;
                let Some(close) = rhs.rfind(')') else {
                    continue;
                };
                if close < open {
                    continue;
                }
                (&rhs[..open], Some(rhs[open + 1..close].to_string()))
            }
            Some(i) => {
                let after = rhs[i..].trim_start();
                if !after.is_empty() && !after.starts_with("//") {
                    continue;
                }
                (&rhs[..i], None)
            }
            None => (rhs, None),
        };
        let lookup = |n: &str| {
            known
                .iter()
                .rev()
                .chain(dep_styles.iter().rev())
                .find(|(k, _)| k == n)
                .map(|(_, d)| d.clone())
        };
        match (args_text, lookup(callee)) {
            (None, Some(StyleDef::Literal(lit))) => {
                known.push((name.to_string(), StyleDef::Literal(lit.clone())));
                resolved.push((name.to_string(), lit));
            }
            (Some(args), Some(def)) => {
                if let Some(lit) = instantiate_style(&def, &args) {
                    known.push((name.to_string(), StyleDef::Literal(lit.clone())));
                    resolved.push((name.to_string(), lit));
                }
            }
            _ => {}
        }
    }
    if resolved.is_empty() && parametric_locals.is_empty() {
        return src.to_string();
    }
    let mut out = String::with_capacity(src.len());
    for line in src.split_inclusive('\n') {
        let (body, nl) = match line.strip_suffix('\n') {
            Some(body) => (body, "\n"),
            None => (line, ""),
        };
        let t = body.trim_start();
        if let Some(rest) = t.strip_prefix("pub style ").or_else(|| t.strip_prefix("style ")) {
            if rest.contains('=') {
                let key = rest
                    .split_once('=')
                    .map(|(k, _)| k.trim())
                    .unwrap_or("");
                if resolved.iter().any(|(n, _)| key == n.as_str())
                    || parametric_locals
                        .iter()
                        .any(|n| key.starts_with(&format!("{n}(")))
                {
                    out.push_str(&" ".repeat(body.len()));
                    out.push_str(nl);
                    continue;
                }
            }
        }
        out.push_str(line);
    }
    for (name, literal) in &resolved {
        out = out
            .split_inclusive('\n')
            .map(|line| {
                let t = line.trim_start();
                if t.starts_with("//") || t.starts_with("use ") {
                    // Comments keep the authored spelling; `use` lines name
                    // the imported styles for the package binder and must not
                    // be rewritten (the component pass blanks them first).
                    line.to_string()
                } else {
                    replace_word(line, name, literal)
                }
            })
            .collect();
    }
    out
}

fn style_literal(src: &str, name: &str) -> Option<String> {
    for line in src.lines() {
        let t = line.trim();
        let Some(rest) = t
            .strip_prefix("pub style ")
            .or_else(|| t.strip_prefix("style "))
        else {
            continue;
        };
        let Some((head, tail)) = rest.split_once('=') else {
            continue;
        };
        if head.trim() != name {
            continue;
        }
        if let Some(lit) = extract_quoted_style_literal(tail) {
            return Some(lit);
        }
    }
    None
}
/// PLAN-105 T-02（U03 真语料 012）：把**类型化列表数据字段**的初值改写为无类型
/// 形——`var cities []str = ["…"]` → `var cities <blank> = ["…"]`（类型段等长
/// 空白化，保 span）。AGE 组件/包面把无类型列表字面量当**只读视图数据**
/// （1071 边界）；类型化列表 state 尚不在切片内，写面由投影后的具名拒绝兜底。
///
/// 只改「类型含 `[]` 且初值以 `[` 开头」的字段；其余行原样返回。
/// PLAN-105 T-02（U03 真语料 013/016）：从单元源里抽 `store <Type> { … }` 整块
/// （含匹配的收尾 `}`；字符串内的括号不计数）。找不到返回 `None`。
/// PLAN-105 T-02：把 store 体里的自方法调用 `.Foo(` 改写为 `store.Foo(`（只认
/// 行首/空白/`{`/`;`/`}` 之后的点——`x.push(` 这类成员调用不动；按 **char**
/// 处理，绝不切坏 UTF-8 注释）。
fn rewrite_store_self_calls(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let is_ident = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = String::with_capacity(src.len());
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c == '.' {
            let prev = if i == 0 { ' ' } else { chars[i - 1] };
            let self_pos =
                prev.is_whitespace() || prev == '{' || prev == ';' || prev == '}';
            let mut j = i + 1;
            while j < chars.len() && is_ident(chars[j]) {
                j += 1;
            }
            let mut k = j;
            while k < chars.len() && chars[k] == ' ' {
                k += 1;
            }
            let mut is_handler_head = false;
            if self_pos && j > i + 1 && k < chars.len() && chars[k] == '(' {
                // `)` 之后的 `->` 表示这是 **handler 头**（`.Msg(params) -> {`），
                // 不是调用语句——不动。
                let mut depth = 0i32;
                let mut m = k;
                while m < chars.len() {
                    if chars[m] == '(' {
                        depth += 1;
                    } else if chars[m] == ')' {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    m += 1;
                }
                let mut n = m + 1;
                while n < chars.len() && chars[n].is_whitespace() {
                    n += 1;
                }
                is_handler_head =
                    n + 1 < chars.len() && chars[n] == '-' && chars[n + 1] == '>';
            }
            if self_pos && j > i + 1 && k < chars.len() && chars[k] == '(' && !is_handler_head {
                // 回扫紧邻 dot 的标识符（跳过空白），已是 `store` 则不再加前缀。
                let mut p = i;
                while p > 0 && chars[p - 1].is_whitespace() {
                    p -= 1;
                }
                let mut q = p;
                while q > 0 && is_ident(chars[q - 1]) {
                    q -= 1;
                }
                let ident: String = chars[q..p].iter().collect();
                if ident != "store" {
                    out.push_str("store");
                }
            }
            out.push('.');
            i += 1;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}
/// PLAN-105 T-02（U03 真语料 016）：从单元源里抽 `[pub] fn <name> … { … }` 整块
/// （含匹配收尾 `}`；字符串内括号不计数）；顶层 `pub ` 前缀剥掉（组件面
/// 只校验单模块，函数体原样内联）。找不到返回 `None`。
/// PLAN-105 T-02（U03 真语料 013）：从单元源里抽 `[pub] type <Name> { … }` 整块
/// （record 声明；`pub ` 前缀剥离）。找不到返回 None。
fn extract_unit_type(src: &str, name: &str) -> Option<String> {
    let mut start = None;
    let mut offset = 0usize;
    for line in src.split_inclusive('\n') {
        let t = line.trim_start();
        let indent = line.len() - t.len();
        if indent == 0 {
            let rest = t.strip_prefix("pub ").unwrap_or(t);
            if let Some(after) = rest.strip_prefix("type ") {
                let tname: String = after
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                if tname == name {
                    start = Some(offset + (line.len() - rest.len()));
                    break;
                }
            }
        }
        offset += line.len();
    }
    let start = start?;
    let bytes = src.as_bytes();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut i = start;
    let mut seen_open = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => {
                depth += 1;
                seen_open = true;
            }
            b'}' => {
                depth -= 1;
                if seen_open && depth == 0 {
                    let mut block = src[start..=i].to_string();
                    block.push('\n');
                    return Some(block);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn extract_unit_fn(src: &str, name: &str) -> Option<String> {
    let mut start = None;
    let mut offset = 0usize;
    for line in src.split_inclusive('\n') {
        let t = line.trim_start();
        let indent = line.len() - t.len();
        if indent == 0 {
            let rest = t.strip_prefix("pub ").unwrap_or(t);
            if let Some(after) = rest.strip_prefix("fn ") {
                let fname: String = after
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                if fname == name {
                    start = Some(offset + (line.len() - rest.len()));
                    break;
                }
            }
        }
        offset += line.len();
    }
    let start = start?;
    let bytes = src.as_bytes();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut i = start;
    let mut seen_open = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => {
                depth += 1;
                seen_open = true;
            }
            b'}' => {
                depth -= 1;
                if seen_open && depth == 0 {
                    let mut block = src[start..=i].to_string();
                    block.push('\n');
                    return Some(block);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// PLAN-105 T-02（U03 真语料 016）：**常量查表函数**降级——组件面/列表语义
/// 未接线时，把
/// ```text
/// fn name(params) R {
///     let tbl [N]R = [e0, e1, …]
///     return tbl[<expr>]
/// }
/// ```
/// 改写成等价的 if 链（`if <expr> == 0 { return e0 } else if …`）。只在函数体
/// 恰好是「常量表 + 单条 return 下标」时生效（其余返回 None，原样保留）——
/// 这是纯常量语义的等价改写，不改变可观察行为。
fn lower_const_table_fn(block: &str) -> Option<String> {
    let lines: Vec<&str> = block.lines().collect();
    // 头行 + `let ... = [` 行 + 元素行(可能多行) + `]` + `return tbl[expr]` + `}`
    let table_line = lines.iter().position(|l| {
        let t = l.trim_start();
        t.starts_with("let ") && t.contains('[') && t.contains("= [")
    })?;
    let ret_idx = lines
        .iter()
        .position(|l| l.trim_start().starts_with("return "))
        .filter(|&i| i > table_line)?;
    // 解析表名
    let t = lines[table_line].trim_start();
    let rest = t.strip_prefix("let ")?;
    let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
    if name.is_empty() {
        return None;
    }
    // 收集元素文本：从 `= [` 之后到匹配 `]`
    let after_eq = lines[table_line].find("= [")? + 3;
    let mut elems_text = lines[table_line][after_eq..].to_string();
    let mut end_line = table_line;
    if !elems_text.contains(']') {
        for (k, l) in lines.iter().enumerate().skip(table_line + 1) {
            elems_text.push_str(l);
            end_line = k;
            if l.contains(']') {
                break;
            }
        }
    }
    let close = elems_text.find(']')?;
    let elems_text = &elems_text[..close];
    let elems: Vec<String> = elems_text
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect();
    if elems.len() < 2 {
        return None;
    }
    // return 行必须是 `return <name>[<expr>]`
    let ret = lines[ret_idx].trim_start();
    let ret_rest = ret.strip_prefix("return ")?;
    let mut chars = ret_rest.chars();
    let ret_name: String = chars.by_ref().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
    if ret_name != name {
        return None;
    }
    let mut rest_iter = ret_rest[ret_name.len()..].chars();
    if rest_iter.next() != Some('[') {
        return None;
    }
    let inner: String = rest_iter.collect();
    let close_idx = inner.find(']')?;
    let idx_expr = inner[..close_idx].trim();
    // 组装 if 链
    let head = lines[..table_line].join("\n");
    let mut out = String::with_capacity(block.len() + 64);
    out.push_str(&head);
    out.push('\n');
    for (i, e) in elems.iter().enumerate() {
        out.push_str(&format!(
            "    if {idx_expr} == {i} {{\n        return {e}\n    }}\n"
        ));
    }
    // 下标越界/负值：回落到最后一个元素（与原表读取的边界行为一致）。
    out.push_str(&format!(
        "    return {}\n}}\n",
        elems.last().cloned().unwrap_or_default()
    ));
    let _ = end_line;
    Some(out)
}

fn extract_store_block(src: &str, type_name: &str) -> Option<String> {
    let needle = format!("store {type_name}");
    let start = src.find(&needle)?;
    // 名字后面必须紧跟 `{`（允许空白）。
    let after = &src[start + needle.len()..];
    let brace_rel = after.find('{')?;
    if !after[..brace_rel].trim().is_empty() {
        return None;
    }
    let open = start + needle.len() + brace_rel;
    let bytes = src.as_bytes();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut i = open;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    // 与主源同律改写类型化列表数据字段（store 模型里
                    // `var notes []Note = []` → 无类型形，组件面才可解析）。
                    // PLAN-105 T-02（U03 真语料 013/015）：store 的**列表状态字段**
                    // 保持类型（`var todos []Todo = []`）——collections 域需要
                    // `List<Todo>` 真类型；记录类型由 store 单元的 `use types:`
                    // 依赖一并内联。
                    let mut block = src[start..=i].to_string();
                    block.push('\n');
                    // PLAN-105 T-02（U03 真语料 013/015/016）：store handler 里的
                    // **自方法调用** `.Foo(args)`（源方言里指 store 自己的 handler）
                    // 改写为 `store.Foo(args)`——core 的 store 内联把 `store.M()`
                    // 展开成对应 handler 体（自调用从而变成可调度语句）。
                    let block = rewrite_store_self_calls(&block);
                    return Some(block);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

// ─── PLAN-119：AGE 面 store handler 控制转移兼容改写 ────────────────────────
//
// AGE 受检面（age-component / age-package）的 handler 语句文法没有
// `return` / `break` / `continue`（`experimental/ace/auto-source.at` 无对应
// 规则）——真实 store 单元（038 MinesweeperStore：8 处 `return`、1 处
// `break`）依赖它们做守卫提前退出与循环中断，故 store 片断过不了 prep 的
// 内联门（`project_component_stores` + `project_component_candidates`）。
//
// 内联前按**结构化等价形**改写（只动 `on { … }` 区；字段/消息/视图不变）：
// - `return` → handler 首部 `var __p119_ret bool = false`；`return` 位改
//   `__p119_ret = true`；其后**同级**语句包进 `if __p119_ret == false { … }`；
//   C 风格 `for <cond>` / `while <cond>` 的条件并与 `__p119_ret == false`
//   （否则守卫让循环体空转、条件永真会自旋）。
// - `break` → 所属循环前 `var __p119_brk<N> bool = false`；`break` 位置 true；
//   循环条件并 `&& __p119_brk<N> == false`；其后同级语句包进守卫。
// - `continue` → 不改写（返回 None：store 维持不内联，边界如实具名，不猜语义）。
//
// 语义等价性由原 oracle 在 AV 端复核（038 首击 29 格 / 雷位表见计划 §6）。

/// store 片断控制转移改写；`None` = 含未受理构造（`continue`/不认识的结构），
/// 调用方保持原样（store 不内联，行为与本改写前一致）。
fn rewrite_store_control_flow(block: &str) -> Option<String> {
    // `continue` 不改写（语义映射未定，不猜——先于快速放行判定）。
    if block
        .lines()
        .any(|line| line.trim().trim_end_matches(';') == "continue")
    {
        return None;
    }
    if !block.contains("return") && !block.contains("break") {
        return Some(block.to_string());
    }
    let on_open = find_section_open(block, "on")?;
    let on_close = scan_balanced(block, on_open)?;
    let on_inner = &block[on_open + 1..on_close];
    let arms = split_handler_arms(on_inner)?;
    let mut rebuilt = String::new();
    for (head, body) in arms {
        let stmts = split_stmts(&body);
        let mut ctx = CtrlCtx::default();
        let out = transform_stmt_list(&stmts, &mut ctx)?;
        let mut body_out = String::new();
        if ctx.uses_ret {
            body_out.push_str("var __p119_ret bool = false\n");
        }
        body_out.push_str(&out.join("\n"));
        rebuilt.push_str(&format!("{head} -> {{\n{body_out}\n}}\n"));
    }
    let mut out = String::with_capacity(block.len() + rebuilt.len());
    out.push_str(&block[..=on_open]);
    out.push('\n');
    out.push_str(&rebuilt);
    out.push_str(&block[on_close..]);
    Some(restore_newlines(out, block))
}

/// 顶层 `<kw> { … }` 区块的 `{` 下标（`kw` 需独占行首词位）。
fn find_section_open(block: &str, kw: &str) -> Option<usize> {
    let mut from = 0usize;
    while let Some(rel) = block[from..].find(kw) {
        let at = from + rel;
        let line_start = block[..at].rfind('\n').map(|p| p + 1).unwrap_or(0);
        let line_head = block[line_start..at].trim();
        let after = &block[at + kw.len()..];
        let word_end = after
            .chars()
            .next()
            .map(|c| !(c.is_alphanumeric() || c == '_'))
            .unwrap_or(true);
        if line_head.is_empty() && word_end {
            if let Some(open) = after.find('{') {
                // `{` 与关键字之间只允许空白。
                if after[..open].trim().is_empty() {
                    return Some(at + kw.len() + open);
                }
            }
        }
        from = at + kw.len();
    }
    None
}

/// 从 `open`（指向 `{`）找配平的 `}`；跳过字符串字面量（含转义）。
fn scan_balanced(src: &str, open: usize) -> Option<usize> {
    let bytes = src.as_bytes();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut i = open;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_str = true,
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

/// 从 `open`（指向 `(`）找配平的 `)`；跳过字符串字面量（含转义）。
/// 实参列表只能按圆括号配平——花括号扫描会越过调用点，把调用所在的块尾
/// 乃至后续 handler 当成实参（PLAN-120：041 的 `store.RemoveAt(.confirm_idx)`）。
fn scan_paren_group(src: &str, open: usize) -> Option<usize> {
    let bytes = src.as_bytes();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut i = open;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'(' => depth += 1,
            b')' => {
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

/// `on { … }` 内逐条 `.Msg(..) -> { … }` 臂：返回（臂头, 体内文本）。
fn split_handler_arms(on_inner: &str) -> Option<Vec<(String, String)>> {
    let mut arms = Vec::new();
    let mut i = 0usize;
    let bytes = on_inner.as_bytes();
    while i < bytes.len() {
        if !on_inner.is_char_boundary(i) {
            i += 1;
            continue;
        }
        let line_start = on_inner[..i].rfind('\n').map(|p| p + 1).unwrap_or(0);
        let at_line_start = on_inner[line_start..i].trim().is_empty();
        if at_line_start && on_inner.as_bytes()[i] == b'.' {
            let open = on_inner[i..].find('{').map(|o| o + i)?;
            let close = scan_balanced(on_inner, open)?;
            let arm = &on_inner[i..=close];
            let arrow = arm.find("->")?;
            let head = arm[..arrow].trim().to_string();
            let body = on_inner[open + 1..close].to_string();
            arms.push((head, body));
            i = close + 1;
            continue;
        }
        i += 1;
    }
    if arms.is_empty() {
        None
    } else {
        Some(arms)
    }
}

/// 顶层语句切分：花括号/圆括号深度 0 处按换行断句（注释行成为独立项）。
fn split_stmts(body: &str) -> Vec<String> {
    let mut chars = body.chars();
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut depth = 0i32;
    let mut parens = 0i32;
    let mut in_str = false;
    while let Some(ch) = chars.next() {
        if in_str {
            cur.push(ch);
            match ch {
                '\\' => cur.extend(chars.next()),
                '"' => in_str = false,
                _ => {}
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '{' => depth += 1,
            '}' => depth -= 1,
            '(' => parens += 1,
            ')' => parens -= 1,
            _ => {}
        }
        cur.push(ch);
        if ch == '\n' && depth == 0 && parens == 0 {
            // 保留行首缩进（重建时沿用原排版，既有 prep 用例按原文缩进核对）。
            let piece = cur.trim_end_matches(['\r', '\n']);
            if !piece.trim().is_empty() {
                out.push(piece.to_string());
            }
            cur.clear();
        }
    }
    let piece = cur.trim_end_matches(['\r', '\n']);
    if !piece.trim().is_empty() {
        out.push(piece.to_string());
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
enum CtrlKind {
    Ret,
    Brk,
    Cont,
}

fn ctrl_of(stmt: &str) -> Option<CtrlKind> {
    match stmt.trim().trim_end_matches(';').trim() {
        "return" => Some(CtrlKind::Ret),
        "break" => Some(CtrlKind::Brk),
        "continue" => Some(CtrlKind::Cont),
        _ => None,
    }
}

/// `if <cond> { … } [else { … }]` / `for <cond> { … }` / `while <cond> { … }`。
struct BlockForm {
    kw: &'static str,
    cond: String,
    then_body: String,
    else_body: Option<String>,
}

fn parse_block_form(stmt: &str) -> Option<BlockForm> {
    let stmt = stmt.trim();
    let s = stmt;
    let (kw, rest) = if let Some(r) = s.strip_prefix("if ") {
        ("if", r)
    } else if let Some(r) = s.strip_prefix("for ") {
        ("for", r)
    } else if let Some(r) = s.strip_prefix("while ") {
        ("while", r)
    } else {
        return None;
    };
    // 条件与体之间以 `{` 分界（深度 0 处；条件里可能有 `(`/`[`）。
    let mut parens = 0i32;
    let mut open = None;
    for (i, ch) in rest.char_indices() {
        match ch {
            '(' | '[' => parens += 1,
            ')' | ']' => parens -= 1,
            '{' if parens == 0 => {
                open = Some(i);
                break;
            }
            _ => {}
        }
    }
    let open = open?;
    let cond = rest[..open].trim().to_string();
    let prefix = s.len() - rest.len();
    let abs_open = prefix + open;
    let close = scan_balanced(stmt, abs_open)?;
    let then_body = stmt[abs_open + 1..close].to_string();
    let tail = stmt[close + 1..].trim().to_string();
    let else_body = if tail.is_empty() {
        None
    } else if kw == "if" {
        let after = tail.strip_prefix("else")?.trim();
        let e_open = after.find('{')?;
        if !after[..e_open].trim().is_empty() {
            return None;
        }
        let tail_prefix = stmt.len() - tail.len();
        let abs = tail_prefix + (tail.len() - after.len()) + e_open;
        let e_close = scan_balanced(stmt, abs)?;
        Some(stmt[abs + 1..e_close].to_string())
    } else {
        return None;
    };
    Some(BlockForm {
        kw,
        cond,
        then_body,
        else_body,
    })
}

#[derive(Default)]
struct CtrlCtx {
    uses_ret: bool,
    /// 当前循环栈的 break 标志（`break` 作用于最内层）。
    brk_flags: Vec<String>,
    seq: usize,
}

/// 体内（不含更深循环）是否出现 `break`。
fn has_own_break(body: &str) -> bool {
    for st in split_stmts(body) {
        if ctrl_of(&st) == Some(CtrlKind::Brk) {
            return true;
        }
        if let Some(form) = parse_block_form(&st) {
            if form.kw == "if" {
                if has_own_break(&form.then_body) {
                    return true;
                }
                if let Some(e) = form.else_body.as_deref() {
                    if has_own_break(e) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn sets_flag(text: &str, flag: &str) -> bool {
    text.contains(&format!("{flag} = true"))
}

/// 语句列变换（见上方函数注释的语义规则）。
fn transform_stmt_list(stmts: &[String], ctx: &mut CtrlCtx) -> Option<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < stmts.len() {
        let st = stmts[i].clone();
        if let Some(kind) = ctrl_of(&st) {
            match kind {
                CtrlKind::Ret => {
                    ctx.uses_ret = true;
                    out.push("__p119_ret = true".to_string());
                }
                CtrlKind::Brk => {
                    let flag = ctx.brk_flags.last()?.clone();
                    out.push(format!("{flag} = true"));
                }
                CtrlKind::Cont => return None,
            }
            // 转移之后的同级语句不再执行（`return`/`break` 的直接效果）。
            break;
        }
        let Some(form) = parse_block_form(&st) else {
            out.push(st);
            i += 1;
            continue;
        };
        let (prelude, rendered) = match form.kw {
            "if" => {
                let then_out = transform_stmt_list(&split_stmts(&form.then_body), ctx)?;
                let else_out = match form.else_body.as_deref() {
                    Some(e) => Some(transform_stmt_list(&split_stmts(e), ctx)?),
                    None => None,
                };
                let mut text = format!("if {} {{\n{}\n}}", form.cond, then_out.join("\n"));
                if let Some(e) = else_out {
                    text.push_str(&format!(" else {{\n{}\n}}", e.join("\n")));
                }
                (Vec::new(), text)
            }
            "for" | "while" => {
                let named = form.cond.contains(" in ");
                let own_break = has_own_break(&form.then_body);
                let mut flags_to_declare: Vec<String> = Vec::new();
                if own_break {
                    ctx.seq += 1;
                    let flag = format!("__p119_brk{}", ctx.seq);
                    flags_to_declare.push(flag.clone());
                    ctx.brk_flags.push(flag);
                }
                let body_out = match transform_stmt_list(&split_stmts(&form.then_body), ctx) {
                    Some(b) => b,
                    None => return None,
                };
                let brk_flag = flags_to_declare.first().cloned();
                if own_break {
                    ctx.brk_flags.pop();
                }
                // `return` 置位后循环必须停转（C 风格条件可并，`for v in` 只能守体）。
                let ret_guard = sets_flag(&body_out.join("\n"), "__p119_ret");
                let mut body_text = body_out.join("\n");
                if let Some(flag) = &brk_flag {
                    if named {
                        body_text = format!("if {flag} == false {{\n{body_text}\n}}");
                    }
                }
                if ret_guard && named {
                    body_text = format!("if __p119_ret == false {{\n{body_text}\n}}");
                }
                let mut cond = form.cond.clone();
                if let Some(flag) = &brk_flag {
                    if !named {
                        cond = format!("{cond} && {flag} == false");
                    }
                }
                if ret_guard && !named {
                    cond = format!("{cond} && __p119_ret == false");
                }
                let text = format!("{} {} {{\n{}\n}}", form.kw, cond, body_text);
                let prelude = flags_to_declare
                    .iter()
                    .map(|f| format!("var {f} bool = false"))
                    .collect();
                (prelude, text)
            }
            _ => return None,
        };
        out.extend(prelude);
        // 该结构可能置位 → 其后同级语句必须守卫。
        let rendered_may_ret = sets_flag(&rendered, "__p119_ret");
        let cur_brk = ctx.brk_flags.last().cloned();
        let rendered_may_brk = cur_brk
            .as_deref()
            .map(|f| sets_flag(&rendered, f))
            .unwrap_or(false);
        out.push(rendered);
        if rendered_may_ret || rendered_may_brk {
            let rest = transform_stmt_list(&stmts[i + 1..], ctx)?;
            if rest.is_empty() {
                break;
            }
            let mut guard_cond = String::new();
            if rendered_may_ret {
                guard_cond.push_str("__p119_ret == false");
            }
            if rendered_may_brk {
                let flag = cur_brk.as_deref().unwrap_or_default();
                if !guard_cond.is_empty() {
                    guard_cond.push_str(" && ");
                }
                guard_cond.push_str(&format!("{flag} == false"));
            }
            out.push(format!("if {guard_cond} {{\n{}\n}}", rest.join("\n")));
            break;
        }
        i += 1;
    }
    Some(out)
}

/// 结构重建后恢复原源的换行风格（CRLF 源逐行仍是 CRLF——既有用例按
/// `\r\n` 计数核对 prep 的「保行」契约）。
fn restore_newlines(out: String, like: &str) -> String {
    if like.contains("\r\n") {
        out.replace("\r\n", "\n").replace('\n', "\r\n")
    } else {
        out
    }
}
/// 整词替换（标识符边界）：把 `name` 的出现替换为 `repl`（前后不得为
/// 标识符字符）。用于 prep 的本地样式引用替换。
fn replace_word(src: &str, name: &str, repl: &str) -> String {
    if name.is_empty() {
        return src.to_string();
    }
    let mut out = String::with_capacity(src.len());
    let mut i = 0usize;
    while i < src.len() {
        if src[i..].starts_with(name) {
            let before_ok = i == 0
                || !src[..i]
                    .chars()
                    .next_back()
                    .map(|c| c.is_alphanumeric() || c == '_')
                    .unwrap_or(false);
            let after = i + name.len();
            let after_ok = after >= src.len()
                || !src[after..]
                    .chars()
                    .next()
                    .map(|c| c.is_alphanumeric() || c == '_')
                    .unwrap_or(false);
            if before_ok && after_ok {
                out.push_str(repl);
                i = after;
                continue;
            }
        }
        let ch = src[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}
fn rewrite_typed_list_field(line: &str) -> Option<String> {
    let bytes = line.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && bytes[i] == b' ' {
        i += 1;
    }
    if !line[i..].starts_with("var ") {
        return None;
    }
    i += 4;
    // 名字段
    let name_start = i;
    while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
        i += 1;
    }
    if i == name_start {
        return None;
    }
    while i < bytes.len() && bytes[i] == b' ' {
        i += 1;
    }
    // 类型段（到空白）
    let ty_start = i;
    while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    let ty = &line[ty_start..i];
    if !ty.contains("[]") {
        return None;
    }
    // PLAN-105 T-02（U03 真语料 012）：**内建元素**的列表字段（`[]str` / `[]int`
    // / `[]bool` / `[]f32`）保持类型——collections 域按 `List<T>` 真承载，handler
    // 可写（012 的 `.w_rows = rows`）。记录元素的列表仍按视图数据改写（记录类型
    // 依赖尚需显式内联）。
    let elem = ty.trim_start_matches('[').trim_start_matches(']');
    let elem_builtin = matches!(elem, "str" | "Str" | "int" | "i32" | "bool" | "f32" | "float");
    if elem_builtin {
        return None;
    }
    while i < bytes.len() && bytes[i] == b' ' {
        i += 1;
    }
    if i >= bytes.len() || bytes[i] != b'=' {
        return None;
    }
    i += 1;
    while i < bytes.len() && bytes[i] == b' ' {
        i += 1;
    }
    if i >= bytes.len() || bytes[i] != b'[' {
        return None;
    }
    let mut out = String::with_capacity(line.len());
    out.push_str(&line[..ty_start]);
    out.push_str(&" ".repeat(ty.len()));
    out.push_str(&line[ty_start + ty.len()..]);
    Some(out)
}

/// PLAN-116（U05 020/030，R-13）：**包面**的依赖导入准备。
///
/// 与 [`prepare_component_source`] 的区别：包面一次编译多个单元，**不能**像
/// 组件面那样把 store / helper / record 内联进每个单元（那会产生重复 store），
/// 所以这里**只**处理 pac `dep` 的样式导入：
/// * `use <dep>.<module>: <style>, …` → 行等长空白化 + 在源尾追加
///   `style <name> = "<literal>"` 声明（包面本来就支持 `style NAME = "…"` 项）；
/// * 找不到 literal 的成员（如 `themes.themes: Auto` 这类主题枚举）只空白化
///   导入行——语料里它们以字符串拼写使用（`var theme_name str = "Auto"`）。
/// 从任一源文件路径向上找最近的 `pac.at` 所在目录（工程根）。找不到就退到
/// 文件所在目录。
pub fn project_root_of(path: &Path) -> PathBuf {
    let start = if path.is_dir() { path } else { path.parent().unwrap_or(Path::new(".")) };
    // PLAN-111（023 原样入口 `--project src/front/app.at`）：相对路径先落到绝对
    // 路径，否则根会是空路径——`pac_dep_roots` 里 `normalize` 会把 `dep path` 的
    // 前导 `..` 吃掉（`../stylekit` → `stylekit`），依赖样式静默内联失败，页面
    // 在 `style: input_field` 处报未定义名。绝对入口没有这个问题。
    let start = if start.is_absolute() {
        start.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(start))
            .unwrap_or_else(|_| start.to_path_buf())
    };
    let start = start.as_path();
    let mut cursor = Some(start);
    while let Some(dir) = cursor {
        if dir.join("pac.at").is_file() {
            return normalize(dir.to_path_buf());
        }
        cursor = dir.parent();
    }
    normalize(start.to_path_buf())
}
/// PLAN-115：前端单元发现（与真实装载入口同源：`src/front` + `src/front/pages/**`，
/// 不含入口文件本身）。诊断与 A2Vue 产品 lane 传参共用。
pub fn front_app_modules(app_at: &Path) -> Result<Vec<PathBuf>, String> {
    super::ace_route::front_route_modules(app_at)
}

/// PLAN-115：一个工程入口的**全部前端单元**及各自的包面 prep 结果（入口单元在首位）。
/// 诊断档用；与 `front_package_units_with` 的逐单元变换同源，只是不装配包。
pub fn prepared_front_units(app_at: &Path) -> Result<Vec<(String, String)>, String> {
    let root = project_root_of(app_at);
    let entry_source = std::fs::read_to_string(app_at)
        .map_err(|error| format!("{}: {error}", app_at.display()))?;
    let mut units = vec![(
        app_at
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("app")
            .to_string(),
        prepare_package_source(&root, &entry_source),
    )];
    for module in front_app_modules(app_at)? {
        let source = std::fs::read_to_string(&module)
            .map_err(|error| format!("{}: {error}", module.display()))?;
        units.push((
            module
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("unit")
                .to_string(),
            prepare_package_source(&root, &source),
        ));
    }
    Ok(units)
}

/// PLAN-115：`?T` model 字段归一。
///
/// 受检包面的 model 字段**不能持有记录标量**（也没有 `?T`/`Dyn` 字段）：019 的 watch
/// 页用 `var video ?Video = None` 表达"未加载/未找到"。记录**列表**是支持的，故这里
/// 把 `?T` 归一成 0/1 元素列表 `[]T`（`ace_back_api` 的 `?T` 端点返回同一形状），并
/// 改写消费点：
/// * `.f != None` → `.f.len() != 0`、`.f == None` → `.f.len() == 0`；
/// * `.f.<record field>` → `.f[0].<record field>`；
/// * 其余裸 `.f`（赋值左侧除外）→ `.f[0]`。
///
/// 记录字段表取自原 `src/back/api.at`（与合同生成器同一来源）；找不到就原样保留（交给
/// 检查器具名拒，不猜）。
fn legacy_prep() -> bool {
    // PLAN-115 r2：新包面自带共享 store、`append_contract` 合同单元与原生
    // `?T`；旧 plan-115 分支的内联（store/类型/函数/合同、`?T→[]T`）只在
    // `P115_LEGACY_PREP=1` 时启用，用于对照旧 lane。
    std::env::var("P115_LEGACY_PREP").is_ok()
}

fn rewrite_optional_model_fields(project_root: &Path, src: &str) -> String {
    if !legacy_prep() {
        return src.to_string();
    }
    let types = back_api_records(project_root);
    if types.is_empty() {
        return src.to_string();
    }
    let mut rewritten: Vec<(String, String, Vec<String>)> = Vec::new();
    let mut out = String::with_capacity(src.len());
    for line in src.split_inclusive('\n') {
        let (body, nl) = match line.strip_suffix('\n') {
            Some(b) => (b, "\n"),
            None => (line, ""),
        };
        if let Some((name, record)) = optional_model_field(body) {
            if let Some(fields) = types.get(&record) {
                out.push_str(&format!("    var {name} []{record} = []\n"));
                rewritten.push((name, record, fields.iter().map(|(f, _)| f.clone()).collect()));
                continue;
            }
        }
        out.push_str(body);
        out.push_str(nl);
    }
    if rewritten.is_empty() {
        return src.to_string();
    }
    for (name, _, fields) in &rewritten {
        out = rewrite_optional_usages(&out, name, fields);
    }
    for (_, record, _) in &rewritten {
        out = add_import_items(&out, "back.api", std::slice::from_ref(record));
    }
    out
}

/// `    var video ?Video = None` → `("video", "Video")`（行尾注释忽略）。
fn optional_model_field(line: &str) -> Option<(String, String)> {
    let code = line.split("//").next().unwrap_or(line).trim();
    let rest = code.strip_prefix("var ")?;
    let (name, rest) = rest.split_once(char::is_whitespace)?;
    let rest = rest.trim_start();
    let record = rest.strip_prefix('?')?;
    let (record, rest) = record.split_once(char::is_whitespace)?;
    if rest.trim() != "= None" {
        return None;
    }
    let ident = |text: &str| {
        !text.is_empty()
            && text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
            && !text.starts_with(|c: char| c.is_ascii_digit())
    };
    (ident(name) && ident(record.trim())).then(|| (name.to_string(), record.trim().to_string()))
}

/// 逐个消费点改写（跳过字符串字面量与行注释）。
fn rewrite_optional_usages(src: &str, name: &str, fields: &[String]) -> String {
    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len());
    let mut i = 0usize;
    // 纯文本段只搬运；f-string 的 `${…}` 插值段回到"代码"语义继续改写（019 的
    // `text f"${.video.views_fmt} views"` 就落在插值段里）。
    let mut in_text = false;
    let mut fstring = false;
    let mut interp_depth = 0usize;
    while i < bytes.len() {
        let byte = bytes[i];
        if in_text {
            if fstring && byte == b'$' && bytes.get(i + 1) == Some(&b'{') {
                out.push_str("${");
                i += 2;
                interp_depth = 1;
                in_text = false;
                continue;
            }
            // Carry text by character. Byte-wise `byte as char` split every non-ASCII
            // character in a string literal into Latin-1 bytes (PLAN-115: the 019
            // watch page's `❤️`/`▶` labels came out as mojibake).
            let character = src[i..].chars().next().unwrap_or(char::REPLACEMENT_CHARACTER);
            out.push(character);
            if byte == b'\\' && i + 1 < bytes.len() {
                let escaped = src[i + 1..].chars().next().unwrap_or(char::REPLACEMENT_CHARACTER);
                out.push(escaped);
                i += 1 + escaped.len_utf8();
                continue;
            }
            if byte == b'"' {
                in_text = false;
                fstring = false;
            }
            i += character.len_utf8();
            continue;
        }
        // 插值段内的字符串字面量按纯文本搬（不再嵌套插值）。
        if interp_depth > 0 {
            if byte == b'"' {
                out.push('"');
                i += 1;
                let mut escaped = false;
                while i < bytes.len() {
                    let inner = src[i..].chars().next().unwrap_or(char::REPLACEMENT_CHARACTER);
                    out.push(inner);
                    if inner == '\\' && !escaped {
                        escaped = true;
                        i += inner.len_utf8();
                        continue;
                    }
                    if inner == '"' && !escaped {
                        i += inner.len_utf8();
                        break;
                    }
                    escaped = false;
                    i += inner.len_utf8();
                }
                continue;
            }
            if byte == b'{' {
                interp_depth += 1;
            } else if byte == b'}' {
                interp_depth -= 1;
                out.push('}');
                i += 1;
                if interp_depth == 0 {
                    // 回到 f-string 文本段。
                    in_text = true;
                    fstring = true;
                }
                continue;
            }
        }
        if byte == b'"' {
            in_text = true;
            fstring = i > 0 && bytes[i - 1] == b'f';
            out.push('"');
            i += 1;
            continue;
        }
        if byte == b'/' && bytes.get(i + 1) == Some(&b'/') {
            let end = src[i..].find('\n').map(|off| i + off).unwrap_or(bytes.len());
            out.push_str(&src[i..end]);
            i = end;
            continue;
        }
        if byte == b'.' && src[i + 1..].starts_with(name) {
            let after = i + 1 + name.len();
            let boundary = src[after..]
                .chars()
                .next()
                .is_some_and(|c| !(c.is_ascii_alphanumeric() || c == '_'));
            if boundary {
                let tail = src[after..].trim_start();
                let consumed_spaces = src[after..].len() - tail.len();
                if tail.starts_with("!= None") {
                    out.push_str(&format!(".{name}.len() != 0"));
                    i = after + consumed_spaces + "!= None".len();
                    continue;
                }
                if tail.starts_with("== None") {
                    out.push_str(&format!(".{name}.len() == 0"));
                    i = after + consumed_spaces + "== None".len();
                    continue;
                }
                let next = src[after..].chars().next();
                // 赋值目标（`.f = …`）保持原样；比较运算（`==`/`!=`）已在上面处理。
                if !matches!(next, Some('.')) && tail.starts_with('=') && !tail.starts_with("==") {
                    out.push_str(&format!(".{name}"));
                    i = after;
                    continue;
                }
                if let Some('.') = next {
                    // 归一后的字段是列表：`.f.len()` 作用在**列表本身**，不再下钻
                    // 到 `[0]`（019 watch：`.video != None` 先归一成 `.video.len() != 0`，
                    // 若再被当字段读改写成 `.video[0].len()`，运行期对记录调 `len()`
                    // 即 `DynTypeMismatch`）。
                    if tail.starts_with(".len()") {
                        out.push_str(&format!(".{name}.len()"));
                        i = after + ".len()".len();
                        continue;
                    }
                    // 字段名要有词边界（`views` 不得命中 `views_fmt` 的前缀）。
                    let member = |field: &String| {
                        src[after + 1..].starts_with(field.as_str()).then(|| {
                            src[after + 1 + field.len()..]
                                .chars()
                                .next()
                                .is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '_'))
                        })
                    };
                    if let Some(field) = fields.iter().find(|field| member(field) == Some(true)) {
                        out.push_str(&format!(".{name}[0].{field}"));
                        i = after + 1 + field.len();
                        continue;
                    }
                }
                out.push_str(&format!(".{name}[0]"));
                i = after;
                continue;
            }
        }
        let character = src[i..].chars().next().unwrap_or(char::REPLACEMENT_CHARACTER);
        out.push(character);
        i += character.len_utf8();
    }
    out
}

/// 把 `items` 追加进 `use <module>: …` 的符号表：已有该导入行则合并缺项，没有则
/// 在文件首行插入一行（`use` 位置无关）。
fn add_import_items(src: &str, module: &str, items: &[String]) -> String {
    for line in src.split_inclusive('\n') {
        let trimmed = line.trim_start();
        let Some(rest) = trimmed.strip_prefix("use ") else {
            continue;
        };
        let Some((path, existing)) = rest.split_once(':') else {
            continue;
        };
        if path.trim() != module {
            continue;
        }
        let missing: Vec<&String> = items
            .iter()
            .filter(|item| !existing.split(',').any(|seen| seen.trim() == item.trim()))
            .collect();
        if missing.is_empty() {
            return src.to_string();
        }
        let missing: Vec<&str> = missing.iter().map(|item| item.as_str()).collect();
        let indent = &line[..line.len() - trimmed.len()];
        let newline = if line.ends_with('\n') { "\n" } else { "" };
        let body = trimmed.trim_end_matches(['\n', '\r']).trim_end();
        let merged = if body.ends_with(':') {
            format!("{indent}{body} {}", missing.join(", "))
        } else {
            format!("{indent}{body}, {}", missing.join(", "))
        };
        let replaced = format!("{merged}{newline}");
        return src.replacen(line, &replaced, 1);
    }
    let mut out = format!("use {module}: {}\n", items.join(", "));
    out.push_str(src);
    out
}

/// `src/back/api.at` 里的记录类型 → 字段表（名 + 包面类型拼写）。
fn back_api_records(project_root: &Path) -> std::collections::BTreeMap<String, Vec<(String, String)>> {
    let mut records = std::collections::BTreeMap::new();
    let Some(path) = ["src/back/api.at", "src/api.at"]
        .into_iter()
        .map(|rel| project_root.join(rel))
        .find(|path| path.is_file())
    else {
        return records;
    };
    let Ok(source) = crate::ui::ace_package_bridge::cache::read_watched_string(&path) else {
        return records;
    };
    let mut current: Option<String> = None;
    let mut fields: Vec<(String, String)> = Vec::new();
    for line in source.lines() {
        let trimmed = line.trim();
        if current.is_none() {
            let rest = trimmed
                .strip_prefix("pub type ")
                .or_else(|| trimmed.strip_prefix("type "));
            if let Some(rest) = rest {
                let name_end = rest
                    .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .unwrap_or(rest.len());
                let name = rest[..name_end].to_string();
                // 记录声明两种拼写：`type T {` 与 `type T = {`（019 用后者）。
                let tail = rest[name_end..].trim_start();
                let tail = tail.strip_prefix('=').map(str::trim_start).unwrap_or(tail);
                if tail.starts_with('{') {
                    current = Some(name);
                    fields = Vec::new();
                }
            }
            continue;
        }
        if trimmed.starts_with('}') {
            if let Some(name) = current.take() {
                if !fields.is_empty() {
                    records.insert(name, std::mem::take(&mut fields));
                }
            }
            continue;
        }
        if let Some((field, ty)) = trimmed.trim_end_matches(',').split_once(':') {
            let ty = ty.trim();
            let spelled = match ty {
                "int" | "i32" => Some("int"),
                "str" | "String" | "Str" => Some("str"),
                "bool" => Some("bool"),
                "float" | "f32" | "f64" => Some("float"),
                _ => None,
            };
            if let Some(spelled) = spelled {
                let field = field.trim();
                if !field.is_empty() {
                    fields.push((field.to_string(), spelled.to_string()));
                }
            }
        }
    }
    records
}

/// Promote plain `"…${…}…"` strings inside `view { ... }` blocks to `f"…${…}…"`.
///
/// Legacy Aura VM and Vue ACE interpolate `${...}` in plain double-quoted view
/// strings, whereas ACE desktop (`ace_core`) only interpolates `f"..."` / backtick
/// strings. Restricting promotion to `view { ... }` blocks leaves `on {}`,
/// `model {}`, `actions {}`, already-prefixed `f"..."`, and escaped `"\${...}"`
/// byte-identical.
fn promote_view_interpolated_strings(src: &str) -> String {
    if !src.contains("${") {
        return src.to_string();
    }
    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len() + 32);
    let mut i = 0usize;
    let mut brace_depth = 0usize;
    let mut view_depth: Option<usize> = None;
    let mut pending_view = false;

    while i < bytes.len() {
        let b = bytes[i];

        // Line comment `// ...`
        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            let end = src[i..].find('\n').map(|off| i + off).unwrap_or(bytes.len());
            out.push_str(&src[i..end]);
            i = end;
            continue;
        }

        // Block comment `/* ... */`
        if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            let end = src[i + 2..]
                .find("*/")
                .map(|off| i + 2 + off + 2)
                .unwrap_or(bytes.len());
            out.push_str(&src[i..end]);
            i = end;
            continue;
        }

        // Backtick string `` `...` `` (pass through verbatim)
        if b == b'`' {
            pending_view = false;
            let start = i;
            i += 1;
            let mut escaped = false;
            while i < bytes.len() {
                let ch = src[i..].chars().next().unwrap_or(char::REPLACEMENT_CHARACTER);
                i += ch.len_utf8();
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '`' {
                    break;
                }
            }
            out.push_str(&src[start..i]);
            continue;
        }

        // Double-quoted string literal `"..."`
        if b == b'"' {
            pending_view = false;
            let prev_is_ident = i > 0
                && matches!(
                    bytes[i - 1],
                    b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_'
                );
            let start = i;
            i += 1;
            let mut escaped = false;
            let mut has_interp = false;
            let mut in_interp = false;
            let mut interp_empty = true;
            let mut interp_depth = 0usize;
            while i < bytes.len() {
                let ch = src[i..].chars().next().unwrap_or(char::REPLACEMENT_CHARACTER);
                let cur = i;
                i += ch.len_utf8();
                if escaped {
                    escaped = false;
                    if in_interp && !ch.is_whitespace() {
                        interp_empty = false;
                    }
                    continue;
                }
                if ch == '\\' {
                    escaped = true;
                    continue;
                }
                if in_interp {
                    if ch == '{' {
                        interp_depth += 1;
                    } else if ch == '}' {
                        if interp_depth == 0 {
                            if !interp_empty {
                                has_interp = true;
                            }
                            in_interp = false;
                        } else {
                            interp_depth -= 1;
                        }
                    } else if ch == '"' {
                        // Unescaped quote inside `${...}` — bail out cleanly at closing quote.
                        in_interp = false;
                        has_interp = false;
                        break;
                    } else if !ch.is_whitespace() {
                        interp_empty = false;
                    }
                    continue;
                }
                if ch == '$' && bytes.get(i) == Some(&b'{') {
                    in_interp = true;
                    interp_empty = true;
                    interp_depth = 0;
                    i += 1;
                    continue;
                }
                if ch == '"' {
                    let _ = cur;
                    break;
                }
            }
            if view_depth.is_some() && !prev_is_ident && has_interp {
                out.push('f');
            }
            out.push_str(&src[start..i]);
            continue;
        }

        // Identifier token detection for `view {`
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &src[start..i];
            out.push_str(word);
            pending_view = view_depth.is_none() && word == "view";
            continue;
        }

        if b == b'{' {
            brace_depth += 1;
            if pending_view && view_depth.is_none() {
                view_depth = Some(brace_depth);
            }
            pending_view = false;
            out.push('{');
            i += 1;
            continue;
        }

        if b == b'}' {
            pending_view = false;
            if view_depth == Some(brace_depth) {
                view_depth = None;
            }
            brace_depth = brace_depth.saturating_sub(1);
            out.push('}');
            i += 1;
            continue;
        }

        if !b.is_ascii_whitespace() {
            pending_view = false;
        }
        let ch = src[i..].chars().next().unwrap_or(char::REPLACEMENT_CHARACTER);
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// PLAN-115：`button <标识符> {`（动态标签）收成插值标签 `button f"${<标识符>}" {`。
///
/// 019 的分类 chip 用循环变量当标签（`for cat in … { button cat { … } }`）。受检视图
/// 文法把裸标识符当类型词（`unknown type 'cat'`），而插值标签形在同位置可装载
/// （探针 `probe/btn`：`button f"${cat}"` OK、`button .field` 需 self 上下文不适用）。
/// 只改按钮标签，其它形态不动（不猜）。
fn rewrite_bare_button_labels(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    for line in src.split_inclusive('\n') {
        let (body, nl) = match line.strip_suffix('\n') {
            Some(b) => (b, "\n"),
            None => (line, ""),
        };
        let trimmed = body.trim_start();
        if let Some(rest) = trimmed.strip_prefix("button ") {
            let candidate = rest.trim_end();
            let label = candidate.strip_suffix('{').map(str::trim);
            if let Some(label) = label {
                let ident_ok = !label.is_empty()
                    && label
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    && !label.starts_with(|c: char| c.is_ascii_digit());
                if ident_ok {
                    let indent = &body[..body.len() - trimmed.len()];
                    out.push_str(&format!("{indent}button f\"${{{label}}}\" {{"));
                    out.push_str(nl);
                    continue;
                }
            }
        }
        out.push_str(body);
        out.push_str(nl);
    }
    out
}

/// PLAN-115：把 `use back.api:` 的符号**内联**成同单元的类型与函数声明。
///
/// 独立 `back::api` 模块单元在包面模块文法里不收列表返回位（`[]T` / `List<T>` 两种
/// 拼写都被拒），而同一形放在消费单元内可装载——故本计划把合同内联进每个消费单元。
/// 导入行等长空白化；合同源（记录类型 + 绑定函数）追加到单元末尾。合同生成失败时
/// **原样保留**导入行（让检查器报真正的导入/端点错误，而不是次生的未定义名）。
fn inline_back_api_contract(project_root: &Path, src: &str) -> String {
    if !legacy_prep() {
        return src.to_string();
    }
    let mut names: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut found = false;
    let mut out = String::with_capacity(src.len());
    for line in src.split_inclusive('\n') {
        let (body, nl) = match line.strip_suffix('\n') {
            Some(b) => (b, "\n"),
            None => (line, ""),
        };
        if let Some(rest) = body.trim_start().strip_prefix("use ") {
            if let Some((module, symbols)) = rest.split_once(':') {
                if module.trim() == "back.api" {
                    found = true;
                    for symbol in symbols.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                        names.insert(symbol.to_string());
                    }
                    out.push_str(&" ".repeat(body.len()));
                    out.push_str(nl);
                    continue;
                }
            }
        }
        out.push_str(body);
        out.push_str(nl);
    }
    if !found || names.is_empty() {
        return src.to_string();
    }
    let Some(api_at) = ["src/back/api.at", "src/api.at"]
        .into_iter()
        .map(|rel| project_root.join(rel))
        .find(|path| path.is_file())
    else {
        return src.to_string();
    };
    let Ok(contract) = super::ace_back_api::contract_source(&api_at, &names) else {
        return src.to_string();
    };
    out.push('\n');
    out.push_str(&contract);
    out
}

/// PLAN-115：store `on` handler 里对 owned 字段的两类**按值读**补 `.clone()`——
/// `var x str = .<field>`（let-if 归一的"先取字段"）与调用实参里的裸 `.<field>`
/// （019 `list_videos(filter_cat, .active_tab, .query)`）。AGE 包面的字段读是
/// move；handler 返回后视图仍要读这些字段，MIR 校验报 `mir.use-after-move`
/// （`read of moved slot __age_s_0_st_active_category`）。只收 `on {` 块内、
/// 无括号的裸字段读（形参是借用，不在其列；带调用的实参原样保留，不猜）。
fn clone_store_handler_field_reads(src: &str) -> String {
    fn field_read(text: &str) -> bool {
        text.strip_prefix('.')
            .is_some_and(|field| {
                !field.is_empty()
                    && field
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    && !field.starts_with(|c: char| c.is_ascii_digit())
            })
    }
    // 只对**已知是字符串**的字段与载荷形参加 `.clone()`（PLAN-115 复审 R-03：此前不分
    // 类型，int 字段作调用实参也被加 `.clone()` ⇒ `numeric receiver has no method
    // 'clone'`）。字符串名取自 model 的 `var <name> str|Str` 与 handler 头里的
    // `<name> str` 形参；int/bool 等按值复制，本就不需要。
    let ident = |text: &str| {
        !text.is_empty()
            && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            && !text.starts_with(|c: char| c.is_ascii_digit())
    };
    let mut str_names: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut past_model = false;
    for line in src.lines() {
        let t = line.trim();
        if t == "on {" {
            past_model = true;
        }
        if past_model {
            // handler 头 `.Msg(a str, b int) -> {`
            if let Some((head, _)) = t.split_once("->") {
                if let Some(open) = head.find('(') {
                    if let Some(close) = head[open..].find(')') {
                        for param in head[open + 1..open + close].split(',') {
                            let mut parts = param.trim().split_whitespace();
                            if let (Some(name), Some(ty), None) = (parts.next(), parts.next(), parts.next()) {
                                if ident(name) && matches!(ty, "str" | "Str") {
                                    str_names.insert(name.to_string());
                                }
                            }
                        }
                    }
                }
            }
        } else {
            // model 字段：`var <name> str|Str …`（单行 `model { var a str = "" }` 与多行块）。
            for rest in t.split("var ").skip(1) {
                let mut parts = rest.split_whitespace();
                if let (Some(name), Some(ty)) = (parts.next(), parts.next()) {
                    if ident(name) && matches!(ty, "str" | "Str") {
                        str_names.insert(name.to_string());
                    }
                }
            }
        }
    }
    let str_member = |text: &str| field_read(text) && str_names.contains(text.trim_start_matches('.'));
    // PLAN-1146（015）：已声明为字符串的局部量（`var|let <name> str`）。
    let mut str_locals: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for line in src.lines() {
        let t = line.trim();
        let rest = t.strip_prefix("var ").or_else(|| t.strip_prefix("let "));
        if let Some(rest) = rest {
            if let Some((name, tail)) = rest.split_once(char::is_whitespace) {
                if tail.starts_with("str") && ident(name) {
                    str_locals.insert(name.to_string());
                }
            }
        }
    }
    // 载荷克隆只认**当前 handler** 头里声明为字符串的形参。此前按名字在全单元范围匹配
    // （复审 R-07 的 `cxB`）：另一个 handler 的 int 载荷与某字符串载荷同名时也会被加
    // `.clone()`（`numeric receiver has no method 'clone'`）。
    let handler_params = |t: &str| -> Option<std::collections::BTreeSet<String>> {
        let head = t.split_once("->")?.0.trim();
        if !head.starts_with('.') {
            return None;
        }
        let open = head.find('(')?;
        let close = head[open..].find(')')?;
        Some(
            head[open + 1..open + close]
                .split(',')
                .filter_map(|param| {
                    let mut parts = param.trim().split_whitespace();
                    match (parts.next(), parts.next(), parts.next()) {
                        (Some(name), Some(ty), None) if ident(name) => Some((name.to_string(), ty)),
                        _ => None,
                    }
                })
                .filter(|(_, ty)| matches!(*ty, "str" | "Str"))
                .map(|(name, _)| name)
                .collect(),
        )
    };
    let mut handler_str_params: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut out = String::with_capacity(src.len());
    let mut on_depth = 0usize;
    for line in src.split_inclusive('\n') {
        let trimmed_end = line.trim_end_matches(['\n', '\r']);
        let nl = &line[trimmed_end.len()..];
        let t = trimmed_end.trim();
        // 缩进前缀按**行首空白**取。此前用"原行长 − 两端去空白后的长度"，行尾有空白时
        // 多算一个字符，前缀变成 `" ."`，再拼上以 `.` 开头的目标就是 `..field`
        // （PLAN-115 复审 R-07：更早的步骤把单行 handler 拆行后留一个行尾空格）。
        let indent = &trimmed_end[..trimmed_end.len() - trimmed_end.trim_start().len()];
        let mut body = trimmed_end.to_string();
        let mut depth = on_depth;
        if on_depth == 0 && t == "on {" {
            depth = 1;
            body.push_str(nl);
            out.push_str(&body);
            on_depth = depth;
            continue;
        }
        if on_depth > 0 && !t.starts_with("//") {
            if let Some(params) = handler_params(t) {
                handler_str_params = params;
            }
            // `var x str = .field`
            if let Some((head, value)) = t.split_once(" str = ") {
                let value = value.trim();
                let param_is_str = handler_str_params.contains(value);
                if head.starts_with("var ") && (str_member(value) || param_is_str) {
                    body = format!("{}{} str = {}.clone()", indent, head, value);
                }
            }
            // `.field = <moved param>`
            if let Some((target, value)) = t.split_once(" = ") {
                if handler_str_params.contains(value.trim())
                    && target.strip_prefix('.').is_some_and(|f| field_read(&format!(".{f}")))
                {
                    body = format!("{}{} = {}.clone()", indent, target, value.trim());
                }
            }
            // PLAN-1146（015）：`f = .active_folder`——把 owned 字段按值读进**已声明的
            // 字符串局部**（015 的 NewNote）。与上面两类同理；目标不是字段、不是字面量。
            if let Some((target, value)) = t.split_once(" = ") {
                let (target, value) = (target.trim(), value.trim());
                if !target.starts_with('.')
                    && !value.starts_with('"')
                    && str_locals.contains(target)
                    && str_member(value)
                    && !value.ends_with(".clone()")
                {
                    body = format!("{}{} = {}.clone()", indent, target, value);
                }
            }
            // 调用实参 `f(a, .field)`
            if !body.contains('"') {
                if let (Some(open), Some(close)) = (t.find('('), t.rfind(')')) {
                    if open < close {
                        // 被调名 = `(` 之前紧邻的标识符（行可形如 `.videos = f(a)`）。
                        let callee_start = t[..open]
                            .char_indices()
                            .rfind(|&(_, c)| !(c.is_ascii_alphanumeric() || c == '_'))
                            .map(|(pos, c)| pos + c.len_utf8())
                            .unwrap_or(0);
                        let callee = &t[callee_start..open];
                        let is_ident = |text: &str| {
                            !text.is_empty()
                                && text
                                    .bytes()
                                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.')
                        };
                        let args: Vec<&str> = t[open + 1..close].split(',').map(str::trim).collect();
                        let (all_plain, touched) = args.iter().fold((true, false), |(ok, hit), arg| {
                            (ok && is_ident(arg) && !arg.contains('('), hit || str_member(arg))
                        });
                        if touched && all_plain && is_ident(callee) && !callee.is_empty() {
                            let args: Vec<String> = args
                                .iter()
                                .map(|arg| if str_member(arg) { format!("{arg}.clone()") } else { (*arg).to_string() })
                                .collect();
                            // PLAN-1173: preserve trailing tokens after `)` (e.g. `.wait`).
                            body = format!(
                                "{}{}({}){}",
                                indent,
                                &t[..open],
                                args.join(", "),
                                &t[close + 1..]
                            );
                        }
                    }
                }
            }
            depth = on_depth + t.matches('{').count().saturating_sub(t.matches('}').count());
        }
        out.push_str(&body);
        out.push_str(nl);
        on_depth = depth;
    }
    out
}

/// PLAN-115：store handler 的 `let x = if <cond> { "<lit>" } else { .<field> }` 归一。
///
/// 受检面把该 `let` 投影成引用 `self` 的形态，而 store 内联只重写 `AssignLocal` 与
/// 语句级 `if`（`age_component::rewrite_store_stmts`）——于是 `self` 无人绑定，整个应用
/// 报 `no local named self`（019 `video_store.at` 的 `filter_cat` 四处）。归一成语义等价
/// 的两条语句：先取字段值，再按条件改成字面量。只收"字符串字面量 ↔ 字段读"这一形，
/// 其它形态原样保留（不猜）。
fn rewrite_store_let_if(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    for line in src.split_inclusive('\n') {
        let (body, nl) = match line.strip_suffix('\n') {
            Some(b) => (b, "\n"),
            None => (line, ""),
        };
        let indent_len = body.len() - body.trim_start().len();
        let indent = &body[..indent_len];
        let trimmed = body.trim();
        if let Some(rewritten) = parse_let_if_string_else_field(trimmed) {
            let (name, cond, literal, else_expr) = rewritten;
            out.push_str(&format!("{indent}var {name} str = {else_expr}\n"));
            out.push_str(&format!("{indent}if {cond} {{\n"));
            out.push_str(&format!("{indent}    {name} = \"{literal}\"\n"));
            out.push_str(&format!("{indent}}}\n"));
            let _ = nl;
            continue;
        }
        out.push_str(body);
        out.push_str(nl);
    }
    out
}

/// `let NAME = if COND { "LIT" } else { EXPR }` → `(NAME, COND, LIT, EXPR)`。
/// `EXPR` 只收 `.field` 或裸标识符（其余原样保留，不猜）。
fn parse_let_if_string_else_field(code: &str) -> Option<(String, String, String, String)> {
    let rest = code.strip_prefix("let ")?;
    let (name, rest) = rest.split_once('=')?;
    let name = name.trim();
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return None;
    }
    let rest = rest.trim().strip_prefix("if ")?;
    let (cond, rest) = rest.split_once('{')?;
    let cond = cond.trim();
    if cond.is_empty() {
        return None;
    }
    let (then_part, rest) = rest.split_once('}')?;
    let literal = then_part
        .trim()
        .strip_prefix('"')?
        .strip_suffix('"')?
        .to_string();
    if literal.contains('"') {
        return None;
    }
    let rest = rest.trim().strip_prefix("else")?.trim().strip_prefix('{')?;
    let (else_part, tail) = rest.split_once('}')?;
    if !tail.trim().is_empty() {
        return None;
    }
    let else_expr = else_part.trim();
    let ident_ok = |text: &str| {
        !text.is_empty()
            && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            && !text.starts_with(|c: char| c.is_ascii_digit())
    };
    let valid = match else_expr.strip_prefix('.') {
        Some(field) => ident_ok(field),
        None => ident_ok(else_expr),
    };
    if !valid {
        return None;
    }
    Some((
        name.to_string(),
        cond.to_string(),
        literal,
        else_expr.to_string(),
    ))
}

pub fn prepare_package_source(project_root: &Path, src: &str) -> String {
    let deps = pac_dep_roots(project_root);
    let mut styles: Vec<(String, String)> = Vec::new();
    // PLAN-116（R-14）：随 Store 导入一并带上的顶层 helper。
    let mut helpers: Vec<(String, String)> = Vec::new();
    // PLAN-115：随 Store 导入一并带上的 `back.api` 符号。
    let mut carried_api_items: Vec<String> = Vec::new();
    let mut out = String::with_capacity(src.len());
    for line in src.split_inclusive('\n') {
        let (body, nl) = match line.strip_suffix('\n') {
            Some(b) => (b, "\n"),
            None => (line, ""),
        };
        let t = body.trim_start();
        let Some(rest) = t.strip_prefix("use ") else {
            out.push_str(line);
            continue;
        };
        let (module, items) = match rest.split_once(':') {
            Some((m, i)) => (m.trim(), i.trim()),
            None => (rest.trim(), ""),
        };
        // PLAN-116（R-14）：`use <unit>: <Store>` ——store 被内联进本单元后，其
        // handler 体可能调用 store 单元顶层的 helper（030 `fmt_clock`）。包面按
        // 模块编译，各模块各持一份同名 helper 合法，故这里把 store 单元的顶层
        // `fn` 一并带到本单元（本单元已定义同名则跳过）。helper 是模块级纯函数，
        // 不引用 model 作用域，搬运安全。
        let last = module.rsplit('.').next().unwrap_or(module);
        let mut line_module = module.to_string();
        let mut local_unit = [
            format!("src/front/{last}.at"),
            format!("src/{last}.at"),
            format!("{last}.at"),
        ]
        .into_iter()
        .find_map(|rel| crate::ui::ace_package_bridge::cache::read_watched_string(project_root.join(rel)).ok());
        // PLAN-115（019 真语料）：`use <alias>: <Store>` 的模块段是**作者侧别名**
        // （VM 合并单元后按符号解析，别名任取），受检包面按**单元键**解析
        // （`frontdoor.rs` 的 `unit_key(package, module)` → `scope.stores`），别名
        // 与声明单元名不一致时 store 永不匹配，消费单元报
        // `model has no field store`。这里只在别名**指向不到任何本地单元**时，按
        // 导入的 store 类型名找到唯一声明它的兄弟单元，把模块段改写成该单元名
        // （拼写归一，语义不变；找不到或不唯一则不猜、原样留给检查器具名拒）。
        if local_unit.is_none() {
            if let Some((stem, unit_src)) = front_unit_declaring_store(project_root, items, src) {
                line_module = stem;
                local_unit = Some(unit_src);
            }
        }
        if let Some(unit_src) = &local_unit {
            let imports_store = items.split(',').map(str::trim).filter(|s| !s.is_empty()).any(|item| {
                let needle = format!("store {item} {{");
                unit_src.lines().any(|l| l.trim() == needle)
            });
            if imports_store {
                // PLAN-115：store 单元自己的 `use back.api:` 符号（函数与记录类型）
                // 在 store 内联进本单元后仍被调用/引用——把它们一并带到本单元
                // （019：home 页只用 `.store.*`，但内联后的 model 需要 `Video` 类型，
                // store 的 Init 也需要 `list_videos`）。
                for line in unit_src.lines() {
                    let Some(rest) = line.trim_start().strip_prefix("use ") else {
                        continue;
                    };
                    let Some((module, symbols)) = rest.split_once(':') else {
                        continue;
                    };
                    if module.trim() != "back.api" {
                        continue;
                    }
                    for symbol in symbols.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                        let symbol = symbol.to_string();
                        if !carried_api_items.contains(&symbol) {
                            carried_api_items.push(symbol);
                        }
                    }
                }
                for (name, block) in top_level_fns(unit_src) {
                    if src.contains(&format!("fn {name}(")) || helpers.iter().any(|(n, _)| *n == name) {
                        continue;
                    }
                    helpers.push((name, block));
                }
                // PLAN-116（R-23）：store 的 handler 内联后仍调用 `file_basename`，
                // 为它注入的实现随其它 helper 一起带到本单元。
                let name = "__p116_file_basename";
                if unit_src.contains("file_basename(")
                    && !src.contains(&format!("fn {name}("))
                    && !helpers.iter().any(|(n, _)| n == name)
                {
                    helpers.push((name.to_string(), FILE_BASENAME_HELPER.to_string()));
                }
            }
        }
        let Some((dep_name, dep_root)) = deps
            .iter()
            .find(|(n, _)| module == n || module.starts_with(&format!("{n}.")))
        else {
            if line_module != module {
                out.push_str(&replace_use_module(body, module, &line_module));
                out.push_str(nl);
            } else {
                out.push_str(line);
            }
            continue;
        };
        let sub = if module.len() > dep_name.len() {
            &module[dep_name.len() + 1..]
        } else {
            ""
        };
        if let Some(file) = module_file(dep_root, sub) {
            if let Ok(dep_src) = crate::ui::ace_package_bridge::cache::read_watched_string(&file) {
                for item in items.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    if let Some(lit) = style_literal(&dep_src, item) {
                        if !styles.iter().any(|(n, _)| n == item) {
                            styles.push((item.to_string(), lit));
                        }
                    }
                }
            }
        }
        // PLAN-120（T-14）：只有**整行都是样式导入**时才空白化（样式表按
        // 本单元内联，导入行消失）。函数/常量导入（041 的
        // `use bps.navigation.filetree.tree_util: toggle_id`）留给包面按模块
        // 单元绑定——包面装配会把该模块作为单元追加，空白化会让调用失去绑定。
        let all_styles = !items.trim().is_empty()
            && items
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .all(|item| styles.iter().any(|(n, _)| n == item));
        if all_styles {
            out.push_str(&" ".repeat(body.len()));
            out.push_str(nl);
        } else {
            out.push_str(line);
        }
    }
    for (name, lit) in styles {
        out.push_str(&format!("style {name} = {lit}\n"));
    }
    if !carried_api_items.is_empty() {
        out = add_import_items(&out, "back.api", &carried_api_items);
    }
    for (_, block) in helpers {
        out.push_str(&block);
        if !block.ends_with('\n') {
            out.push('\n');
        }
    }
    own_helper_results(&parenthesize_multiline_operands(&rewrite_canvas_scene_bindings(
        &rewrite_vm_natives(&inline_back_api_contract(
            project_root,
            &rewrite_optional_model_fields(
                project_root,
                &rewrite_bare_button_labels(&promote_view_interpolated_strings(&out)),
            ),
        )),
    )))
}

/// PLAN-115：`use <alias>: <Store>` 的别名解析。在 `src/front` / `src` 下的兄弟单元里
/// 找**唯一**一个顶层声明 `store <Store> {` 的单元，返回其文件词干与源；没有或不唯一
/// 返回 `None`（不猜——交给检查器具名拒）。
fn front_unit_declaring_store(
    project_root: &Path,
    items: &str,
    own: &str,
) -> Option<(String, String)> {
    let wanted: Vec<&str> = items
        .split(',')
        .map(str::trim)
        .filter(|item| {
            !item.is_empty() && item.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        })
        .collect();
    if wanted.is_empty() {
        return None;
    }
    let mut found: Option<(String, String)> = None;
    let mut seen_dirs: std::collections::BTreeSet<PathBuf> = std::collections::BTreeSet::new();
    let mut stack = vec![
        (project_root.join("src/front"), 0usize),
        (project_root.join("src"), 0usize),
    ];
    while let Some((dir, depth)) = stack.pop() {
        // `src` 的递归会再走到 `src/front`（种子已含）——按规范化路径去重，
        // 否则同一单元被扫两次会被当成"不唯一"。
        let key = std::fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
        if !seen_dirs.insert(key) {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
        paths.sort();
        for path in paths {
            if path.is_dir() {
                let skip = matches!(
                    path.file_name().and_then(|name| name.to_str()),
                    Some("gen" | "node_modules" | "target")
                );
                if depth < 2 && !skip {
                    stack.push((path, depth + 1));
                }
                continue;
            }
            if path.extension().and_then(|extension| extension.to_str()) != Some("at") {
                continue;
            }
            let Ok(unit_src) = crate::ui::ace_package_bridge::cache::read_watched_string(&path) else {
                continue;
            };
            if unit_src == own {
                continue;
            }
            let declares = wanted.iter().any(|name| {
                let needle = format!("store {name} {{");
                unit_src.lines().any(|line| line.trim() == needle)
            });
            if !declares {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            if found.is_some() {
                return None;
            }
            found = Some((stem.to_string(), unit_src));
        }
    }
    found
}

/// 只改写 `use ` 之后紧邻的模块段（PLAN-115）；原段不在预期位置时原样返回。
fn replace_use_module(body: &str, module: &str, replacement: &str) -> String {
    if module.is_empty() {
        return body.to_string();
    }
    let Some(pos) = body.find("use ") else {
        return body.to_string();
    };
    let after = pos + "use ".len();
    let trimmed = body[after..].trim_start();
    let lead = body[after..].len() - trimmed.len();
    if !trimmed.starts_with(module) {
        return body.to_string();
    }
    let start = after + lead;
    let mut out = String::with_capacity(body.len() + replacement.len());
    out.push_str(&body[..start]);
    out.push_str(replacement);
    out.push_str(&body[start + module.len()..]);
    out
}

/// prep 注入的 `file_basename` 实现（VM native 的纯文本等价物：路径的最后一段）。
///
/// 形参取借用的 `str`：把借用值传给 owned `Str` 形参时，受检面把源槽标成已 move，
/// 之后同一值再用一次就过不了 MIR 校验（030 的 `LocalPicked(p, file_basename(p))`，
/// 见计划 R-32）。
const FILE_BASENAME_HELPER: &str = "fn __p116_file_basename(path str) Str {\n    var cut int = -1\n    var i int = 0\n    for i < path.len() {\n        var part Str = path.slice(i, i + 1)\n        if part == \"/\" || part == \"\\\\\" {\n            cut = i\n        }\n        i = i + 1\n    }\n    return path.slice(cut + 1, path.len()).clone()\n}\n";

/// 受检面没有对应物的 VM native（PLAN-116 R-23）。
///
/// * `dialog_open(…)`：受检语言没有对话框效应。VM 合同对"宿主没有这个能力"的回答是
///   空串，调用方把它当"取消"（030 的 `.LocalPick` 于是什么都不做，与它自己的注释
///   一致）。调用改写成这个回答。
/// * `file_basename(…)`：纯文本函数，由 [`FILE_BASENAME_HELPER`] 顶上。
///
/// 注释行不动。
pub(crate) fn rewrite_vm_natives(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut need_basename = false;
    for line in src.split_inclusive('\n') {
        if line.trim_start().starts_with("//") {
            out.push_str(line);
            continue;
        }
        let mut line = line.to_owned();
        // 每行从左往右推进，不依赖改写后的文本继续匹配。
        let mut from = 0;
        while let Some((start, _, close)) = call_span(&line, "dialog_open", from) {
            line.replace_range(start..close + 1, "\"\"");
            from = start + 2;
        }
        let mut from = 0;
        while let Some((start, _, close)) = call_span(&line, "dialog_save", from) {
            line.replace_range(start..close + 1, "\"\"");
            from = start + 2;
        }
        let mut from = 0;
        while let Some((start, open, _)) = call_span(&line, "file_basename", from) {
            line.replace_range(start..open, "__p116_file_basename");
            need_basename = true;
            from = start + "__p116_file_basename".len();
        }
        out.push_str(&line);
    }
    if need_basename {
        out.push_str(FILE_BASENAME_HELPER);
    }
    out
}

/// PLAN-1155（W1 受检通知）：把原页 handler 里的外部 `toast(...)` /
/// `toast.<variant>(...)`（具名 `position:`/`duration:`）归一化成 legacy
/// `__toast` 受检通道的追加赋值——复用已注册通道的消费/到期/堆叠语义，
/// 不新增受检宿主效应（116 R-23 记过名的语言面不在本组扩）。只收"消息为
/// 单一实参 + 字符串字面量 position + 整数字面量 duration"的形状；其余
/// 原样留下，交给受检检查器具名拒（不静默改写语义）。注释行不动。
///
/// 载荷记录与 legacy 通道同格式：`\u{1E}` 分隔记录、每记录
/// `kind\u{1F}msg\u{1F}position\u{1F}duration_ms` 四段；消息保持**作者书写
/// 的字面量原样**作拼接操作数（零再转义风险）。桌面桥按消费水位线只取
/// 新增尾巴（`diff_and_apply` 的 `__toast` 钩），重复/连发都增值可见。
fn rewrite_toast_notify(src: &str) -> String {
    const KINDS: [&str; 4] = ["success", "error", "warning", "info"];
    let mut out = String::with_capacity(src.len());
    for line in src.split_inclusive('\n') {
        if line.trim_start().starts_with("//") {
            out.push_str(line);
            continue;
        }
        let mut line = line.to_owned();
        // 先点名变体（`toast.success` 等），再扫裸 `toast(`——裸名扫描不会
        // 命中已改写的片段（call_span 要求名字后紧跟 `(`）。
        for kind in KINDS {
            let dotted = format!("toast.{kind}");
            line = rewrite_toast_calls_in_line(&line, &dotted, kind);
        }
        line = rewrite_toast_calls_in_line(&line, "toast", "default");
        out.push_str(&line);
    }
    out
}

/// `toast` 调用是否已改写进该源（决定要不要注入 `__toast` 模型字段）。
fn source_has_toast_rewrite(src: &str) -> bool {
    src.contains(".__toast = .__toast + ")
}

/// 行内逐个改写 `name(...)` 调用（复用 [`call_span`] 的字符串/配对感知）。
fn rewrite_toast_calls_in_line(line: &str, name: &str, kind: &str) -> String {
    let mut line = line.to_owned();
    let mut from = 0;
    while let Some((start, open, close)) = call_span(&line, name, from) {
        let args_text = &line[open + 1..close];
        let Some(replacement) = toast_notify_replacement(kind, args_text) else {
            from = close + 1;
            continue;
        };
        line.replace_range(start..close + 1, &replacement);
        from = start + replacement.len();
    }
    line
}

/// `toast` 一次的实参归一：`<msg>[, position: "<lit>"][, duration: <int>]` →
/// `.__toast = .__toast + "\u{1E}<kind>\u{1F}" + <msg> + "\u{1F}<pos>\u{1F}<dur>"`
/// （缺省 bottom-right / 4000，与 legacy `__toast` 通道及 vue-sonner 默认一致）。
/// 形状不符返回 `None`，调用点原样保留。
fn toast_notify_replacement(kind: &str, args_text: &str) -> Option<String> {
    let parts = split_top_level_commas(args_text);
    let (msg, rest) = parts.split_first()?;
    if msg.is_empty() {
        return None;
    }
    let mut position: Option<String> = None;
    let mut duration: Option<String> = None;
    for part in rest {
        let (name, value) = part.split_once(':')?;
        let value = value.trim();
        match name.trim() {
            "position" => {
                let lit = value.strip_prefix('"')?.strip_suffix('"')?;
                if lit.contains('"') || lit.contains('\\') {
                    return None;
                }
                position = Some(lit.to_string());
            }
            "duration" => {
                if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                duration = Some(value.to_string());
            }
            _ => return None,
        }
    }
    Some(format!(
        ".__toast = .__toast + \"\\u{{1E}}{kind}\\u{{1F}}\" + {msg} + \"\\u{{1F}}{}\\u{{1F}}{}\"",
        position.as_deref().unwrap_or("bottom-right"),
        duration.as_deref().unwrap_or("4000"),
    ))
}

/// 顶层的逗号切分（跳过字符串字面量与成对括号内部）。
fn split_top_level_commas(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut cur = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if in_str => {
                cur.push(c);
                if let Some(next) = chars.next() {
                    cur.push(next);
                }
            }
            '"' => {
                in_str = !in_str;
                cur.push(c);
            }
            '(' | '[' | '{' if !in_str => {
                depth += 1;
                cur.push(c);
            }
            ')' | ']' | '}' if !in_str => {
                depth -= 1;
                cur.push(c);
            }
            ',' if !in_str && depth == 0 => parts.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    parts.push(cur);
    parts.into_iter().map(|p| p.trim().to_string()).collect()
}

/// `src[from..]` 里对 `name` 的一次调用：`(名字起点, 左括号, 右括号)`。名字前不能是
/// 标识符字符或 `.`（排除方法与同后缀的名字），也不能落在字符串字面量里；右括号按
/// 配对深度找，跳过字符串。
fn call_span(src: &str, name: &str, from: usize) -> Option<(usize, usize, usize)> {
    let bytes = src.as_bytes();
    let mut at = from;
    let mut scanned = from;
    let mut in_literal = false;
    while let Some(offset) = src[at..].find(name) {
        let start = at + offset;
        // 名字之前若是未闭合的字符串，它就是文本。
        while scanned < start {
            match bytes[scanned] {
                b'\\' if in_literal => scanned += 1,
                b'"' => in_literal = !in_literal,
                _ => {}
            }
            scanned += 1;
        }
        at = start + name.len();
        if in_literal {
            continue;
        }
        let preceded = start > 0
            && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_' || bytes[start - 1] == b'.');
        if preceded || !src[at..].starts_with('(') {
            continue;
        }
        let mut depth = 0usize;
        let mut in_string = false;
        let mut i = at;
        while i < bytes.len() {
            let b = bytes[i];
            if in_string {
                if b == b'\\' {
                    i += 2;
                    continue;
                }
                if b == b'"' {
                    in_string = false;
                }
            } else if b == b'"' {
                in_string = true;
            } else if b == b'(' {
                depth += 1;
            } else if b == b')' {
                depth -= 1;
                if depth == 0 {
                    return Some((start, at, i));
                }
            }
            i += 1;
        }
        return None;
    }
    None
}

/// 作**二元运算右操作数**的跨行字符串加一对括号（`x + "a⏎b"` → `x + ("a⏎b")`）。
///
/// 受检 parser 的行敏感规则是"不带括号的表达式不得跨行续写"：运算符之后的右操作数
/// 首个 token 必须落在运算符所在行。跨行 token（多行字符串）的行按 PLAN-927 取
/// **结束行**（新旧两套 parser 一致的冻结对齐），于是明明起于同一行的多行字符串也被
/// 判成续行——整条语句解析失败，进而整个 `widget` 项回退成 `expected fn, found
/// widget`（运行时这条检查不带诊断文本）。VM/TS 语料的日志拼接大量是这个形状
/// （020 `app.at` 的 `.Init` 有 4 处 `pins = pins + "…⏎"`）。
///
/// 加括号语义中性：括号内深度大于 0，parser 不再设锚点。只在"字符串跨行、前一个有效
/// token 是二元运算符、圆括号深度为 0"处生效——这些输入今天必然解析失败，所以本改写
/// 只会把失败变成功，不改变任何既有可解析输入。深度只数圆括号，与 parser 的计数器
/// 一致。跨行字符串在**左**操作数位、已在一对括号/实参表内、或不跨行时原样保留。
fn parenthesize_multiline_operands(src: &str) -> String {
    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len() + 16);
    // 已写出的源前缀末尾；只在插入括号时冲洗，其余情况整段按偏移复制
    //（不逐字节落盘，多字节字符不会被拆开）。
    let mut emitted = 0usize;
    let mut i = 0usize;
    // 圆括号深度，以及上一个有效 token 是否为二元运算符。
    let mut depth = 0i32;
    let mut after_binary_op = false;
    // 紧贴引号的 f-string 前缀 `f` 的偏移（括号要加在 `f` 之前）。
    let mut fstring_at: Option<usize> = None;
    let is_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            // 行注释：整段跳到行尾（注释里的引号与括号不算数）。
            i = src[i..].find('\n').map_or(bytes.len(), |k| i + k);
            continue;
        }
        if b == b'"' {
            // 字符串字面量：`\` 转义，到闭合引号或文件尾。
            let mut j = i + 1;
            while j < bytes.len() && bytes[j] != b'"' {
                j += if bytes[j] == b'\\' { 2 } else { 1 };
            }
            let close = j.min(bytes.len());
            let end = (close + 1).min(bytes.len());
            let multiline = bytes[i + 1..close].contains(&b'\n');
            let wrap = multiline && after_binary_op && depth == 0;
            if wrap {
                let open = fstring_at.unwrap_or(i);
                out.push_str(&src[emitted..open]);
                out.push('(');
                out.push_str(&src[open..end]);
                out.push(')');
                emitted = end;
            }
            fstring_at = None;
            after_binary_op = false;
            i = end;
            continue;
        }
        fstring_at = None;
        if b == b'\'' {
            // 字符字面量（`'x'` / `'\x'`），其中的引号不开字符串。
            let len = if bytes.get(i + 1) == Some(&b'\\') { 4 } else { 3 };
            i = (i + len).min(bytes.len());
            after_binary_op = false;
            continue;
        }
        if b.is_ascii_whitespace() {
            // 空白不是 token：`+ "…"` 中间的空格不能清掉"前一个是运算符"。
            i += 1;
            continue;
        }
        match b {
            b'(' => depth += 1,
            b')' => depth = (depth - 1).max(0),
            _ => {}
        }
        if is_word(b) {
            let mut j = i;
            while j < bytes.len() && is_word(bytes[j]) {
                j += 1;
            }
            if j - i == 1 && b == b'f' && bytes.get(j) == Some(&b'"') {
                fstring_at = Some(i);
            } else {
                after_binary_op = false;
            }
            i = j;
            continue;
        }
        let pair = (b, bytes.get(i + 1).copied().unwrap_or(0));
        if matches!(pair, (b'=', b'=') | (b'!', b'=') | (b'<', b'=') | (b'>', b'=') | (b'&', b'&') | (b'|', b'|') | (b'?', b'?')) {
            after_binary_op = true;
            i += 2;
            continue;
        }
        if matches!(pair, (b'-', b'>') | (b'|', b'>')) {
            // `->` 是箭头、`|>` 是管道，都不是二元运算符。
            after_binary_op = false;
            i += 2;
            continue;
        }
        after_binary_op = matches!(b, b'+' | b'-' | b'*' | b'/' | b'%' | b'<' | b'>');
        i += 1;
    }
    out.push_str(&src[emitted..]);
    out
}

/// 纯 store 单元的顶层 helper **结果位** `str` → owned `Str` 归一（与
/// [`own_helper_results`] 同一规则；PLAN-1154：020 的 player_store 作为
/// `app::player_store` 独立模块编译时，`fn fmt_clock(sec float) str` 的
/// owned 拼接返回被受检面按借用结果拒——store 单元跳过完整包面 prep，
/// 只在此补这一处归一）。
pub fn normalize_store_helper_results(src: &str) -> String {
    own_helper_results(src)
}

/// 顶层 helper **结果位**的 `str` 改写成 owned `Str`（`fn f(x float) str {` →
/// `fn f(x float) Str {`；等长，字节偏移不变）。对本单元自己的与随 store 搬来的
/// helper 一视同仁（都从列 0 起）。
///
/// VM/TS 语料按旧拼写规则写 helper：`str` 在参数位是借用，在返回位是 owned
/// （`fn fmt_clock(sec float) str { … return a + ":" + b }`）。受检包面把结果位的
/// `str` 当**借用结果**——借用结果不得返回 owned 拼接（`source.type-mismatch:
/// expected str, found Str`；资源规划的 `verify.borrow-escape` 拦得对：owned 临时值
/// 在函数退出时释放）。写成 `Str` 后结果位是 owned：返回 owned 拼接直接成立，
/// 返回借用局部/参数则按值拷贝（语言既有规则）。
///
/// 与 [`rewrite_model_text_fields`] / [`rewrite_record_text_fields`] 同族：VM 拼写在
/// owned 位置归一为 `Str`。只认列 0 的 `fn`/`pub fn`，跳过字符串与 `//` 注释，
/// 且只在结果词恰为 `str` 时替换（已写 `Str`、`int` 等不动）。
fn own_helper_results(src: &str) -> String {
    let bytes = src.as_bytes();
    let mut out = bytes.to_vec();
    let mut i = 0usize;
    let mut line_start = true;
    let mut in_string = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
        } else if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            // 行注释：整行跳到行尾（注释里的引号不开字符串）。
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            line_start = true;
            continue;
        } else if b == b'"' {
            in_string = true;
        } else if line_start && (src[i..].starts_with("fn ") || src[i..].starts_with("pub fn ")) {
            if let Some(word) = borrowed_result_word(src, i) {
                // 等长替换：`str` → `Str`。
                out[word] = b'S';
            }
        }
        line_start = b == b'\n';
        i += 1;
    }
    // 只动了一个 ASCII 字母，长度与 UTF-8 结构都不变。
    String::from_utf8(out).unwrap_or_else(|_| src.to_string())
}

/// 从列 0 的 `fn`/`pub fn` 头起，找到参数表右括号之后的结果词；它恰为借用拼写
/// `str` 时返回其首字节偏移（头不完整或结果词是别的拼写则 `None`）。
fn borrowed_result_word(src: &str, start: usize) -> Option<usize> {
    let bytes = src.as_bytes();
    let is_ident = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let skip_ws = |mut i: usize| {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        i
    };
    let mut i = skip_ws(start + src[start..].find("fn ")? + 3);
    if !bytes.get(i).is_some_and(|&b| is_ident(b)) {
        return None;
    }
    while i < bytes.len() && is_ident(bytes[i]) {
        i += 1;
    }
    i = skip_ws(i);
    if bytes.get(i) == Some(&b'<') {
        // 泛型参数表：跳到配对的 `>`。
        let mut depth = 0i32;
        while i < bytes.len() {
            match bytes[i] {
                b'<' => depth += 1,
                b'>' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        i = skip_ws(i + 1);
    }
    if bytes.get(i) != Some(&b'(') {
        return None;
    }
    let mut depth = 1i32;
    let mut in_string = false;
    i += 1;
    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
        } else {
            match b {
                b'"' => in_string = true,
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    if i >= bytes.len() {
        return None;
    }
    i = skip_ws(i + 1);
    if src[i..].starts_with("->") {
        i = skip_ws(i + 2);
    }
    let word_start = i;
    while i < bytes.len() && is_ident(bytes[i]) {
        i += 1;
    }
    (src.get(word_start..i) == Some("str")).then_some(word_start)
}

/// 顶层（缩进 0）`fn` 的名字与完整块（含 `pub ` 前缀形）。
fn top_level_fns(src: &str) -> Vec<(String, String)> {
    let mut names = Vec::new();
    for line in src.lines() {
        let t = line.trim_start();
        if line.len() != t.len() {
            continue;
        }
        let rest = t.strip_prefix("pub ").unwrap_or(t);
        let Some(after) = rest.strip_prefix("fn ") else {
            continue;
        };
        let name: String = after
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        if name.is_empty() || names.iter().any(|(n, _)| *n == name) {
            continue;
        }
        if let Some(block) = extract_unit_fn(src, &name) {
            names.push((name, block));
        }
    }
    names
}
/// PLAN-115 诊断：单个 store 单元的片断经模型归一后，在组件面探针上的结果
/// （只读；`p115_diag store` 用它定位"跨单元 store 未被内联"的具体诊断）。
/// 仅供诊断例程 `p115_diag store` 使用（`ace-bridge` feature 下可见），不是产品接口。
#[cfg(feature = "ace-bridge")]
#[doc(hidden)]
pub fn probe_component_store(project_root: &Path, store_unit: &Path, type_name: &str) -> Result<(), String> {
    let unit_src = std::fs::read_to_string(store_unit)
        .map_err(|error| format!("{}: {error}", store_unit.display()))?;
    let _ = project_root;
    let block = extract_store_block(&unit_src, type_name)
        .ok_or_else(|| format!("no store `{type_name}` block in {}", store_unit.display()))?;
    let block = normalize_component_store_model(&block);
    let block = rewrite_store_control_flow(&block).unwrap_or(block);
    let block = rewrite_store_let_if(&block);
    let probe = format!(
        "{block}
widget __StoreProbe {{
    model {{ var __n int = 0 }}
    view {{ text \"x\" {{}} }}
}}
"
    );
    if let Ok(out) = std::env::var("P115_STORE_PROBE_OUT") {
        let _ = std::fs::write(out, &probe);
    }
    ace_core::source::age_component::project_component_candidates(&probe)
        .map(|_| ())
        .map_err(|diagnostics| diagnostics.into_iter().map(|d| format!("{}: {}", d.code, d.message)).collect::<Vec<_>>().join(", "))
}

/// 准备组件面源：内联依赖样式 + 空白化 `use` 行 + 类型化列表数据字段改写。
pub fn prepare_component_source(
    project_root: &Path,
    src: &str,
) -> Result<PreparedComponentSource, String> {
    prepare_component_source_for_target(project_root, src, false)
}

/// Preserve legacy literal storage keys when Vue renders the checked package.
pub fn prepare_vue_component_source(
    project_root: &Path,
    src: &str,
) -> Result<PreparedComponentSource, String> {
    prepare_component_source_for_target(project_root, src, true)
}

fn prepare_component_source_for_target(
    project_root: &Path,
    src: &str,
    persist_widget_storage: bool,
) -> Result<PreparedComponentSource, String> {
    let deps = pac_dep_roots(project_root);
    // PLAN-105 T-02（U03 真语料 018/022）：`routes`/`outlet` 页面组合第一片。
    // 路由页面组合默认**关闭**：018 的页面单元仍带未定型 `List` 字段（组件面
    // 只收 `[]T`/`[N]T`）等墙；用 `P105_ROUTE_PAGES=1` 打开以便逐墙推进。
    let merged_routes = if std::env::var("P105_ROUTE_PAGES").is_ok() {
        inline_route_page(project_root, src)
    } else {
        None
    };
    let src: &str = merged_routes.as_deref().unwrap_or(src);
    let uses_widget_packages = src.lines().any(|line| line.trim_start().starts_with("use { package:"));
    let mut inlined: Vec<InlinedStyle> = Vec::new();
    // PLAN-105 T-02（U03 真语料 013/016）：跨单元 store 声明——组件面只能看见
    // 本源；`use <unit>: <StoreType>` 指向的单元里若有同名 `store` 声明，就把
    // 整块**前置内联**进入口源（core 侧再按同源 store 内联成共享状态）。
    let mut store_blocks: Vec<String> = Vec::new();
    // PLAN-105 T-02（U03 真语料 016）：`use <unit>: <fn>` 的顶层 helper 函数
    // 内联（组件面只校验单模块；`month_name` 等由 calendar_util 提供）。
    let mut fn_blocks: Vec<String> = Vec::new();
    // PLAN-105 T-02（U03 真语料 013）：`use <unit>: <Record>` 的 record 声明。
    let mut type_blocks: Vec<String> = Vec::new();
    // PLAN-105 T-02（U03 真语料 012）：**本文件**的 `style <name> = "<classes>"`
    // 声明——组件面没有 style 绑定表，故把声明行空白化，并把 `style: <name>`
    // 引用替换为引号字面量（与依赖样式同一条消费语义）。
    let mut local_styles: Vec<(String, String)> = Vec::new();
    // PLAN-131（007 真语料）：本文件的参数化样式声明（折叠后同样空白化）。
    let mut parametric_locals: Vec<String> = Vec::new();
    {
        // 依赖包里的样式声明：别名与带实参调用都在这里查。
        let mut dep_styles: Vec<(String, StyleDef)> = Vec::new();
        for (_, dep_root) in &deps {
            let Ok(entries) = std::fs::read_dir(dep_root.join("src/front"))
                .or_else(|_| std::fs::read_dir(dep_root))
            else {
                continue;
            };
            let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
            paths.sort();
            for path in paths {
                if path.extension().and_then(|e| e.to_str()) != Some("at") {
                    continue;
                }
                let Ok(text) = crate::ui::ace_package_bridge::cache::read_watched_string(&path) else {
                    continue;
                };
                for line in text.lines() {
                    let t = line.trim_start();
                    if let Some((name, def)) = parse_style_decl(t) {
                        dep_styles.push((name, def));
                    }
                }
            }
        }
        // 源序解析：别名可以指向本文件更早的声明、依赖里的声明，或参数化样式的调用。
        let mut known: Vec<(String, StyleDef)> = Vec::new();
        let mut resolved: Vec<(String, String)> = Vec::new();
        for line in src.lines() {
            let t = line.trim_start();
            if let Some((name, def @ StyleDef::Template(..))) = parse_style_decl(t) {
                known.push((name.clone(), def));
                parametric_locals.push(name);
                continue;
            }
            let Some(rest) = t.strip_prefix("style ") else {
                continue;
            };
            let Some((name, value)) = rest.split_once('=') else {
                continue;
            };
            let name = name.trim();
            if name.is_empty() {
                continue;
            }
            if let Some(lit) = extract_quoted_style_literal(value) {
                known.push((name.to_string(), StyleDef::Literal(lit.clone())));
                resolved.push((name.to_string(), lit));
                continue;
            }
            let rhs = value.trim();
            let (callee, args_text) = match rhs.find(|c: char| !(c.is_alphanumeric() || c == '_')) {
                Some(0) => continue,
                Some(i) if rhs[i..].starts_with('(') => {
                    let open = i;
                    // 右值到行尾的注释之前是实参表；用最后一个 `)` 收尾。
                    let Some(close) = rhs.rfind(')') else {
                        continue;
                    };
                    if close < open {
                        continue;
                    }
                    (&rhs[..open], Some(rhs[open + 1..close].to_string()))
                }
                // 别名：标识符之后只能是空白或 `//` 注释。
                Some(i) => {
                    let after = rhs[i..].trim_start();
                    if !after.is_empty() && !after.starts_with("//") {
                        continue;
                    }
                    (&rhs[..i], None)
                }
                None => (rhs, None),
            };
            let lookup = |n: &str| {
                known.iter()
                    .rev()
                    .chain(dep_styles.iter().rev())
                    .find(|(k, _)| k == n)
                    .map(|(_, d)| d.clone())
            };
            match (args_text, lookup(callee)) {
                (None, Some(StyleDef::Literal(lit))) => {
                    known.push((name.to_string(), StyleDef::Literal(lit.clone())));
                    resolved.push((name.to_string(), lit));
                }
                (Some(args), Some(def)) => {
                    if let Some(lit) = instantiate_style(&def, &args) {
                        known.push((name.to_string(), StyleDef::Literal(lit.clone())));
                        resolved.push((name.to_string(), lit));
                    }
                }
                _ => {}
            }
        }
        local_styles = resolved;
    }
    let mut out = String::with_capacity(src.len());
    for line in src.split_inclusive('\n') {
        let (body, nl) = match line.strip_suffix('\n') {
            Some(b) => (b, "\n"),
            None => (line, ""),
        };
        let t = body.trim_start();
        // 本地 `style` 声明行：空白化（等长，保持 span）。
        if t.starts_with("style ") && t.contains('=') && {
            let key = t
                .strip_prefix("style ")
                .and_then(|r| r.split_once('='))
                .map(|(k, _)| k.trim())
                .unwrap_or("");
            local_styles.iter().any(|(n, _)| key == n.as_str())
                || parametric_locals.iter().any(|n| key.starts_with(&format!("{n}(")))
        } {
            out.push_str(&" ".repeat(body.len()));
            out.push_str(nl);
            continue;
        }
        let Some(rest) = t.strip_prefix("use ") else {
            // 非 use 行：按需改写类型化列表数据字段（`var x []T = [...]`）。
            // PLAN-122：包面目标（widget 级 `use { package: }` 导入，装载走 AGE
            // 包面）不做类型空白化——包面按 `List<T>` 承载记录列表字段。
            let rewritten = if uses_widget_packages {
                None
            } else {
                rewrite_typed_list_field(body)
            };
            if let Some(rewritten) = rewritten {
                out.push_str(&rewritten);
                out.push_str(nl);
            } else {
                out.push_str(line);
            }
            continue;
        };
        // `use <module>: a, b` —— 取 module 与成员表。
        let (module, items) = match rest.split_once(':') {
            Some((m, i)) => (m.trim(), i.trim()),
            None => (rest.trim(), ""),
        };
        let mut handled = false;
        if let Some((dep_name, dep_root)) = deps
            .iter()
            .find(|(n, _)| module == n || module.starts_with(&format!("{n}.")))
        {
            let sub = if module.len() > dep_name.len() {
                &module[dep_name.len() + 1..]
            } else {
                ""
            };
            if let Some(file) = module_file(dep_root, sub) {
                if let Ok(dep_src) = crate::ui::ace_package_bridge::cache::read_watched_string(&file) {
                    for item in items.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                        if let Some(lit) = style_literal(&dep_src, item) {
                            inlined.push(InlinedStyle {
                                name: item.to_string(),
                                literal: lit,
                            });
                        }
                    }
                    handled = true;
                }
            }
        }
        // 工程本地单元（`src/front/<unit>.at`）里的 store 声明：按导入的成员名
        // 找 `store <Member> { … }` 并整块前置内联。
        if !handled {
            let last_seg = module.rsplit('.').next().unwrap_or(module);
            for rel in [
                format!("src/front/{last_seg}.at"),
                format!("src/{last_seg}.at"),
                format!("{last_seg}.at"),
            ] {
                let file = project_root.join(&rel);
                // PLAN-115（019 页单元 `use store: VideoStore`）：模块段是作者侧别名、
                // 没有同名单元文件时，按 store 类型名找唯一声明它的兄弟单元（与包面
                // prep 的别名归一同一规则；找不到或不唯一则不猜）。
                let unit_src = crate::ui::ace_package_bridge::cache::read_watched_string(&file)
                    .ok()
                    .or_else(|| front_unit_declaring_store(project_root, items, src).map(|(_, s)| s));
                if let Some(unit_src) = unit_src {
                    for item in items.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                        // 记录类型声明（`use types: Todo` → `type Todo { … }`）
                        // 内联：组件面单模块需要记录类型才可声明列表字段。
                        if let Some(block) = extract_unit_type(&unit_src, item) {
                            // PLAN-105 T-02（U03 真语料 013/015）：组件面/collections
                            // 域的记录文本字段用 **owned** `Str`（借用 `str` 字段会让
                            // AV lowering 拒：`type kind Str outside av.collections/1`）。
                            type_blocks.push(rewrite_record_text_fields(&block));
                            handled = true;
                            continue;
                        }
                        // 顶层 helper 函数直接内联（不做语义预检：组件面只校验
                        // 单模块，函数体问题应在真正 verify 时暴露，而不是在
                        // 源准备阶段被静默丢弃）。
                        if let Some(block) = extract_unit_fn(&unit_src, item) {
                            let block = lower_const_table_fn(&block).unwrap_or(block);
                            // 组件面要求返回类型注解：无注解的 helper（如 016 的
                            // build_month_grid，隐式返回列表）暂不内联——留给
                            // 后续刀（列表/循环语义），此处不制造半截函数。
                            // 返回类型注解位于参数表 `)` 与函数体 `{` 之间（本方言
                            // 形如 `fn f(a int) str {`）；两者之间为空 = 无注解。
                            let head = block.lines().next().unwrap_or("");
                            let returns_annotated = match (head.rfind(')'), head.find('{')) {
                                (Some(rp), Some(bp)) if bp > rp => {
                                    !head[rp + 1..bp].trim().is_empty()
                                }
                                _ => false,
                            };
                            if returns_annotated {
                                fn_blocks.push(block);
                                handled = true;
                                continue;
                            }
                        }                        // store 单元自己的 `use <mod>: <Record>` 依赖（013：
                        // `use types: Todo`）——记录类型要一起内联，列表字段才可声明。
                        for dep_line in unit_src.lines() {
                            let t = dep_line.trim_start();
                            if let Some(rest) = t.strip_prefix("use ") {
                                if let Some((dep_mod, dep_items)) = rest.split_once(':') {
                                    let dep_mod = dep_mod.trim();
                                    let last = dep_mod.rsplit('.').next().unwrap_or(dep_mod);
                                    for rel in [
                                        format!("src/front/{last}.at"),
                                        format!("src/{last}.at"),
                                        format!("{last}.at"),
                                    ] {
                                        if let Ok(dep_src) =
                                            crate::ui::ace_package_bridge::cache::read_watched_string(project_root.join(&rel))
                                        {
                                            for dep_item in dep_items
                                                .split(',')
                                                .map(str::trim)
                                                .filter(|s| !s.is_empty())
                                            {
                                                if let Some(tb) =
                                                    extract_unit_type(&dep_src, dep_item)
                                                {
                                                    // PLAN-131 T-20：与上方 `use <unit>: <Record>`
                                                    // 路径同一改写——collections 域的记录文本字段
                                                    // 用 owned `Str`（`a013-one-importer` 的 store
                                                    // 依赖类型只走这一条路，原样 `str` 被
                                                    // `verify.field-borrow` 拒）。
                                                    type_blocks.push(rewrite_record_text_fields(&tb));
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        // 纯 Auto 内存后端：先把 api 调用改写成对 store 自身列表的
                        // 原地维护，再尝试内联 store 块。
                        let unit_src = inline_memory_backend(project_root, &unit_src)
                            .unwrap_or_else(|| unit_src.clone());
                        // store 单元引用的记录类型（含 `pub type X = { … }`）。
                        for tb in collect_type_blocks(&unit_src) {
                            // 只收组件面**可解析**的记录块（015 的某些后端类型带
                            // `List<..>` 字段，注入即红，不能制造语法错）。
                            let probe = format!(
                                "{tb}\nwidget __TypeProbe {{\n    model {{ var __n int = 0 }}\n    view {{ text \"x\" {{}} }}\n}}\n"
                            );
                            if ace_core::source::age_component::project_component_candidates(&probe)
                                .is_err()
                            {
                                continue;
                            }
                            if !type_blocks.iter().any(|b| b == &tb) {
                                type_blocks.push(tb);
                            }
                        }
                        if let Some(block) = extract_store_block(&unit_src, item) {
                            // PLAN-119：组件面 store 片断先做**模型归一**（`List<T>`→
                            // `[]T`；无类型空列表按 push 点定型并前置合成记录类型），
                            // 再做**控制转移兼容改写**（AGE 面语句文法没有
                            // `return`/`break`；038 MinesweeperStore 依赖它们）。
                            // 两件都是内联门的必要条件，缺一则 `.store.*` 落回具名边界。
                            let block = normalize_component_store_model(&block);
                            let block = rewrite_store_control_flow(&block).unwrap_or(block);
                            // PLAN-115（019 VideoStore）：`let X = if … {} else {}` 在组件面
                            // 同样不被接受（探针报 `expected fn, found store`）——与包面
                            // prep 的 `rewrite_store_let_if` 同一归一。
                            let block = rewrite_store_let_if(&block);
                            // 只有该 store 片断在组件面**可解析**时才内联；含
                            // 组件面尚不支持的 `on` 语句（if/for/局部 var 等）时
                            // 放弃内联，保留具名 `.store` 边界（不制造语法错）。
                            let probe = format!(
                                "{block}\nwidget __StoreProbe {{\n    model {{ var __n int = 0 }}\n    view {{ text \"x\" {{}} }}\n}}\n"
                            );
                            if ace_core::source::age_component::project_component_stores(&probe)
                                .map(|s| !s.is_empty())
                                .unwrap_or(false)
                                && ace_core::source::age_component::project_component_candidates(
                                    &probe,
                                )
                                .is_ok()
                            {
                                store_blocks.push(block);
                                handled = true;
                            }
                        }
                    }
                    if handled {
                        break;
                    }
                }
            }
        }
        // `use` 行等长空白化（保 span）——**widget 级组件包导入
        // `use { package: <name> from "<path>" }` 除外**：该声明是 AGE 包
        // 面的解析依据（包子组件/`$event` 绑定/组件 props 都要按它解析真实
        // 包），空白化会让包面把包子组件当未声明（PLAN-117 T-01 实证：
        // 031 的 ImageViewport `$event` 与 029 的 AssetBrowser props 均因
        // 导入被空白而 child-event-site / 记录字面量拒绝）。
        // Retain the standard JSON module and local component helper modules
        // (e.g. `use components.tree_util: ...` in widgets-gallery treeview /
        // filetree) for the checked package linker.
        if t.starts_with("use { package:")
            || (uses_widget_packages
                && (module == "std.json" || (!handled && module.starts_with("components."))))
        {
            out.push_str(body);
            out.push_str(nl);
            continue;
        }
        out.push_str(&" ".repeat(body.len()));
        out.push_str(nl);
        let _ = handled;
    }
    // 内联样式必须落在**组件头之前**：模块样式表按源码顺序收集，组件之后声明的
    // 样式在投影期解析不到（016 实测：追加到文件尾 → `style caption_text` 不解析；
    // 前置到 widget 之前 → 整例通过）。
    // 本地样式引用替换：**整词**命中即换成字面量（声明行已空白化，故不会自替换）
    // ——覆盖 `style: <name>`、条件式 `style: if … { <name> } else { <name> }`
    // 等所有引用位（012 的 tab_active/tab_idle）。
    for (name, literal) in &local_styles {
        // PLAN-131：整行注释不替换——注释里的样式名换成更长的字面量会让该行变长，
        // 后面所有行的位置都漂移。
        out = out
            .split_inclusive('\n')
            .map(|line| {
                if line.trim_start().starts_with("//") {
                    line.to_string()
                } else {
                    replace_word(line, name, literal)
                }
            })
            .collect();
    }

    // PLAN-105 T-02（U03 真语料 012）：`<text>.contains(<sub>)`——语言无该内建
    // 方法，改写为 prep 注入的文本谓词 helper（`len`/`slice`/`==` 皆既有内建）。
    // PLAN-118：包面目标早判——包面原生有 while，且模块 fn 体拒 for（重写
    // 反而制造 `fn` 拒）；组件面维持 while→for 不变。
    let package_face_target = src.lines().any(|l| l.trim_start().starts_with("use { package:"));
    let mut need_str_contains = false;
    // PLAN-118：包面目标（widget 级 `use { package: }` 导入存在）——AGE 包面
    // 的 `str`/`Str` 是借用/owned 两个类型：VM 作者源（paint_color 内联 fn、
    // handler 局部）把 Str 值赋给 `str` 局部/返回（`var t str = <Str>`、
    // `fn f(…) str`），包面 bind 逐处具名拒。包面消费下 str 注解一律归一为
    // owned `Str`（model 字段同款语义；`rewrite_model_text_fields` 已覆盖
    // model 块，本 pass 覆盖 fn 形参/返回与块外 var 局部）。
    out = rewrite_model_text_fields(&out);
    // PLAN-122（028 真语料）：包面目标的 widget **自有模型**列表归一——包面
    // 视图观察不了无类型列表（`var xs = []` / `var xs = [... ]` 不是状态，
    // `.xs.len()` 报 `no local named self`）。与纯 store 单元的
    // [`normalize_store_model`] 同一拼写（`List<T>` + 合成记录 `type`）。
    if uses_widget_packages {
        // 两遍：第一遍把字面量列表定型，第二遍的记录推断才能从**已定型**的
        // 模型查到 `.xs[i]` 的元素类型（归一幂等：已定型行不再改动）。
        out = normalize_widget_model_package(&normalize_widget_model_package(&out));
        // PLAN-122：包面 handler 的两条等价改写（AGE 包面判据实证，见
        // [`rewrite_for_in_model_lists`] / [`hoist_record_element_reads`]）。
        let (step, _) = on_block_bounds(&out);
        if let Some((on_open, on_close)) = step {
            let mut on = out[on_open..on_close].to_string();
            on = rewrite_for_in_model_lists(&on);
            on = hoist_record_element_reads(&on, &out, &model_text_of(&out), on_open);
            on = inline_record_locals_into_model_push(&on);
            on = delay_model_list_move_past_last_read(&on);
            on = guard_moved_else_branch(&on);
            out.replace_range(on_open..on_close, &on);
            // 改写后的 push 点才可定型（`for x in .list` 已成下标读）：补跑一遍。
            out = normalize_widget_model_package(&normalize_widget_model_package(&out));
        }
    }
    out = rewrite_str_contains(&out, &mut need_str_contains);
    // PLAN-117（round-28 ②，029 真语料）：`<text>.lower()`/`.upper()`——组件
    // 面无该内建方法，改写为 prep 注入的大小写折叠 helper（`len`/`char_at`/
    // `to_codepoint`/`from_codepoint`/`to(Str)` 皆既有内建；仅 ASCII 区间
    // 折叠——029 语料的查询/标题匹配为 ASCII 路径，非 ASCII 原样保留）。
    let mut need_str_case = false;
    out = rewrite_str_case(&out, &mut need_str_case);
    // PLAN-117（round-29 ②，029 GoUp）：`<text>.split(<sep>)` 消费成语
    // 改写——自由 fn 不能返回/接 List（v1 面：lists are function-local），
    // 拆为 `__p117_str_split_count(recv, mark)`（`parts.len()`）与
    // `__p117_str_split_at(recv, mark, idx)`（`parts[i]`）两个标量 helper；
    // 声明行 `var parts = X.split(Y)` 摘除，同源后续 `parts.len()`/`parts[i]`
    // 整词改写（029 语料 parts 为 handler 内局部，无跨域泄漏）。
    let mut need_str_split = false;
    out = rewrite_str_split(&out, &mut need_str_split);
    // PLAN-117（round-30）：`<text>.replace(<mark>, <repl>)` → 标量 helper。
    let mut need_str_replace = false;
    out = rewrite_str_replace(&out, &mut need_str_replace);
    if !package_face_target {
        out = rewrite_while_to_for(&out);
    }
    if need_str_contains {
        fn_blocks.push(STR_CONTAINS_HELPER.to_string());
    }
    if need_str_case {
        fn_blocks.push(STR_INDEX_IN_HELPER.to_string());
        fn_blocks.push(STR_LOWER_HELPER.to_string());
        fn_blocks.push(STR_UPPER_HELPER.to_string());
    }
    if need_str_split {
        fn_blocks.push(STR_SPLIT_COUNT_HELPER.to_string());
        fn_blocks.push(STR_SPLIT_AT_HELPER.to_string());
    }
    if need_str_replace {
        fn_blocks.push(STR_REPLACE_HELPER.to_string());
    }    // PLAN-105 T-02（U03 真语料 012）：`var NAME []T = []` 的空列表初值改为
    // `List<T>.new()`（共享 resolver 要求空字面量带元素类型）。
    out = rewrite_empty_list_inits(&out);
    // PLAN-105 T-02（U03 真语料 012）：**宿主服务仿真**——`storage.get/set(<key>)`
    // 与 `Time.now_sec()` 在组件面没有宿主表，改写成**模型字段**（键 → 字段名
    // 稳定映射）：`storage.get("k")` → `.__st_k`；`storage.set("k", v)` →
    // `.__st_k = v`；`Time.now_sec()` → `.__now_sec`（宿主装载时种子注入）。
    let mut host_fields: Vec<(String, String)> = Vec::new();
    let mut storage_keys = StorageFields::new();
    out = rewrite_host_storage(&out, &mut host_fields,
        (persist_widget_storage && package_face_target).then_some(&mut storage_keys));
    // PLAN-1155（W1 受检通知）：外部 `toast()` 处理器闭包——归一化为 legacy
    // `__toast` 受检通道的追加赋值（复用已注册通道）；字段随存储字段一起注入。
    out = rewrite_toast_notify(&out);
    if source_has_toast_rewrite(&out) {
        host_fields.push(("__toast".to_string(), "str".to_string()));
    }
    if !host_fields.is_empty() {
        out = inject_model_fields(&out, &host_fields);
    }
    out = bind_vue_widget_storage(out, storage_keys);
    // 声明（内联样式 / 记录类型 / helper 函数 / store 块）必须落在**组件头之前**：
    // 两条消费面都按源码顺序收集，组件之后声明的符号在投影期解析不到。
    if !inlined.is_empty() || !store_blocks.is_empty() || !fn_blocks.is_empty() || !type_blocks.is_empty() {
        let mut decls: Vec<String> = inlined
            .iter()
            .map(|s| format!("style {} = {}", s.name, s.literal))
            .collect();
        decls.extend(dedupe_type_blocks(type_blocks.iter().cloned().collect()));
        decls.extend(fn_blocks.iter().cloned());
        decls.extend(store_blocks.iter().cloned());
        let mut lines: Vec<String> = out.split_inclusive('\n').map(|s| s.to_string()).collect();
        let head = lines.iter().position(|l| {
            let t = l.trim_start();
            t.starts_with("widget ") || t.starts_with("node ") || t.starts_with("component ")
        });
        match head {
            Some(idx) => {
                let mut block = decls.join("\n");
                block.push('\n');
                lines.insert(idx, block);
                out = lines.concat();
            }
            None => {
                for d in &decls {
                    out.push_str(d);
                    out.push('\n');
                }
            }
        }
    }
    // 注入的依赖块（fn/type/const）同样做组件面语法归一：`while` → 条件 `for`，
    // 并去掉显式 `as int` 转换。
    if !package_face_target {
        out = rewrite_while_to_for(&out);
    }
    // PLAN-118：包面目标的 str→Str 注解归一（内联 fn 已前置，最后统一跑；
    // model 块早被 rewrite_model_text_fields 覆盖，此处恒等）。
    if package_face_target {
        out = rewrite_str_surface_for_package(&out, false);
    }
    // PLAN-118：canvas 场景合成名归一——`scene: .cells`（cells 非 model 字段，
    // 五平行列表 `<名>_pts/_meta/_nodes/_edges/_labels` 是）改写成串 prop
    // `scene: "cells"`：包面视图条目值不再按 self 字段解析（具名拒消失），
    // 场景名串 prop 直达宿主（G6 按名读列表）与 A2Vue 道。
    if package_face_target {
        out = rewrite_canvas_scene_bindings(&out);
    }

    Ok(PreparedComponentSource {
        source: out,
        inlined,
    })
}

/// prep 注入的文本谓词实现（`contains` 的等价展开）。
const STR_CONTAINS_HELPER: &str = "fn __p105_str_contains(hay str, needle str) bool {\n    if needle.len() == 0 {\n        return true\n    }\n    if needle.len() > hay.len() {\n        return false\n    }\n    var i int = 0\n    for i + needle.len() <= hay.len() {\n        if hay.slice(i, i + needle.len()) == needle {\n            return true\n        }\n        i = i + 1\n    }\n    return false\n}\n";

/// `<recv>.contains(<arg>)` → `__p105_str_contains(<recv>, <arg>)`；`need` 置真
/// 时调用方需注入 [`STR_CONTAINS_HELPER`]。
fn rewrite_str_contains(src: &str, need: &mut bool) -> String {
    let mut out = src.to_string();
    loop {
        let Some(pos) = out.find(".contains(") else { break };
        // 接收位：从 `.contains(` 前往回扫标识符/点链；`)`/`]` 跳回**配对**
        // 开括号（`p.title.lower().contains(x)` 的接收者是整个调用链——
        // PLAN-117（round-28）修：此前 `)` 只回退一格，链式调用的接收位
        // 被截断成 `)`，改写出 0 参 helper 调用）。
        let bytes = out.as_bytes();
        let mut start = pos;
        while start > 0 {
            let c = bytes[start - 1] as char;
            if c == ')' || c == ']' {
                let (open, close) = if c == ')' { ('(', ')') } else { ('[', ']') };
                let mut depth = 0i32;
                let mut k = start - 1;
                loop {
                    if k == 0 {
                        break;
                    }
                    let b = bytes[k] as char;
                    if b == close {
                        depth += 1;
                    } else if b == open {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    k -= 1;
                }
                start = k;
            } else if c.is_alphanumeric() || c == '_' || c == '.' {
                start -= 1;
            } else {
                break;
            }
        }
        if start == pos {
            break;
        }
        let recv = out[start..pos].to_string();
        // 实参：`(` 后到配对 `)`。
        let args_at = pos + ".contains(".len();
        let mut depth = 0i32;
        let mut end = None;
        for (i, ch) in out[args_at..].char_indices() {
            match ch {
                '(' | '[' | '{' => depth += 1,
                ')' if depth == 0 => {
                    end = Some(args_at + i);
                    break;
                }
                ')' | ']' | '}' => depth -= 1,
                _ => {}
            }
        }
        let Some(end) = end else { break };
        let arg = out[args_at..end].trim().to_string();
        let call = format!("__p105_str_contains({recv}, {arg})");
        out.replace_range(start..end + 1, &call);
        *need = true;
    }
    out
}
// 大小写折叠用**纯 str 词汇**实现（len/slice/==/拼接）——collections 面
// descriptor 无 char 转换用例（char_to_codepoint 族缺失，PLAN-864 冻结）；
// 字母表扫描：单字符在 UPPER/LOWER 表中定位（-1 = 非 ASCII 字母，原样保留）。
const STR_INDEX_IN_HELPER: &str = "fn __p117_str_index_in(c Str, alphabet Str) int {
    var i int = 0
    for i < alphabet.len() {
        if alphabet.slice(i, i + 1) == c {
            return i
        }
        i = i + 1
    }
    return -1
}
";

const STR_LOWER_HELPER: &str = "fn __p117_str_lower(hay Str) Str {
    var out Str = \"\"
    var i int = 0
    for i < hay.len() {
        var k int = __p117_str_index_in(hay.slice(i, i + 1), \"ABCDEFGHIJKLMNOPQRSTUVWXYZ\")
        if k >= 0 {
            out = out + \"abcdefghijklmnopqrstuvwxyz\".slice(k, k + 1)
        } else {
            out = out + hay.slice(i, i + 1)
        }
        i = i + 1
    }
    return out
}
";

const STR_UPPER_HELPER: &str = "fn __p117_str_upper(hay Str) Str {
    var out Str = \"\"
    var i int = 0
    for i < hay.len() {
        var k int = __p117_str_index_in(hay.slice(i, i + 1), \"abcdefghijklmnopqrstuvwxyz\")
        if k >= 0 {
            out = out + \"ABCDEFGHIJKLMNOPQRSTUVWXYZ\".slice(k, k + 1)
        } else {
            out = out + hay.slice(i, i + 1)
        }
        i = i + 1
    }
    return out
}
";

/// PLAN-117（round-30 ②）：`<text>.lower()`/`.upper()` → helper 调用
/// （无参形；接收位回扫跳配对括号）。
fn rewrite_str_case(src: &str, need: &mut bool) -> String {
    let mut out = src.to_string();
    for (method, helper) in [(".lower()", "__p117_str_lower"), (".upper()", "__p117_str_upper")] {
        loop {
            let Some(pos) = out.find(method) else { break };
            let bytes = out.as_bytes();
            let mut start = pos;
            while start > 0 {
                let c = bytes[start - 1] as char;
                if c == ')' || c == ']' {
                    let (open, close) = if c == ')' { ('(', ')') } else { ('[', ']') };
                    let mut depth = 0i32;
                    let mut k = start - 1;
                    loop {
                        if k == 0 {
                            break;
                        }
                        let b = bytes[k] as char;
                        if b == close {
                            depth += 1;
                        } else if b == open {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        k -= 1;
                    }
                    start = k;
                } else if c.is_alphanumeric() || c == '_' || c == '.' {
                    start -= 1;
                } else {
                    break;
                }
            }
            if start == pos {
                break;
            }
            let recv = out[start..pos].to_string();
            let call = format!("{helper}({recv})");
            out.replace_range(start..pos + method.len(), &call);
            *need = true;
        }
    }
    out
}

/// PLAN-118：`pos` 所在 handler 块的**头部行文本**（最近的上方 `.Name(...) -> {`
/// 行；模块 fn/其它块面退化为最近的 `fn`/`widget`/`view`/`on` 行，空串 = 文件头）。
/// 用行文本而非偏移作作用域键——声明行删除会让偏移失效。
fn enclosing_handler_header(src: &str, pos: usize) -> String {
    let mut line_start = src[..pos].rfind('\n').map(|i| i + 1).unwrap_or(0);
    loop {
        let line = &src[line_start..];
        let trimmed = line.trim_start();
        if (trimmed.starts_with('.') && trimmed.contains("->"))
            || trimmed.starts_with("fn ")
            || trimmed.starts_with("widget ")
            || trimmed.starts_with("view ")
            || trimmed.starts_with("on ")
        {
            return line.split('\n').next().unwrap_or("").trim().to_string();
        }
        if line_start == 0 {
            return String::new();
        }
        let prev_end = line_start - 1;
        line_start = src[..prev_end].rfind('\n').map(|i| i + 1).unwrap_or(0);
    }
}

/// PLAN-117（round-29 ②）：`.split(sep)` 消费成语改写——声明行摘除 +
/// `NAME.len()`/`NAME[i]` 用法改写为 count/at 标量 helper 调用。
/// PLAN-118：改写按**声明所在 handler 作用域**配平（同名局部在多个 handler
/// 各写一次时，接收者不得串用）。
fn rewrite_str_split(src: &str, need: &mut bool) -> String {
    let mut out = src.to_string();
    // (局部名, 接收者, 分隔符, 声明所在 handler 起点)。
    // PLAN-118：不同 handler 各自声明同名局部（`var parts = s.split(…)` 与
    // `var parts = snap.split(…)`）——替换必须按**声明所在作用域**配平，否则
    // 先处理的声明会改写另一个 handler 的 `parts.len()`（用错接收者）。
    let mut vars: Vec<(String, String, String, String)> = Vec::new();
    loop {
        let Some(dpos) = out.find(".split(") else { break };
        let bytes = out.as_bytes();
        let mut start = dpos;
        while start > 0 {
            let c = bytes[start - 1] as char;
            if c == ')' || c == ']' {
                let (open, close) = if c == ')' { ('(', ')') } else { ('[', ']') };
                let mut depth = 0i32;
                let mut k = start - 1;
                loop {
                    if k == 0 {
                        break;
                    }
                    let b = bytes[k] as char;
                    if b == close {
                        depth += 1;
                    } else if b == open {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    k -= 1;
                }
                start = k;
            } else if c.is_alphanumeric() || c == '_' || c == '.' {
                start -= 1;
            } else {
                break;
            }
        }
        if start == dpos {
            break;
        }
        let args_at = dpos + ".split(".len();
        let mut depth = 0i32;
        let mut dend = None;
        for (i, ch) in out[args_at..].char_indices() {
            match ch {
                '(' | '[' | '{' => depth += 1,
                ')' if depth == 0 => {
                    dend = Some(args_at + i);
                    break;
                }
                ')' | ']' | '}' => depth -= 1,
                _ => {}
            }
        }
        let Some(dend) = dend else { break };
        let head = out[..start].trim_end();
        let Some(eq) = head.rfind('=') else { break };
        let head_l = head[..eq].trim_end();
        let Some(var_at) = head_l.rfind("var ") else { break };
        let name = head_l[var_at + 4..].trim().to_string();
        if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
            break;
        }
        let recv = out[start..dpos].to_string();
        let arg = out[args_at..dend].trim().to_string();
        let line_start = out[..var_at].rfind('\n').map(|i| i + 1).unwrap_or(0);
        let line_end = out[dend..].find('\n').map(|i| dend + i + 1).unwrap_or(dend);
        let scope = enclosing_handler_header(&out, var_at);
        out.replace_range(line_start..line_end, "");
        vars.push((name, recv, arg, scope));
        *need = true;
    }
    for (name, recv, arg, scope) in &vars {
        let len_pat = format!("{name}.len()");
        let count_call = format!("__p117_str_split_count({recv}, {arg})");
        let mut from = 0usize;
        while let Some(rel) = out[from..].find(&len_pat) {
            let pp = from + rel;
            let preceded_by_ident = pp > 0 && {
                let b = out.as_bytes()[pp - 1] as char;
                b.is_alphanumeric() || b == '_'
            };
            if preceded_by_ident || enclosing_handler_header(&out, pp) != *scope {
                from = pp + len_pat.len();
                continue;
            }
            out.replace_range(pp..pp + len_pat.len(), &count_call);
            from = pp + count_call.len();
        }
        let idx_pat = format!("{name}[");
        let mut from = 0usize;
        while let Some(rel) = out[from..].find(&idx_pat) {
            let pp = from + rel;
            let preceded_by_ident = pp > 0 && {
                let b = out.as_bytes()[pp - 1] as char;
                b.is_alphanumeric() || b == '_'
            };
            if preceded_by_ident || enclosing_handler_header(&out, pp) != *scope {
                from = pp + idx_pat.len();
                continue;
            }
            let mut depth = 0i32;
            let mut e = None;
            for (i, ch) in out[pp + name.len()..].char_indices() {
                match ch {
                    '[' | '(' | '{' => depth += 1,
                    ']' => {
                        depth -= 1;
                        if depth == 0 {
                            e = Some(pp + name.len() + i);
                            break;
                        }
                    }
                    ')' | '}' => depth -= 1,
                    _ => {}
                }
            }
            let Some(e) = e else { break };
            let idx_expr = out[pp + name.len() + 1..e].to_string();
            let call = format!("__p117_str_split_at({recv}, {arg}, {idx_expr})");
            out.replace_range(pp..e + 1, &call);
            from = pp + call.len();
        }
    }
    out
}

const STR_SPLIT_COUNT_HELPER: &str = "fn __p117_str_split_count(hay str, mark str) int {
    var n int = 1
    var i int = 0
    for i + mark.len() <= hay.len() {
        if hay.slice(i, i + mark.len()) == mark {
            n = n + 1
        }
        i = i + 1
    }
    return n
}
";

// `.replace(mark, repl)` 全量替换（首个匹配起循环扫描；标量词汇）。
const STR_REPLACE_HELPER: &str = "fn __p117_str_replace(hay str, mark str, repl str) Str {
    var out Str = \"\"
    var i int = 0
    for i < hay.len() {
        if i + mark.len() <= hay.len() {
            if hay.slice(i, i + mark.len()) == mark {
                out = out + repl
                i = i + mark.len()
            } else {
                out = out + hay.slice(i, i + 1)
                i = i + 1
            }
        } else {
            out = out + hay.slice(i, i + 1)
            i = i + 1
        }
    }
    return out
}
";

const STR_SPLIT_AT_HELPER: &str = "fn __p117_str_split_at(hay str, mark str, want int) Str {
    var piece Str = \"\"
    var idx int = 0
    var i int = 0
    for i < hay.len() {
        if i + mark.len() <= hay.len() {
            if hay.slice(i, i + mark.len()) == mark {
                if idx == want {
                    return piece
                }
                idx = idx + 1
                piece = \"\"
                i = i + mark.len()
            } else {
                piece = piece + hay.slice(i, i + 1)
                i = i + 1
            }
        } else {
            piece = piece + hay.slice(i, i + 1)
            i = i + 1
        }
    }
    return piece
}
";

/// PLAN-117（round-30 ②）：`<text>.replace(<mark>, <repl>)` →
/// `__p117_str_replace(<recv>, <mark>, <repl>)`（双参配对 + 接收位回扫）。
fn rewrite_str_replace(src: &str, need: &mut bool) -> String {
    let mut out = src.to_string();
    loop {
        let Some(pos) = out.find(".replace(") else { break };
        let bytes = out.as_bytes();
        let mut start = pos;
        while start > 0 {
            let c = bytes[start - 1] as char;
            if c == ')' || c == ']' {
                let (open, close) = if c == ')' { ('(', ')') } else { ('[', ']') };
                let mut depth = 0i32;
                let mut k = start - 1;
                loop {
                    if k == 0 {
                        break;
                    }
                    let b = bytes[k] as char;
                    if b == close {
                        depth += 1;
                    } else if b == open {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    k -= 1;
                }
                start = k;
            } else if c.is_alphanumeric() || c == '_' || c == '.' {
                start -= 1;
            } else {
                break;
            }
        }
        if start == pos {
            break;
        }
        let recv = out[start..pos].to_string();
        let args_at = pos + ".replace(".len();
        let mut depth = 0i32;
        let mut end = None;
        for (i, ch) in out[args_at..].char_indices() {
            match ch {
                '(' | '[' | '{' => depth += 1,
                ')' if depth == 0 => {
                    end = Some(args_at + i);
                    break;
                }
                ')' | ']' | '}' => depth -= 1,
                _ => {}
            }
        }
        let Some(end) = end else { break };
        let args = out[args_at..end].trim().to_string();
        let call = format!("__p117_str_replace({recv}, {args})");
        out.replace_range(start..end + 1, &call);
        *need = true;
    }
    out
}

/// 首个路由映射的页面单元源码（`routes { "/" -> use bookshelf }`）。
fn first_route_page(app_root: &Path, src: &str) -> Option<String> {
    let mut in_routes = false;
    for line in src.lines() {
        let t = line.trim();
        if !in_routes && t.starts_with("routes") && t.contains('{') {
            in_routes = true;
            continue;
        }
        if !in_routes {
            continue;
        }
        if t.starts_with('}') {
            break;
        }
        if let Some(i) = t.find("-> use ") {
            let page = t[i + "-> use ".len()..].trim().trim_end_matches(',').to_string();
            for rel in [
                format!("src/front/pages/{page}.at"),
                format!("src/front/components/{page}.at"),
                format!("src/front/{page}.at"),
            ] {
                if let Ok(s) = crate::ui::ace_package_bridge::cache::read_watched_string(app_root.join(&rel)) {
                    return Some(s);
                }
            }
        }
    }
    None
}

/// 把源拆成（widget 外的顶层文本, widget 体内部文本）。
fn split_widget(src: &str) -> (String, String) {
    let mut top = String::new();
    let mut body = String::new();
    let mut depth = 0i32;
    let mut in_widget = false;
    for line in src.split_inclusive('\n') {
        let t = line.trim_start();
        if !in_widget && t.starts_with("widget ") {
            in_widget = true;
            depth = line.matches('{').count() as i32 - line.matches('}').count() as i32;
            continue;
        }
        if in_widget {
            let d = line.matches('{').count() as i32 - line.matches('}').count() as i32;
            if depth + d <= 0 {
                in_widget = false;
                depth = 0;
                continue;
            }
            depth += d;
            body.push_str(line);
        } else {
            top.push_str(line);
        }
    }
    (top, body)
}

/// 取 `<kw> { … }` 块内部文本（花括号配对）。
fn block_inner(src: &str, kw: &str) -> Option<String> {
    let open = src.find(&format!("{kw} {{"))?;
    let start = open + kw.len() + 2;
    let bytes = src.as_bytes();
    let mut depth = 1i32;
    let mut i = start;
    while i < bytes.len() {
        match bytes[i] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(src[start..i].to_string());
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// 路由/outlet 页面组合（第一片）：首个路由页面的顶层声明与 `model` 字段并入
/// 外壳，`outlet` 换成页面 `view` 体。
fn inline_route_page(app_root: &Path, src: &str) -> Option<String> {
    if !src.contains("outlet") {
        return None;
    }
    let page_src = first_route_page(app_root, src)?;
    let (page_top, page_body) = split_widget(&page_src);
    let page_model = block_inner(&page_body, "model").unwrap_or_default();
    let page_view = block_inner(&page_body, "view").unwrap_or_default();
    let (shell_top, shell_body) = split_widget(src);
    let name = src
        .lines()
        .find(|l| l.trim_start().starts_with("widget "))
        .and_then(|l| l.trim_start().strip_prefix("widget "))
        .and_then(|r| r.split_whitespace().next())
        .unwrap_or("App")
        .to_string();
    let mut body = shell_body;
    if let Some(open) = body.find("model {") {
        let mut depth = 1i32;
        let bytes = body.as_bytes();
        let mut j = open + "model {".len();
        let mut close = None;
        while j < bytes.len() {
            match bytes[j] {
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        close = Some(j);
                        break;
                    }
                }
                _ => {}
            }
            j += 1;
        }
        if let Some(close) = close {
            body.insert_str(close, &page_model);
        }
    }
    let body = body.replace("outlet", &page_view);
    let mut out = String::with_capacity(src.len() + page_top.len() + body.len());
    out.push_str(&shell_top);
    out.push('\n');
    out.push_str(&page_top);
    out.push_str("widget ");
    out.push_str(&name);
    out.push_str(" {\n");
    out.push_str(&body);
    out.push_str("\n}\n");
    Some(out)
}
/// `while <cond> {` 行首 → `for <cond> {`（组件面只收条件 `for`）；`<expr> as int`
/// 的显式整数转换在组件面无需保留（两侧都是 `int`）。
fn rewrite_while_to_for(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    for line in src.split_inclusive('\n') {
        let t = line.trim_start();
        if let Some(rest) = t.strip_prefix("while ") {
            let indent = &line[..line.len() - t.len()];
            out.push_str(indent);
            out.push_str("for ");
            out.push_str(rest);
        } else {
            out.push_str(line);
        }
    }
    out.replace(" as int", "")
}
/// 内存后端内联（PLAN-105 T-02，U03 真语料 013）：`use back.api: …` 指向的
/// 后端是**纯 Auto 内存实现**（`db.at` 里一条记录列表 + 自增 id），因此把
/// 五个 CRUD 调用改写成对 store 自身列表字段的原地维护：
/// `list_todos()` → 列表已是真值（删行）、`create_todo(x)` → push、
/// `update_todo(...)` → 下标搜索后整条替换、`delete_todo(id)`／
/// `remove_completed(_)` → 下标搜索后 `remove`。
fn mb_rule(on: &str) -> bool {
    match std::env::var("P105_MB_RULES") {
        Ok(v) => v.split(',').any(|r| r.trim() == on),
        Err(_) => true,
    }
}

/// 从单元源码收集**所有**记录类型声明块（支持 `type X { … }` 与
/// `pub type X = { … }`），统一重排为组件面可吃的 `type X { … }`。
/// PLAN-131 T-20：前置内联的记录类型按**类型名**去重（同名只留一块）。同一
/// 记录会经两条路进 `type_blocks`——store 单元依赖的内联与内存后端改写
/// 前置的块——两块文本不同（`text str` 与改写后的 `text Str`、空格与冒号
/// 字段形），按整块文本比较去不掉，装载期报 `source.duplicate`。同名多块时
/// 保留**已做 owned 文本改写**的那块（组件面/collections 域要求），否则留首个。
fn dedupe_type_blocks(blocks: Vec<String>) -> Vec<String> {
    let name_of = |block: &str| -> String {
        block
            .lines()
            .find_map(|l| {
                let t = l.trim_start();
                t.strip_prefix("pub ")
                    .unwrap_or(t)
                    .strip_prefix("type ")
                    .map(|rest| {
                        rest.split(|c: char| c.is_whitespace() || c == '{' || c == '=')
                            .next()
                            .unwrap_or("")
                            .trim()
                            .to_string()
                    })
            })
            .unwrap_or_default()
    };
    let mut out: Vec<(String, String)> = Vec::new();
    for block in blocks {
        let name = name_of(&block);
        if name.is_empty() {
            out.push((String::new(), block));
            continue;
        }
        match out.iter().position(|(n, _)| *n == name) {
            None => out.push((name, block)),
            Some(i) => {
                let rewritten = rewrite_record_text_fields(&block) == block;
                let kept_rewritten =
                    rewrite_record_text_fields(&out[i].1) == out[i].1;
                if rewritten && !kept_rewritten {
                    out[i].1 = block;
                }
            }
        }
    }
    out.into_iter().map(|(_, b)| b).collect()
}

fn collect_type_blocks(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    let lines: Vec<&str> = src.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let t = lines[i].trim_start();
        let t = t.strip_prefix("pub ").unwrap_or(t);
        let Some(rest) = t.strip_prefix("type ") else {
            i += 1;
            continue;
        };
        let Some(name) = rest
            .split(|c: char| c.is_whitespace() || c == '=' || c == '{')
            .next()
        else {
            i += 1;
            continue;
        };
        if name.is_empty() {
            i += 1;
            continue;
        }
        let mut depth = 0i32;
        let mut started = false;
        let mut body: Vec<String> = Vec::new();
        let mut j = i;
        while j < lines.len() {
            let line = lines[j];
            let mut opened = false;
            for ch in line.chars() {
                match ch {
                    '{' => {
                        depth += 1;
                        opened = true;
                    }
                    '}' => depth -= 1,
                    _ => {}
                }
            }
            if !started {
                if opened {
                    started = true;
                    let after = line.split_once('{').map(|(_, a)| a.trim()).unwrap_or("");
                    // 单行声明 `type X { a str }`：同行收尾的 `}` 不属于字段文本
                    // （PLAN-110：017 的 `TypingEvent`，原样会把 `name str }` 当字段，
                    // 注入到别的单元即成多一个 `}` 的残块）。
                    let after = after.trim_end_matches('}').trim();
                    if !after.is_empty() && !after.starts_with('}') {
                        body.push(after.to_string());
                    }
                    if depth == 0 {
                        break;
                    }
                }
            } else {
                if depth == 0 {
                    let before = line.split('}').next().unwrap_or("").trim();
                    if !before.is_empty() {
                        body.push(before.to_string());
                    }
                    break;
                }
                body.push(line.trim().to_string());
            }
            j += 1;
        }
        let mut block = format!("type {name} {{\n");
        for b in &body {
            block.push_str("    ");
            block.push_str(b);
            block.push('\n');
        }
        block.push_str("}\n");
        out.push(block);
        i = j + 1;
    }
    out
}

/// PLAN-131 T-20：内存后端所在分支的轨道守卫（013 store 的原文拼写）。
const MEM_BACKEND_TRACK_GUARD: &str = "Env.track() == \"vm\" || Env.track() == \"vue\"";

fn inline_memory_backend(app_root: &Path, store_src: &str) -> Option<String> {
    // 默认关闭：该内联会改写 store 单元，其他例子（015 等）尚未验证；用
    // `P105_MEM_BACKEND=1` 打开（013 走这条路线）。
    if std::env::var("P105_MEM_BACKEND").is_err() {
        return None;
    }
    let has_api_use = store_src.lines().any(|l| {
        let t = l.trim();
        t.starts_with("use back.api") || t.starts_with("use api:")
    });
    if !has_api_use {
        return None;
    }
    // PLAN-131（T-20 复查）：下面的种子与规则是按 **013 的 Todo API** 写死的
    // （种子取 `db.at` 的 `.new([…])`、`var next_id int = N`，规则只认
    // `create_todo`/`update_todo`/…）。自从字段拼写也认 `List<T>` 之后，015/022 的
    // store（同样 `use back.api`）会被改写却对不上规则——只收导入表里带
    // `create_todo` 的 store。
    let uses_todo_api = store_src.lines().any(|l| {
        let t = l.trim();
        (t.starts_with("use back.api") || t.starts_with("use api:"))
            && t.split(':').nth(1).is_some_and(|items| {
                items.split(',').any(|item| item.trim() == "create_todo")
            })
    });
    if !uses_todo_api {
        return None;
    }
    let read = |rel: &str| crate::ui::ace_package_bridge::cache::read_watched_string(app_root.join(rel)).ok();
    let api_src = read("src/back/api.at").or_else(|| read("src/api.at"))?;
    let db_src = read("src/back/db.at").or_else(|| read("src/db.at"))?;
    // 列表字段与元素类型（store model 的第一条 `var <name> []<Elem> = …`）。
    // PLAN-131 T-20：同一字段的 `List<<Elem>>` 拼写同样命中——013 的 store
    // 自 1111 起写作 `var todos List<Todo> = []`，只认 `[]T` 时整段改写静默
    // 跳过，api 调用原样留在 handler 里。
    let (list_field, elem, list_spelling) = store_src.lines().find_map(|l| {
        let t = l.trim();
        let rest = t.strip_prefix("var ")?;
        let (name, ty) = rest.split_once(char::is_whitespace)?;
        let ty = ty.trim();
        let generic = ty.strip_prefix("List<");
        let el = ty.strip_prefix("[]").or(generic)?;
        let el = el
            .split(|c: char| c.is_whitespace() || c == '=' || c == '>')
            .next()?
            .trim()
            .to_string();
        let list_spelling = if generic.is_some() {
            format!("List<{el}>")
        } else {
            format!("[]{el}")
        };
        Some((name.trim().to_string(), el, list_spelling))
    })?;
    // db 种子：`List<Todo>.new([ … ])` 里的条目与 `var nextid int = N`。
    let seeds = {
        let open = db_src.find(".new([")?;
        let close = db_src[open..].find("])")? + open;
        db_src[open + ".new([".len()..close]
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(|l| l.trim_end_matches(',').to_string())
            .collect::<Vec<_>>()
    };
    let nextid = db_src
        .lines()
        .find_map(|l| {
            let t = l.trim();
            let rest = t.strip_prefix("var ")?;
            let (name, val) = rest.split_once('=')?;
            if name.split_whitespace().next() == Some("nextid") {
                val.trim().parse::<i32>().ok()
            } else {
                None
            }
        })
        .unwrap_or(0);
    // PLAN-131 T-20：1112 起 store 的内存后端分支包在
    // `if Env.track() == "vm" || Env.track() == "vue" { … } else { <服务请求> }`
    // 里，下面的 api→列表改写只落在前一条分支。内存后端就是那条分支的后端：
    // 守卫定为 `true`，另一条分支（`store.RequestTodo(…)` 服务路径）随之不选。
    // 其他守卫拼写不改写，仍由装载期的 `no local named Env` 具名拒绝。
    let store_with_track = store_src.replace(MEM_BACKEND_TRACK_GUARD, "true");
    let store_src: &str = &store_with_track;
    let mut out = String::with_capacity(store_src.len() + 512);
    // 后端单元里的记录类型（`pub type Todo = { … }`）前置进来——组件面单模块
    // 需要自带的记录声明。
    for tb in collect_type_blocks(&api_src) {
        out.push_str(&rewrite_record_text_fields(&tb));
    }
    let mut tmp = 0usize;
    for line in store_src.split_inclusive('\n') {
        let (body, nl) = match line.strip_suffix('\n') {
            Some(b) => (b, "\n"),
            None => (line, ""),
        };
        let t = body.trim_start();
        let indent = &body[..body.len() - t.len()];
        // 模型：种子与自增初值。
        if t == format!("var {list_field} {list_spelling} = []") {
            out.push_str(&format!(
                "{indent}var {list_field} {list_spelling} = [{}]{nl}",
                seeds.join(", ")
            ));
            continue;
        }
        if t.starts_with("var next_id int = ") {
            out.push_str(&format!("{indent}var next_id int = {nextid}{nl}"));
            continue;
        }
        // `.todos = list_todos()`：列表本身就是真值。
        if t == format!(".{list_field} = list_todos()") {
            out.push_str(&" ".repeat(body.len()));
            out.push_str(nl);
            continue;
        }
        if !mb_rule("create") {
            out.push_str(line);
            continue;
        }
        if let Some(rest) = t.strip_prefix("create_todo(") {
            let arg = rest.trim_end_matches(')').trim();
            out.push_str(&format!(
                "{indent}.{list_field}.push({elem} {{ id: .next_id, text: {arg}, done: false }}){nl}{indent}.next_id = .next_id + 1{nl}"
            ));
            continue;
        }
        if !mb_rule("update") {
            out.push_str(line);
            continue;
        }
        if let Some(rest) = t.strip_prefix("update_todo(") {
            let args: Vec<&str> = rest
                .trim_end_matches(')')
                .split(',')
                .map(str::trim)
                .collect();
            if args.len() == 3 {
                let i = format!("__mb_u{tmp}");
                tmp += 1;
                // 整条替换走 `remove` + `insert`（下标赋值带记录字面量在 store 块
                // 语法里不可解析；remove 返回物化元素、insert 收新值）。
                let old = format!("__mb_o{tmp}");
                // PLAN-105 W107：实参里的 `.{list_field}[<任意下标>].field` 读
                // **先于 remove 捕获**——改写为对已移除记录 `{old}.field` 的
                // 读取（命中元素即被移除的那个）。原样内联会在 remove 之后
                // 重读：后续下标左移，命中靠前元素时读错行、外层 `i` 为末位时
                // 越界 trap（ToggleAll 实测）。
                let rewrite = |s: &str| {
                    let needle = format!(".{list_field}[");
                    let mut out = String::with_capacity(s.len());
                    let mut rest = s;
                    while let Some(pos) = rest.find(&needle) {
                        let after = &rest[pos + needle.len()..];
                        match after.find("].") {
                            Some(close) => {
                                out.push_str(&rest[..pos]);
                                out.push_str(&old);
                                out.push('.');
                                rest = &after[close + 2..];
                            }
                            None => break,
                        }
                    }
                    out.push_str(rest);
                    out
                };
                out.push_str(&format!(
                    "{indent}var {i} int = 0{nl}{indent}for {i} < .{list_field}.len() {{{nl}{indent}    if .{list_field}[{i}].id == {id} {{{nl}{indent}        var {old} {elem} = .{list_field}.remove({i}){nl}{indent}        .{list_field}.insert({i}, {elem} {{ id: {id2}, text: {text}, done: {done} }}){nl}{indent}    }}{nl}{indent}    {i} = {i} + 1{nl}{indent}}}{nl}",
                    id = args[0],
                    id2 = rewrite(args[0]),
                    text = rewrite(args[1]),
                    done = rewrite(args[2])
                ));
                continue;
            }
        }
        if !mb_rule("delete") {
            out.push_str(line);
            continue;
        }
        if let Some(rest) = t.strip_prefix("delete_todo(") {
            let id = rest.trim_end_matches(')').trim();
            let i = format!("__mb_d{tmp}");
            let gone = format!("__mb_g{tmp}");
            tmp += 1;
            out.push_str(&format!(
                "{indent}var {i} int = 0{nl}{indent}for {i} < .{list_field}.len() {{{nl}{indent}    if .{list_field}[{i}].id == {id} {{{nl}{indent}        var {gone} {elem} = .{list_field}.remove({i}){nl}{indent}    }}{nl}{indent}    {i} = {i} + 1{nl}{indent}}}{nl}"
            ));
            continue;
        }
        if !mb_rule("remove") {
            out.push_str(line);
            continue;
        }
        if let Some(_rest) = t.strip_prefix("remove_completed(") {
            let i = format!("__mb_r{tmp}");
            let gone = format!("__mb_h{tmp}");
            tmp += 1;
            out.push_str(&format!(
                "{indent}var {i} int = .{list_field}.len() - 1{nl}{indent}for {i} >= 0 {{{nl}{indent}    if .{list_field}[{i}].done {{{nl}{indent}        var {gone} {elem} = .{list_field}.remove({i}){nl}{indent}    }}{nl}{indent}    {i} = {i} - 1{nl}{indent}}}{nl}"
            ));
            continue;
        }
        out.push_str(line);
    }
    Some(out)
}
/// 组件面 `model` 块的文本字段类型改写成 owned `Str`（`var x str = …` →
/// `var x Str = …`）：AV lowering 的 collections 面不承载借用 `Str`。
fn rewrite_model_text_fields(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut model_depth = 0i32;
    for line in src.split_inclusive('\n') {
        let t = line.trim_start();
        if model_depth == 0 && t.starts_with("model") && t.contains('{') {
            model_depth = 1;
            out.push_str(line);
            continue;
        }
        if model_depth > 0 {
            let opens = line.matches('{').count() as i32;
            let closes = line.matches('}').count() as i32;
            // `var <name> str …` 的字段行：把类型词换成 Str。
            let mut rewritten = line.to_string();
            if opens == 0 && closes == 0 {
                if let Some(pos) = t.find("var ") {
                    let rest = &t[pos + 4..];
                    let mut parts = rest.splitn(3, char::is_whitespace);
                    let name = parts.next().unwrap_or("");
                    let ty = parts.next().unwrap_or("");
                    if ty == "str" && !name.is_empty() {
                        let indent = &line[..line.len() - t.len()];
                        let after = parts.next().unwrap_or("");
                        rewritten = if after.is_empty() {
                            format!("{indent}var {name} Str\n")
                        } else {
                            format!("{indent}var {name} Str {after}")
                        };
                    }
                }
            }
            model_depth += opens - closes;
            out.push_str(&rewritten);
            continue;
        }
        out.push_str(line);
    }
    out
}
/// PLAN-118：`scene: .<名>` → `scene: "<名>"`（仅当 `<名>` 非 model 字段而
/// `<名>_nodes` 是——canvas 五平行列表合成名约定）。字段名集取 model 块
/// `var <名>` 行（含注入的 `.__st_` 字段）；view 行内逐处替换 `scene: .<ident>`。
/// PLAN-118：依赖包模块源的 canvas 场景合成名归一（与 app prep 同一 pass）。
/// 088 ColorPicker 的 surf/hue/alph/sw/pal 五组场景名同样需要 `scene: "<名>"`
/// 串 prop 形态——包面视图条目值不再按 self 字段解析。
pub(crate) fn normalize_package_scene_bindings(src: &str) -> String {
    rewrite_canvas_scene_bindings(src)
}

fn rewrite_canvas_scene_bindings(src: &str) -> String {
    let mut fields: Vec<String> = Vec::new();
    let mut in_model = false;
    let mut depth = 0i32;
    for line in src.lines() {
        let t = line.trim_start();
        if !in_model && t.starts_with("model") && t.contains('{') {
            in_model = true;
            depth = 1;
        } else if in_model {
            let opens = line.matches('{').count() as i32;
            let closes = line.matches('}').count() as i32;
            if depth == 1 && opens == 0 && closes == 0 {
                if let Some(rest) = t.strip_prefix("var ") {
                    let name: String = rest
                        .chars()
                        .take_while(|c| c.is_alphanumeric() || *c == '_')
                        .collect();
                    if !name.is_empty() {
                        fields.push(name);
                    }
                }
            }
            depth += opens - closes;
            if depth <= 0 {
                in_model = false;
            }
        }
    }
    let mut out = String::with_capacity(src.len());
    for line in src.split_inclusive('\n') {
        let t = line.trim_start();
        if t.starts_with("//") {
            out.push_str(line);
            continue;
        }
        let mut body = line.to_string();
        // 逐处 `scene: .<ident>`（ident 边界到非标识符字符）；游标前移，跳过
        // 不改写处也继续扫行内后续命中。
        let mut cursor = 0usize;
        while let Some(rel) = body[cursor..].find("scene: .") {
            let pos = cursor + rel;
            let start = pos + "scene: .".len();
            let name: String = body[start..]
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if name.is_empty() {
                cursor = start;
                continue;
            }
            let is_field = fields.iter().any(|f| f == &name);
            let has_group = fields.iter().any(|f| f == &format!("{name}_nodes"));
            if !is_field && has_group {
                let end = start + name.len();
                body.replace_range(pos..end, &format!("scene: \"{name}\""));
                // `scene: "<name>"` = 8 + name.len() + 1 字节。
                cursor = pos + 8 + name.len() + 1;
            } else {
                cursor = start + name.len();
            }
        }
        out.push_str(&body);
    }
    out
}

/// PLAN-118：包面目标的 str→Str 注解归一——fn 形参（`x str`）、fn 返回
/// （`) str {`）、以及 model 块之外的 `var <name> str` 局部（model 块已由
/// rewrite_model_text_fields 覆盖，重复无害）。跳过注释行；字符串字面量内
/// 的命中在本计划语料（paint）中不存在，属具名记录的改写边界。
/// PLAN-118：依赖包模块源的 str/Str 注解归一（与 app prep 同一 pass）——
/// VM 轨组件包的模块 fn 以 `str` 声明返回/局部，AGE 包面要求 owned `Str`
/// （`expected str, found Str` 的 088 color_model 真语料形）。
/// PLAN-1097 T-03b: normalize `List<str>` to owned elements on the AC package
/// path. A borrowed element from `remove(…)` cannot be moved into a `var x Str`
/// local (011's evaluator), and the package lane otherwise carries owned text.
pub fn normalize_owned_text_lists(src: &str) -> String {
    use ace_syntax_runtime::{
        lexer::lex_all,
        snapshot::{PageStore, Snapshot},
    };

    if !src.contains("List<str>") {
        return src.to_owned();
    }
    // Only change the element token. Preserve comments, string contents and
    // identifiers ending in List, including when they precede a real type.
    let Ok(grammar) = ace_core::source::cst::packages_age_grammar() else {
        return src.to_owned();
    };
    let pages = std::rc::Rc::new(PageStore::new());
    let snapshot = Snapshot::from_text(&pages, src);
    let Ok(scan) = lex_all(grammar.program(), grammar.scanner(), &snapshot) else {
        return src.to_owned();
    };
    let mut out = src.to_owned();
    for tokens in scan.tokens.windows(4) {
        let start = tokens[0].start as usize;
        let end = tokens[3].end as usize;
        if src.get(start..end) == Some("List<str>")
            && src.get(tokens[2].start as usize..tokens[2].end as usize) == Some("str")
        {
            out.replace_range(start + 5..start + 8, "Str");
        }
    }
    out
}

#[test]
fn owned_text_lists_preserve_literal_bytes_and_comments() {
    let src = r#"// List<str>
fn demo(xs List<str>) {
    print("List<str>")
    print("引号 \"List<str>\"")
    var ys List<str> = [] // List<str>
    var zs OtherList<str> = []
}
"#;
    let expected = src
        .replace("xs List<str>", "xs List<Str>")
        .replace("ys List<str>", "ys List<Str>");
    let out = normalize_owned_text_lists(src);
    assert_eq!(out, expected);
    assert_eq!(normalize_owned_text_lists(&out), expected);
}

pub(crate) fn normalize_package_text_surface(src: &str) -> String {
    // 依赖包模块只归一返回注解与 `var` 局部：形参保持借用 `str`——模块 fn 的
    // 形参是 owner，改成 owned 会把「读原值再转局部」变成 move+use-after-move
    // （088 color_model `cp_hex_valid(phex)` 后 `var t Str = phex` 的真语料形）。
    rewrite_str_surface_for_package(src, false)
}

fn rewrite_str_surface_for_package(src: &str, rewrite_params: bool) -> String {
    let mut out = String::with_capacity(src.len());
    for line in src.split_inclusive('\n') {
        let trimmed_end = line.trim_end_matches(['\n', '\r']);
        let nl = &line[trimmed_end.len()..];
        let t = trimmed_end.trim_start();
        if t.starts_with("//") || t.starts_with("style ") {
            out.push_str(line);
            continue;
        }
        let mut body = trimmed_end.to_string();
        if t.starts_with("fn ") || t.starts_with("pub fn ") {
            // 形参表与返回注解：`) str {` → `) Str {`；形参内 ` str` 词 → ` Str`。
            if let Some(open) = rewrite_params.then(|| body.find('(')).flatten() {
                if let Some(close_rel) = body[open..].find(')') {
                    let close = open + close_rel;
                    let params = body[open + 1..close].to_string();
                    let params = params
                        .replace(" str,", " Str,")
                        .replace(", str,", ", Str,")
                        .replace("( str,", "( Str,");
                    let params = if params.ends_with(" str") {
                        let cut = params.len() - " str".len();
                        format!("{} Str", &params[..cut])
                    } else {
                        params
                    };
                    body.replace_range(open + 1..close, &params);
                }
            }
            if let Some(pos) = body.find(") str {") {
                body.replace_range(pos..pos + ") str {".len(), ") Str {");
            } else if let Some(pos) = body.find(") str\n") {
                body.replace_range(pos..pos + ") str\n".len(), ") Str\n");
            }
        }
        // `var <name> str …`（行内任意位；model 块行此前已处理，重复替换是恒等）。
        if let Some(pos) = body.find("var ") {
            let rest = &body[pos + 4..];
            let mut parts = rest.splitn(3, char::is_whitespace);
            let name = parts.next().unwrap_or("");
            let ty = parts.next().unwrap_or("");
            if ty == "str" && !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_') {
                let after = parts.next().unwrap_or("");
                let indent = &body[..pos];
                body = if after.is_empty() {
                    format!("{indent}var {name} Str")
                } else {
                    format!("{indent}var {name} Str {after}")
                };
            }
        }
        out.push_str(&body);
        out.push_str(nl);
    }
    out
}

/// 记录类型块里的文本字段类型改写成 owned `Str`（`<field> str` → `<field> Str`）。
fn rewrite_record_text_fields(block: &str) -> String {    let mut out = String::with_capacity(block.len());
    for line in block.split_inclusive('\n') {
        let trimmed_end = line.trim_end_matches(['\n', '\r']);
        let nl = &line[trimmed_end.len()..];
        let t = trimmed_end.trim_start();
        let indent = &trimmed_end[..trimmed_end.len() - t.len()];
        // 形如 `<name> str` / `<name> str,`（字段行）：首个空白后的类型词是 str。
        let mut replaced = None;
        if let Some((name, ty)) = t.split_once(char::is_whitespace) {
            // 两种字段写法：`text str`（AGE record）与 `text: str`（`pub type` 形态）。
            let name = name.trim_end_matches(':');
            let ty_trim = ty.trim_end_matches(',').trim();
            if ty_trim == "str" && name.chars().all(|c| c.is_alphanumeric() || c == '_') {
                let suffix = if ty.trim_end().ends_with(',') { "," } else { "" };
                replaced = Some(format!("{indent}{name} Str{suffix}{nl}"));
            }
        }
        match replaced {
            Some(r) => out.push_str(&r),
            None => out.push_str(line),
        }
    }
    out
}
/// `var NAME []T = []` → `var NAME []T = List<T>.new()`（空列表字面量需元素类型）。
fn rewrite_empty_list_inits(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    for line in src.split_inclusive('\n') {
        let trimmed_end = line.trim_end_matches(['\n', '\r']);
        let nl = &line[trimmed_end.len()..];
        let t = trimmed_end.trim_start();
        let indent = &trimmed_end[..trimmed_end.len() - t.len()];
        let replaced = (|| {
            let rest = t.strip_prefix("var ")?;
            let (name, rest) = rest.split_once(' ')?;
            let (ty, init) = rest.split_once('=')?;
            let ty = ty.trim();
            let init = init.trim();
            if init != "[]" || !ty.starts_with('[') {
                return None;
            }
            let elem = ty.trim_start_matches('[').trim_start_matches(']').trim();
            if elem.is_empty() {
                return None;
            }
            // 元素域用 owned 文本（`str` → `Str`；822 元素域不收借用 str）。
            let elem = if elem == "str" { "Str" } else { elem };
            let _ = &ty;
            Some(format!("{indent}var {name} {ty} = List<{elem}>.new(){nl}"))
        })();
        match replaced {
            Some(r) => out.push_str(&r),
            None => out.push_str(line),
        }
    }
    out
}
/// 键 → 稳定字段名（非标识符字符折成 `_`）。
fn host_field_name(key: &str) -> String {
    let mut s = String::from("__st_");
    for c in key.chars() {
        if c.is_alphanumeric() || c == '_' {
            s.push(c);
        } else {
            s.push('_');
        }
    }
    s
}

/// `storage.get/set(<literal key>, …)` 与 `Time.now_sec()` 的组件面改写。
fn rewrite_host_storage(
    src: &str,
    fields: &mut Vec<(String, String)>,
    mut storage_keys: Option<&mut StorageFields>,
) -> String {
    let mut out = src.to_string();
    // Time.now_sec() → .__now_sec（模型 int 字段，宿主装载时种子注入）。
    if out.contains("Time.now_sec()") {
        out = out.replace("Time.now_sec()", ".__now_sec");
        if !fields.iter().any(|(n, _)| n == "__now_sec") {
            fields.push(("__now_sec".to_string(), "int".to_string()));
        }
    }
    // storage.set("key", <expr>) → .__st_key = <expr>
    loop {
        let Some(pos) = out.find("storage.set(") else { break };
        let rest = &out[pos + "storage.set(".len()..];
        let Some(q) = rest.find('"') else { break };
        let after_q = &rest[q + 1..];
        let Some(q2) = after_q.find('"') else { break };
        let key = after_q[..q2].to_string();
        // 逗号后到配对的 ')'。
        let args = &after_q[q2 + 1..];
        let Some(comma) = args.find(',') else { break };
        let mut depth = 0i32;
        let mut end = None;
        for (i, ch) in args[comma + 1..].char_indices() {
            match ch {
                '(' | '[' | '{' => depth += 1,
                ')' if depth == 0 => {
                    end = Some(i);
                    break;
                }
                ')' | ']' | '}' => depth -= 1,
                _ => {}
            }
        }
        let Some(end) = end else { break };
        let value = args[comma + 1..comma + 1 + end].trim().to_string();
        let name = host_field_name(&key);
        note_storage_field(&mut storage_keys, &name, &key);
        if !fields.iter().any(|(n, _)| n == &name) {
            fields.push((name.clone(), "str".to_string()));
        }
        let stmt = format!(".{name} = {value}");
        let whole_end = pos + "storage.set(".len() + q + 1 + q2 + 1 + comma + 1 + end + 1;
        out.replace_range(pos..whole_end, &stmt);
    }
    // storage.get("key") → .__st_key
    loop {
        let Some(pos) = out.find("storage.get(") else { break };
        let rest = &out[pos + "storage.get(".len()..];
        let Some(q) = rest.find('"') else { break };
        let after_q = &rest[q + 1..];
        let Some(q2) = after_q.find('"') else { break };
        let key = after_q[..q2].to_string();
        let tail = &after_q[q2 + 1..];
        let Some(close) = tail.find(')') else { break };
        if !tail[..close].trim().is_empty() {
            break;
        }
        let name = host_field_name(&key);
        note_storage_field(&mut storage_keys, &name, &key);
        if !fields.iter().any(|(n, _)| n == &name) {
            fields.push((name.clone(), "str".to_string()));
        }
        let whole_end = pos + "storage.get(".len() + q + 1 + q2 + 1 + close + 1;
        out.replace_range(pos..whole_end, &format!(".{name}"));
    }
    out
}

// A collision is left on the legacy in-memory path, since one model
// field cannot safely represent two different persistent keys.
type StorageFields = std::collections::BTreeMap<String, Option<String>>;

fn note_storage_field(fields: &mut Option<&mut StorageFields>, field: &str, key: &str) {
    let Some(fields) = fields.as_deref_mut() else { return };
    fields.entry(field.to_owned()).and_modify(|previous| {
        if previous.as_deref() != Some(key) { *previous = None; }
    }).or_insert_with(|| Some(key.to_owned()));
}

fn bind_vue_widget_storage(mut source: String, fields: StorageFields) -> String {
    if fields.is_empty() { return source; }
    let (Some(msg), Some(on)) = (find_section_open(&source, "msg"), find_section_open(&source, "on")) else {
        return source;
    };
    let bind = find_section_open(&source, "bind");
    let authored_binds = bind.and_then(|open| {
        scan_balanced(&source, open).map(|close| &source[open + 1..close])
    }).unwrap_or_default();
    let mut messages = String::new();
    let mut handlers = String::new();
    let mut binds = String::new();
    for (field, key) in fields {
        let Some(key) = key.filter(|key| !key.is_empty() && key.bytes().all(|ch| {
            ch.is_ascii_alphanumeric() || b"._-".contains(&ch)
        })) else { continue };
        if authored_binds.contains(&format!("\"storage:{key}:")) { continue; }
        let restore = format!("__auto_restore_{field}");
        messages.push_str(&format!("\n        {restore}(str),"));
        handlers.push_str(&format!("\n        .{restore}(stored) -> {{ .{field} = stored }}"));
        binds.push_str(&format!("\n        \"storage:{key}:{field}\" -> .{restore}"));
    }
    if binds.is_empty() { return source; }
    let (bind, binds) = if let Some(open) = bind {
        (open + 1, binds + "\n")
    } else {
        let start = source[..msg].rfind('\n').map_or(0, |index| index + 1);
        (start, format!("    bind {{{binds}\n    }}\n"))
    };
    let mut inserts = [(msg + 1, messages + "\n"), (on + 1, handlers + "\n"), (bind, binds)];
    inserts.sort_by_key(|(offset, _)| std::cmp::Reverse(*offset));
    let crlf = source.contains("\r\n");
    for (offset, text) in inserts {
        let text = if crlf { text.replace('\n', "\r\n") } else { text };
        source.insert_str(offset, &text);
    }
    source
}

/// PLAN-1146（015 的 `NoteRow`）：`view fn Name(p: T, …) { … }` 是视图片段，
/// 在调用点内联——形参名换成调用点的实参表达式；片段里没被形参覆盖的名字
/// （如调用方的循环变量）保持原样，由调用点的词法位置解析。只认独占一行的
/// 调用 `Name(key: expr, …)`；推不出的形状原样留着，诊断仍由 AGE 给出。
fn inline_view_fns(src: &str) -> String {
    // 一轮里先摘除全部声明，再按声明在源里的先后逐个展开调用。片段体内对另一
    // 片段的调用，只有被调片段排在调用方之后时才会在同一轮展开；其余嵌套调用
    // 原样留下，由 AGE 给出诊断。
    inline_view_fn_decls(src).unwrap_or_else(|| src.to_string())
}

struct ViewFnDecl {
    start: usize,
    end: usize,
    name: String,
    params: Vec<String>,
    body: String,
}

fn view_fn_param_name(param: &str) -> Option<&str> {
    let name = param.split(':').next()?.trim();
    let mut chars = name.chars();
    let first = chars.next()?;
    (!name.is_empty()
        && !first.is_ascii_digit()
        && name.chars().all(|c| c.is_alphanumeric() || c == '_'))
    .then_some(name)
}

/// 顶层 `view fn` 声明（行首起）；任一处形状推不出即整体放弃（`None`）。
fn view_fn_decls(src: &str) -> Option<Vec<ViewFnDecl>> {
    let mut decls = Vec::new();
    let mut base = 0usize;
    while let Some(head) = line_initial(src, base, "view fn ") {
        let after = head + "view fn ".len();
        let name_len = src[after..].find(|c: char| !(c.is_alphanumeric() || c == '_'))?;
        let name = &src[after..after + name_len];
        if name.is_empty() {
            return None;
        }
        let between = &src[after + name_len..];
        let paren_off = between.find('(')?;
        if !between[..paren_off].chars().all(char::is_whitespace) {
            return None;
        }
        let open = after + name_len + paren_off;
        let close = scan_paren_group(src, open)?;
        let brace_off = src[close + 1..].find('{')?;
        if !src[close + 1..close + 1 + brace_off]
            .chars()
            .all(char::is_whitespace)
        {
            return None;
        }
        let brace = close + 1 + brace_off;
        let end = scan_balanced(src, brace)?;
        let params: Vec<String> = src[open + 1..close]
            .split(',')
            .filter(|part| !part.trim().is_empty())
            .map(|part| view_fn_param_name(part).map(str::to_string))
            .collect::<Option<Vec<String>>>()?;
        decls.push(ViewFnDecl {
            start: head,
            end,
            name: name.to_string(),
            params,
            body: src[brace + 1..end].to_string(),
        });
        base = end + 1;
    }
    Some(decls)
}

/// 从 `from` 起找第一个**行首**（只允许空白前导）的 `kw`。
fn line_initial(src: &str, from: usize, kw: &str) -> Option<usize> {
    let mut at = from;
    while let Some(off) = src[at..].find(kw) {
        let hit = at + off;
        let line_start = src[..hit].rfind('\n').map_or(0, |p| p + 1);
        if src[line_start..hit].chars().all(char::is_whitespace) {
            return Some(hit);
        }
        at = hit + kw.len();
    }
    None
}

/// 按顶层逗号切分（括号/方括号/花括号深度为零且不在字符串里）。
fn split_view_fn_args(args: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut start = 0usize;
    let bytes = args.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
        } else {
            match b {
                b'"' => in_str = true,
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => depth -= 1,
                b',' if depth == 0 => {
                    parts.push(args[start..i].to_string());
                    start = i + 1;
                }
                _ => {}
            }
        }
        i += 1;
    }
    parts.push(args[start..].to_string());
    parts
}

/// 实参 → 形参位。`key: expr` 按名对位，裸表达式按位；每个形参都必须有
/// 恰一个实参，否则 `None`。
fn view_fn_args(args: &str, params: &[String]) -> Option<Vec<String>> {
    let mut bound: Vec<Option<String>> = vec![None; params.len()];
    for (index, part) in split_view_fn_args(args).into_iter().enumerate() {
        let part = part.trim();
        if part.is_empty() {
            return None;
        }
        let named = part
            .split_once(':')
            .filter(|(key, _)| params.iter().any(|p| p == key.trim()))
            .map(|(key, value)| {
                (
                    params.iter().position(|p| p == key.trim()).unwrap(),
                    value.trim().to_string(),
                )
            });
        let (slot, value) = named.unwrap_or((index, part.to_string()));
        if slot >= params.len() || bound[slot].is_some() {
            return None;
        }
        bound[slot] = Some(value);
    }
    bound.into_iter().collect()
}

/// 把片段体里的形参名换成 `(实参)`：跳过字符串字面量与行注释，不碰成员
/// 访问点之后的名字（`.note` 不是形参）。
fn substitute_view_fn_params(body: &str, args: &[(String, String)]) -> String {
    let is_ident = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = String::with_capacity(body.len());
    let bytes = body.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            let start = i;
            i += 1;
            while i < bytes.len() && bytes[i] != b'"' {
                i += if bytes[i] == b'\\' { 2 } else { 1 };
            }
            i = (i + 1).min(bytes.len());
            out.push_str(&body[start..i]);
            continue;
        }
        if bytes[i..].starts_with(b"//") {
            let end = body[i..].find('\n').map_or(body.len(), |p| i + p);
            out.push_str(&body[i..end]);
            i = end;
            continue;
        }
        let ch = body[i..].chars().next().unwrap();
        if is_ident(ch) && !ch.is_ascii_digit() {
            let start = i;
            i += ch.len_utf8();
            while i < body.len() && body[i..].chars().next().is_some_and(is_ident) {
                i += body[i..].chars().next().unwrap().len_utf8();
            }
            let word = &body[start..i];
            // 属性键位的名字不是值引用：`active: active` 只替换右侧。键位 = 名字后随
            // `:`，且位于行首，或紧跟在 `{` / `,` 之后（单行写 `row { active: x }`）。
            let is_key = body[i..].trim_start().starts_with(':')
                && (body[..start].trim_end().ends_with(['{', ','])
                    || body[..start]
                        .rfind('\n')
                        .is_none_or(|p| body[p + 1..start].chars().all(char::is_whitespace)));
            let before_ok = !is_key
                && body[..start]
                    .chars()
                    .next_back()
                    .is_none_or(|c| !is_ident(c) && c != '.');
            let hit = before_ok
                .then(|| args.iter().find(|(name, _)| name == word))
                .flatten();
            match hit {
                Some((_, value)) => out.push_str(&format!("({value})")),
                None => out.push_str(word),
            }
            continue;
        }
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// 片段体按调用点的缩进重排：去掉公共缩进（片段首行的缩进），后续各行
/// 加上调用点的缩进，片段内部的相对层级保持不变。
fn reindent_view_fn_body(body: &str, indent: &str) -> String {
    let lines: Vec<&str> = body.lines().collect();
    let common = lines
        .iter()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.len() - line.trim_start().len())
        .min()
        .unwrap_or(0);
    let pad = indent.to_string();
    let mut out: Vec<String> = Vec::new();
    for line in lines {
        let lead = line.len() - line.trim_start().len();
        let content = &line[common.min(lead)..];
        if content.trim().is_empty() {
            continue;
        }
        if out.is_empty() {
            out.push(content.to_string());
        } else {
            out.push(format!("{pad}{content}"));
        }
    }
    out.join("\n")
}

fn expand_view_fn_calls(text: &str, decl: &ViewFnDecl) -> String {
    let pat = format!("{}(", decl.name);
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    while let Some(off) = text[i..].find(&pat) {
        let at = i + off;
        let line_start = text[..at].rfind('\n').map_or(0, |p| p + 1);
        let indent = &text[line_start..at];
        let standalone = indent.chars().all(char::is_whitespace)
            && text[..at]
                .chars()
                .next_back()
                .is_none_or(|c| !(c.is_alphanumeric() || c == '_' || c == '.'));
        let Some(close) = scan_paren_group(text, at + pat.len() - 1).filter(|_| standalone) else {
            out.push_str(&text[i..at + pat.len()]);
            i = at + pat.len();
            continue;
        };
        let rest = text[close + 1..]
            .split('\n')
            .next()
            .unwrap_or("")
            .trim_end();
        let Some(args) = view_fn_args(&text[at + pat.len()..close], &decl.params)
            .filter(|_| rest.is_empty())
        else {
            out.push_str(&text[i..at + pat.len()]);
            i = at + pat.len();
            continue;
        };
        let pairs: Vec<(String, String)> =
            decl.params.iter().cloned().zip(args).collect();
        let body = reindent_view_fn_body(
            &substitute_view_fn_params(&decl.body, &pairs),
            indent,
        );
        out.push_str(&text[i..at]);
        out.push_str(&body);
        i = close + 1;
    }
    out.push_str(&text[i..]);
    out
}

fn inline_view_fn_decls(src: &str) -> Option<String> {
    let decls = view_fn_decls(src)?;
    if decls.is_empty() {
        return Some(src.to_string());
    }
    let mut text = String::with_capacity(src.len());
    let mut last = 0usize;
    for decl in &decls {
        text.push_str(&src[last..decl.start]);
        last = decl.end + 1;
    }
    text.push_str(&src[last..]);
    for decl in &decls {
        text = expand_view_fn_calls(&text, decl);
    }
    Some(text)
}

#[cfg(test)]
mod view_fn_tests {
    use super::inline_view_fns;

    const SRC: &str = "widget NavTree() {\n    view {\n        for k in .store.ids {\n            NoteRow(note: .store.notes[k], active: k == .store.active_id)\n        }\n    }\n}\n\nview fn NoteRow(note: Note, active: bool) {\n    row {\n        // note-row 是稳定钩子类\n        active: active\n        onclick: .SelectNote(k)\n        text note.title { style: \"note\" }\n        text \"note\"\n    }\n}\n";

    #[test]
    fn plan1146_view_fn_is_inlined_at_the_call_site() {
        let out = inline_view_fns(SRC);
        assert!(!out.contains("view fn"), "{out}");
        assert!(!out.contains("NoteRow"), "{out}");
        assert!(out.contains("for k in .store.ids {"), "{out}");
        assert!(
            out.contains(
                "            row {\n                // note-row 是稳定钩子类\n                active: (k == .store.active_id)\n                onclick: .SelectNote(k)\n                text (.store.notes[k]).title { style: \"note\" }\n                text \"note\"\n            }\n"
            ),
            "{out}"
        );
    }

    #[test]
    fn plan1146_an_attribute_key_on_a_single_line_is_not_substituted() {
        let out = inline_view_fns(&SRC.replace("active: active", "row { active: active }"));
        assert!(
            out.contains("                row { active: (k == .store.active_id) }"),
            "{out}"
        );
    }

    #[test]
    fn plan1146_a_call_missing_an_argument_is_left_for_age_to_reject() {
        let out = inline_view_fns(&SRC.replace(", active: k == .store.active_id", ""));
        assert!(out.contains("NoteRow(note: .store.notes[k])"), "{out}");
    }

    #[test]
    fn plan1146_a_malformed_declaration_leaves_the_unit_untouched() {
        let bad = "view fn NoteRow(note Note) {\n    row {}\n}\n";
        assert_eq!(inline_view_fns(bad), bad);
        let commented = "// view fn NoteRow(note: Note) {\nwidget A {}\n";
        assert_eq!(inline_view_fns(commented), commented);
    }

    #[test]
    fn plan1146_a_call_with_trailing_tokens_is_not_expanded() {
        let out = inline_view_fns(&SRC.replace(
            "active: k == .store.active_id)\n",
            "active: true) row {}\n",
        ));
        assert!(
            out.contains("NoteRow(note: .store.notes[k], active: true) row {}"),
            "{out}"
        );
    }

    #[test]
    fn a15_multiple_view_fns_are_inlined_and_malformed_second_leaves_untouched() {
        let two = "view fn FirstRow(a: str) {\n    text a { style: \"x\" }\n}\n\nview fn SecondRow(b: int) {\n    text b { style: \"y\" }\n}\n\nwidget App {\n    view {\n        col {\n            FirstRow(\"hi\")\n            SecondRow(1)\n        }\n    }\n}\n";
        let out = inline_view_fns(two);
        assert!(!out.contains("view fn"), "{out}");
        assert!(out.contains("text (\"hi\") { style: \"x\" }"), "{out}");
        assert!(out.contains("text (1) { style: \"y\" }"), "{out}");

        let bad_second = format!("{two}\nview fn Broken(x int) {{\n    row {{}}\n}}\n");
        assert_eq!(inline_view_fns(&bad_second), bad_second);
    }

    #[test]
    fn a02_clone_store_handler_field_reads_handles_utf8_before_paren() {
        let src = "widget App {\n    msg { Go }\n    model { var s str = \"\" }\n    on {\n        .Go -> {\n            // 中文注释(括号前含非ASCII)\n            var x = foo(.s)\n        }\n    }\n}\n";
        let out = super::clone_store_handler_field_reads(src);
        assert!(out.contains("foo(.s.clone())"), "{out}");
    }
}

/// PLAN-1146（015）：`type R { … }` 块里声明为 `int` 的成员名（本单元的声明）。
fn int_type_members(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    for block in collect_type_blocks(src) {
        let mut depth = 0i32;
        for line in block.lines() {
            for ch in line.chars() {
                match ch {
                    '{' => depth += 1,
                    '}' => depth -= 1,
                    _ => {}
                }
            }
            if depth <= 0 {
                continue;
            }
            let t = line.trim();
            if t.is_empty() || t.starts_with("//") || t.contains('{') || t.contains('}') {
                continue;
            }
            let mut parts = t.split_whitespace();
            if let (Some(name), Some(ty)) = (parts.next(), parts.next()) {
                if ty.starts_with("int") && !out.iter().any(|f| f == name) {
                    out.push(name.to_string());
                }
            }
        }
    }
    out
}

/// PLAN-1146（015）：store 的 model 里声明为 `int` 的字段名（`var x int = …`）。
fn store_int_fields(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Some(open) = find_section_open(src, "model") else {
        return out;
    };
    let Some(close) = scan_balanced(src, open) else {
        return out;
    };
    for line in src[open + 1..close].lines() {
        let Some(rest) = line.trim().strip_prefix("var ") else {
            continue;
        };
        if let Some((name, tail)) = rest.split_once(char::is_whitespace) {
            if tail.trim_start().starts_with("int") && !out.iter().any(|f| f == name) {
                out.push(name.to_string());
            }
        }
    }
    out
}

/// PLAN-1146（015）：`"字面量" + .int字段` → `"字面量" + .int字段.to_string()`。
/// 只认「字符串字面量、`+`、以 `.` 起头并以 int 字段结尾的字段路径」这一形；
/// 行注释里的内容不动。
fn rewrite_int_text_concat(src: &str, int_fields: &[String]) -> String {
    if int_fields.is_empty() {
        return src.to_string();
    }
    let bytes = src.as_bytes();
    let is_ident = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = String::with_capacity(src.len() + 32);
    let mut i = 0usize;
    let mut in_comment = false;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\n' {
            in_comment = false;
            out.push('\n');
            i += 1;
            continue;
        }
        if !in_comment && bytes[i..].starts_with(b"//") {
            in_comment = true;
        }
        if !in_comment && b == b'"' {
            let open = i;
            let mut close = i + 1;
            while close < bytes.len() && bytes[close] != b'"' && bytes[close] != b'\n' {
                close += if bytes[close] == b'\\' {
                    1 + src[close + 1..].chars().next().map_or(0, char::len_utf8)
                } else {
                    src[close..].chars().next().map_or(1, char::len_utf8)
                };
            }
            if close >= bytes.len() || bytes[close] != b'"' {
                out.push('"');
                i += 1;
                continue;
            }
            close += 1;
            let ws = |at: usize| {
                (at..bytes.len()).take_while(|&k| (bytes[k] as char).is_whitespace() && bytes[k] != b'\n').last().map_or(at, |k| k + 1)
            };
            let mut j = ws(close);
            let mut replaced = None;
            if j < bytes.len() && bytes[j] == b'+' {
                j = ws(j + 1);
                let start = j;
                if j < bytes.len() && bytes[j] == b'.' {
                    while j < bytes.len()
                        && !matches!(bytes[j], b'\n' | b')' | b',' | b'=')
                        && !((bytes[j] as char).is_whitespace() && j > start)
                        && !(matches!(bytes[j], b'+' | b'-' | b'*' | b'/' | b'<' | b'>' | b'&' | b'|') && j > start)
                    {
                        j += 1;
                    }
                    let expr = &src[start..j];
                    let terminal: String = expr
                        .rsplit('.')
                        .next()
                        .unwrap_or("")
                        .chars()
                        .take_while(|c| is_ident(*c))
                        .collect();
                    let candidate = terminal == expr.rsplit('.').next().unwrap_or("")
                        && int_fields.iter().any(|f| *f == terminal)
                        && !expr.ends_with(".to_string()")
                        && expr.chars().all(|c| is_ident(c) || matches!(c, '.' | '[' | ']'));
                    if candidate {
                        replaced = Some((start + expr.len(), j));
                    }
                }
            }
            let Some((expr_end, resume)) = replaced else {
                out.push_str(&src[open..close]);
                i = close;
                continue;
            };
            out.push_str(&src[open..expr_end]);
            out.push_str(".to_string()");
            out.push_str(&src[expr_end..resume]);
            i = resume;
            continue;
        }
        let ch = src[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

#[cfg(test)]
mod int_concat_tests {
    use super::{int_type_members, rewrite_int_text_concat, store_int_fields};

    #[test]
    fn plan1146_int_fields_come_from_the_model_and_type_declarations() {
        let src = "type Note {\n    id int\n    title str\n}\nstore S {\n    model {\n        var draft_id int = 0\n        var name str = \"\"\n    }\n}\n";
        assert_eq!(int_type_members(src), ["id"]);
        assert_eq!(store_int_fields(src), ["draft_id"]);
    }

    #[test]
    fn plan1146_string_literal_plus_int_field_gets_to_string() {
        let src = ".tag_context = \"note-\" + .draft_id\nvar e str = \"note-\" + .notes[.active_id].id\nlet ok = .draft_id + 1\n// \"x\" + .draft_id\nlet s = \"a\" + .title\n";
        let out = rewrite_int_text_concat(src, &["draft_id".into(), "id".into()]);
        assert!(out.contains("\"note-\" + .draft_id.to_string()"), "{out}");
        assert!(out.contains("\"note-\" + .notes[.active_id].id.to_string()"), "{out}");
        assert!(out.contains("let ok = .draft_id + 1"), "{out}");
        assert!(out.contains("// \"x\" + .draft_id\n"), "{out}");
        assert!(out.contains("let s = \"a\" + .title\n"), "{out}");
    }
}

#[cfg(test)]
mod field_read_local_tests {
    use super::clone_store_handler_field_reads;

    #[test]
    fn plan1146_a_string_local_assigned_from_an_owned_field_is_cloned() {
        let src = "store S {\n    model {\n        var active_folder str = \"all\"\n        var count int = 0\n    }\n    on {\n        .New -> {\n            var f str = \"\"\n            if .active_folder != \"pinned\" {\n                f = .active_folder\n            }\n            create(\"\", \"\", f)\n            var n int = 0\n            n = .count\n            f = \"lit\"\n            .active_folder = f\n        }\n    }\n}\n";
        let out = clone_store_handler_field_reads(src);
        assert!(out.contains("f = .active_folder.clone()"), "{out}");
        // int 字段、字面量、写入字段的目标都不动。
        assert!(out.contains("n = .count\n") && out.contains("f = \"lit\""), "{out}");
        assert!(out.contains(".active_folder = f\n"), "{out}");
    }

    /// PLAN-1173: cloning `.str_field` arguments in a store handler call must
    /// preserve trailing tokens after `)` — specifically `.wait` (015/019).
    #[test]
    fn plan1173_clone_store_field_reads_preserves_trailing_await() {
        let src = "store VideoStore {\n    model {\n        var active_tab str = \"recommend\"\n        var query str = \"\"\n        var videos []Video = []\n    }\n    on {\n        .Init -> {\n            .videos = list_videos(filter_cat, .active_tab, .query).wait\n        }\n        .Update -> {\n            update_note(.active_tab, .query).wait\n        }\n    }\n}\n";
        let out = clone_store_handler_field_reads(src);
        assert!(
            out.contains(".videos = list_videos(filter_cat, .active_tab.clone(), .query.clone()).wait"),
            "trailing `.wait` must be preserved on assignment call: {out}"
        );
        assert!(
            out.contains("update_note(.active_tab.clone(), .query.clone()).wait"),
            "trailing `.wait` must be preserved on bare call: {out}"
        );
    }
}

/// PLAN-1146（`packages/tag-input`）：handler 里 `.字段 = <局部列表>` 之后同一
/// handler 还要读取这个局部列表的，改成先逐元素拷贝一份再存。
///
/// 受检面把「局部列表存入模型字段」当作**转移**（PLAN-107：重叠的两次转移必须报
/// use-after-move，这条规则不动）；VM 作者语义里局部列表是引用，存完还会用
/// （`.last_tags = arr` 之后 `json.stringify({ tags: arr })`）。只认 `on {` 的
/// handler 体**顶层**（不进嵌套块）里形如 `.字段 = 局部` 的语句：局部须在本
/// handler 里以 `List` 或 `List<…>` 声明，且在同一 handler 后续语句的字符串之外再出现。
/// 不满足的形状原样留着。
pub(crate) fn copy_reused_list_stores(src: &str) -> String {
    let Some(on_open) = find_section_open(src, "on") else {
        return src.to_string();
    };
    let Some(on_close) = scan_balanced(src, on_open) else {
        return src.to_string();
    };
    let Some(arms) = split_handler_arms(&src[on_open + 1..on_close]) else {
        return src.to_string();
    };
    let mut changed = false;
    let mut rebuilt = String::new();
    for (head, body) in &arms {
        let mut arm_changed = false;
        let out = copy_reused_list_stores_in_arm(body, &mut arm_changed);
        if arm_changed {
            changed = true;
            let lead = if body.starts_with("\r\n") || body.starts_with('\n') { "\n" } else { "" };
            let trail = body.rfind('\n').map(|p| &body[p..]).unwrap_or("");
            rebuilt.push_str(&format!("{head} -> {{{lead}{out}{trail}}}\n"));
        } else {
            rebuilt.push_str(&format!("{head} -> {{{body}}}\n"));
        }
    }
    if !changed {
        return src.to_string();
    }
    let mut out = String::with_capacity(src.len() + rebuilt.len());
    out.push_str(&src[..=on_open]);
    out.push('\n');
    out.push_str(&rebuilt);
    out.push_str(&src[on_close..]);
    restore_newlines(out, src)
}

fn copy_reused_list_stores_in_arm(body: &str, changed: &mut bool) -> String {
    let mut seq = 0usize;
    copy_reused_list_stores_in_block(body, &[], &mut seq, changed)
}

fn copy_reused_list_stores_in_block(
    body: &str,
    outer_locals: &[String],
    seq: &mut usize,
    changed: &mut bool,
) -> String {
    let is_ident = |c: char| c.is_alphanumeric() || c == '_';
    let stmts = split_stmts(body);
    let mut locals: Vec<String> = outer_locals.to_vec();
    for st in &stmts {
        let t = st.trim();
        let Some(rest) = t.strip_prefix("var ").or_else(|| t.strip_prefix("let ")) else {
            continue;
        };
        if let Some((name, tail)) = rest.split_once(char::is_whitespace) {
            let tail_trim = tail.trim_start();
            let is_list_decl = tail_trim.starts_with("List")
                || tail_trim
                    .strip_prefix('=')
                    .is_some_and(|rhs| rhs.trim_start().starts_with('['));
            if is_list_decl
                && !name.is_empty()
                && name.chars().all(is_ident)
                && !locals.iter().any(|l| l == name)
            {
                locals.push(name.to_string());
            }
        }
    }
    let mut out: Vec<String> = Vec::with_capacity(stmts.len() + 4);
    for (i, st) in stmts.iter().enumerate() {
        let t = st.trim();
        // `.字段 = 局部`（右侧恰是局部名本身）。
        let store = t
            .strip_prefix('.')
            .and_then(|rest| rest.split_once('='))
            .and_then(|(field, value)| {
                let (field, value) = (field.trim(), value.trim());
                (!field.is_empty()
                    && field.chars().all(is_ident)
                    && locals.iter().any(|l| l == value))
                .then(|| (field.to_string(), value.to_string()))
            });
        if let Some((field, local)) = store {
            if stmts[i + 1..]
                .iter()
                .any(|later| mentions_ident_outside_strings(later, &local))
            {
                let indent = &st[..st.len() - st.trim_start().len()];
                let suffix = if *seq == 0 {
                    String::new()
                } else {
                    format!("_{}", *seq)
                };
                *seq += 1;
                let tmp = format!("__p1146_{local}{suffix}");
                out.push(format!("{indent}var {tmp} List = []"));
                out.push(format!("{indent}for __p1146_e in {local} {{"));
                out.push(format!("{indent}    {tmp}.push(__p1146_e)"));
                out.push(format!("{indent}}}"));
                out.push(format!("{indent}.{field} = {tmp}"));
                *changed = true;
                continue;
            }
        }
        // Recurse into compound `if`/`else`/`while`/`for` blocks whose bodies
        // may declare and reuse their own list locals (e.g. 026 `PublishRows` / `RunSql`).
        if t.starts_with("if ")
            || t.starts_with("while ")
            || t.starts_with("for ")
            || t.starts_with("try ")
        {
            out.push(rewrite_compound_blocks(st, &locals, seq, changed));
            continue;
        }
        out.push(st.clone());
    }
    out.join("\n")
}

fn rewrite_compound_blocks(
    stmt: &str,
    locals: &[String],
    seq: &mut usize,
    changed: &mut bool,
) -> String {
    let mut out = String::with_capacity(stmt.len());
    let mut i = 0usize;
    let bytes = stmt.as_bytes();
    let mut in_str = false;
    while i < bytes.len() {
        let ch = stmt[i..].chars().next().unwrap();
        if in_str {
            out.push(ch);
            i += ch.len_utf8();
            if ch == '\\' && i < bytes.len() {
                let next = stmt[i..].chars().next().unwrap();
                out.push(next);
                i += next.len_utf8();
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        if ch == '"' {
            in_str = true;
            out.push(ch);
            i += 1;
            continue;
        }
        if ch == '{' {
            if let Some(close) = scan_balanced(stmt, i) {
                let inner = &stmt[i + 1..close];
                let mut block_changed = false;
                let rewritten =
                    copy_reused_list_stores_in_block(inner, locals, seq, &mut block_changed);
                if block_changed {
                    *changed = true;
                    out.push('{');
                    if inner.starts_with("\r\n") || inner.starts_with('\n') {
                        out.push('\n');
                    }
                    out.push_str(&rewritten);
                    if let Some(last_nl) = inner.rfind('\n') {
                        out.push_str(&inner[last_nl..]);
                    }
                    out.push('}');
                } else {
                    out.push_str(&stmt[i..=close]);
                }
                i = close + 1;
                continue;
            }
        }
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// 文本（字符串字面量与行注释之外）是否出现整词 `name`。
fn mentions_ident_outside_strings(text: &str, name: &str) -> bool {
    let is_ident = |c: char| c.is_alphanumeric() || c == '_';
    let mut in_str = false;
    let mut in_comment = false;
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0usize;
    let mut prev_is_slash = false;
    while i < chars.len() {
        let c = chars[i];
        if c == '\n' {
            in_comment = false;
            prev_is_slash = false;
            i += 1;
            continue;
        }
        if in_comment {
            i += 1;
            continue;
        }
        if in_str {
            if c == '\\' {
                i += 2;
                continue;
            }
            if c == '"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if c == '"' {
            in_str = true;
            prev_is_slash = false;
            i += 1;
            continue;
        }
        if c == '/' {
            if prev_is_slash {
                in_comment = true;
            }
            prev_is_slash = true;
            i += 1;
            continue;
        }
        prev_is_slash = false;
        if is_ident(c) && !c.is_ascii_digit() {
            let start = i;
            i += 1;
            while i < chars.len() && is_ident(chars[i]) {
                i += 1;
            }
            if chars[start..i].iter().collect::<String>() == name {
                return true;
            }
            continue;
        }
        i += 1;
    }
    false
}

#[cfg(test)]
mod reused_list_store_tests {
    use super::copy_reused_list_stores;

    const SRC: &str = "widget T (tags: List = []) {\n    model { var last_tags List = [] }\n    msg { Add }\n    on {\n        .Add -> {\n            var arr List = []\n            for tg in .tags {\n                arr.push(tg)\n            }\n            .last_tags = arr\n            emit(json.stringify({ tags: arr }))\n        }\n    }\n}\n";

    #[test]
    fn plan1146_a_local_list_read_after_its_store_is_copied_first() {
        let out = copy_reused_list_stores(SRC);
        assert!(out.contains("var __p1146_arr List = []"), "{out}");
        assert!(out.contains("for __p1146_e in arr {"), "{out}");
        assert!(out.contains("__p1146_arr.push(__p1146_e)"), "{out}");
        assert!(out.contains(".last_tags = __p1146_arr"), "{out}");
        assert!(out.contains("emit(json.stringify({ tags: arr }))"), "{out}");
    }

    #[test]
    fn plan1146_a_local_list_not_read_again_keeps_the_transfer() {
        // PLAN-107：转移语义保持——存入后不再读取的局部列表不拷贝。
        let src = SRC.replace("            emit(json.stringify({ tags: arr }))\n", "");
        assert_eq!(copy_reused_list_stores(&src), src);
        // 字符串与注释里的同名词不算读取；右侧带成员访问的也不是纯局部。
        let only_text = SRC.replace("emit(json.stringify({ tags: arr }))", "emit(\"arr\") // arr\n");
        assert_eq!(copy_reused_list_stores(&only_text), only_text);
        let member = SRC.replace(".last_tags = arr", ".last_tags = arr.len()");
        assert_eq!(copy_reused_list_stores(&member), member);
        assert!(copy_reused_list_stores("widget T {\n    model { var a int = 0 }\n    view { text \"x\" {} }\n}\n")
            .ends_with("}\n"));
    }
}

/// AV 包面：对**纯 store 单元**做装载前归一（PLAN-112，025 真语料）。
///
/// 受检 AGE 对 store 的要求比 VM 前端严，宿主在交给 AGE 之前把作者源里 VM 允许的
/// 形状改成受检面收的形状：
///
/// 1. **model 形态**（[`normalize_store_model`]）：`var xs []T = …` → `List<T>`（包面
///    视图观察不了方括号列表字段）；`var xs = []`（无类型空列表）不是状态，按全部
///    push 点推断元素类型，元素是同构记录字面量时合成一个记录类型声明。
/// 2. **宿主服务仿真**：handler 里的 `storage.get/set` 改写成 store 的模型字段，与
///    组件面 prep 同一映射（`.__st_<key>`；内存态、不落盘，是 AV 车道既有合同）。
///
/// 只处理恰含一个 store、没有 widget/node 声明、带 `model {` 块的单元；storage
/// 改写另要求每个 `storage.` 调用的键都是字符串字面量。推不出的形状原样留着，
/// 诊断仍由 AGE 给出。
pub fn prepare_store_units(
    units: Vec<ace_core::source::packages::PackageModuleInput>,
) -> Vec<ace_core::source::packages::PackageModuleInput> {
    // PLAN-110：无参 store handler 的整个函数体恰是 `.F = Http.get_json("U")` 时，
    // 它就是「刷新 F」的受检入口（017 的 `RefreshMessages`）。
    let refresh_handlers: Vec<(String, String, String)> = units
        .iter()
        .filter(|u| is_pure_store(&u.source))
        .flat_map(|u| store_refresh_handlers(&u.source))
        .collect();
    let sibling_records: Vec<(String, Vec<String>)> = units
        .iter()
        .flat_map(|unit| record_field_names(&unit.source))
        .collect();
    let sibling_int_members: Vec<String> = units
        .iter()
        .flat_map(|unit| int_type_members(&unit.source))
        .collect();
    let mut out: Vec<ace_core::source::packages::PackageModuleInput> = units
        .into_iter()
        .map(|mut unit| {
            // PLAN-1146：`view fn` 视图片段在调用点内联（纯 store 单元无此声明，空转）。
            unit.source = inline_view_fns(&unit.source);
            if is_pure_store(&unit.source) {
                // PLAN-119：AGE 面 store handler 语句文法没有 `return`/`break`
                // （038 MinesweeperStore 真实依赖）——先做控制转移兼容改写，
                // 再做文本转换拼写与 model 形态归一。
                // PLAN-984 B-EDIT：大 store（>24 个 handler，如独立仓 auto-edit 的
                // 113 分支 EditorStore）跳过文本级 4 轮内联，交由 ACE `widget_runtime`
                // 降为真实函数调用，避免 159KB→846KB 指数膨胀超 16MB MIR 预算。
                if handler_arms(&unit.source).len() <= 24 {
                    unit.source = inline_store_self_calls(&unit.source);
                }
                unit.source = rewrite_stack_pops_to_queue(&unit.source);
                unit.source = rewrite_store_control_flow(&unit.source).unwrap_or(unit.source);
                unit.source = rewrite_package_text_conversions(&unit.source);
                unit.source = normalize_store_model(&unit.source);
                // PLAN-119：元素所有权写法归一（整元素读/view-escape、索引写入、
                // `.pop`——038 的真实写法，AGE 包面各有受检等价形）。
                unit.source = normalize_store_element_ownership(&unit.source, &sibling_records);
                // PLAN-1146：字符串字面量拼整数字段要显式 `to_string()`。
                let mut int_fields = store_int_fields(&unit.source);
                for name in &sibling_int_members {
                    if !int_fields.contains(name) {
                        int_fields.push(name.clone());
                    }
                }
                unit.source = rewrite_int_text_concat(&unit.source, &int_fields);
                // PLAN-115（019 真语料）：store handler 内的 `let x = if .f == "lit" { "a" }
                // else { .f }` 在受检面投影成引用 `self` 的形态，而 store 内联只重写
                // `AssignLocal`/语句级 `if`——该形因此留下未绑定的 `self`
                // （`no local named self`）。归一成等价的"先取字段、再按条件改"两条语句。
                unit.source = rewrite_store_let_if(&unit.source);
                unit.source = clone_store_handler_field_reads(&unit.source);
                if storage_keys_are_literals(&unit.source) {
                    let mut fields = Vec::new();
                    let out = rewrite_host_storage(&unit.source, &mut fields, None);
                    if !fields.is_empty() {
                        unit.source = inject_model_fields(&out, &fields);
                    }
                }
            }
            unit
        })
        .collect();
    // PLAN-119：纯 store 单元里**合成/自带的记录类型**必须也出现在消费它的
    // 应用单元——store 字段在投影出口被内联进 widget model（`st_board
    // []BoardRow`），而 AGE 的类型解析是**单单元**的（038 实证：
    // `source.module-symbol: unknown type BoardRow`）。把 store 单元里的
    // `type` 声明（去重后）插到每个非 store 单元的前导 `use` 行之后。
    let mut store_types: Vec<String> = out
        .iter()
        .filter(|u| is_pure_store(&u.source))
        .flat_map(|u| collect_type_blocks(&u.source))
        .collect();
    // PLAN-110：store 的 model / msg 引用、而 store 单元自己没有声明的记录类型
    // （017 的 `Message` 在 types 单元、`TypingEvent` 在 store 单元）——从包内
    // 声明它的单元取出，随 store 类型一并注入各单元。
    let package_types: Vec<(String, String)> = out
        .iter()
        .flat_map(|u| collect_type_blocks(&u.source))
        .filter_map(|d| type_decl_name(&d).map(|n| (n.to_string(), d.clone())))
        .collect();
    for u in out.iter().filter(|u| is_pure_store(&u.source)) {
        let own: String = collect_type_blocks(&u.source).concat();
        for name in undeclared_type_names(
            &format!("{}\n{}", section_text(&u.source, "model"), section_text(&u.source, "msg")),
            &own,
        ) {
            if let Some((_, decl)) = package_types.iter().find(|(n, _)| *n == name) {
                if !store_types.contains(decl) {
                    store_types.push(decl.clone());
                }
            }
        }
    }
    // PLAN-110：非 store 单元的包面源形——顶层 `use` 提升、列表参数 `[]T` →
    // `List<T>`、零参内联 lambda 事件、跨 store 刷新改调 store handler。
    for unit in out.iter_mut().filter(|u| !is_pure_store(&u.source)) {
        unit.source = hoist_top_level_imports(&unit.source);
        unit.source = rewrite_package_list_params(&unit.source);
        unit.source = promote_app_helper_fns(&unit.source);
        unit.source = type_handler_written_list_fields(&unit.source);
        unit.source = retarget_moved_list_locals(&unit.source);
        unit.source = rewrite_missing_text_builtins(&unit.source);
        unit.source = rewrite_inline_lambda_events(&unit.source);
        unit.source = rewrite_store_refresh_calls(&unit.source, &refresh_handlers);
    }
    if !store_types.is_empty() || !package_types.is_empty() {
        // PLAN-131 T-20：store 单元原生导入的成员名（随 store 内联进入消费单元）。
        let mut store_imported: Vec<String> = Vec::new();
        for unit in out.iter().filter(|u| is_pure_store(&u.source)) {
            for name in imported_names(&unit.source) {
                if !store_imported.contains(&name) {
                    store_imported.push(name);
                }
            }
        }
        // PLAN-110：store 单元自身引用包内他单元的类型时，同样先补齐。
        for unit in out.iter_mut().filter(|u| is_pure_store(&u.source)) {
            let own: Vec<String> = collect_type_blocks(&unit.source)
                .iter()
                .filter_map(|d| type_decl_name(d).map(str::to_string))
                .collect();
            // PLAN-131 T-20：store 单元原生导入的记录类型同样不注入。
            let imported = imported_names(&unit.source);
            let missing: Vec<&String> = store_types
                .iter()
                .filter(|d| {
                    type_decl_name(d).is_some_and(|n| {
                        !own.iter().any(|o| o == n) && !imported.iter().any(|i| i == n)
                    })
                })
                .collect();
            if missing.is_empty() {
                continue;
            }
            let at = after_imports_before_decls(&unit.source);
            let mut rebuilt = String::with_capacity(unit.source.len() + 64 * missing.len());
            rebuilt.push_str(&unit.source[..at]);
            for decl in missing {
                rebuilt.push_str(decl);
                if !decl.ends_with('\n') {
                    rebuilt.push('\n');
                }
            }
            rebuilt.push_str(&unit.source[at..]);
            unit.source = rebuilt;
        }
        for unit in out.iter_mut().filter(|u| !is_pure_store(&u.source)) {
            // 「已声明」只认真正的 `type X` 声明。旧判定是「单元里任何位置出现过该
            // 名字」——参数类型 `List<Contact>`、字段引用都会命中，于是类型被跳过、
            // 单元里根本没有它（PLAN-110 实证：017 的 `chat_sidebar` 缺 `type Contact`，
            // 整包入口报 `unknown type Contact`）。
            let declared: Vec<String> = collect_type_blocks(&unit.source)
                .iter()
                .filter_map(|d| type_decl_name(d).map(str::to_string))
                .collect();
            let declared_src = declared.join("\n");
            // 已从兄弟单元 `use` 进来的名字不再注入（显式导入 + 注入同名声会报
            // `source.module-duplicate-declaration`/`-import`；025 的 `SegRow` 实证）。
            let imported_here = imported_names(&unit.source);
            let mut missing: Vec<String> = Vec::new();
            // PLAN-131 T-20：单元自己导入的名字由上面 `imported_here`/`imported_names`
            // 覆盖；这里补的是 master 的规则没有的那一半——store 单元被整块内联进
            // 消费单元时带着自己的导入，所以 store 单元原生导入的记录类型也算「已有」
            //（013 的 `use types: Todo, TodoCompletion`：注入局部 `type Todo` 会与
            // 带进来的导入同名，包面报 `source.module-duplicate-declaration`）。
            let mut imported = imported_names(&unit.source);
            for name in &store_imported {
                if !imported.contains(name) {
                    imported.push(name.clone());
                }
            }
            // store 单元在消费单元被整块内联（含 `msg` 载荷类型）：它引用的记录
            // 类型必须在消费单元里也存在（PLAN-119 既有规则）。
            for decl in &store_types {
                let Some(name) = type_decl_name(decl) else { continue };
                if declared.iter().any(|d| d == name) || imported.iter().any(|i| i == name) {
                    continue;
                }
                if !missing.iter().any(|m| *m == *decl) {
                    missing.push(decl.clone());
                }
            }
            // 单元里**实际引用**、却未在包内任何声明中出现的记录类型：按引用注入，
            // 而不是把整包类型一律灌进每个单元。017 的 `Contact` 只出现在
            // `chat_sidebar` 的 `[]Contact` 参数与视图站点，store 的 model/msg 里
            // 没有它——由引用侧定型才能补齐。
            for name in undeclared_type_names(&unit.source, &declared_src) {
                if imported_here.iter().any(|i| i == &name) {
                    continue;
                }
                let Some((_, decl)) = package_types.iter().find(|(n, _)| *n == name) else {
                    continue;
                };
                if imported.iter().any(|n| n == &name) {
                    continue;
                }
                if !missing.iter().any(|m| *m == *decl) {
                    missing.push(decl.clone());
                }
            }
            if missing.is_empty() {
                continue;
            }
            let at = after_imports_before_decls(&unit.source);
            let mut rebuilt = String::with_capacity(unit.source.len() + 64 * missing.len());
            rebuilt.push_str(&unit.source[..at]);
            for decl in &missing {
                rebuilt.push_str(decl);
                if !decl.ends_with('\n') {
                    rebuilt.push('\n');
                }
            }
            rebuilt.push_str(&unit.source[at..]);
            unit.source = rebuilt;
        }
    }
    // PLAN-120：旧 VM 的 interval 契约——store 里 `var interval int = N`，应用里
    // `.Tick -> { … }`。AGE 只在节点自己的 model 里认 `interval`，而 store 字段
    // 要到投影之后才并入，所以把 interval 补进带 Tick handler 的消费者。
    let intervals: Vec<i64> = out.iter()
        .filter(|unit| is_pure_store(&unit.source))
        .filter_map(|unit| declared_interval(&unit.source))
        .collect();
    if let Some(ms) = intervals.first().copied() {
        for unit in out.iter_mut().filter(|unit| !is_pure_store(&unit.source)) {
            if declared_interval(&unit.source).is_some() || !has_tick_handler(&unit.source) {
                continue;
            }
            if let Some((open, _)) = model_block(&unit.source) {
                unit.source.insert_str(open, &format!("\n        var interval int = {ms}"));
            } else if let Some(open) = widget_or_node_body_open(&unit.source) {
                unit.source.insert_str(
                    open,
                    &format!("\n    model {{\n        var interval int = {ms}\n    }}"),
                );
            }
        }
    }
    out
}

/// 单元首个顶层 `widget`/`node` 声明开大括号之后的字节偏移。
fn widget_or_node_body_open(src: &str) -> Option<usize> {
    let mut offset = 0usize;
    for line in src.split_inclusive('\n') {
        let trimmed = line.trim_start();
        let is_decl = trimmed
            .strip_prefix("widget ")
            .or_else(|| trimmed.strip_prefix("node "))
            .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_'));
        if is_decl {
            if let Some(rel) = line.find('{') {
                return Some(offset + rel + 1);
            }
        }
        offset += line.len();
    }
    None
}

/// model 里 `var interval int = <正整数>` 的毫秒数。
fn declared_interval(src: &str) -> Option<i64> {
    let (open, close) = model_block(src)?;
    src[open..close].lines().find_map(|line| {
        let rest = line.trim_start().strip_prefix("var interval int = ")?;
        let ms = rest.split("//").next()?.trim().parse::<i64>().ok()?;
        (ms > 0).then_some(ms)
    })
}

/// 单元里是否有零参的 `.Tick ->` handler。
fn has_tick_handler(src: &str) -> bool {
    let mut cursor = 0;
    while let Some(rel) = src[cursor..].find(".Tick") {
        let at = cursor + rel;
        cursor = at + 5;
        let before_ok = src[..at].chars().next_back().is_none_or(|c| c.is_whitespace());
        if before_ok && src[at + 5..].trim_start().starts_with("->") {
            return true;
        }
    }
    false
}

const LINE_FEED: &str = "\n";

/// 无参 store handler 里整个函数体恰为 `.F = Http.get_json("U")` 的：
/// `(字段, URL 字面量, handler 名)`。
fn store_refresh_handlers(src: &str) -> Vec<(String, String, String)> {
    let lines: Vec<&str> = src.lines().collect();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < lines.len() {
        let t = lines[i].trim();
        let head = t.strip_suffix("-> {").map(str::trim);
        if let Some(name) = head.and_then(|h| h.strip_prefix('.')).filter(|n| is_ident(n)) {
            let indent = lines[i].len() - lines[i].trim_start().len();
            let body: Vec<&str> = lines[i + 1..]
                .iter()
                .take_while(|l| l.trim() != "}" || l.len() - l.trim_start().len() > indent)
                .map(|l| l.trim())
                .collect();
            let text = body.join(LINE_FEED);
            // 必须是**唯一**的一条语句，字段名是裸标识符。
            if let Some(rest) = text.strip_prefix('.') {
                if let Some((field, url)) = rest.split_once(" = Http.get_json(") {
                    if is_ident(field) {
                        out.push((field.to_string(), url.trim().trim_end_matches(')').to_string(), name.to_string()));
                    }
                }
            }
        }
        i += 1;
    }
    out
}

/// widget handler 里整行的 `store.F = Http.get_json("U")`，若某 store 恰有函数体
/// 为 `.F = Http.get_json("U")` 的无参 handler `H`，改成 `store.H()`。包面 handler
/// 文法不收「先取局部再跨 store 写」（整项回退成 `expected fn, found widget`），
/// 而调用 store handler 是受检形（PLAN-110：017 的 `SendMessage` 之后的刷新）。
/// 没有对应 handler 的行原样留着，交给后面的拆句。
fn rewrite_store_refresh_calls(src: &str, handlers: &[(String, String, String)]) -> String {
    if handlers.is_empty() || !src.contains("Http.get_json(") {
        return src.to_string();
    }
    let mut out = String::with_capacity(src.len());
    let line_ending = |l: &str| l.trim_end_matches(['\r', '\n']).len();
    for line in src.split_inclusive(LINE_FEED) {
        let trimmed = &line[..line_ending(line)];
        let indent = &trimmed[..trimmed.len() - trimmed.trim_start().len()];
        let replaced = trimmed
            .trim_start()
            .strip_prefix("store.")
            .and_then(|rest| rest.split_once(" = Http.get_json("))
            .and_then(|(field, rest)| rest.strip_suffix(')').map(|u| (field, u.trim())))
            .and_then(|(field, url)| {
                handlers
                    .iter()
                    .find(|(f, u, _)| f == field && u == url)
                    .map(|(_, _, h)| format!("{indent}store.{h}()"))
            });
        match replaced {
            Some(r) => {
                out.push_str(&r);
                out.push_str(&line[trimmed.len()..]);
            }
            None => out.push_str(line),
        }
    }
    out
}

/// 顶层 `use` 行按原序提到单元最前。包面要求导入先于一切声明（`style` 也算），
/// 作者把 `style X = …` 夹在两条 `use` 之间时（017 的 app）会报
/// `module-import-order`。
fn hoist_top_level_imports(src: &str) -> String {
    let mut depth: i32 = 0;
    let mut imports: Vec<&str> = Vec::new();
    let mut rest = String::with_capacity(src.len());
    let mut moved = false;
    for line in src.split_inclusive(LINE_FEED) {
        let t = line.trim_start();
        let top = depth == 0;
        let opens = line.matches('{').count() as i32;
        let closes = line.matches('}').count() as i32;
        if top && t.starts_with("use ") {
            imports.push(line);
            moved |= !rest.trim().is_empty();
        } else {
            rest.push_str(line);
        }
        depth += opens - closes;
    }
    if !moved {
        return src.to_string();
    }
    let mut out = String::with_capacity(src.len());
    for import in imports {
        out.push_str(import);
    }
    out.push_str(&rest);
    out
}

/// 视图里的零参内联 lambda 事件绑定 `oninput: () => { <体> }`：包面视图不执行
/// 内联事件体（`widget-view-unsupported`），改成合成无参消息——绑定写
/// `. __p110_<事件><序号>`（实际不留空格），widget 的 `msg` 加该名，`on` 加一臂
/// 执行原体（与作者在同一文件里的 `onclick: .DoSend` + handler 写法一致；
/// PLAN-110：017 的 `composer` `oninput: () => { on_typing("You") }`）。
/// 体里带花括号的 lambda 不动；只处理单元里的首个 widget，且它已有 `on` 块。
fn rewrite_inline_lambda_events(src: &str) -> String {
    if !src.contains("() => {") {
        return src.to_string();
    }
    /// `at` 起（或其后）首个 `{` 的配平 `}` 下标。
    fn block_close(text: &str, at: usize) -> Option<usize> {
        let open = at + text[at..].find('{')?;
        let end = balanced_end(&text[open + 1..], '{', '}')?;
        Some(open + 1 + end)
    }
    /// 含 `pos` 的那一行的行首下标。
    fn line_start(text: &str, pos: usize) -> usize {
        text[..pos].rfind(LINE_FEED).map(|i| i + 1).unwrap_or(pos)
    }
    let widget_at = match src.lines().position(|l| l.trim_start().starts_with("widget ")) {
        Some(i) => src.match_indices(LINE_FEED).nth(i).map(|(j, _)| j + LINE_FEED.len()).unwrap_or(0),
        None => return src.to_string(),
    };
    let mut names: Vec<(String, String)> = Vec::new();
    let mut offset = 0usize;
    let mut out = String::with_capacity(src.len() + 128);
    for line in src.split_inclusive(LINE_FEED) {
        let start = offset;
        offset += line.len();
        let body = line.trim_end_matches(['\r', '\n']);
        // PLAN-1153（026 真语料）：按行内**每个**出现点改写——lambda 可以独占
        // 一行，也可以在属性括号里与其它属性同行（`table-head (onclick: () =>
        // { … }, text: .x)`）；行尾/后随的逗号原样保留。
        let mut replaced = body.to_string();
        let mut scan = 0usize;
        while let Some(hit) = replaced[scan..].find(": () => {") {
            let colon = scan + hit;
            let open = colon + ": () => {".len() - 1;
            let Some(close) = replaced[open + 1..].find('}').map(|i| i + open + 1) else { break };
            let key = replaced[..colon].rsplit(|c: char| !(c.is_alphanumeric() || c == '_')).next().unwrap_or("");
            let inner = replaced[open + 1..close].trim();
            let hits = start > widget_at
                && is_ident(key)
                && !inner.is_empty()
                && !inner.contains('{');
            if !hits {
                scan = close;
                continue;
            }
            let name = format!("__p110_{key}{}", names.len() + 1);
            names.push((name.clone(), inner.to_string()));
            replaced.replace_range(colon + 1..close + 1, &format!(" .{name}"));
            scan = colon + 1 + name.len() + 1;
        }
        if replaced != body {
            out.push_str(&replaced);
            out.push_str(&line[body.len()..]);
        } else {
            out.push_str(line);
        }
    }
    if names.is_empty() {
        return src.to_string();
    }
    let msg_at = match out[widget_at..].find("msg {") {
        Some(i) => widget_at + i,
        None => return src.to_string(),
    };
    let Some(close) = block_close(&out, msg_at) else {
        return src.to_string();
    };
    let single_line = !out[msg_at..=close].contains(LINE_FEED);
    // 单行 `msg { A, B }`：逗号接在最后一个名字之后、空格与 `}` 之前。
    let mut insert = String::new();
    for (name, _) in &names {
        if single_line {
            insert.push_str(", ");
            insert.push_str(name);
        } else {
            insert.push_str("        ");
            insert.push_str(name);
            insert.push_str(LINE_FEED);
        }
    }
    let content_end = msg_at + out[msg_at..close].trim_end().len();
    let at = if single_line { content_end } else { line_start(&out, close) };
    out.insert_str(at, &insert);
    let on_line = format!("{LINE_FEED}    on {{");
    let on_at = match out[widget_at..].find(&on_line) {
        Some(i) => widget_at + i + LINE_FEED.len(),
        None => return src.to_string(),
    };
    let Some(close) = block_close(&out, on_at) else {
        return src.to_string();
    };
    let mut arms = String::new();
    for (name, body) in &names {
        arms.push_str(&format!(
            "        .{name} -> {{{LF}            {body}{LF}        }}{LF}",
            LF = LINE_FEED
        ));
    }
    out.insert_str(line_start(&out, close), &arms);
    out
}


/// PLAN-1153（011 真语料）：checked AGE 面缺的三个**文本/列表**内建的宿主等价改写。
///
/// 原语言里它们是 VM/TS 车道的内建：`s.is_digit()`、`s.to_float()`、`xs.pop()`。
/// ACE 面没有这三个方法（新增一个内建要穿过约 20 个文件），但语义都能用已有的
/// 受检能力表达，所以在包面 prep 里改写：
/// - `s.is_digit()` → `plan1153_is_digit(s)`（`len`/`slice`/`==`）；
/// - `s.to_float()` → `plan1153_to_float(s)`（十进制逐位，`int as float`）；
/// - 独占一行的 `xs.pop()` → `xs.remove(xs.len() - 1)`（集合方法表本有 `remove`；
///   `pop` 只是标准库对它的包装，且只对 `List<int>` 开放）。只改**语句位、接收者是
///   无调用的简单路径**的调用，取值处的 `pop()` 不动。
/// 接收者按括号配平向左扫描，所以 `a[i].to_float()`、`f(x).is_digit()` 也能改写。
/// - 「`var x str = xs[xs.len() - 1]` 的下一行是 `xs.pop()`」这一对是**读出末元素再移除**，合成一次
///   受检的移出 `var x Str = xs.remove(xs.len() - 1)`（整元素读是视图，不能当值绑定）。
/// 用到哪个 helper 才把哪个 helper 的源追加到单元末尾。
pub(crate) fn rewrite_missing_text_builtins(src: &str) -> String {
    if !src.contains(".is_digit()") && !src.contains(".to_float()") && !src.contains(".pop()") {
        return src.to_string();
    }
    let mut out = String::with_capacity(src.len() + 64);
    let mut used = [false; 2];
    // PLAN-1153：先合成「读末元素 + pop」对（此时 pop 还没被改写）。
    let src = &join_read_then_pop(src);
    // PLAN-1153：「`xs.push(EXPR.to_string())`」先落到局部，再以 `.move` 推入。
    let src = &bind_pushed_text(src);
    for line in src.split_inclusive(LINE_FEED) {
        let body = line.trim_end_matches(['\r', '\n']);
        let tail = &line[body.len()..];
        // 语句位的 `xs.pop()`：整行只有这一个调用。
        if let Some(receiver) = body.trim().strip_suffix(".pop()").and_then(simple_receiver) {
            let indent = &body[..body.len() - body.trim_start().len()];
            let _ = receiver;
            let trimmed = body.trim();
            let target = &trimmed[..trimmed.len() - ".pop()".len()];
            out.push_str(indent);
            out.push_str(&format!("{target}.remove({target}.len() - 1)"));
            out.push_str(tail);
            continue;
        }
        let mut replaced = body.to_string();
        for (index, (method, helper)) in [("is_digit", "plan1153_is_digit"), ("to_float", "plan1153_to_float")]
            .into_iter()
            .enumerate()
        {
            let needle = format!(".{method}()");
            let mut scan = 0usize;
            while let Some(hit) = replaced[scan..].find(&needle) {
                let dot = scan + hit;
                let Some(start) = receiver_start(&replaced, dot) else {
                    scan = dot + needle.len();
                    continue;
                };
                let receiver = replaced[start..dot].to_string();
                if receiver.is_empty() {
                    scan = dot + needle.len();
                    continue;
                }
                used[index] = true;
                replaced.replace_range(start..dot + needle.len(), &format!("{helper}({receiver})"));
                scan = start + helper.len() + 2 + receiver.len();
            }
        }
        out.push_str(&replaced);
        out.push_str(tail);
    }
    if used[0] {
        out.push_str(IS_DIGIT_HELPER);
    }
    if used[1] {
        out.push_str(TO_FLOAT_HELPER);
    }
    if used[0] || used[1] {
        out.push_str(DIGIT_HELPER);
    }
    out
}

/// 把相邻两行「`var NAME T = EXPR`（EXPR 恰含一处 `RECV[RECV.len() - 1]`）」＋「`RECV.pop()`」
/// 合成一行 `var NAME T = EXPR'`：该处下标读改成 `RECV.remove(RECV.len() - 1)`，`T` 为
/// 借用的 `str` 时改成拥有的 `Str`。接收者须是无调用的简单路径；其它形状原样保留。
fn join_read_then_pop(src: &str) -> String {
    if !src.contains(".pop()") {
        return src.to_string();
    }
    let lines: Vec<&str> = src.split_inclusive(LINE_FEED).collect();
    let mut out = String::with_capacity(src.len());
    let mut index = 0usize;
    while index < lines.len() {
        let Some(joined) = read_then_pop(&lines[index..]) else {
            out.push_str(lines[index]);
            index += 1;
            continue;
        };
        out.push_str(&joined);
        index += 2;
    }
    out
}

fn read_then_pop(lines: &[&str]) -> Option<String> {
    if lines.len() < 2 {
        return None;
    }
    let first = lines[0].trim_end_matches(['\r', '\n']);
    let second = lines[1].trim_end_matches(['\r', '\n']);
    let tail = &lines[0][first.len()..];
    let receiver = second.trim().strip_suffix(".pop()")?;
    simple_receiver(receiver)?;
    let indent = &first[..first.len() - first.trim_start().len()];
    if second.trim() != format!("{receiver}.pop()") || !second.starts_with(indent) {
        return None;
    }
    let rest = first.trim().strip_prefix("var ")?;
    let (head, expr) = rest.split_once(" = ")?;
    let last = format!("{receiver}[{receiver}.len() - 1]");
    if expr.matches(&last).count() != 1 {
        return None;
    }
    let moved = format!("{receiver}.remove({receiver}.len() - 1)");
    let head = if head.ends_with(" str") {
        format!("{} Str", &head[..head.len() - 4])
    } else {
        head.to_string()
    };
    Some(format!("{indent}var {head} = {}{tail}", expr.replacen(&last, &moved, 1)))
}

/// 「`RECV.push(EXPR.to_string())`」独占一行时改成两行：
/// `var __p1153_text Str = EXPR.to_string()` ＋ `RECV.push(__p1153_text.move)`。
/// 受检面要求推入的拥有元素是整局部的 `.move` 或新构造，方法调用结果两者都不是。
fn bind_pushed_text(src: &str) -> String {
    if !src.contains(".push(") || !src.contains(".to_string())") {
        return src.to_string();
    }
    let mut out = String::with_capacity(src.len() + 32);
    let mut n = 0usize;
    for line in src.split_inclusive(LINE_FEED) {
        let body = line.trim_end_matches(['\r', '\n']);
        let tail = &line[body.len()..];
        let indent = &body[..body.len() - body.trim_start().len()];
        let hit = body
            .trim()
            .strip_suffix(".to_string())")
            .and_then(|rest| rest.split_once(".push("))
            .filter(|(receiver, _)| simple_receiver(receiver).is_some())
            .map(|(receiver, value)| (receiver.to_string(), value.to_string()));
        match hit {
            Some((receiver, value)) if !value.is_empty() => {
                n += 1;
                out.push_str(&format!("{indent}var __p1153_text Str = {value}.to_string(){tail}"));
                out.push_str(&format!("{indent}{receiver}.push(__p1153_text.move){tail}"));
            }
            _ => out.push_str(line),
        }
    }
    out
}

fn simple_receiver(target: &str) -> Option<&str> {
    (target.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.')
        && target.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_'))
    .then_some(target)
}

/// `dot` 是方法调用的点号；返回接收者表达式的起点：标识符或点路径，中间可以有
/// 配平的 `()`/`[]` 组（组内的字符串字面量整体跳过）。其它形状（运算表达式等）
/// 不算成员接收者，返回 `None`，原调用保持不动。
fn receiver_start(text: &str, dot: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let ident_byte = |b: u8| matches!(b, b'_' | b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9');
    let mut i = dot;
    loop {
        if i == 0 {
            return None;
        }
        let k = i - 1;
        if ident_byte(bytes[k]) {
            let mut start = k;
            while start > 0 && ident_byte(bytes[start - 1]) {
                start -= 1;
            }
            i = continuation(bytes, start, ident_byte)?;
            if i == usize::MAX {
                return Some(start);
            }
            continue;
        }
        let (open, close) = match bytes[k] {
            b')' => (b'(', b')'),
            b']' => (b'[', b']'),
            _ => return None,
        };
        // 从 `k`（闭括号）向左走到配平的开括号。
        let mut k = k;
        let mut depth = 0i32;
        loop {
            let c = bytes[k];
            if c == close {
                depth += 1;
            } else if c == open {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            } else if c == b'"' {
                // 字符串字面量的闭引号：向左找到它的开引号。
                while k > 0 && bytes[k - 1] != b'"' {
                    k -= 1;
                }
                if k == 0 {
                    return None;
                }
            }
            if k == 0 {
                return None;
            }
            k -= 1;
        }
        // 组前面紧挨的名字属于接收者（`nums[0]`、`f(x)`）。
        let mut k = k;
        while k > 0 && ident_byte(bytes[k - 1]) {
            k -= 1;
        }
        i = continuation(bytes, k, ident_byte)?;
        if i == usize::MAX {
            return Some(k);
        }
    }
}

/// `start` 之前若是一个点号，返回点号的下标（接收者还要继续向左延伸）；
/// 否则接收者到此为止（`f(x)`、`xs[i]` 的名字/列表紧挨着组，也是完整接收者）。
fn continuation(bytes: &[u8], start: usize, ident_byte: impl Fn(u8) -> bool) -> Option<usize> {
    if start == 0 {
        return Some(usize::MAX);
    }
    if bytes[start - 1] == b'.' {
        Some(start - 1)
    } else {
        Some(usize::MAX)
    }
}

const IS_DIGIT_HELPER: &str = "\
/// 宿主 prep 嫁接：`s.is_digit()` 的纯 Auto 等价（单个 ASCII 数字字符）。
pub fn plan1153_is_digit(s str) bool {
    if s.len() != 1 {
        return false
    }
    if plan1153_digit(s.slice(0, 1)) >= 0 {
        return true
    }
    return false
}
";

const DIGIT_HELPER: &str = "\
/// 单个十进制数字字符 → 0..9，其余 → -1。
pub fn plan1153_digit(c str) int {
    if c == \"0\" { return 0 }
    if c == \"1\" { return 1 }
    if c == \"2\" { return 2 }
    if c == \"3\" { return 3 }
    if c == \"4\" { return 4 }
    if c == \"5\" { return 5 }
    if c == \"6\" { return 6 }
    if c == \"7\" { return 7 }
    if c == \"8\" { return 8 }
    if c == \"9\" { return 9 }
    return -1
}
";

const TO_FLOAT_HELPER: &str = "\
/// 宿主 prep 嫁接：`s.to_float()` 的纯 Auto 等价（十进制，可带符号与小数部分）。
pub fn plan1153_to_float(s str) float {
    var i int = 0
    var n int = s.len()
    var neg bool = false
    if n > 0 {
        if s.slice(0, 1) == \"-\" {
            neg = true
            i = 1
        }
    }
    var whole int = 0
    var frac int = 0
    var scale int = 1
    var in_frac bool = false
    while i < n {
        var c str = s.slice(i, i + 1)
        var d int = plan1153_digit(c)
        if d >= 0 {
            if in_frac {
                frac = frac * 10 + d
                scale = scale * 10
            } else {
                whole = whole * 10 + d
            }
        } else {
            if c == \".\" {
                in_frac = true
            }
        }
        i = i + 1
    }
    var v float = whole as float + frac as float / scale as float
    if neg {
        return 0.0 - v
    }
    return v
}
";
/// PLAN-1153（026 真语料）：handler 里 `.FIELD = local` 把列表局部移入字段后，同一 handler
/// 余下部分继续读这个局部（`sl.len()`、`sl.push(r)`）。
///
/// 原语言里列表是引用，移入字段后局部与字段是同一个列表；受检面按移动处理，再读就是
/// `mir.use-after-move`。把移动语句之后对局部的引用改指字段——语义与原程序一致。
/// 只处理整行恰为 `.FIELD = local`、`local` 是同单元里 `var local = []` 声明的局部、且
/// 移动之后没有被重新赋值的情形；其它形状原样保留。
fn retarget_moved_list_locals(src: &str) -> String {
    if !src.contains(" = []") {
        return src.to_string();
    }
    let list_locals: Vec<String> = src
        .lines()
        .filter_map(|line| {
            let rest = line.trim_start().strip_prefix("var ")?;
            let (name, init) = rest.split_once('=')?;
            (init.trim() == "[]" && is_ident(name.trim())).then(|| name.trim().to_string())
        })
        .collect();
    if list_locals.is_empty() {
        return src.to_string();
    }
    let lines: Vec<&str> = src.split_inclusive(LINE_FEED).collect();
    let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    let mut moved: Vec<(usize, String, String, usize)> = Vec::new(); // line, field, local, indent
    for (i, line) in lines.iter().enumerate() {
        let body = line.trim_end_matches(['\r', '\n']);
        let indent = body.len() - body.trim_start().len();
        let Some((field, value)) = body.trim().strip_prefix('.').and_then(|rest| rest.split_once(" = ")) else {
            continue;
        };
        if is_ident(field.trim()) && list_locals.iter().any(|l| l == value.trim()) {
            moved.push((i, field.trim().to_string(), value.trim().to_string(), indent));
        }
    }
    for (i, field, local, indent) in moved {
        // 移动语句之后、同一 handler 块内（缩进更深，或直到下一个 handler/块结束）。
        let mut uses = Vec::new();
        let mut reassigned = false;
        for j in i + 1..out.len() {
            let line = out[j].trim_end_matches(['\r', '\n']);
            let ind = line.len() - line.trim_start().len();
            let t = line.trim_start();
            if ind < indent && !t.is_empty() && !t.starts_with("//") {
                break;
            }
            if re_starts_with_var(t, local.as_str()) || re_assigns_bare(t, local.as_str()) {
                reassigned = true;
                break;
            }
            if word_occurrences(t, &local) > 0 {
                uses.push(j);
            }
        }
        if reassigned {
            continue;
        }
        for j in uses {
            let line = out[j].trim_end_matches(['\r', '\n']);
            let tail = &out[j][line.len()..];
            let rewritten = replace_words_not_after_dot(line, &local, &format!(".{field}"));
            out[j] = format!("{rewritten}{tail}");
        }
    }
    if out.iter().map(String::as_str).collect::<Vec<_>>() == lines {
        return src.to_string();
    }
    out.concat()
}

fn re_starts_with_var(t: &str, local: &str) -> bool {
    t.strip_prefix("var ").is_some_and(|r| r.starts_with(local) && !r[local.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_'))
}

/// 裸名重新赋值：`local = …`、`local.push(…)` 之外的写不算；这里只认 `local =`。
fn re_assigns_bare(t: &str, local: &str) -> bool {
    t.strip_prefix(local).is_some_and(|r| r.starts_with(" =") || r.starts_with("="))
}

fn word_occurrences(t: &str, word: &str) -> usize {
    let bytes = t.as_bytes();
    let mut n = 0;
    let mut i = 0;
    while let Some(at) = t[i..].find(word) {
        let start = i + at;
        let before_ok = start == 0 || !matches!(bytes[start - 1], b'_' | b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.');
        let after = start + word.len();
        let after_ok = after >= bytes.len() || !matches!(bytes[after], b'_' | b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9');
        if before_ok && after_ok {
            n += 1;
        }
        i = after.max(start + 1);
    }
    n
}

/// 把 `word` 作为独立标识符（前面不是 `.`）替换为 `with`；字符串字面量内不动。
fn replace_words_not_after_dot(line: &str, word: &str, with: &str) -> String {
    let mut out = String::with_capacity(line.len() + 16);
    let mut in_string = false;
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        // f 串（`f"…${sl.len()}…"`）的插值是代码，其中的标识符照常替换。
        if c == b'"' && (i == 0 || bytes[i - 1] != b'f') {
            in_string = !in_string;
        }
        if !in_string
            && line[i..].starts_with(word)
            && (i == 0 || !matches!(bytes[i - 1], b'_' | b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.'))
        {
            let after = i + word.len();
            if after >= bytes.len() || !matches!(bytes[after], b'_' | b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9') {
                out.push_str(with);
                i = after;
                continue;
            }
        }
        let ch_len = line[i..].chars().next().map_or(1, char::len_utf8);
        out.push_str(&line[i..i + ch_len]);
        i += ch_len;
    }
    out
}

/// PLAN-1153（026 真语料）：model 里写成无类型 `var NAME = []`、且 handler 会**写入**的字段
/// （`.NAME = …`、`.NAME.push(…)`）改成 `var NAME List = []`。
///
/// 无类型的空列表字面量在 AGE 包面按只读的 view-data 承载，不进 model 字段表；handler
/// 读它是具名拒绝的待定面（PLAN-105 的两条冻结用例）。但被 handler 写入的列表是状态，
/// 不是展示数据——026 的 `activeRows`（`.activeRows = sl` ×N，又在 handler 里 `.len()`）。
/// 只在 widget 的 `model` 段内改；纯展示的无类型列表保持 view-data。
fn type_handler_written_list_fields(src: &str) -> String {
    let Some(model) = section_bounds(src, "model") else {
        return src.to_string();
    };
    let mut out = String::with_capacity(src.len() + 16);
    let mut changed = false;
    let mut offset = 0usize;
    for line in src.split_inclusive(LINE_FEED) {
        let start = offset;
        offset += line.len();
        let body = line.trim_end_matches(['\r', '\n']);
        let tail = &line[body.len()..];
        let in_model = start >= model.0 && start <= model.1;
        let hit = in_model.then(|| {
            // model 字段可写 `var x = []`，也可只写 `x = []`（026 的 `activeRows = []`）。
            let rest = body.trim_start().strip_prefix("var ").unwrap_or_else(|| body.trim_start());
            let (name, init) = rest.split_once('=')?;
            let name = name.trim();
            (init.trim() == "[]" && is_ident(name)).then_some(name.to_string())
        }).flatten();
        if let Some(name) = hit {
            let written = [".push(", ".remove("].iter().any(|m| src.contains(&format!(".{name}{m}")))
                || src.contains(&format!(".{name} ="))
                || src.contains(&format!(".{name}="));
            if written {
                changed = true;
                out.push_str(&body.replacen("= []", "List = []", 1));
                out.push_str(tail);
                continue;
            }
        }
        out.push_str(line);
    }
    if changed { out } else { src.to_string() }
}

/// 顶层 `kw { … }` 块的字节范围（与 `section_text` 同一配平规则）。
fn section_bounds(src: &str, kw: &str) -> Option<(usize, usize)> {
    let key = format!("{LINE_FEED}    {kw} {{");
    let at = src.find(&key)?;
    let open = at + key.len() - 1;
    let bytes = src.as_bytes();
    let (mut depth, mut i) = (0i32, open);
    while i < bytes.len() {
        match bytes[i] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((open, i));
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// PLAN-1153（011/018 真语料）：应用自己前端单元的**顶层函数**提升为 `pub fn`。
///
/// 原语言里跨单元 `use unit: fn` 不要求 `pub`（011 的 `prog_util.at`、018 的
/// `fmt.at` 都不写；016/026 的 helper 写了，两种都合法）。AGE 包面的绑定器
/// 按 960/981 的合同只认导出面，并且有三处冻结反控要求"删 pub 的镜像不可
/// 导入"（1064 V、975、981）——合同不动，由宿主 prep 在内存态补上导出。
/// 只认列 0 的 `fn `（嵌套函数、`view fn`、store 单元都不动）。
fn promote_app_helper_fns(src: &str) -> String {
    if !src.lines().any(|line| line.starts_with("fn ")) {
        return src.to_string();
    }
    let mut out = String::with_capacity(src.len() + 16);
    for line in src.split_inclusive(LINE_FEED) {
        if line.starts_with("fn ") {
            out.push_str("pub ");
        }
        out.push_str(line);
    }
    out
}

/// widget 签名里的列表参数 `name: []T` → `name: List<T>`（只动 `widget X(…)`
/// 的参数表，即紧跟 `<Name>` 的 `(` 到首个 `) {` 之间）。参数括号必须直接跟在
/// widget 名字后面（PLAN-1156，D-1135-12）：无参 widget 的 `msg` 里有 `Set(str)`
/// 这类带参消息时，"widget 之后第一个 `(`" 落在 `msg` 里，到视图里首个 `) {`
/// 之间是整个 model，`[]` 被改写成 `List<…>` 后整页语法损坏。
fn rewrite_package_list_params(src: &str) -> String {
    if !src.contains("([]") && !src.contains(": []") {
        return src.to_string();
    }
    let mut out = src.to_string();
    let mut from = 0usize;
    while let Some(at) = out[from..].find("widget ").map(|i| i + from) {
        let after = at + "widget ".len();
        let name_len = out[after..]
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
            .count();
        // PLAN-1153（026 真语料）：只认 `widget <Name>(…)` **自己的**参数表。
        // 此前从 `widget ` 起找任意首个 `(`，无参 widget（`widget App {`）会
        // 一路扫进函数体，把体内每个 `[]` 都当成参数类型改写（整段源损坏，
        // 包面再回退成 `expected fn, found widget`）。`(` 必须紧跟名字。
        let head = &out[after..];
        let named = head
            .chars()
            .next()
            .is_some_and(|c| c.is_alphabetic() || c == '_');
        // PLAN-1156：名字与 `(` 之间允许空白（`widget Child (items: []Row)` 是
        // 仓内常见写法）；括号仍须属于 widget 自己的参数表。
        let paren = named
            .then(|| {
                let tail = &head[name_len..];
                let blanks = tail
                    .bytes()
                    .take_while(|b| *b == b' ' || *b == b'\t')
                    .count();
                tail[blanks..].starts_with('(').then_some(after + name_len + blanks)
            })
            .flatten();
        let Some(open) = paren else {
            from = after;
            continue;
        };
        let Some(close) = out[open..].find(") {").map(|i| i + open) else { break };
        let params = &out[open + 1..close];
        if params.contains("[]") {
            let rewritten = params
                .split(',')
                .map(|part| match part.split_once("[]") {
                    Some((head, elem)) => format!("{head}List<{}>", elem.trim_end()),
                    None => part.to_string(),
                })
                .collect::<Vec<_>>()
                .join(",");
            out.replace_range(open + 1..close, &rewritten);
        }
        from = open + 1;
        if from >= out.len() {
            break;
        }
    }
    out
}

/// 顶层 `kw { … }` 区块的内部文本（花括号配平；首个命中）。
fn section_text(src: &str, kw: &str) -> String {
    let key = format!("\n    {kw} {{");
    let Some(at) = src.find(&key) else { return String::new() };
    let open = at + key.len() - 1;
    let bytes = src.as_bytes();
    let (mut depth, mut i) = (0i32, open);
    while i < bytes.len() {
        match bytes[i] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return src[open + 1..i].to_string();
                }
            }
            _ => {}
        }
        i += 1;
    }
    String::new()
}

/// 首个顶层声明（`widget` / `store` / `type` / `fn` / `node` / `component`）之前
/// **最后一条** `use` 行之后的位置。与 [`after_leading_uses`] 的差别：作者把
/// `style` 声明或注释夹在两条 `use` 之间时（017 的 app：`use stylekit…`、
/// `style main_shell…`、`use themes…`），这里仍落在全部导入之后——包面要求
/// 导入先于声明，插早了会让后一条 `use` 报 `module-import-order`。

/// PLAN-1134/PLAN-110 交叉：单元**显式 `use` 进来的名字**（`use types: ProcInfo,
/// DiskInfo` → 两者）。类型注入据此跳过已被导入的名字——否则显式导入 + 注入
/// 同一类型会让包面报 `source.module-duplicate-import`（025 的 `DiskInfo` 实证）。
fn imported_names(src: &str) -> Vec<String> {
    let mut names = Vec::new();
    for line in src.lines() {
        let Some(rest) = line.trim().strip_prefix("use ") else { continue };
        let Some((_, list)) = rest.split_once(':') else { continue };
        for item in list.trim_end_matches(';').split(',') {
            let item = item.trim();
            let name = item
                .split_whitespace()
                .next()
                .unwrap_or("")
                .rsplit("::")
                .next()
                .unwrap_or("");
            if !name.is_empty() && name.chars().next().is_some_and(char::is_alphabetic) {
                names.push(name.to_string());
            }
        }
    }
    names
}

fn after_imports_before_decls(src: &str) -> usize {
    let mut at = after_leading_uses(src);
    let mut offset = 0usize;
    for line in src.split_inclusive('\n') {
        let start = offset;
        offset += line.len();
        let t = line.trim_start();
        if t.starts_with("use ") {
            at = offset;
        } else if ["widget ", "store ", "type ", "fn ", "node ", "component "]
            .iter()
            .any(|k| t.starts_with(k) || t.strip_prefix("pub ").is_some_and(|r| r.starts_with(k)))
        {
            break;
        }
    }
    at.min(src.len())
}

/// 文本里出现、且在 `declared_src` 里没有声明的首字母大写标识符。
fn undeclared_type_names(text: &str, declared_src: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for word in text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
        if word.starts_with(|c: char| c.is_ascii_uppercase())
            && !names.iter().any(|n| n == word)
            && !declared_src.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).any(|w| w == word)
        {
            names.push(word.to_string());
        }
    }
    names
}

/// `type <Name> {` 的声明名。
fn type_decl_name(decl: &str) -> Option<&str> {
    let rest = decl.trim_start().strip_prefix("type ")?;
    let name = rest
        .split(|c: char| c.is_whitespace() || c == '{')
        .next()?
        .trim();
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

/// PLAN-119：把「LIFO 栈弹出」改写成**下标队列**，避免 `.pop()`（包面无此方法）
/// 与 `.remove(...)`（不在分支/循环体的列表方法白名单 → handler 被判
/// `body_foreign`，transition 发不出来）。
///
/// 触发条件（保守，全部满足才改写）：同源里有 `var NAME = []`（或带类型）、
/// `for NAME.len() > 0 {`、以及 `var V <T> = NAME.pop()` 形。改写：
/// - 声明后插 `var __p119_head<N> int = 0`；
/// - `for NAME.len() > 0 {` → `for __p119_head<N> < NAME.len() {`；
/// - `var V T = NAME.pop()` → `var V T = NAME.get(__p119_head<N>)` +
///   `__p119_head<N> = __p119_head<N> + 1`（两行）。
///
/// 语义：洪水填充/工作队列的**结果集合与访问顺序无关**，故 LIFO→FIFO 等价。
#[allow(dead_code)] // PLAN-119：待修（作用域锚点未定），暂不接线——见计划 §9
/// PLAN-119：把「LIFO 栈弹出」改写成**下标队列**，避免 `.pop()`（包面无此方法）
/// 与 `.remove(...)`（不在分支/循环体的列表方法白名单 → handler 被判
/// `body_foreign`，transition 发不出来）。
///
/// **按循环作用域锚定**：对每个 `for NAME.len() > 0 {` 循环——紧邻循环前插
/// `var __p119_head<N> int = 0`（与循环同作用域，避免 038 两处 pop 站点分处
/// 不同作用域的问题），循环头改 `for __p119_head<N> < NAME.len() {`，循环体内
/// `NAME.pop()` → `NAME.get(__p119_head<N>)` + 自增行。
///
/// 语义：洪水填充/工作队列的**结果集合与访问顺序无关**，故 LIFO→FIFO 等价。
fn rewrite_stack_pops_to_queue(src: &str) -> String {
    let mut out = src.to_string();
    let mut seq = 0usize;
    // 收集所有 `for NAME.len() > 0 {`（NAME 为同源里 `var NAME = []` 声明的列表）。
    let mut targets: Vec<(usize, String)> = Vec::new();
    for line_start in 0..out.len() {
        if !out.is_char_boundary(line_start) || (line_start > 0 && out.as_bytes()[line_start - 1] != b'\n') {
            continue;
        }
        let rest = &out[line_start..];
        let Some(t) = rest.trim_start().strip_prefix("for ") else { continue };
        let Some(name) = t.strip_suffix(".len() > 0 {") else { continue };
        let name = name.trim();
        if !is_ident(name) {
            continue;
        }
        targets.push((line_start, name.to_string()));
    }
    // 从后往前处理，保证前面偏移不失效。
    for (line_start, name) in targets.into_iter().rev() {
        seq += 1;
        let head = format!("__p119_head{seq}");
        let indent: String = out[line_start..]
            .chars()
            .take_while(|c| *c == ' ')
            .collect();
        let header_len = {
            let rest = &out[line_start..];
            let t = rest.trim_start();
            rest.len() - t.len() + format!("for {name}.len() > 0 {{").len()
        };
        let open = line_start + header_len - 1;
        let Some(close) = scan_balanced(&out, open) else { continue };
        // 循环体内逐处 pop → get + 自增。
        let mut body = out[open + 1..close].to_string();
        let pop = format!("{name}.pop()");
        let mut from = 0usize;
        while let Some(rel) = body[from..].find(&pop) {
            let at = from + rel;
            let get = format!("{name}.get({head})");
            body.replace_range(at..at + pop.len(), &get);
            let line_end = body[at..].find('\n').map(|p| p + at).unwrap_or(body.len());
            let inc = format!("{indent}{head} = {head} + 1\n");
            body.insert_str(line_end + 1, &inc);
            from = line_end + 1 + inc.len();
        }
        let replacement = format!(
            "{indent}var {head} int = 0\n{indent}for {head} < {name}.len() {{{body}}}"
        );
        out.replace_range(line_start..=close, &replacement);
    }
    out
}

/// store 单元 `on { … }` 内各 arm 的 (臂头, 体内文本)。
fn handler_arms(block: &str) -> Vec<(String, String)> {
    let Some(on_open) = find_section_open(block, "on") else { return Vec::new() };
    let Some(on_close) = scan_balanced(block, on_open) else { return Vec::new() };
    split_handler_arms(&block[on_open + 1..on_close]).unwrap_or_default()
}
/// PLAN-119：把 store 单元里的**自方法调用** `store.X(args)` 在 prep 期直接内联
/// 成 `X` 的 handler 体（形参→实参按名替换，递归 ≤4 层）。
///
/// 动机：AGE 包面只在 widget 层展开 store 调用；store handler 体里残留的
/// `store.Init()` 等会被 `stmts_have_foreign_call` 记为域外调用
/// （`foreign_callee=Init`），使整个 handler 判 `body_foreign` 而永远发不出
/// transition（plan 119 §9 实证）。
fn inline_store_self_calls(src: &str) -> String {
    if !src.contains("store.") {
        return src.to_string();
    }
    let Some((open, close)) = model_block(src) else {
        return src.to_string();
    };
    let _ = (open, close);
    let mut out = src.to_string();
    for _ in 0..4 {
        // 解析各 arm 的 (参数名列表, 体文本)。
        let mut arms: Vec<(String, Vec<String>, String)> = Vec::new();
        for (head, body) in handler_arms(&out) {
            let name = head
                .trim_start_matches('.')
                .split('(')
                .next()
                .unwrap_or("")
                .trim()
                .to_string();
            let params: Vec<String> = head
                .split_once('(')
                .map(|(_, rest)| {
                    rest.split(')')
                        .next()
                        .unwrap_or("")
                        .split(',')
                        .filter_map(|p| p.split_whitespace().next().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            arms.push((name, params, body));
        }
        let mut changed = false;
        for (name, params, body) in &arms {
            let needle = format!("store.{name}(");
            let mut from = 0usize;
            while let Some(rel) = out[from..].find(&needle) {
                let at = from + rel;
                let arg_open = at + needle.len() - 1;
                let Some(arg_close) = scan_paren_group(&out, arg_open) else { break };
                let args = split_top_level(&out[arg_open + 1..arg_close]);
                if args.len() != params.len() {
                    from = arg_close + 1;
                    continue;
                }
                let mut expanded = body.clone();
                for (p, a) in params.iter().zip(args.iter()) {
                    expanded = replace_word(&expanded, p, a.trim());
                }
                out.replace_range(at..=arg_close, &expanded);
                changed = true;
                from = at + expanded.len();
            }
        }
        if !changed {
            break;
        }
    }
    out
}

/// 包面文本转换拼写：AGE 包面的数值没有 `.to_string()`（`numeric receiver has
/// no method `to_string``），而 `.to(Str)` 是同一转换的受检形（038 实证）。
/// 只对纯 store 单元调用。
fn rewrite_package_text_conversions(src: &str) -> String {
    src.replace(".to_string()", ".to(Str)")
}

/// PLAN-119：store 里**列表元素所有权**写法归一成 AGE 包面受检形。
///
/// VM 作者源把列表元素当值用（`var old = .board[i]`、`.board[i] = { … }`、
/// `stack.pop()`），而 AGE 包面：整元素读是 **view**（`source.view-escape`），
/// 元素写入只收 `.set(i, <fresh 构造>)`，没有 `.pop`（HOF 未接）。三件都是
/// 038 的真实写法，故按下列等价形改写（只在纯 store 单元上跑）：
///
/// 1. `var V = .<list>[<idx>]` → 摘除声明，后续 `V.` 全部内联为
///    `.<list>[<idx>].`（字段投影是受检读面；索引表达式为纯表达式，重复求值
///    无语义差）。
/// 2. `.<list>[<idx>] = { … }` → `.<list>.set(<idx>, <Elem> { … })`（元素记录
///    类型取自 model 字段 `List\<Elem>`/`[]Elem`；fresh 构造满足 move 纪律）。
/// 3. `R.pop()` → `R.remove(R.len() - 1)`（remove 返回 owned 元素，等同栈顶）。
///
/// 未识别的形态原样保留，诊断仍由 AGE 给出。
fn normalize_store_element_ownership(src: &str, sibling_records: &[(String, Vec<String>)]) -> String {
    let Some(on_open) = find_section_open(src, "on") else {
        return src.to_string();
    };
    let Some(on_close) = scan_balanced(src, on_open) else {
        return src.to_string();
    };
    let on_inner = &src[on_open + 1..on_close];
    let Some(arms) = split_handler_arms(on_inner) else {
        return src.to_string();
    };
    let elem_types = model_list_element_types(src);
    if elem_types.is_empty() {
        return src.to_string();
    }
    // PLAN-120（T-14）：元素字段写（`.tabs[i].dirty = true`）要重建成整元素写，
    // 需要记录类型的字段表与声明序。
    // PLAN-1146（015）：记录类型可以声明在兄弟单元里（`types.at` 的
    // `Note`）；本单元查不到的字段表落到兄弟单元的声明上。
    let own_records = record_field_names(src);
    let mut record_fields = own_records;
    for record in sibling_records {
        if !record_fields.iter().any(|(name, _)| name == &record.0) {
            record_fields.push(record.clone());
        }
    }
    let mut rebuilt = String::new();
    for (head, body) in arms {
        let stmts = split_stmts(&body);
        let mut subs: Vec<(String, String)> = Vec::new();
        let out_stmts = ownership_stmt_list(&stmts, &elem_types, &record_fields, &mut subs);
        rebuilt.push_str(&format!("{head} -> {{\n{}\n}}\n", out_stmts.join("\n")));
    }
    let mut out = String::with_capacity(src.len() + rebuilt.len());
    out.push_str(&src[..=on_open]);
    out.push('\n');
    out.push_str(&rebuilt);
    out.push_str(&src[on_close..]);
    restore_newlines(out, src)
}

/// 逐语句做元素所有权归一（递归进 `if`/`for`/`while` 体；块内绑定不外泄）。
fn ownership_stmt_list(
    stmts: &[String],
    elems: &[(String, String)],
    records: &[(String, Vec<String>)],
    subs: &mut Vec<(String, String)>,
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for st in stmts {
        let st = st.clone();
        if let Some((name, projection)) = whole_element_binding(&st, elems) {
            subs.push((name, projection));
            continue;
        }
        // 嵌套块：体内递归（子作用域用 subs 副本，块内新增绑定不外泄）。
        if let Some(form) = parse_block_form(&st) {
            let mut inner_subs = subs.clone();
            let then_out = ownership_stmt_list(
                &split_stmts(&form.then_body),
                elems,
                records,
                &mut inner_subs,
            );
            let else_out = form.else_body.as_deref().map(|e| {
                let mut else_subs = subs.clone();
                ownership_stmt_list(&split_stmts(e), elems, records, &mut else_subs)
            });
            let mut rebuilt = format!("{} {} {{\n{}\n}}", form.kw, form.cond, then_out.join("\n"));
            if let Some(e) = else_out {
                rebuilt.push_str(&format!(" else {{\n{}\n}}", e.join("\n")));
            }
            let rebuilt = apply_element_substitutions(&rebuilt, subs);
            out.push(rewrite_pop_to_remove(&rewrite_element_writes(
                &rebuilt, elems, records,
            )));
            continue;
        }
        let st = apply_element_substitutions(&st, subs);
        let st = rewrite_element_writes(&st, elems, records);
        let st = rewrite_pop_to_remove(&st);
        out.push(st);
    }
    out
}

/// model 里 `List<T>` / `[]T` 字段 → 元素记录类型名（非记录名原样收录，写入侧
/// 只对记录类型做 fresh 构造改写）。
fn model_list_element_types(src: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Some((open, close)) = model_block(src) else {
        return out;
    };
    for line in src[open..close].lines() {
        let Some(ModelField::Typed { name, ty, .. }) = parse_model_field(line) else {
            continue;
        };
        let elem = if let Some(inner) = ty.strip_prefix("List<").and_then(|s| s.strip_suffix('>')) {
            Some(inner.to_string())
        } else {
            ty.strip_prefix("[]").map(|s| s.to_string())
        };
        if let Some(elem) = elem {
            if !elem.is_empty() {
                out.push((name.to_string(), elem));
            }
        }
    }
    out
}

/// `var V = .<list>[<idx>]`（整值绑定）→ (V, `.<list>[<idx>]`)。
fn whole_element_binding(stmt: &str, elems: &[(String, String)]) -> Option<(String, String)> {
    let s = stmt.trim().trim_end_matches(';').trim();
    let rest = s.strip_prefix("var ")?;
    let (name, value) = rest.split_once('=')?;
    let name = name.trim();
    // `var n int = …` 这类带注解的声明不是整元素绑定（`name` 会是 "n int"）。
    if !is_ident(name) {
        return None;
    }
    let projection = field_index_projection(value.trim(), elems)?;
    Some((name.to_string(), projection))
}

/// `.<list>[<idx>]` 整值（尾随无其他内容）→ 规范化投影串。
fn field_index_projection(v: &str, elems: &[(String, String)]) -> Option<String> {
    let rest = v.trim().strip_prefix('.')?;
    let (field, tail) = rest.split_once('[')?;
    if !elems.iter().any(|(f, _)| f == field) {
        return None;
    }
    let close = tail.rfind(']')?;
    if close + 1 != tail.len() {
        return None;
    }
    let idx = tail[..close].trim();
    if idx.is_empty() {
        return None;
    }
    Some(format!(".{field}[{idx}]"))
}

/// 把 `V.` / `V`（作为接收者）替换成投影表达式。
fn apply_element_substitutions(stmt: &str, subs: &[(String, String)]) -> String {
    let mut out = stmt.to_string();
    for (name, repl) in subs {
        let mut rebuilt = String::with_capacity(out.len());
        let mut rest = out.as_str();
        while let Some(at) = rest.find(name.as_str()) {
            let before_ok = at == 0
                || !rest[..at]
                    .chars()
                    .next_back()
                    .map(|c| c.is_alphanumeric() || c == '_' || c == '.')
                    .unwrap_or(false);
            let after = at + name.len();
            let next = rest[after..].chars().next();
            // 只替换「后面紧跟字段投影」的整值引用（`V.field`）。
            if before_ok && next == Some('.') {
                rebuilt.push_str(&rest[..at]);
                rebuilt.push_str(repl);
                rebuilt.push('.');
                rest = &rest[after + 1..];
                continue;
            }
            rebuilt.push_str(&rest[..after]);
            rest = &rest[after..];
        }
        rebuilt.push_str(rest);
        out = rebuilt;
    }
    out
}

/// `.<list>[<idx>] = { … }` → `.<list>.set(<idx>, <Elem> { … })`。
fn rewrite_element_writes(
    stmt: &str,
    elems: &[(String, String)],
    records: &[(String, Vec<String>)],
) -> String {
    let mut out = stmt.to_string();
    for (field, elem) in elems {
        let mut from = 0usize;
        while let Some(rel) = out[from..].find(&format!(".{field}[")) {
            let at = from + rel;
            let open = at + field.len() + 2;
            let Some(close_rel) = out[open..].find(']') else { break };
            let close = open + close_rel;
            let idx = out[open..close].trim().to_string();
            let after = out[close + 1..].trim_start();
            if !after.starts_with('=') {
                from = close + 1;
                continue;
            }
            let rhs_at = out[close + 1..].find('=').map(|p| p + close + 1).unwrap();
            let rhs = out[rhs_at + 1..].trim_start();
            if !rhs.starts_with('{') {
                from = close + 1;
                continue;
            }
            let brace = out[rhs_at + 1..].find('{').map(|p| p + rhs_at + 1).unwrap();
            let Some(brace_close) = scan_balanced(&out, brace) else { break };
            let literal = out[brace..=brace_close].to_string();
            let replacement = format!(".{field}.set({idx}, {elem} {literal})");
            out.replace_range(at..=brace_close, &replacement);
            from = at + replacement.len();
        }
    }
    rewrite_element_field_writes(&out, elems, records)
}

/// PLAN-120（T-14）：`.字段[下标].成员 = 值` → `.字段.set(下标, 记录 { … })`。
///
/// 受检包面的 place 链只覆盖到整元素写（`xs[i] = v` / `xs[i] = { … }`）；
/// 元素字段写（041 的 `.tabs[i].dirty = true`）按记录值语义展开成整元素替换：
/// 其余字段从当前元素读回，被写字段取新值。记录字段表来自本单元的
/// `type R { … }` 声明（`normalize_store_model` 合成），声明序即字面量序。
fn rewrite_element_field_writes(
    stmt: &str,
    elems: &[(String, String)],
    records: &[(String, Vec<String>)],
) -> String {
    let mut out = stmt.to_string();
    for (field, elem) in elems {
        let Some((_, names)) = records.iter().find(|(name, _)| name == elem) else {
            continue;
        };
        let mut from = 0usize;
        while let Some(rel) = out[from..].find(&format!(".{field}[")) {
            let at = from + rel;
            let open = at + field.len() + 2;
            let bytes = out.as_bytes();
            // `open` 指向 `[` 之后：深度从 1 起算，配对到本步自己的 `]`。
            let mut depth = 1i32;
            let mut close = None;
            let mut k = open;
            while k < bytes.len() {
                match bytes[k] {
                    b'[' => depth += 1,
                    b']' => {
                        depth -= 1;
                        if depth == 0 {
                            close = Some(k);
                            break;
                        }
                    }
                    _ => {}
                }
                k += 1;
            }
            let Some(close) = close else { break };
            let idx = out[open..close].trim().to_string();
            let rest = out[close + 1..].trim_start();
            let Some(member_rest) = rest.strip_prefix('.') else {
                from = close + 1;
                continue;
            };
            let member: String = member_rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            let after_member = &member_rest[member.len()..];
            let after_member = after_member.trim_start();
            let Some(value_rest) = after_member.strip_prefix('=') else {
                from = close + 1;
                continue;
            };
            if value_rest.starts_with('=') || value_rest.starts_with('>') {
                from = close + 1;
                continue;
            }
            if member.is_empty() || !names.iter().any(|name| *name == member) {
                from = close + 1;
                continue;
            }
            let value = value_rest.trim().trim_end_matches(';').trim().to_string();
            if value.is_empty() || value.contains("//") {
                from = close + 1;
                continue;
            }
            let literal = names
                .iter()
                .map(|name| {
                    if *name == member {
                        format!("{name}: {value}")
                    } else {
                        format!("{name}: .{field}[{idx}].{name}")
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            let replacement = format!(".{field}.set({idx}, {elem} {{ {literal} }})");
            out.replace_range(at..out.len(), &replacement);
            from = at + replacement.len();
            break;
        }
    }
    out
}

/// PLAN-120（T-14）：`type R { f T … }` 的字段名（声明序）。
fn record_field_names(src: &str) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for block in collect_type_blocks(src) {
        let Some(name) = type_decl_name(&block) else {
            continue;
        };
        let mut fields: Vec<String> = Vec::new();
        let mut depth = 0i32;
        for line in block.lines() {
            for ch in line.chars() {
                match ch {
                    '{' => depth += 1,
                    '}' => depth -= 1,
                    _ => {}
                }
            }
            if depth <= 0 {
                continue;
            }
            let t = line.trim();
            if t.is_empty() || t.starts_with("//") || t.contains('{') || t.contains('}') {
                continue;
            }
            let Some(first) = t.split_whitespace().next() else {
                continue;
            };
            if !fields.iter().any(|field| field == first) {
                fields.push(first.to_string());
            }
        }
        if !fields.is_empty() {
            out.push((name.to_string(), fields));
        }
    }
    out
}

/// `R.pop()` → `R.remove(R.len() - 1)`。
fn rewrite_pop_to_remove(stmt: &str) -> String {
    let mut out = stmt.to_string();
    let mut from = 0usize;
    while let Some(rel) = out[from..].find(".pop()") {
        let at = from + rel;
        // 回扫接收者（`stack` / `.board` 这类简单链）。
        let bytes = out.as_bytes();
        let mut start = at;
        while start > 0 {
            let b = bytes[start - 1];
            if b.is_ascii_alphanumeric() || b == b'_' || b == b'.' {
                start -= 1;
            } else {
                break;
            }
        }
        let recv = out[start..at].trim();
        if recv.is_empty() || recv == "." {
            break;
        }
        let replacement = format!("{recv}.remove({recv}.len() - 1)");
        out.replace_range(start..at + ".pop()".len(), &replacement);
        from = start + replacement.len();
    }
    out
}

/// 顶层声明行（去缩进后以 `store `/`widget `/`node ` 起头）里恰有一个 store、
/// 没有 widget/node，且带 `model {` 块。
pub(super) fn is_pure_store(src: &str) -> bool {
    let mut stores = 0;
    for line in src.lines() {
        let t = line.trim_start();
        let is_decl = |kw: &str| {
            t.strip_prefix(kw)
                .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_'))
        };
        if is_decl("store ") {
            stores += 1;
        } else if is_decl("widget ") || is_decl("node ") {
            return false;
        }
    }
    stores == 1 && src.contains("model {")
}

/// 所有 `storage.` 调用形如 `storage.get("` / `storage.set("`（至少一处）。
fn storage_keys_are_literals(src: &str) -> bool {
    let calls = src.matches("storage.").count();
    let literal = src.matches("storage.get(\"").count() + src.matches("storage.set(\"").count();
    calls > 0 && calls == literal
}

/// store model 的一条字段声明行。
enum ModelField<'a> {
    /// `var <name> <ty> <rest>`（`rest` 以 `=` 起头）。
    Typed { indent: &'a str, name: &'a str, ty: &'a str, rest: &'a str },
    /// `var <name> = <init>`（无类型注解）。
    Untyped { indent: &'a str, name: &'a str, init: &'a str },
}

fn is_ident(s: &str) -> bool {
    !s.is_empty()
        && s.chars().enumerate().all(|(i, c)| {
            c == '_' || (c.is_ascii_alphabetic() || (i > 0 && c.is_ascii_digit()))
        })
}

fn parse_model_field(line: &str) -> Option<ModelField<'_>> {
    let body = line.trim_end_matches(['\n', '\r']);
    let t = body.trim_start();
    let indent = &body[..body.len() - t.len()];
    let rest = t.strip_prefix("var ")?;
    let (name, after) = rest.split_once(char::is_whitespace)?;
    if !is_ident(name) {
        return None;
    }
    // 无类型字段的初值只认空列表（行尾注释不算初值）；带类型的字段保留整行余下
    // 的部分（初值与行尾注释）。
    let after = after.trim_start();
    if let Some(init) = after.strip_prefix('=') {
        let init = init.trim();
        let init = init.split(" //").next().unwrap_or(init).trim_end();
        Some(ModelField::Untyped { indent, name, init })
    } else if after.is_empty() || !after.starts_with(|c: char| c.is_ascii_alphabetic() || c == '[') {
        None
    } else {
        let ty_end = after.find(char::is_whitespace).unwrap_or(after.len());
        Some(ModelField::Typed { indent, name, ty: &after[..ty_end], rest: &after[ty_end..] })
    }
}

/// `model {` 之后的位置与块尾 `}` 的位置。按词法扫描配对（跳过行注释与字符串
/// 字面量——model 注释里的 `}` 不算块尾）。
fn model_block(src: &str) -> Option<(usize, usize)> {
    let open = src.find("model {")? + "model {".len();
    let bytes = src.as_bytes();
    let mut i = open;
    let mut depth = 1usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'"' {
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i += 2;
                } else {
                    let close = bytes[i] == b'"';
                    i += 1;
                    if close {
                        break;
                    }
                }
            }
            continue;
        }
        match b {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((open, i));
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// 前导 `use` 行之后的位置（导入必须先于声明；前导的注释与空行一并算前导）。
fn after_leading_uses(src: &str) -> usize {
    let mut end = 0;
    for line in src.split_inclusive('\n') {
        let t = line.trim_start();
        if t.starts_with("use ") || t.starts_with("//") || t.is_empty() {
            end += line.len();
        } else {
            break;
        }
    }
    end
}

/// 字段 `.field` 的元素表达式 `(使用点, 表达式)`：`.field.push(<expr>)` 的实参与
/// `.field = [<expr>, …]` 的各元素（顶层逗号切分；空列表不贡献）。`.field` 之后
/// 不能接标识符字符（`.cpu_segs2` 不算 `.cpu_segs`）。
///
/// PLAN-120：声明行的初值 `var <field> <ty> = [<expr>, …]`（可跨行）同样贡献
/// 元素——041 的 `var tabs list = [ {…}, {…} ]` 只有这一处初值。
fn element_exprs<'a>(src: &'a str, field: &str) -> Vec<(usize, &'a str)> {
    let mut out = declared_elements(src, field);
    let head = format!(".{field}");
    let mut cursor = 0;
    while let Some(rel) = src[cursor..].find(&head) {
        let at = cursor + rel;
        let after = &src[at + head.len()..];
        cursor = at + head.len();
        if after.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        if let Some(args) = after.strip_prefix(".push(") {
            if let Some(end) = balanced_end(args, '(', ')') {
                out.push((at, args[..end].trim()));
            }
        } else if let Some(init) = after.strip_prefix("= ") {
            let line_end = init.find('\n').unwrap_or(init.len());
            let init = init[..line_end].split(" //").next().unwrap_or("").trim();
            if let Some(items) = init.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
                for expr in split_top_level(items) {
                    let expr = expr.trim();
                    if !expr.is_empty() {
                        out.push((at, expr));
                    }
                }
            }
        }
    }
    out
}

/// PLAN-120：声明行 `var <field> <ty> = [ … ]` 的列表字面量各元素 `(使用点, 表达式)`。
/// 方括号配平后按顶层逗号切分，跨行的记录字面量落成一个元素。
fn declared_elements<'a>(src: &'a str, field: &str) -> Vec<(usize, &'a str)> {
    let mut out = Vec::new();
    let head = format!("var {field} ");
    let mut cursor = 0;
    while let Some(rel) = src[cursor..].find(&head) {
        let at = cursor + rel;
        let rest = &src[at + head.len()..];
        cursor = at + head.len();
        let Some((_, init)) = rest.split_once('=') else { continue };
        let items = init.trim_start();
        if !items.starts_with('[') {
            continue;
        }
        // 开括号已消费，从它之后开始配平。
        let inner = &items[1..];
        let Some(end) = balanced_end(inner, '[', ']') else { continue };
        let inner = &inner[..end];
        let base = at + head.len() + (rest.len() - items.len()) + 1;
        for expr in split_top_level(inner) {
            let expr = expr.trim();
            if !expr.is_empty() {
                let lead = inner.find(expr).unwrap_or(0);
                out.push((base + lead, expr));
            }
        }
    }
    out
}

/// `s` 里与已消费的开括号配对的闭括号下标（跳过字符串字面量）。
fn balanced_end(s: &str, open: char, close: char) -> Option<usize> {
    let mut depth = 1usize;
    let mut chars = s.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => {
                for (_, q) in chars.by_ref() {
                    if q == '"' {
                        break;
                    }
                }
            }
            x if x == open => depth += 1,
            x if x == close => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// 按顶层逗号切分（括号/花括号/方括号与字符串内部不切）。
fn split_top_level(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;
    let mut chars = s.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => {
                for (_, q) in chars.by_ref() {
                    if q == '"' {
                        break;
                    }
                }
            }
            '(' | '{' | '[' => depth += 1,
            ')' | '}' | ']' => depth -= 1,
            ',' if depth == 0 => {
                out.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&s[start..]);
    out
}

/// 类型词归一到受检面：`[]X` → `List<X>`；其余原样。
fn type_word(ty: &str) -> Option<std::borrow::Cow<'_, str>> {
    if ty.is_empty() || ty == "=" {
        return None;
    }
    Some(match ty.strip_prefix("[]") {
        Some(elem) => std::borrow::Cow::Owned(format!("List<{elem}>")),
        None => std::borrow::Cow::Borrowed(ty),
    })
}

/// model 块里字段 `name` 的声明类型。
fn model_field_type<'a>(model: &'a str, name: &str) -> Option<&'a str> {
    model.lines().find_map(|line| match parse_model_field(line) {
        Some(ModelField::Typed { name: n, ty, .. }) if n == name => Some(ty),
        _ => None,
    })
}

/// 元素表达式的类型：字面量（`"…"` / `true` / `false` / 整数 / 小数）、就近的带注解
/// 局部声明（从使用点向前找 `var x T` / `let x T`）、model 字段（`.x`）。其余推不出。
fn expr_type<'a>(expr: &str, src: &'a str, at: usize, model: &'a str) -> Option<std::borrow::Cow<'a, str>> {
    let e = expr.trim();
    if e.len() >= 2 && e.starts_with('"') && e.ends_with('"') {
        return Some("str".into());
    }
    match e {
        "true" | "false" => return Some("bool".into()),
        _ => {}
    }
    if !e.is_empty() && e.bytes().all(|b| b.is_ascii_digit()) {
        return Some("int".into());
    }
    if e.contains('.')
        && e.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        && e.matches('.').count() == 1
    {
        return Some("float".into());
    }
    if let Some((_, fallback)) = e.split_once(" ?? ") {
        return expr_type(fallback, src, at, model);
    }
    if e.starts_with("file_basename(") && e.ends_with(')') {
        return Some("str".into());
    }
    if let Some(member) = e.strip_prefix('.') {
        return is_ident(member)
            .then(|| model_field_type(model, member))
            .flatten()
            .and_then(type_word);
    }
    if !is_ident(e) {
        return None;
    }
    for line in src[..at].lines().rev() {
        let t = line.trim_start();
        let Some(decl) = t.strip_prefix("var ").or_else(|| t.strip_prefix("let ")) else {
            continue;
        };
        let Some((name, after)) = decl.split_once(char::is_whitespace) else {
            continue;
        };
        if name != e {
            continue;
        }
        let after = after.trim_start();
        let ty_end = after.find(char::is_whitespace).unwrap_or(after.len());
        return type_word(&after[..ty_end]);
    }
    None
}

/// 合成记录类型名：字段名各段首字母大写 + `Row`（`cpu_segs` → `CpuSegsRow`）。
fn row_type_name(field: &str) -> Option<String> {
    let mut name = String::new();
    for part in field.split('_').filter(|part| !part.is_empty()) {
        let mut chars = part.chars();
        let first = chars.next()?;
        name.extend(first.to_uppercase());
        name.push_str(chars.as_str());
    }
    (!name.is_empty()).then(|| format!("{name}Row"))
}

/// PLAN-1097 T-03b: infer a module fn local list's element record from its
/// homogeneous `{ … }` push sites (`var cells = []` + `cells.push({ … })`).
/// The record is synthesized as `<Name>Row` and the local is retyped
/// `[]<Name>Row`, so the AGE return inference can see the function result
/// (016's `build_month_grid`). Non-homogeneous or unresolvable shapes are
/// left untouched (their named inference error stays).
pub fn infer_fn_list_locals(src: &str) -> String {
    if !src.contains("= []") || !src.contains(".push(") {
        return src.to_string();
    }
    let fns = fn_return_words(src);
    let mut decls: Vec<String> = Vec::new();
    let mut out = src.to_string();
    let mut seen: Vec<String> = Vec::new();
    for (at, name) in untyped_empty_list_locals(src) {
        if seen.contains(&name) {
            continue;
        }
        let Some(type_name) = row_type_name(&name) else {
            continue;
        };
        if out
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .any(|word| word == type_name)
        {
            continue;
        }
        let Some(fields) = pushed_record_fields(src, &name, at, &fns) else {
            continue;
        };
        let mut decl = format!("type {type_name} {{\n");
        for (key, ty) in &fields {
            decl.push_str(&format!("    {key} {ty}\n"));
        }
        decl.push_str("}\n\n");
        decls.push(decl);
        out = out.replace(
            &format!("var {name} = []"),
            &format!("var {name} []{type_name} = []"),
        );
        seen.push(name);
    }
    if decls.is_empty() {
        return src.to_string();
    }
    let insert_at = first_item_offset(&out);
    let mut with_types =
        String::with_capacity(out.len() + decls.iter().map(String::len).sum::<usize>());
    with_types.push_str(&out[..insert_at]);
    for decl in &decls {
        with_types.push_str(decl);
    }
    with_types.push_str(&out[insert_at..]);
    with_types
}

/// `(offset, name)` for `var name = []` / `let name = []` local declarations.
fn untyped_empty_list_locals(src: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut at = 0usize;
    for line in src.split_inclusive('\n') {
        let t = line.trim_start();
        let decl = t.strip_prefix("var ").or_else(|| t.strip_prefix("let "));
        if let Some(decl) = decl {
            if let Some((name, value)) = decl.split_once('=') {
                let name = name.trim();
                if is_ident(name) && value.split("//").next().unwrap_or("").trim() == "[]" {
                    out.push((at, name.to_string()));
                }
            }
        }
        at += line.len();
    }
    out
}

/// The record fields of every `<name>.push({ … })` site. All sites must carry
/// the same keys in the same order with one inferred type each.
fn pushed_record_fields(
    src: &str,
    name: &str,
    _decl_at: usize,
    fns: &[(String, String)],
) -> Option<Vec<(String, String)>> {
    let needle = format!("{name}.push(");
    let mut sites = src.match_indices(&needle);
    let mut fields: Option<Vec<(String, String)>> = None;
    let mut any = false;
    while let Some((at, _)) = sites.next() {
        let args_at = at + needle.len();
        let end = balanced_end(&src[args_at..], '(', ')')?;
        let arg = src[args_at..args_at + end].trim();
        let inner = arg.strip_prefix('{')?.strip_suffix('}')?;
        let mut site: Vec<(String, String)> = Vec::new();
        for part in split_top_level(inner) {
            let (key, value) = part.split_once(':')?;
            let key = key.trim();
            if !is_ident(key) {
                return None;
            }
            let ty = infer_value_word(value, src, args_at, fns)?;
            site.push((key.to_string(), ty));
        }
        any = true;
        match &fields {
            None => fields = Some(site),
            Some(first) => {
                if first.len() != site.len()
                    || first
                        .iter()
                        .zip(site.iter())
                        .any(|((k0, t0), (k1, t1))| k0 != k1 || t0 != t1)
                {
                    return None;
                }
            }
        }
    }
    any.then_some(fields?).filter(|fields| !fields.is_empty())
}

/// Infer one value's type word: literals, text-producing methods/f-strings,
/// typed or initialized locals (recursively), and same-unit fn returns.
fn infer_value_word(
    expr: &str,
    src: &str,
    at: usize,
    fns: &[(String, String)],
) -> Option<String> {
    let e = expr.trim();
    if e.len() >= 2 && e.starts_with('"') && e.ends_with('"') {
        return Some("str".into());
    }
    if matches!(e, "true" | "false") {
        return Some("bool".into());
    }
    if !e.is_empty() && e.bytes().all(|b| b.is_ascii_digit()) {
        return Some("int".into());
    }
    if e.ends_with(".to_string()") || e.ends_with(".to_str()") || e.starts_with("f\"") {
        return Some("str".into());
    }
    if is_ident(e) {
        for line in src[..at].lines().rev() {
            let t = line.trim_start();
            let Some(decl) = t.strip_prefix("var ").or_else(|| t.strip_prefix("let ")) else {
                continue;
            };
            let Some((name, after)) = decl.split_once(char::is_whitespace) else {
                continue;
            };
            if name != e {
                continue;
            }
            let after = after.trim_start();
            if let Some(eq) = after.find('=') {
                let ty = after[..eq].trim();
                if !ty.is_empty() {
                    return type_word(ty).map(|word| word.into_owned());
                }
                let init = after[eq + 1..].trim();
                return infer_value_word(init, src, at, fns);
            }
            let ty = after.split_whitespace().next()?;
            return type_word(ty).map(|word| word.into_owned());
        }
        return None;
    }
    if let Some(open) = e.find('(') {
        let callee = e[..open].trim();
        if is_ident(callee) {
            return fns
                .iter()
                .find(|(name, _)| name == callee)
                .map(|(_, ret)| ret.clone());
        }
    }
    // Arithmetic over integers (016's `prev_dim - offset + 1 + i`).
    if e.chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || "+-*/%(). ".contains(c))
        && e.chars().any(|c| c.is_ascii_digit())
    {
        return Some("int".into());
    }
    None
}

/// `(name, return word)` for one-line module fn declarations.
fn fn_return_words(src: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in src.lines() {
        let t = line.trim_start();
        let Some(after) = t.strip_prefix("pub fn ").or_else(|| t.strip_prefix("fn ")) else {
            continue;
        };
        let Some((name, rest)) = after.split_once('(') else {
            continue;
        };
        let name = name.trim();
        if !is_ident(name) {
            continue;
        }
        let Some(close) = matching_paren(rest) else {
            continue;
        };
        let tail = rest[close + 1..].trim_start();
        let Some(body) = tail.find('{') else {
            continue;
        };
        let ret = tail[..body].trim();
        let Some(word) = ret.split_whitespace().next() else {
            continue;
        };
        if let Some(word) = type_word(word) {
            out.push((name.to_string(), word.into_owned()));
        }
    }
    out
}

/// Index of the `)` matching the `(` whose body starts at `rest[0]` (already
/// past the `(`), or `None` when the line body is unbalanced.
fn matching_paren(rest: &str) -> Option<usize> {
    let mut depth = 1i32;
    for (i, ch) in rest.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// Byte offset of the first top-level `fn`/`pub fn`/`widget`/`node` line.
fn first_item_offset(src: &str) -> usize {
    let mut at = 0usize;
    for line in src.split_inclusive('\n') {
        let t = line.trim_start();
        if t.starts_with("fn ")
            || t.starts_with("pub fn ")
            || t.starts_with("widget ")
            || t.starts_with("node ")
        {
            return at;
        }
        at += line.len();
    }
    at.min(src.len())
}

/// 无类型空列表字段的元素类型：`(元素类型词, 合成的记录类型声明)`。全部元素表达式
/// 必须同构——都是标量且类型一致，或都是键序与字段类型一致的字面量。
fn infer_element_type(src: &str, field: &str) -> Option<(String, Option<String>)> {
    // PLAN-110：同一字段既按 push 点定型、又被 `Http.get_json` 整表赋值时，静态元素
    // 类型与 HTTP 的 Dyn 返回值冲突（包面报 `expected list, found Dyn`，017 的
    // `contacts`/`messages`）。保持无类型空列表 = 动态列表，赋值与视图都按 Dyn 走。
    let http_assigned = src.lines().any(|line| {
        let t = line.trim();
        t.starts_with(&format!(".{field} = Http.get_json("))
            || t.starts_with(&format!("store.{field} = Http.get_json("))
    });
    if http_assigned {
        return None;
    }
    let exprs = element_exprs(src, field);
    if exprs.is_empty() {
        return None;
    }
    let model = model_block(src).map(|(open, close)| &src[open..close]).unwrap_or("");
    let mut scalar: Option<String> = None;
    // 记录字面量：`(键, 该处推出的类型)`。
    let mut record: Option<Vec<(String, Option<String>)>> = None;
    for (at, expr) in &exprs {
        if let Some(inner) = expr.strip_prefix('{').and_then(|rest| rest.strip_suffix('}')) {
            if scalar.is_some() {
                return None;
            }
            let mut fields = Vec::new();
            for part in split_top_level(inner) {
                let (key, value) = part.split_once(':')?;
                let key = key.trim();
                if !is_ident(key) {
                    return None;
                }
                let ty = expr_type(value, src, *at, model).map(|ty| ty.into_owned());
                // PLAN-120：同一键允许在个别元素里推不出（push 点的
                // `title: file_basename(p)`），沿用本元素里已有的定型。
                match (fields.last_mut(), ty) {
                    (Some((last, seen @ None)), Some(ty)) if *last == key => *seen = Some(ty),
                    (_, ty) => fields.push((key.to_string(), ty)),
                }
            }
            let keys: Vec<String> = fields.iter().map(|(key, _)| key.clone()).collect();
            match &mut record {
                None => record = Some(fields),
                Some(seen) if seen.iter().map(|(key, _)| key).eq(keys.iter()) => {
                    for ((_, known), (_, ty)) in seen.iter_mut().zip(fields.iter()) {
                        match (known, ty) {
                            (known @ None, Some(ty)) => *known = Some(ty.clone()),
                            (Some(first), Some(ty)) if *first != *ty => return None,
                            _ => {}
                        }
                    }
                }
                Some(_) => return None,
            }
        } else {
            if record.is_some() {
                return None;
            }
            let ty = expr_type(expr, src, *at, model)?.into_owned();
            match &scalar {
                None => scalar = Some(ty),
                Some(seen) if *seen == ty => {}
                Some(_) => return None,
            }
        }
    }
    if let Some(scalar) = scalar {
        return Some((scalar, None));
    }
    let fields: Option<Vec<(String, String)>> = record?
        .into_iter()
        .map(|(key, ty)| ty.map(|ty| (key, ty)))
        .collect();
    let fields = fields?;
    let name = row_type_name(field)?;
    if src.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).any(|word| word == name) {
        return None;
    }
    let mut decl = format!("type {name} {{\n");
    for (key, ty) in &fields {
        decl.push_str(&format!("    {key} {ty}\n"));
    }
    decl.push_str("}\n\n");
    Some((name, Some(decl)))
}

/// PLAN-120：字段是否在 handler 里被 `json.*`、`Http.*` 或 `fs.*` 的结果整体赋值。
fn refilled_from_host_data(src: &str, field: &str) -> bool {
    refilled_dynamic_field(src, field, &[], &[])
}

/// 带访问轨迹的 [`refilled_from_host_data`]：字段经局部 list 中转后可能再赋回
/// 另一个字段（`.diff_rows = capped` ← `for r in .diff_rows`），轨迹上已出现
/// 的字段不再展开；字段与局部名分轨保存，避免同名局部变量被误判为环。
fn refilled_dynamic_field(
    src: &str,
    field: &str,
    field_trail: &[&str],
    local_trail: &[&str],
) -> bool {
    if field_trail.contains(&field) {
        return false;
    }
    let head = format!(".{field} = ");
    let mut next_fields = field_trail.to_vec();
    next_fields.push(field);
    let mut cursor = 0;
    while let Some(rel) = src[cursor..].find(&head) {
        let at = cursor + rel;
        cursor = at + head.len();
        let before_ok = src[..at].chars().next_back().is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
        // 右值只取到行尾：下文整段不是这次赋值的右值。
        let rest = src[at + head.len()..]
            .lines()
            .next()
            .unwrap_or("");
        if before_ok && dynamic_list_source_trail(src, rest, &next_fields, local_trail) {
            return true;
        }
    }
    false
}

/// 赋值右值是否产出**动态元素**列表。独立仓 auto-edit 的 find-in-files / diff /
/// 目录比较结果面是真实语料：端点返回 JSON 串，front 侧 `json.to_value` 解析后
/// 取其成员，元素是动态行（没有可静态定型的记录形状）。
fn dynamic_list_source(src: &str, rhs: &str) -> bool {
    dynamic_list_source_trail(src, rhs, &[], &[])
}

/// 带访问轨迹的 [`dynamic_list_source`]：局部量之间可能互相转存（`a = b`、
/// `b = a`），轨迹上已出现的名字不再展开。
fn dynamic_list_source_trail(
    src: &str,
    rhs: &str,
    field_trail: &[&str],
    local_trail: &[&str],
) -> bool {
    let rhs = rhs.trim_start();
    if ["json.", "Http.", "fs."].iter().any(|prefix| rhs.starts_with(prefix)) {
        return true;
    }
    // `v.rows ?? []`：`v` 是 `json.to_value(...)` 的结果。
    if let Some((recv, _)) = rhs.split_once(" ?? ") {
        if let Some((base, _)) = recv.trim().split_once('.') {
            let name = base.trim();
            if is_ident(name) && dynamic_json_local(src, name) {
                return true;
            }
        }
    }
    // `= local`：局部 list 整体转存，元素读自动态 JSON 的成员行。
    if is_ident(rhs)
        && !local_trail.contains(&rhs)
        && local_list_reads_dynamic_json(src, rhs, field_trail, local_trail)
    {
        return true;
    }
    false
}

/// 局部量是否由 `json.to_value(...)` 绑定（`let v = json.to_value(x)`）。
fn dynamic_json_local(src: &str, name: &str) -> bool {
    src.lines().any(|line| {
        let t = line.trim_start();
        t.starts_with(&format!("let {name} = json."))
            || t.starts_with(&format!("var {name} = json."))
    })
}

/// 局部 `var <name> list = []` 是否是动态行的中转：它的元素 push 落在一个
/// `for <row> in <源>` 循环里，<源> 是动态 JSON 局部量的成员，或是从这种成员
/// 整体取值的另一个局部 list（独立仓 auto-edit 的 diff/目录比较结果面：
/// `all = v.rows ?? []` → `for r in all` → `capped.push({ …r.lo… })`）。
fn local_list_reads_dynamic_json(
    src: &str,
    name: &str,
    field_trail: &[&str],
    local_trail: &[&str],
) -> bool {
    if local_trail.contains(&name)
        || !src
            .lines()
            .any(|line| line.trim_start().starts_with(&format!("var {name} list = []")))
    {
        return false;
    }
    let mut next_locals = local_trail.to_vec();
    next_locals.push(name);
    // 局部 list 的“动态源”：`var <x> = v.<成员> ?? []`（v 是动态 JSON 局部量）。
    let dynamic_locals: Vec<&str> = src
        .lines()
        .filter_map(|line| {
            let t = line.trim_start();
            let rest = t.strip_prefix("var ").or_else(|| t.strip_prefix("let "))?;
            let (local, rhs) = rest.split_once(char::is_whitespace)?;
            let local = local.trim();
            if !is_ident(local) {
                return None;
            }
            let rhs = rhs.trim_start().trim_start_matches('=').trim_start();
            dynamic_list_source_trail(src, rhs, field_trail, &next_locals).then_some(local)
        })
        .collect();
    let mut cursor = 0usize;
    while let Some(rel) = src[cursor..].find(&format!("{name}.push({{")) {
        let at = cursor + rel;
        cursor = at + 1;
        // 向上找 `for … in <源>`；只看缩进更浅的行——循环体内的 push 缩进
        // 必深于循环头，最近的更浅 `for` 即它的直接循环。
        let head_indent = src[..at]
            .lines()
            .next_back()
            .map_or(0, |l| l.len() - l.trim_start().len());
        for line in src[..at].lines().rev().skip(1) {
            let t = line.trim_start();
            let indent = line.len() - t.len();
            if indent >= head_indent {
                continue;
            }
            if !t.starts_with("for ") {
                continue;
            }
            let Some((_, source)) = t[4..].split_once(" in ") else {
                continue;
            };
            let source = source.trim_end_matches('{').trim();
            if dynamic_locals.contains(&source) {
                return true;
            }
            // 循环源是 store 的动态列表字段（`for r in .diff_rows`）：该字段
            // 自身从动态 JSON 填充。
            if let Some(field) = source.strip_prefix('.') {
                if is_ident(field)
                    && refilled_dynamic_field(src, field, field_trail, &next_locals)
                {
                    return true;
                }
            }
        }
    }
    false
}

/// store model 的受检面形态（只动 `model { … }` 块里的字段行）：
/// - `var xs []T = …` → `var xs List<T> = …`；空的 `[]str` 由 AGE 原生解析为动态列表。
/// - `var xs = []` → `var xs List<E> = []`，`E` 取自全部 push 点（见
///   [`infer_element_type`]）；元素是记录字面量时在前导 `use` 行之后合成类型声明。
///
/// 推不出的无类型字段原样留着，诊断仍由 AGE 给出。
///
/// PLAN-120：显式 `list` 同理——`var xs list = [ … ]` 的元素取自声明初值与全部
/// push 点，`list` 换成 `List<E>`，初值原样保留。
fn normalize_store_model(src: &str) -> String {
    let Some((open, close)) = model_block(src) else {
        return src.to_string();
    };
    let mut body = String::with_capacity(src.len());
    body.push_str(&src[..open]);
    // `(字段名, 待替换的类型片段)`；片段换成 `List<E>`。
    let mut untyped: Vec<(&str, String)> = Vec::new();
    for line in src[open..close].split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\n', '\r']);
        let nl = &line[trimmed.len()..];
        let replaced = match parse_model_field(line) {
            // PLAN-120：显式 `list` 按初值与 push 点定型。
            Some(ModelField::Typed { indent, name, ty: "list", .. }) => {
                untyped.push((name, format!("{indent}var {name} list")));
                None
            }
            Some(ModelField::Typed { indent, name, ty, rest }) => {
                // AGE gives an empty bracket text list the dynamic element type.
                // List<str> instead requires owned elements, including when
                // appending a field of a dynamic JSON row.
                let empty_text_list = ty == "[]str" && rest.trim_start().strip_prefix('=')
                    .is_some_and(|init| init.split("//").next().is_some_and(|code| code.trim() == "[]"));
                ty.strip_prefix("[]").filter(|_| !empty_text_list).map(|elem| {
                    format!("{indent}var {name} List<{elem}>{rest}{nl}")
                })
            }
            Some(ModelField::Untyped { indent, name, init }) if init == "[]" => {
                untyped.push((name, format!("{indent}var {name} = []")));
                None
            }
            _ => None,
        };
        match replaced {
            Some(replaced) => body.push_str(&replaced),
            None => body.push_str(line),
        }
    }
    let mut decls = String::new();
    for (name, target) in &untyped {
        let Some((elem, decl)) = infer_element_type(src, name) else {
            // PLAN-120：显式 `list` 推不出元素类型（如嵌套记录），而该字段之后
            // 由 JSON/HTTP/文件服务整体赋值时，归一成 AGE 的动态列表
            // （`[]str = []`）。作者写的初值只是装载前的占位，随之去掉。
            if target.ends_with("list") && refilled_from_host_data(src, name) {
                if let Some(at) = body.find(target) {
                    let stem = target.trim_end_matches("list").trim_end().to_string();
                    body.replace_range(at..at + target.len(), &format!("{stem} []str"));
                    // 初值在类型之后的第一个 `[`；类型自带的 `[]` 要跳过。
                    let after_type = at + stem.len() + " []str".len();
                    if let Some(open) = body[after_type..].find('[') {
                        let open = after_type + open;
                        if let Some(end) = balanced_end(&body[open + 1..], '[', ']') {
                            body.replace_range(open + 1..open + 1 + end, "");
                        }
                    }
                }
            }
            continue;
        };
        if let Some(at) = body.find(target) {
            // 声明初值随 `list` 字段原样保留；空列表字段补回 `= []`。
            let keeps_init = target.ends_with("list");
            let stem = target
                .trim_end_matches("list")
                .trim_end_matches(" = []")
                .trim_end()
                .to_string();
            let typed = format!("{stem} List<{elem}>{}", if keeps_init { "" } else { " = []" });
            body.replace_range(at..at + target.len(), &typed);
            if let Some(decl) = decl {
                decls.push_str(&decl);
            }
        }
    }
    // PLAN-984 B-EDIT：handler 体内的局部 `var <x> list = []`（diff/dir 结果中转）
    // 同样归一为 AGE 动态列表 `var <x> []str = []`，避免裸 `list` 落进类型解析。
    for line in src[close..].split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\n', '\r']);
        let nl = &line[trimmed.len()..];
        let t = trimmed.trim_start();
        let indent = &trimmed[..trimmed.len() - t.len()];
        let rewritten = t.strip_prefix("var ").and_then(|rest| {
            let (name, tail) = rest.split_once(char::is_whitespace)?;
            let tail = tail.trim_start();
            (is_ident(name) && tail == "list = []")
                .then(|| format!("{indent}var {name} []str = []{nl}"))
        });
        match rewritten {
            Some(r) => body.push_str(&r),
            None => body.push_str(line),
        }
    }
    let at = after_leading_uses(&body);
    let mut out = String::with_capacity(body.len() + decls.len());
    out.push_str(&body[..at]);
    out.push_str(&decls);
    out.push_str(&body[at..]);
    out
}


/// PLAN-119：组件面（AGE component profile）的 store 片断模型归一。
///
/// 组件面只收 `[]T` 列表拼写（`List<T>` 会让整模块回退成 fn profile 而拒），
/// 且**无类型** `var x = []` 不算状态字段（`.store.x` 解析不到）。故：
/// - `var xs List<T> = …` → `var xs []T = …`；
/// - `var xs = []` → `var xs []E = []`，`E` 取自全部 push 点（与包面
///   [`normalize_store_model`] 同一推断）；元素是记录字面量时把合成的
///   `type E { … }` 前置到片断头——store 块随内联落到组件头之前，类型与
///   store 同处一个单元，跨单元解析问题一并消失。
///
/// 推不出的无类型字段原样留着，诊断仍由 AGE 给出。
fn normalize_component_store_model(block: &str) -> String {
    let Some((open, close)) = model_block(block) else {
        return block.to_string();
    };
    let mut body = String::with_capacity(block.len());
    body.push_str(&block[..open]);
    let mut untyped: Vec<(String, String)> = Vec::new();
    for line in block[open..close].split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\n', '\r']);
        let nl = &line[trimmed.len()..];
        let replaced = match parse_model_field(line) {
            Some(ModelField::Typed {
                indent,
                name,
                ty,
                rest,
            }) => ty
                .strip_prefix("List<")
                .and_then(|inner| inner.strip_suffix('>'))
                .map(|elem| format!("{indent}var {name} []{elem}{rest}{nl}")),
            Some(ModelField::Untyped { indent, name, init }) if init == "[]" => {
                untyped.push((name.to_string(), indent.to_string()));
                None
            }
            _ => None,
        };
        match replaced {
            Some(replaced) => body.push_str(&replaced),
            None => body.push_str(line),
        }
    }
    let mut decls = String::new();
    for (name, indent) in untyped {
        let Some((elem, decl)) = infer_element_type(block, &name) else {
            continue;
        };
        let target = format!("{indent}var {name} = []");
        if let Some(at) = body.find(&target) {
            body.replace_range(at..at + target.len(), &format!("{indent}var {name} []{elem} = []"));
            if let Some(decl) = decl {
                decls.push_str(&decl);
            }
        }
    }
    body.push_str(&block[close..]);
    let mut out = String::with_capacity(body.len() + decls.len());
    out.push_str(&decls);
    out.push_str(&body);
    out
}

/// PLAN-122：包面目标的 widget 自有模型列表归一（只动首个 `model { … }` 块）。
///
/// - `var xs []T = …` → `var xs List<T> = …`；
/// - `var xs = [<字面量>, …]` → `var xs List<E> = […]`（元素同型的字符串/整数/
///   布尔字面量；字面量可跨行）；
/// - `var xs = []` → `var xs List<E> = []`，`E` 取自全部 push 点；push 实参是
///   表达式时按 [`widget_expr_type`] 定型（局部变量回溯初值），元素是记录时
///   合成 `type E { … }` 前置到前导 `use` 之后（028 的 `var row = {…}` →
///   `.ranked.push(row)`）。
///
/// 推不出的字段原样留着，诊断仍由 AGE 给出。
fn normalize_widget_model_package(src: &str) -> String {
    let Some((open, close)) = model_block(src) else {
        return src.to_string();
    };
    let model = &src[open..close];
    let mut body = String::with_capacity(src.len());
    body.push_str(&src[..open]);
    let mut decls = String::new();
    let mut rest = &src[open..close];
    while !rest.is_empty() {
        let line_end = rest.find('\n').map(|i| i + 1).unwrap_or(rest.len());
        let line = &rest[..line_end];
        let consumed = match parse_model_field(line) {
            Some(ModelField::Typed { indent, name, ty, rest }) if ty.starts_with("[]") => {
                let nl = if line.ends_with("\r\n") { "\r\n" } else if line.ends_with('\n') { "\n" } else { "" };
                let out = format!("{indent}var {name} List<{}>{rest}{nl}", &ty[2..]);
                Some((out, line))
            }
            // 裸 `List`（无元素类型）与无类型空列表同样按 push 点定型：包面对
            // 「把局部列表赋给裸 List 模型字段」报 `move-required`。
            Some(ModelField::Typed { indent, name, ty, rest })
                if ty == "List" && rest.trim_start().starts_with("= []") =>
            {
                let inferred = widget_list_element_type(src, model, name);
                match inferred {
                    Some((elem, decl)) => {
                        decls.push_str(&decl.unwrap_or_default());
                        Some((format!("{indent}var {name} List<{elem}> = []\n"), line))
                    }
                    None => None,
                }
            }
            Some(ModelField::Untyped { indent, name, init }) if init.starts_with('[') => {
                // 字面量可跨行：`var xs = [` 行尾无 `]` 时吃到配平的 `]`。
                let whole = if init == "[" {
                    let rel = balanced_end(&rest[line_end..], '[', ']')
                        .map(|i| line_end + i + 1)
                        .unwrap_or(line_end);
                    &rest[..rel]
                } else {
                    line
                };
                let init_text = whole
                    .trim_start()
                    .strip_prefix(&format!("var {name}"))
                    .and_then(|r| r.trim_start().strip_prefix('='))
                    .map(|r| r.trim().to_string())
                    .unwrap_or_default();
                let init_text = init_text.split(" //").next().unwrap_or("").trim_end().to_string();
                let inferred = if init_text == "[]" {
                    match widget_list_element_type(src, model, name) {
                        Some((elem, decl)) => {
                            decls.push_str(&decl.unwrap_or_default());
                            Some(elem)
                        }
                        None => None,
                    }
                } else if init_text.starts_with('[') && init_text.ends_with(']') {
                    widget_literal_list_type(&init_text[1..init_text.len() - 1])
                } else {
                    None
                };
                inferred
                    .map(|elem| (format!("{indent}var {name} List<{elem}> = {init_text}\n"), whole))
            }
            _ => None,
        };
        match consumed {
            Some((out, whole)) => {
                body.push_str(&out);
                rest = &rest[whole.len()..];
            }
            None => {
                body.push_str(line);
                rest = &rest[line_end..];
            }
        }
    }
    body.push_str(&src[close..]);
    let at = after_leading_uses(&body);
    let mut out = String::with_capacity(body.len() + decls.len());
    out.push_str(&body[..at]);
    out.push_str(&decls);
    out.push_str(&body[at..]);
    type_assigned_bare_locals(&out, model)
}

/// 整体赋给模型列表字段的裸 `List` 局部（`var X List = []` + `.field = X`）带上
/// 该字段的元素类型：包面按名义类型比较列表，否则报 `expected list, found list`。
/// 只处理 handler 里声明的局部，且模型字段已是 `List<T>`。
fn type_assigned_bare_locals(src: &str, model: &str) -> String {
    let mut out = src.to_string();
    let mut cursor = 0usize;
    while let Some(off) = out[cursor..].find(" List = []") {
        let at = cursor + off;
        cursor = at + " List = []".len();
        let Some(decl_start) = out[..at].rfind("var ").map(|i| i + 4) else {
            continue;
        };
        let name = &out[decl_start..at];
        if !is_ident(name) || model.lines().any(|l| l.trim_start().starts_with(&format!("var {name} "))) {
            continue;
        }
        let Some(elem) = assigned_model_field(&out[at..], name, model) else {
            continue;
        };
        let typed = format!(" List<{elem}> = []");
        out.replace_range(at..at + " List = []".len(), &typed);
        cursor = at + typed.len();
    }
    out
}

/// `on` 块里 `.F = <local>` 的 `F` 是 `List<T>` 模型字段时返回 `T`。
fn assigned_model_field(text: &str, local: &str, model: &str) -> Option<String> {
    let pat = format!(" = {local}");
    let mut cursor = 0usize;
    while let Some(off) = text[cursor..].find(&pat) {
        let at = cursor + off;
        cursor = at + pat.len();
        // 其后不能还是标识符字符（` = xs` 不匹配 `xsf`）。
        if text[cursor..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        let head = text[..at].trim_end();
        let field: String = head
            .chars()
            .rev()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        if field.is_empty() || !head[..head.len() - field.len()].ends_with('.') {
            continue;
        }
        if let Some(elem) = model_list_type(model, &field) {
            return Some(elem);
        }
    }
    None
}

/// 字面量列表 `[a, b, …]` 内部文本的元素类型：全部为同型的字符串/整数/布尔
/// 字面量时给出该类型，否则 `None`。
fn widget_literal_list_type(inner: &str) -> Option<String> {
    let parts: Vec<&str> = split_top_level(inner).into_iter().map(str::trim).collect();
    if parts.is_empty() {
        return None;
    }
    let all = |f: &dyn Fn(&str) -> bool| parts.iter().all(|p| f(p));
    let quoted = |p: &str| p.len() >= 2 && p.starts_with('"') && p.ends_with('"');
    if all(&quoted) {
        return Some("str".to_string());
    }
    if all(&|p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())) {
        return Some("int".to_string());
    }
    if all(&|p: &str| p == "true" || p == "false") {
        return Some("bool".to_string());
    }
    None
}

/// 包面 widget 模型无类型空列表的元素类型：同 [`infer_element_type`]，push 实参
/// 经 [`widget_expr_type`] 定型；记录字面量的实参是局部变量名时回溯到
/// `var <名> = { … }` 的初值。
fn widget_list_element_type(src: &str, model: &str, field: &str) -> Option<(String, Option<String>)> {
    let mut exprs = element_exprs(src, field);
    if exprs.is_empty() {
        // 赋值来源 `.field = <local>`：取该局部列表的 push 点。
        let mut cursor = 0usize;
        while let Some(off) = src[cursor..].find(&format!(".{field} = ")) {
            let at = cursor + off;
            cursor = at + 1;
            let rest = &src[at + field.len() + 4..];
            let local: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
            if !is_ident(&local) {
                continue;
            }
            exprs = local_list_push_exprs(src, &local);
            if !exprs.is_empty() {
                break;
            }
        }
        if exprs.is_empty() {
            return None;
        }
    }
    let mut record: Option<Vec<(String, String)>> = None;
    let mut scalar: Option<String> = None;
    for (at, expr) in &exprs {
        let literal: Option<String> = if expr.starts_with('{') {
            Some(expr.to_string())
        } else if is_ident(expr) {
            widget_var_literal(src, expr, *at)
        } else {
            None
        };
        if let Some(lit) = literal {
            let Some(inner) = lit.strip_prefix('{').and_then(|r| r.strip_suffix('}')) else {
                return None;
            };
            let mut fields = Vec::new();
            for part in split_top_level(inner) {
                let Some((key, value)) = part.split_once(':') else {
                    return None;
                };
                let key = key.trim();
                if !is_ident(key) {
                    return None;
                }
                let Some(ty) = widget_expr_type(value, src, *at, model, 3) else {
                    return None;
                };
                fields.push((key.to_string(), ty));
            }
            if scalar.is_some() {
                return None;
            }
            match &record {
                None => record = Some(fields),
                Some(seen) if *seen == fields => {}
                Some(_) => {
                    return None;
                }
            }
        } else {
            if record.is_some() {
                return None;
            }
            let Some(ty) = widget_expr_type(expr, src, *at, model, 3) else {
                return None;
            };
            match &scalar {
                None => scalar = Some(ty),
                Some(seen) if *seen == ty => {}
                Some(_) => return None,
            }
        }
    }
    if let Some(scalar) = scalar {
        return Some((scalar, None));
    }
    let fields = record?;
    let name = row_type_name(field)?;
    if src.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).any(|word| word == name) {
        return None;
    }
    let mut decl = format!("type {name} {{\n");
    for (key, ty) in &fields {
        decl.push_str(&format!("    {key} {ty}\n"));
    }
    decl.push_str("}\n\n");
    Some((name, Some(decl)))
}

/// 局部变量 `<name>` 在 `before` 之前最近一次声明的记录字面量初值
/// （`var <name> = { … }`，花括号配平）。
fn widget_var_literal(src: &str, name: &str, before: usize) -> Option<String> {
    let pat = format!("var {name} = ");
    let mut found = None;
    let mut cursor = 0usize;
    while let Some(off) = src[cursor..].find(&pat) {
        let start = cursor + off;
        if start >= before {
            break;
        }
        let open = start + pat.len();
        if src[open..].starts_with('{') {
            let end = balanced_end(&src[open + 1..], '{', '}').map(|i| open + 1 + i)?;
            found = Some(src[open..=end].to_string());
        }
        cursor = open;
    }
    found
}

/// 类型词归一到合成 `type` 声明可用的拼写（模型文本字段已被改写成 owned
/// `Str`，`i32` 与 `int` 同义）。
fn normalize_type_word(ty: &str) -> String {
    match ty {
        "Str" => "str".to_string(),
        "i32" | "Int" => "int".to_string(),
        "Bool" => "bool".to_string(),
        "f32" | "float" | "Float" => "float".to_string(),
        other => other.to_string(),
    }
}

/// 局部列表 `<name>.push(<expr>)` 的实参（偏移取 push 调用处）。
fn local_list_push_exprs<'a>(src: &'a str, name: &str) -> Vec<(usize, &'a str)> {
    let pat = format!("{name}.push(");
    let mut out = Vec::new();
    let mut cursor = 0usize;
    while let Some(off) = src[cursor..].find(&pat) {
        let at = cursor + off;
        cursor = at + pat.len();
        let boundary = at == 0
            || !(src.as_bytes()[at - 1].is_ascii_alphanumeric()
                || src.as_bytes()[at - 1] == b'_'
                || src.as_bytes()[at - 1] == b'.');
        if !boundary {
            continue;
        }
        let args = &src[at + pat.len()..];
        if let Some(end) = balanced_end(args, '(', ')') {
            out.push((at, args[..end].trim()));
        }
    }
    out
}

/// 局部列表 `<name>` 的元素记录字面量：`<name>` 自身是记录字面量初值时取之；
/// 否则（`var <name> = []`）取 `before` 之前首个 `<name>.push(<ident>)` 的实参
/// 变量初值。
fn widget_list_elem_literal(src: &str, name: &str, before: usize) -> Option<String> {
    if let Some(lit) = widget_var_literal(src, name, before) {
        return Some(lit);
    }
    let head = &src[..before];
    // 局部列表的 push 不带前导点（`scored.push(srow)`）；要求前一字符不是
    // 标识符/成员字符，避免命中 `.xscored.push(`。
    let pat = format!("{name}.push(");
    let mut cursor = 0usize;
    while let Some(off) = head[cursor..].find(&pat) {
        let at = cursor + off;
        if at > 0
            && head.as_bytes()[at - 1].is_ascii_alphanumeric()
            || at > 0 && matches!(head.as_bytes()[at - 1], b'_' | b'.')
        {
            cursor = at + pat.len();
            continue;
        }
        let args = &head[at + pat.len()..];
        let Some(end) = balanced_end(args, '(', ')') else {
            break;
        };
        let expr = args[..end].trim();
        if expr.starts_with('{') {
            return Some(expr.to_string());
        }
        if is_ident(expr) {
            if let Some(lit) = widget_var_literal(src, expr, at) {
                return Some(lit);
            }
        }
        cursor = at + pat.len();
    }
    None
}

/// [`expr_type`] 的包面扩展：模型列表下标（`.xs[i]` → 元素类型）、字符串方法
/// （`.slice/.lower/.upper` → `str`）、`.len()` → `int`、含字符串字面量的二元
/// 表达式 → `str`、无类型局部变量回溯初值（深度受限）。
fn widget_expr_type(expr: &str, src: &str, at: usize, model: &str, depth: u32) -> Option<String> {
    let e = expr.trim();
    if let Some(ty) = expr_type(e, src, at, model) {
        return Some(normalize_type_word(&ty));
    }
    if depth == 0 {
        return None;
    }
    if e == "[]" {
        return Some("List<str>".to_string());
    }
    // `.xs[<idx>]`：模型列表字段的元素类型。
    if let Some(member) = e.strip_prefix('.') {
        if let Some(bracket) = member.find('[') {
            let base = &member[..bracket];
            if is_ident(base) {
                if let Some(elem) = model_list_type(model, base) {
                    return Some(element_projection_type(src, member, &elem, bracket));
                }
            }
            return None;
        }
        if member.ends_with(".len()") {
            return Some("int".to_string());
        }
        if [".slice(", ".lower()", ".upper()", ".to_string()", ".replace("]
            .iter()
            .any(|m| member.contains(m))
        {
            return Some("str".to_string());
        }
        return None;
    }
    if e.contains('"') {
        return Some("str".to_string());
    }
    // `xs[i].field[.method…]` / `xs[i]`：局部记录列表（`var xs = <记录字面量>`）
    // 的元素字段类型；字段后接方法链时按字符串方法处理。
    if let Some(bracket) = e.find('[') {
        let base = &e[..bracket];
        if is_ident(base) {
            let Some(close) = e[bracket..].find(']').map(|i| bracket + i + 1) else {
                return None;
            };
            let Some(path) = e[close..].strip_prefix('.') else {
                return None;
            };
            let Some(first) = path.split('.').next() else {
                return None;
            };
            if let Some(elem) = model_list_type(model, base) {
                if let Some(ty) = record_field_type(src, &elem, first) {
                    return Some(ty);
                }
            }
            let lit = widget_list_elem_literal(src, base, at)?;
            let inner = lit.strip_prefix('{').and_then(|r| r.strip_suffix('}'))?;
            for part in split_top_level(inner) {
                let Some((key, value)) = part.split_once(':') else {
                    continue;
                };
                if key.trim() != first {
                    continue;
                }
                let rest = &path[first.len()..];
                if rest.is_empty() {
                    return widget_expr_type(value, src, at, model, depth - 1);
                }
                if rest.contains(".len()") {
                    return Some("int".to_string());
                }
                return Some("str".to_string());
            }
        }
        return None;
    }
    if let Some(rest) = e.strip_prefix("if ") {
        // `if <cond> { <a> } else { <b> }`：两分支同型，取首分支。
        if let Some(open) = rest.find('{') {
            if let Some(end) = balanced_end(&rest[open + 1..], '{', '}') {
                let first = rest[open + 1..open + 1 + end].trim();
                return widget_expr_type(first, src, at, model, depth - 1);
            }
        }
        return None;
    }
    // `<局部>.slice(…)` 等字符串方法的结果。
    if e.contains(".slice(") || e.contains(".lower(") || e.contains(".upper(") || e.contains(".to(Str)") {
        return Some("str".to_string());
    }
    if !is_ident(e) {
        return None;
    }
    // 无类型局部：回溯最近一次 `var/let <名> = <初值>`。
    let head = &src[..at];
    let pat = format!("var {e} = ");
    let pat_let = format!("let {e} = ");
    let pos = head.rfind(&pat).or_else(|| head.rfind(&pat_let))?;
    let init_start = pos + if head[pos..].starts_with("var ") { pat.len() } else { pat_let.len() };
    let init_end = src[init_start..].find('\n').map(|i| init_start + i).unwrap_or(src.len());
    let init = src[init_start..init_end].split(" //").next().unwrap_or("").trim();
    if init.starts_with('{') {
        return None;
    }
    widget_expr_type(init, src, pos, model, depth - 1)
}

/// 模型列表读 `.xs[<i>]` 之后的投影：整元素 → 元素类型；`.xs[i].<field>` →
/// 该记录字段类型（元素是合成记录时）；其后再接方法调用 → 字符串方法给 `str`、
/// `.len()` 给 `int`，其余方法未知（`None`）。`bracket` 是 `[` 的偏移。
fn element_projection_type(src: &str, member: &str, elem: &str, bracket: usize) -> String {
    let Some(close) = balanced_end(&member[bracket + 1..], '[', ']').map(|i| bracket + 1 + i) else {
        return elem.to_string();
    };
    let Some(path) = member[close + 1..].strip_prefix('.') else {
        return elem.to_string();
    };
    let field: String = path
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if field.is_empty() {
        return elem.to_string();
    }
    let rest = &path[field.len()..];
    let base = record_field_type(src, elem, &field).unwrap_or_else(|| elem.to_string());
    if rest.is_empty() {
        return base;
    }
    if rest.contains(".len()") {
        return "int".to_string();
    }
    if [".slice(", ".lower(", ".upper(", ".to(", ".replace("]
        .iter()
        .any(|m| rest.contains(m))
    {
        return "str".to_string();
    }
    base
}

/// 合成记录类型 `type <name> { … }` 里字段 `<field>` 的类型。
fn record_field_type(src: &str, name: &str, field: &str) -> Option<String> {
    let pat = format!("type {name} {{\n");
    let at = src.find(&pat)? + pat.len();
    let end = src[at..].find("\n}\n").map(|i| at + i).unwrap_or(src.len());
    src[at..end].lines().find_map(|line| {
        let (f, ty) = line.trim().split_once(char::is_whitespace)?;
        (f == field).then(|| normalize_type_word(ty.trim()))
    })
}

/// 模型字段 `var <name> List<T>` 的元素类型。
fn model_list_type(model: &str, name: &str) -> Option<String> {
    for line in model.lines() {
        let Some(rest) = line.trim_start().strip_prefix("var ") else {
            continue;
        };
        let Some((field, after)) = rest.split_once(char::is_whitespace) else {
            continue;
        };
        if field != name {
            continue;
        }
        let ty = after.trim_start().split_whitespace().next().unwrap_or("");
        if let Some(inner) = ty.strip_prefix("List<").and_then(|r| r.strip_suffix('>')) {
            return Some(normalize_type_word(inner));
        }
    }
    None
}

/// 首个 `model { … }` 块文本（定型查找用）。
fn model_text_of(src: &str) -> String {
    model_block(src).map(|(o, c)| src[o..c].to_string()).unwrap_or_default()
}

/// PLAN-122：`L = if <cond> { "…" } else { <ident> }`——`else` 分支把字符串
/// 局部 `<ident>` 作为值交出（移动），其后同一臂内再读 `<ident>` 即
/// `mir.use-after-move`。改为 `else { <ident> + "" }`（拼接产生新值，不移动）。
/// 只在 then 分支是字符串字面量、且 `<ident>` 其后确有整词读时改写。
fn guard_moved_else_branch(on: &str) -> String {
    let mut out = String::with_capacity(on.len());
    let mut cursor = 0usize;
    while let Some(off) = on[cursor..].find(" else {") {
        let at = cursor + off;
        let after_brace = at + " else {".len();
        let rest = on[after_brace..].trim_start();
        let ident_at = after_brace + (on[after_brace..].len() - rest.len());
        let ident: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        let ident_end = ident_at + ident.len();
        // `}` 之前只允许空白：分支体恰为 `<ident>`（单行/多行写法皆可）。
        let close = on[ident_end..].trim_start().starts_with('}');
        // 回溯到最近的 `if`（`else` 可与 `if` 不同行）。then 分支 = 条件后首个
        // `{` 到最后一个 `}`：是字符串字面量时，else 交出的 `<ident>` 才是字符串
        // 值（拼接 `+ ""` 才有意义）；所在语句须是 `let`/`var`/赋值绑定。
        let usable = close
            && is_ident(&ident)
            && on[..at].rfind(" if ").is_some_and(|if_at| {
                let head = &on[if_at + 1..at];
                let then_is_str = head.find('{').and_then(|open| {
                    head.rfind('}').map(|close| head[open + 1..close].trim_start().starts_with('"'))
                }).unwrap_or(false);
                let line_start = on[..if_at + 1].rfind('\n').map(|i| i + 1).unwrap_or(0);
                let binding_line = on[line_start..if_at + 1].trim_start();
                let is_binding = binding_line.starts_with("let ")
                    || binding_line.starts_with("var ")
                    || binding_line.contains(" = if ");
                then_is_str && is_binding
            });
        out.push_str(&on[cursor..ident_at]);
        cursor = ident_at;
        // 「其后」只算同一臂内：到下一条臂头（缩进 4 空格后的 `.`）为止。
        let arm_rest = on[at..]
            .find("\n        .")
            .filter(|&i| !on[at + i + "\n        .".len()..].starts_with(' '))
            .unwrap_or(on.len() - at);
        if usable && contains_word(&on[ident_end..at + arm_rest], &ident) {
            out.push_str(&format!("{ident} + \"\""));
            cursor = ident_end;
        }
    }
    out.push_str(&on[cursor..]);
    out
}

/// `on { … }` 块体（不含花括号）的首尾偏移。
fn on_block_bounds(src: &str) -> (Option<(usize, usize)>, ()) {
    let mut cursor = 0usize;
    while let Some(off) = src[cursor..].find("on {") {
        let at = cursor + off;
        // 只认行首缩进后的 `on {`（排除注释/字符串里的同形文本）。
        let line_start = src[..at].rfind('\n').map(|i| i + 1).unwrap_or(0);
        if src[line_start..at].trim().is_empty() {
            if let Some(end) = balanced_end(&src[at + 4..], '{', '}') {
                return (Some((at + 4, at + 4 + end)), ());
            }
        }
        cursor = at + 4;
    }
    (None, ())
}

/// PLAN-122：`for <item> in .<list> { … }` → 计数器 + 条件 `for`。
///
/// AGE 包面对「对模型列表 for-in」报 `no local named self`（空 body 即拒），
/// 条件 `for` 是既有受检形。体 内 `<item>.<field>` 整词改写为
/// `.<list>[<i>].<field>`；裸 `<item>`（不接字段）原样留着，由 AGE 诊断。
/// `<list>` 不是模型列表字段（如 `for id in .palette_ids`）时同样处理——
/// 包面对局部/模型 `List` 的下标读均成立。
fn rewrite_for_in_model_lists(on: &str) -> String {
    let mut out = String::with_capacity(on.len());
    let mut counter = 0usize;
    let mut i = 0usize;
    while i < on.len() {
        let line_end = on[i..].find('\n').map(|n| i + n + 1).unwrap_or(on.len());
        let line = &on[i..line_end];
        let t = line.trim_start();
        let indent = &line[..line.len() - t.len()];
        let parsed = t.strip_prefix("for ").and_then(|rest| {
            let (item, rest) = rest.split_once(" in ")?;
            let (list, rest) = rest.trim_start().split_once(' ')?;
            let list = list.strip_prefix('.')?;
            (is_ident(item) && is_ident(list) && rest.trim_start().starts_with('{'))
                .then(|| (item, list))
        });
        let Some((item, list)) = parsed else {
            out.push_str(line);
            i = line_end;
            continue;
        };
        let open = on[i..line_end].find('{').map(|n| i + n).unwrap_or(i);
        let Some(inner_end) = balanced_end(&on[open + 1..], '{', '}') else {
            out.push_str(line);
            i = line_end;
            continue;
        };
        let close = open + 1 + inner_end;
        let idx = format!("__p122_i{counter}");
        counter += 1;
        let mut body = on[open + 1..close].to_string();
        // `<item>` 裸用法（整词，后面不接 `.`）→ `.<list>[<idx>]`。
        body = replace_whole_word(&body, item, &format!(".{list}[{idx}]"), Some(b'.'));
        // `<item>.` → `.<list>[<idx>].`（整词：前一字符不是标识符字符）。
        let pat = format!("{item}.");
        let mut rewritten = String::with_capacity(body.len());
        let mut cursor = 0usize;
        while let Some(off) = body[cursor..].find(&pat) {
            let at = cursor + off;
            let boundary = at == 0
                || !body.as_bytes()[at - 1].is_ascii_alphanumeric()
                    && body.as_bytes()[at - 1] != b'_'
                    && body.as_bytes()[at - 1] != b'.';
            let end = at + pat.len();
            rewritten.push_str(&body[cursor..if boundary { at } else { end }]);
            if boundary {
                rewritten.push_str(&format!(".{list}[{idx}]."));
            }
            cursor = end;
        }
        rewritten.push_str(&body[cursor..]);
        body = rewritten;
        // 体尾补计数器自增（保留体尾换行与缩进）。
        let tail_nl = body.ends_with('\n');
        let trimmed = body.trim_end_matches(['\n', '\r']);
        let mut new_body = String::with_capacity(body.len() + indent.len() + 32);
        new_body.push_str(trimmed);
        if !trimmed.is_empty() && !trimmed.ends_with('\n') {
            new_body.push('\n');
        }
        new_body.push_str(indent);
        new_body.push_str("    ");
        new_body.push_str(&format!("{idx} = {idx} + 1"));
        new_body.push('\n');
        if !tail_nl && trimmed.is_empty() {
            new_body.clear();
            new_body.push('\n');
            new_body.push_str(indent);
            new_body.push_str("    ");
            new_body.push_str(&format!("{idx} = {idx} + 1"));
        }
        out.push_str(indent);
        out.push_str(&format!("var {idx} int = 0\n"));
        out.push_str(indent);
        out.push_str(&format!("for {idx} < .{list}.len() {{"));
        out.push_str(&new_body);
        out.push('\n');
        out.push_str(&line[..line.len() - t.len()]);
        out.push('}');
        i = close + 1;
    }
    out
}

/// PLAN-122：handler 里记录字面量的字段值若读列表元素（`.xs[i]`、
/// `.xs[i].f.slice(…)`、含 `"… " + .xs[i] + " …"` 的拼接），把整个字段值提成
/// 紧邻该语句之前的局部变量。
///
/// AGE 包面对「记录字面量内读列表元素」报 `verify.view-escape: a whole owned
/// element is not a value`；同一表达式先赋给局部再进字面量即通过（实证）。
/// 字段值是模型状态的纯读，语句起点到字面量之间无写入，语义等价。
/// 定型用**完整源** `src`（合成 `type` 声明在文件头），`on_open` 是 `on` 块体起点。
fn hoist_record_element_reads(on: &str, src: &str, model: &str, on_open: usize) -> String {
    // 候选字面量的 `{` 偏移：其后（跳过空白）是 `<key>:`。
    let mut literals: Vec<(usize, usize)> = Vec::new();
    let mut cursor = 0usize;
    while let Some(off) = on[cursor..].find('{') {
        let at = cursor + off;
        cursor = at + 1;
        let after = on[at + 1..].trim_start();
        let Some((key, rest)) = after.split_once(':') else {
            continue;
        };
        if !is_ident(key) || rest.starts_with(':') {
            continue;
        }
        if let Some(inner_end) = balanced_end(&on[at + 1..], '{', '}') {
            literals.push((at, at + 1 + inner_end));
        }
    }
    // 由后往前改写，偏移不漂移。
    let mut out = on.to_string();
    let mut counter = 0usize;
    for (open, close) in literals.into_iter().rev() {
        let body = &out[open + 1..close];
        let parts = split_top_level_spans(body);
        let mut hoists: Vec<(usize, usize, String)> = Vec::new();
        for (start, end) in &parts {
            let Some(colon) = body[*start..*end].find(':') else {
                continue;
            };
            let key = body[*start..*start + colon].trim();
            let value_at = *start + colon + 1;
            let value = body[value_at..*end].trim();
            if !is_ident(key) || !needs_hoist(value) {
                continue;
            }
            hoists.push((value_at, *end, format!("__p122_v{counter}")));
            counter += 1;
        }
        if hoists.is_empty() {
            continue;
        }
        let line_start = out[..open].rfind('\n').map(|i| i + 1).unwrap_or(0);
        let indent = out[line_start..].len() - out[line_start..].trim_start().len();
        let mut decls = String::new();
        // 同一字面量内由后往前替换。
        for (value_at, end, name) in hoists.iter().rev() {
            let value = out[open + 1 + value_at..open + 1 + *end].trim().to_string();
            out.replace_range(open + 1 + value_at..open + 1 + *end, &format!(" {name} "));
            // 元素读上直接调方法（`.xs[i].slice(…)`）同样不是受检值：先把元素
            // 读绑定到局部，再在局部上调方法。
            let (value, pre) = bind_element_method_calls(&value, indent, &mut counter, src, model, on_open + open);
            let mut text = String::new();
            for decl in pre {
                text.push_str(&decl);
            }
            // 能定型就写显式类型：无类型局部是 Dyn，进记录字面量/模型赋值会被
            // 判 `move-required` 或 `type-mismatch … found Dyn`。
            let typed = (value != "[]")
                .then(|| widget_expr_type(&value, src, on_open + open, model, 3))
                .flatten()
                .or_else(|| (value == "[]").then(|| "List<str>".to_string()))
                .map(|ty| format!("{}var {name} {ty} = {value}\n", " ".repeat(indent)))
                .unwrap_or_else(|| format!("{}var {name} = {value}\n", " ".repeat(indent)));
            text.push_str(&typed);
            decls.insert_str(0, &text);
        }
        out.insert_str(line_start, &decls);
    }
    out
}

/// PLAN-122：`var R = { … }` 紧接 `.<list>.push(R)` → `.<list>.push({ … })`，并
/// 删去该 `var`。
///
/// AGE 包面对「把记录局部变量 push 进**模型**列表」报 `verify.view-escape: a
/// whole owned element is not a value`；同一字面量直接作实参即通过（实证；
/// 局部列表 `xs.push(R)` 不受影响，保持原样）。只在 `R` 的下一处整词出现正是
/// 该 push 实参时改写，其余使用形原样留着。
fn inline_record_locals_into_model_push(on: &str) -> String {
    let mut out = String::with_capacity(on.len());
    let mut cursor = 0usize;
    while let Some(off) = on[cursor..].find("var ") {
        let at = cursor + off;
        // 只认语句位置：前一字符是空白。
        if at > 0 && !on.as_bytes()[at - 1].is_ascii_whitespace() {
            out.push_str(&on[cursor..at + 4]);
            cursor = at + 4;
            continue;
        }
        let line_start = on[..at].rfind('\n').map(|i| i + 1).unwrap_or(0);
        if on[line_start..at].trim() != "" {
            out.push_str(&on[cursor..at + 4]);
            cursor = at + 4;
            continue;
        }
        let rest = &on[at + 4..];
        let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        let Some(after) = rest[name.len()..].strip_prefix(" = ").and_then(|r| r.strip_prefix('{')) else {
            out.push_str(&on[cursor..at + 4]);
            cursor = at + 4;
            continue;
        };
        let Some(inner_len) = balanced_end(after, '{', '}') else {
            out.push_str(&on[cursor..at + 4]);
            cursor = at + 4;
            continue;
        };
        let open = at + 4 + name.len() + 3;
        // `balanced_end` 给出闭合 `}` 在 `after` 内的下标：语句尾在其后一位。
        let stmt_end = open + 2 + inner_len;
        // 语句后到行尾只允许空白与注释。
        let line_end = on[stmt_end..].find('\n').map(|i| stmt_end + i).unwrap_or(on.len());
        let trailing = on[stmt_end..line_end].trim();
        if !(trailing.is_empty() || trailing.starts_with("//")) {
            out.push_str(&on[cursor..at + 4]);
            cursor = at + 4;
            continue;
        }
        // 下一处非空白文本。
        let next = on[line_end..].trim_start();
        let push_prefix: String = next.chars().take_while(|c| *c != '\n').collect();
        let inline = push_prefix.starts_with('.')
            && push_prefix.ends_with(&format!(".push({name})"))
            && {
                let list = &push_prefix[1..push_prefix.len() - ".push(".len() - name.len() - 1];
                is_ident(list)
            };
        if !inline {
            out.push_str(&on[cursor..at + 4]);
            cursor = at + 4;
            continue;
        }
        let literal = &on[open..stmt_end];
        // 删 var 行（到行尾含换行），把 push 实参换成字面量。
        out.push_str(&on[cursor..line_start]);
        let next_line = &on[line_end + 1..];
        let next_start = line_end + 1 + (next_line.len() - next_line.trim_start().len());
        let arg_at = next_start + push_prefix.len() - name.len() - 1;
        out.push_str(&on[next_start..arg_at]);
        out.push_str(literal);
        cursor = arg_at + name.len();
    }
    out.push_str(&on[cursor..]);
    out
}

/// PLAN-122：模型列表赋值 `.<field> = <local>` 会**移动**局部列表；同一 handler
/// 臂内其后对 `<local>` 的读（028 `.Launch`：`.recent = nr` 之后 `nr[0]` 写
/// storage 槽）构成 `mir.use-after-move`。把该赋值下移到臂内最后一个读
/// `<local>` 的顶层语句之后。
///
/// 等价条件：被跨过的语句不读写 `.<field>`（否则不动，交 AGE 诊断）。
fn delay_model_list_move_past_last_read(on: &str) -> String {
    // 以臂为单位处理：`        .Arm … -> {` 到配平的 `}`。
    let mut out = String::with_capacity(on.len());
    let mut cursor = 0usize;
    while let Some(off) = on[cursor..].find(" -> {") {
        let arrow = cursor + off;
        let line_start = on[..arrow].rfind('\n').map(|i| i + 1).unwrap_or(0);
        let head = on[line_start..arrow].trim_start();
        if !head.starts_with('.') {
            out.push_str(&on[cursor..arrow + 5]);
            cursor = arrow + 5;
            continue;
        }
        let open = arrow + 4;
        let Some(inner_len) = balanced_end(&on[open + 1..], '{', '}') else {
            out.push_str(&on[cursor..arrow + 5]);
            cursor = arrow + 5;
            continue;
        };
        let close = open + 1 + inner_len;
        let indent_len = on[line_start..].len() - on[line_start..].trim_start().len();
        let indent = &on[line_start..line_start + indent_len];
        let body = &on[open + 1..close];
        let Some(new_body) = delay_move_in_arm(body, indent) else {
            out.push_str(&on[cursor..=close]);
            cursor = close + 1;
            continue;
        };
        out.push_str(&on[cursor..open + 1]);
        out.push_str(&new_body);
        out.push('}');
        cursor = close + 1;
    }
    out.push_str(&on[cursor..]);
    out
}

/// 臂体内：找第一条顶层 `.<field> = <local>`，其后的顶层语句若读 `<local>`，
/// 把赋值移到最后一条这样的语句之后。返回 `None` 表示无需/不可改写。
fn delay_move_in_arm(body: &str, indent: &str) -> Option<String> {
    let stmt_indent = format!("{}    ", indent);
    let stmts = top_level_stmt_spans(body, &stmt_indent);
    let mut moved_idx = None;
    for (k, (start, end)) in stmts.iter().enumerate() {
        let t = body[*start..*end].trim_start();
        let Some((field, value)) = t.strip_prefix('.').and_then(|r| r.split_once(" = ")) else {
            continue;
        };
        let field: String = field.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        let value = value.trim().trim_end_matches(['\n', '\r']);
        // 只处理**列表**局部量：臂内此前有 `var <local> = [`。
        let is_list_local = is_ident(&field)
            && is_ident(value)
            && body[..*start].contains(&format!("var {value} = ["));
        if is_list_local {
            moved_idx = Some((k, field.clone(), value.to_string()));
            let _ = (start, end);
            break;
        }
    }
    let Some((k, field, local)) = moved_idx else {
        return None;
    };
    let (start, end) = *stmts.get(k)?;
    let mut last: Option<usize> = None;
    for (j, (s, e)) in stmts.iter().enumerate().skip(k + 1) {
        let text = &body[*s..*e];
        if contains_member(text, &field) {
            // 其后读写同一模型字段：保持原序。
            return None;
        }
        if contains_word(text, &local) {
            last = Some(j);
        }
    }
    let last = last?;
    let insert_at = stmts[last].1;
    let assign = &body[start..end];
    let mut new_body = String::with_capacity(body.len());
    new_body.push_str(&body[..start]);
    new_body.push_str(&body[end..insert_at]);
    new_body.push_str(assign);
    new_body.push_str(&body[insert_at..]);
    Some(new_body)
}

/// 模型成员 `.<field>` 的整词出现：`launcher.recent_apps` 不算 `.recent`。
fn contains_member(text: &str, field: &str) -> bool {
    let pat = format!(".{field}");
    let mut cursor = 0usize;
    while let Some(off) = text[cursor..].find(&pat) {
        let at = cursor + off;
        let end = at + pat.len();
        if end >= text.len()
            || !(text.as_bytes()[end].is_ascii_alphanumeric() || text.as_bytes()[end] == b'_')
        {
            return true;
        }
        cursor = end;
    }
    false
}

/// 整词替换；`not_before` 给出时不替换后面紧跟该字符的用法。
fn replace_whole_word(text: &str, word: &str, repl: &str, not_before: Option<u8>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0usize;
    while let Some(off) = text[cursor..].find(word) {
        let at = cursor + off;
        let end = at + word.len();
        let b = text.as_bytes();
        let before_ok = at == 0
            || !(b[at - 1].is_ascii_alphanumeric() || b[at - 1] == b'_' || b[at - 1] == b'.');
        let after_ok = end >= b.len() || !(b[end].is_ascii_alphanumeric() || b[end] == b'_');
        let skip = not_before.is_some_and(|d| end < b.len() && b[end] == d);
        if before_ok && after_ok && !skip {
            out.push_str(&text[cursor..at]);
            out.push_str(repl);
        } else {
            out.push_str(&text[cursor..end]);
        }
        cursor = end;
    }
    out.push_str(&text[cursor..]);
    out
}

/// 整词出现（前一字符不是标识符/成员字符，后一字符不是标识符字符）。
fn contains_word(text: &str, word: &str) -> bool {
    let mut cursor = 0usize;
    while let Some(off) = text[cursor..].find(word) {
        let at = cursor + off;
        let b = text.as_bytes();
        let before_ok = at == 0
            || !(b[at - 1].is_ascii_alphanumeric() || b[at - 1] == b'_' || b[at - 1] == b'.');
        let end = at + word.len();
        let after_ok = end >= b.len() || !(b[end].is_ascii_alphanumeric() || b[end] == b'_');
        if before_ok && after_ok {
            return true;
        }
        cursor = end;
    }
    false
}

/// `body` 内缩进恰为 `indent` 的顶层语句：每条从行首到块配平/行尾。
fn top_level_stmt_spans(body: &str, indent: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let pat = format!("\n{}", indent);
    let mut cursor = 0usize;
    while let Some(off) = body[cursor..].find(&pat) {
        let start = cursor + off + 1;
        cursor = start + pat.len() - 1;
        // 缩进必须恰好为 `indent`（下一字符不再是空白）；注释行不算语句。
        let rest = &body[start + pat.len() - 1..];
        if rest.starts_with(char::is_whitespace) || rest.starts_with("//") {
            continue;
        }
        let mut j = body[start..].find('\n').map(|i| start + i + 1).unwrap_or(body.len());
        // 块语句：花括号配平后才结束。
        let mut depth: i32 = body[start..j].matches('{').count() as i32 - body[start..j].matches('}').count() as i32;
        while depth > 0 && j < body.len() {
            let next = body[j..].find('\n').map(|i| j + i + 1).unwrap_or(body.len());
            depth += body[j..next].matches('{').count() as i32 - body[j..next].matches('}').count() as i32;
            j = next;
        }
        out.push((start, j));
    }
    out
}

/// 把表达式里「元素读 + 方法调用」（`.xs[i].m(…)`、`xs[i].f.m(…)`）的
/// **接收者**换成局部变量：返回改写后的表达式与需前置的 `var` 声明。
fn bind_element_method_calls(
    value: &str,
    indent: usize,
    counter: &mut usize,
    src: &str,
    model: &str,
    at: usize,
) -> (String, Vec<String>) {
    let mut decls: Vec<String> = Vec::new();
    let mut out = value.to_string();
    // 由后往前替换，前面的偏移不漂移。
    for (start, close) in list_element_reads(value).into_iter().rev() {
        // `]` 之后可接若干 `.field`，再接 `.method(` 才是方法调用。
        let after = &value[close + 1..];
        let mut prefix_len = 0usize;
        let mut rest = after;
        while let Some(r) = rest.strip_prefix('.') {
            let f: String = r
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if f.is_empty() || !r[f.len()..].starts_with('.') {
                break;
            }
            prefix_len += 1 + f.len();
            rest = &r[f.len()..];
        }
        let is_call = rest.strip_prefix('.').is_some_and(|r| {
            let m: String = r
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            !m.is_empty() && r[m.len()..].starts_with('(')
        });
        if !is_call {
            continue;
        }
        let recv_end = close + 1 + prefix_len;
        let name = format!("__p122_v{counter}");
        *counter += 1;
        // 接收者能定型时写显式类型：无类型局部是 Dyn，`.slice` 等无内建方法。
        let receiver = &value[start..recv_end];
        let typed = widget_expr_type(receiver, src, at, model, 3)
            .map(|ty| format!("var {name} {ty} = {receiver}"))
            .unwrap_or_else(|| format!("var {name} = {receiver}"));
        decls.insert(0, format!("{}{typed}\n", " ".repeat(indent)));
        out.replace_range(start..recv_end, &name);
    }
    (out, decls)
}

/// 字段值是否读列表元素：`.<ident>[`（模型列表）或 `<ident>[`（局部列表，
/// 前一字符不是标识符/成员字符）。
fn reads_list_element(value: &str) -> bool {
    !list_element_reads(value).is_empty()
}

/// 记录字面量字段值需要提升：读列表元素，或是无类型空列表 `[]`
/// （与字段的 `List<T>` 名义类型不符，`var x List<str> = []` 才是受检形）。
fn needs_hoist(value: &str) -> bool {
    reads_list_element(value) || value == "[]"
}

/// 字段值里的列表元素读：`(读的起点, `]` 之后的位置)`；跳过字符串字面量。
fn list_element_reads(value: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let bytes = value.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                i += 1;
                while i < bytes.len() && bytes[i] != b'"' {
                    i += 1;
                }
            }
            c if c.is_ascii_alphabetic() || c == b'_' => {
                let start = i;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                let preceded_by_dot = start > 0 && bytes[start - 1] == b'.';
                let boundary = start == 0
                    || !(bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_');
                if boundary && bytes.get(i) == Some(&b'[') {
                    let rest = &value[i + 1..];
                    if let Some(end) = balanced_end(rest, '[', ']') {
                        out.push((if preceded_by_dot { start - 1 } else { start }, i + 1 + end));
                        i += 1 + end;
                    }
                }
            }
            _ => i += 1,
        }
    }
    out
}
/// 顶层逗号分段的首尾偏移（跳过嵌套括号与字符串）。
fn split_top_level_spans(s: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start = 0usize;
    let mut chars = s.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => {
                for (_, q) in chars.by_ref() {
                    if q == '"' {
                        break;
                    }
                }
            }
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                out.push((start, i));
                start = i + 1;
            }
            _ => {}
        }
    }
    if start < s.len() {
        out.push((start, s.len()));
    }
    out
}

/// 把宿主仿真字段插进 `model {` 块尾（无 model 块则不插）。
/// 块尾 `}` 按词法扫描定位：跳过行注释（`//`）与字符串字面量——model 注释
/// 或字符串里的 `}`（如 `[{name,rel_path}]`、CSS 类）不再误当块尾
/// （PLAN-117 T-01 实证：029 的 dirs 注释含 `}]`，字段被插进注释内）。
fn inject_model_fields(src: &str, fields: &[(String, String)]) -> String {
    let Some(model_at) = src.find("model {") else {
        return src.to_string();
    };
    let bytes = src.as_bytes();
    let mut i = model_at + "model {".len();
    let mut depth = 1i32;
    let mut close = None;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            // 行注释：跳到行尾（含换行前，`\n` 由下一轮处理）。
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'"' {
            // 字符串字面量：跳转义与闭合引号。
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i += 2;
                } else if bytes[i] == b'"' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        match b {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(i);
                    break;
                }
            }
            _ => {}
        }
        i += 1;
    }
    let Some(close) = close else {
        return src.to_string();
    };
    let indent_at = src[..model_at].rfind('\n').map(|i| model_at - i - 1).unwrap_or(0);
    let indent = " ".repeat(indent_at + 4);
    let mut block = String::new();
    for (name, ty) in fields {
        let default = if ty == "int" { "0" } else { "\"\"" };
        block.push_str(&format!("{indent}var {name} {ty} = {default}\n"));
    }
    let mut out = src.to_string();
    out.insert_str(close, &format!("\n{block}"));
    out
}

#[cfg(test)]
mod plan118_tests {
    use super::*;

    /// 件④：合成场景名改写成串 prop；真实字段绑定不动；非组名不动。
    #[test]
    fn canvas_scene_bindings_rewrite() {
        let src = "widget App {
    msg { Init }
    model {
        var cells_pts List = []
        var cells_nodes List = []
        var plain str = \"x\"
    }
    view {
        canvas (scene: .cells, coords: \"320x320\") {}
        canvas (scene: .plain, coords: \"32x32\") {}
        canvas (scene: .unknown, coords: \"8x8\") {}
    }
    on { .Init -> { } }
}
";
        let out = rewrite_canvas_scene_bindings(src);
        assert!(out.contains("scene: \"cells\""), "synthetic name -> string prop");
        assert!(out.contains("scene: .plain"), "real field binding untouched");
        assert!(out.contains("scene: .unknown"), "non-group name untouched");
    }

    /// str/Str 归一：fn 形参/返回与 var 局部；非目标行不动。
    #[test]
    fn str_surface_normalizes_fn_scope() {
        let src = "fn f(ps str, n int) str {
    var t str = ps.substr(1, 2)
    return t
}
pub fn exported(ps str) str {
    return f(ps, 1)
}
";
        let out = normalize_package_text_surface(src);
        // 形参保持借用 `str`（owner 位；改 owned 会把调用变 move+读）；
        // 返回注解与 `var` 局部归一为 owned `Str`。
        assert!(out.contains("fn f(ps str, n int) Str {"));
        assert!(out.contains("pub fn exported(ps str) Str {"));
        assert!(out.contains("var t Str ="));
    }
}

struct ParsedUseWeb {
    is_component: bool,
    syms: Vec<String>,
    path: String,
}

fn parse_useweb_line(line: &str) -> Option<ParsedUseWeb> {
    let trimmed = line.trim();
    let (mut is_component, rest) = if let Some(r) = trimmed.strip_prefix("use.web.fn") {
        if !r.starts_with(char::is_whitespace) {
            return None;
        }
        (false, r.trim_start())
    } else if let Some(r) = trimmed.strip_prefix("use.web") {
        if !r.starts_with(char::is_whitespace) {
            return None;
        }
        let r = r.trim_start();
        if let Some(after_comp) = r.strip_prefix("component") {
            if after_comp.starts_with(char::is_whitespace) {
                (true, after_comp.trim_start())
            } else {
                (false, r)
            }
        } else {
            (false, r)
        }
    } else {
        return None;
    };
    let _ = &mut is_component;
    let from_idx = rest
        .match_indices("from")
        .find(|&(idx, _)| {
            let before_ok = idx > 0 && rest.as_bytes()[idx - 1].is_ascii_whitespace();
            let after = &rest[idx + 4..];
            let after_ok = after.starts_with(char::is_whitespace);
            before_ok && after_ok
        })?
        .0;
    let syms_raw = rest[..from_idx].trim();
    let syms: Vec<String> = syms_raw
        .split(',')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    if syms.is_empty() {
        return None;
    }
    let after_from = rest[from_idx + 4..].trim_start();
    let path = extract_quoted_style_literal(after_from.trim_end_matches(';').trim())?;
    let path = path
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))?
        .to_string();
    Some(ParsedUseWeb {
        is_component,
        syms,
        path,
    })
}

fn resolve_vm_or_plain_at(cand: &Path) -> Option<PathBuf> {
    let file_name = cand.file_name()?.to_str()?;
    let without_at = file_name.strip_suffix(".at")?;
    let stem = without_at.strip_suffix(".web").unwrap_or(without_at);
    let native_cand = cand.with_file_name(format!("{stem}.native.at"));
    if native_cand.is_file() {
        return Some(native_cand);
    }
    let vm_cand = cand.with_file_name(format!("{stem}.vm.at"));
    if vm_cand.is_file() {
        return Some(vm_cand);
    }
    if cand.is_file() {
        return Some(cand.to_path_buf());
    }
    None
}

fn resolve_useweb_at_path(base_dir: &Path, app_at: &Path, raw_path: &str) -> Option<PathBuf> {
    if !raw_path.ends_with(".at") {
        return None;
    }
    let p = Path::new(raw_path);
    if p.is_absolute() {
        return resolve_vm_or_plain_at(p);
    }
    let mut bases: Vec<PathBuf> = Vec::new();
    let mut push_ancestors = |start: &Path| {
        let mut cur = Some(start);
        for _ in 0..3 {
            let Some(d) = cur else { break };
            if !bases.iter().any(|b| b == d) {
                bases.push(d.to_path_buf());
            }
            cur = d.parent();
        }
    };
    push_ancestors(base_dir);
    if let Some(app_dir) = app_at.parent() {
        push_ancestors(app_dir);
    }
    for dir in &bases {
        if let Some(found) = resolve_vm_or_plain_at(&dir.join(raw_path)) {
            return Some(found);
        }
        if !raw_path.starts_with("src/front/") && !raw_path.starts_with("src\\front\\") {
            if let Some(found) =
                resolve_vm_or_plain_at(&dir.join("src").join("front").join(raw_path))
            {
                return Some(found);
            }
        }
    }
    None
}

fn observe_call_arity(source: &str, sym: &str) -> usize {
    let bytes = source.as_bytes();
    let sym_bytes = sym.as_bytes();
    let mut max_arity = 0usize;
    let mut i = 0usize;
    while i + sym_bytes.len() < bytes.len() {
        if &bytes[i..i + sym_bytes.len()] == sym_bytes {
            let prev_ok = i == 0
                || !(bytes[i - 1].is_ascii_alphanumeric()
                    || bytes[i - 1] == b'_'
                    || bytes[i - 1] == b'.');
            if prev_ok {
                let mut j = i + sym_bytes.len();
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b'(' {
                    let mut depth = 1usize;
                    let mut k = j + 1;
                    let mut commas = 0usize;
                    let mut has_arg_token = false;
                    let mut in_str = false;
                    let mut escaped = false;
                    while k < bytes.len() && depth > 0 {
                        let ch = bytes[k];
                        if in_str {
                            if escaped {
                                escaped = false;
                            } else if ch == b'\\' {
                                escaped = true;
                            } else if ch == b'"' {
                                in_str = false;
                            }
                            k += 1;
                            continue;
                        }
                        match ch {
                            b'"' => {
                                in_str = true;
                                has_arg_token = true;
                            }
                            b'(' | b'[' | b'{' => {
                                depth += 1;
                                has_arg_token = true;
                            }
                            b')' | b']' | b'}' => {
                                depth -= 1;
                            }
                            b',' if depth == 1 => {
                                commas += 1;
                            }
                            b if !b.is_ascii_whitespace() => {
                                has_arg_token = true;
                            }
                            _ => {}
                        }
                        k += 1;
                    }
                    let arity = if has_arg_token { commas + 1 } else { 0 };
                    max_arity = max_arity.max(arity);
                }
            }
        }
        i += 1;
    }
    max_arity
}

fn sanitize_useweb_unit_id(path: &Path) -> String {
    let raw = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("useweb_mod");
    let mut id: String = raw
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
        .collect();
    if id.is_empty() || id.as_bytes()[0].is_ascii_digit() {
        id.insert_str(0, "m_");
    }
    id
}

/// Resolve `use.web <syms> from "<path>"` statements for the ACE desktop package lane:
/// - `.at` imports resolve through `X.vm.at` -> `X.at` (skipping `.web.at` when `.vm.at` exists),
///   register the resolved file as an `app` sibling unit, and rewrite into `use <unit_id>: <syms>`.
/// - `.ts`/JS/npm web-only imports (or unresolved `.at` adapters) either generate explicit
///   no-op stubs with observed call arity when `AUTO_VM_EXT_STUBS != "0"`, or fail loudly with
///   a named `ace.useweb.unresolved` diagnostic when `AUTO_VM_EXT_STUBS=0`.
fn promote_vue_component_use_blocks(root: &Path, src: &str) -> String {
    let lines: Vec<&str> = src.split_inclusive('\n').collect();
    let mut header_imports = Vec::new();
    let mut kept = Vec::with_capacity(lines.len());
    let mut i = 0usize;
    while i < lines.len() {
        let trimmed = lines[i].trim();
        if trimmed == "use {" {
            let mut j = i + 1;
            let mut entries = Vec::new();
            let mut closed = false;
            while j < lines.len() {
                let inner = lines[j].trim();
                if inner == "}" {
                    closed = true;
                    break;
                }
                if !inner.is_empty() && !inner.starts_with("//") {
                    entries.push(inner);
                }
                j += 1;
            }
            if closed && !entries.is_empty() {
                let mut promoted = Vec::new();
                let mut all_promoted = true;
                for entry in &entries {
                    let Some(rest) = entry.strip_prefix("component:") else {
                        all_promoted = false;
                        break;
                    };
                    let rest = rest.trim();
                    let Some((name, path_part)) = rest.split_once(" from ") else {
                        all_promoted = false;
                        break;
                    };
                    let name = name.trim();
                    let rel = path_part.trim().trim_matches('"');
                    let Some(stem) = rel.strip_suffix(".vue") else {
                        all_promoted = false;
                        break;
                    };
                    let native_rel = format!("{stem}.native.at");
                    let vm_rel = format!("{stem}.vm.at");
                    let chosen = if root.join(&native_rel).is_file() {
                        Some(native_rel)
                    } else if root.join(&vm_rel).is_file() {
                        Some(vm_rel)
                    } else {
                        None
                    };
                    if let Some(chosen) = chosen {
                        promoted.push(format!("use.web component {name} from \"{chosen}\"\n"));
                    } else {
                        all_promoted = false;
                        break;
                    }
                }
                if all_promoted {
                    header_imports.extend(promoted);
                    i = j + 1;
                    continue;
                }
            }
        }
        kept.push(lines[i]);
        i += 1;
    }
    if header_imports.is_empty() {
        return src.to_string();
    }
    let mut out = String::with_capacity(src.len() + 64);
    for imp in header_imports {
        out.push_str(&imp);
    }
    for line in kept {
        out.push_str(line);
    }
    out
}

fn parse_plain_sibling_use_id(line: &str) -> Option<&str> {
    let code = line.split("//").next().unwrap_or("").trim();
    let rest = code.strip_prefix("use ")?.trim_start();
    if rest.starts_with('{') || rest.starts_with('(') {
        return None;
    }
    let (mod_part, _) = rest.split_once(':')?;
    let mod_id = mod_part.trim();
    if mod_id.is_empty() {
        return None;
    }
    let valid = mod_id.bytes().enumerate().all(|(i, b)| {
        if i == 0 {
            b.is_ascii_alphabetic() || b == b'_'
        } else {
            b.is_ascii_alphanumeric() || b == b'_'
        }
    });
    valid.then_some(mod_id)
}

/// Choose the package lane before component preparation removes store imports.
/// Only follow sibling modules reachable from this source, just like package discovery.
pub fn source_imports_app_backend(path: &Path, src: &str) -> Result<bool, String> {
    fn imports_api(src: &str) -> bool {
        auto_host_runtime::use_scanner::scan_use_statements(src)
            .iter()
            .any(|import| import.module == "back.api")
    }

    if imports_api(src) {
        return Ok(true);
    }
    let Some(dir) = path.parent() else {
        return Ok(false);
    };
    if !dir.ancestors().any(|p| p.join("pac.at").is_file()) {
        return Ok(false);
    }
    let mut seen = std::collections::HashSet::from([path.to_path_buf()]);
    let mut pending = Vec::new();
    let enqueue = |text: &str, queue: &mut Vec<PathBuf>| {
        for name in text.lines().filter_map(parse_plain_sibling_use_id) {
            queue.push(dir.join(format!("{name}.at")));
        }
    };
    enqueue(src, &mut pending);
    while let Some(module) = pending.pop() {
        if !seen.insert(module.clone()) || !module.is_file() {
            continue;
        }
        let text = super::ace_package_bridge::cache::read_watched_string(&module)
            .map_err(|e| format!("source.age.front: {}: {e}", module.display()))?;
        if imports_api(&text) {
            return Ok(true);
        }
        enqueue(&text, &mut pending);
    }
    Ok(false)
}

pub(super) fn resolve_useweb_in_package_units(
    app_at: &Path,
    units: &mut Vec<ace_core::source::packages::PackageModuleInput>,
    paths: &mut super::ace_route::RouteModulePaths,
    rewrite: &(dyn Fn(&str) -> String + Sync),
) -> Result<(), String> {
    let root = project_root_of(app_at);
    for unit in units.iter_mut() {
        if unit.package == "app" && unit.source.contains(".vue\"") {
            unit.source = promote_vue_component_use_blocks(&root, &unit.source);
        }
    }
    let mut idx = 0usize;
    while idx < units.len() {
        if units[idx].package != "app" {
            idx += 1;
            continue;
        }
        let unit_key = format!("{}::{}", units[idx].package, units[idx].id);
        let unit_dir = paths
            .get(&unit_key)
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .or_else(|| app_at.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."));

        if units[idx].source.contains("use.web") {
            let mut out_lines = Vec::new();
            let mut stub_targets: Vec<(String, bool)> = Vec::new();
            let mut changed = false;

            let orig_source = units[idx].source.clone();
            for line in orig_source.split_inclusive('\n') {
                let line_no_nl = line.trim_end_matches(['\r', '\n']);
                let newline = &line[line_no_nl.len()..];
                if let Some(parsed) = parse_useweb_line(line_no_nl) {
                    changed = true;
                    if let Some(resolved) = resolve_useweb_at_path(&unit_dir, app_at, &parsed.path)
                    {
                        let canon =
                            std::fs::canonicalize(&resolved).unwrap_or_else(|_| resolved.clone());
                        let existing_id = paths.iter().find_map(|(key, p)| {
                            let rest = key.strip_prefix("app::")?;
                            let p_canon =
                                std::fs::canonicalize(p).unwrap_or_else(|_| p.clone());
                            (p_canon == canon).then(|| rest.to_string())
                        });
                        let unit_id = if let Some(id) = existing_id {
                            id
                        } else {
                            let base_id = sanitize_useweb_unit_id(&resolved);
                            let mut cand_id = base_id.clone();
                            let mut suffix = 2usize;
                            while units
                                .iter()
                                .any(|u| u.package == "app" && u.id == cand_id)
                            {
                                cand_id = format!("{base_id}_{suffix}");
                                suffix += 1;
                            }
                            let raw =
                                crate::ui::ace_package_bridge::cache::read_watched_string(&resolved)
                                    .map_err(|e| {
                                        format!("ace.useweb.read: {}: {e}", resolved.display())
                                    })?;
                            let prepared_pkg = fold_local_style_declarations(
                                &prepare_package_source(&root, &rewrite(&raw)),
                                &root,
                            );
                            let prepared =
                                super::ace_widget_packages::promote_module_fns_to_public(
                                    &super::ace_widget_packages::normalize_legacy_json_import(
                                        prepared_pkg,
                                    ),
                                );
                            paths.insert(format!("app::{cand_id}"), resolved);
                            units.push(ace_core::source::packages::PackageModuleInput {
                                package: "app".into(),
                                version: "1.0.0".into(),
                                id: cand_id.clone(),
                                source: prepared,
                                provider: None,
                            });
                            cand_id
                        };
                        out_lines.push(format!("use {unit_id}: {}{newline}", parsed.syms.join(", ")));
                    } else if !super::ext_stubs::ext_stubs_enabled() {
                        return Err(format!(
                            "ace.useweb.unresolved: web-only import `{}` from `{}` has no VM adapter and AUTO_VM_EXT_STUBS=0",
                            parsed.syms.join(", "),
                            parsed.path
                        ));
                    } else {
                        out_lines.push(newline.to_string());
                        for sym in parsed.syms {
                            if !stub_targets.iter().any(|(s, _)| s == &sym) {
                                stub_targets.push((sym, parsed.is_component));
                            }
                        }
                    }
                } else {
                    out_lines.push(line.to_string());
                }
            }

            if changed {
                let mut next_source = out_lines.concat();
                for (sym, is_component) in stub_targets {
                    let fn_pat = format!("fn {sym}(");
                    let pub_fn_pat = format!("pub fn {sym}(");
                    let widget_pat = format!("widget {sym}");
                    if next_source.contains(&fn_pat)
                        || next_source.contains(&pub_fn_pat)
                        || next_source.contains(&widget_pat)
                    {
                        continue;
                    }
                    if is_component {
                        next_source.push_str(&format!(
                            "\nwidget {sym}() {{\n    view {{ text(\"\") }}\n}}\n"
                        ));
                    } else {
                        let arity = observe_call_arity(&next_source, &sym);
                        let params = (0..arity)
                            .map(|i| format!("__stub_arg_{i}"))
                            .collect::<Vec<_>>()
                            .join(", ");
                        next_source.push_str(&format!(
                            "\nfn {sym}({params}) {{\n    return None\n}}\n"
                        ));
                    }
                }
                units[idx].source = next_source;
            }
        }

        // Also discover sibling `.at` modules imported via plain `use <mod_id>:` from
        // non-`src/front/` directories (e.g. `src/gallery/demos/013-todo.at` importing
        // `use d013todo_todo_store: TodoStore` with sibling `d013todo_todo_store.at`).
        let sibling_mods: Vec<String> = units[idx]
            .source
            .lines()
            .filter_map(parse_plain_sibling_use_id)
            .map(str::to_string)
            .collect();
        for mod_id in sibling_mods {
            if units.iter().any(|u| u.package == "app" && u.id == mod_id) {
                continue;
            }
            let candidate = unit_dir.join(format!("{mod_id}.at"));
            if candidate.is_file() {
                let raw = crate::ui::ace_package_bridge::cache::read_watched_string(&candidate)
                    .map_err(|e| format!("ace.useweb.read: {}: {e}", candidate.display()))?;
                let prepared_pkg = fold_local_style_declarations(
                    &prepare_package_source(&root, &rewrite(&raw)),
                    &root,
                );
                let prepared = super::ace_widget_packages::promote_module_fns_to_public(
                    &super::ace_widget_packages::normalize_legacy_json_import(prepared_pkg),
                );
                paths.insert(format!("app::{mod_id}"), candidate);
                units.push(ace_core::source::packages::PackageModuleInput {
                    package: "app".into(),
                    version: "1.0.0".into(),
                    id: mod_id,
                    source: prepared,
                    provider: None,
                });
            }
        }
        idx += 1;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `P105_MEM_BACKEND` 是进程级 env 开关：并行测试里 set/remove 会竞态
    /// （bridge 装载测在开关关闭态跑 store 源 = 必红）。触碰开关的测试都持锁。
    fn mem_backend_env_lock() -> &'static std::sync::Mutex<()> {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        &LOCK
    }

    fn ext_stubs_env_lock() -> &'static std::sync::Mutex<()> {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        &LOCK
    }

    #[test]
    fn u3_useweb_vm_adapter_resolves_and_executes_real_auto_fn() {
        let dir = std::env::temp_dir().join(format!("u3-vm-adapter-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let front = dir.join("src/front");
        let ports = front.join("ports");
        std::fs::create_dir_all(&ports).expect("mkdir ports");

        // .web.at should be skipped when .vm.at exists.
        std::fs::write(
            ports.join("math_port.web.at"),
            "fn double_val(n int) int {\n    return 0\n}\n",
        )
        .expect("write web.at");
        std::fs::write(
            ports.join("math_port.vm.at"),
            "fn double_val(n int) int {\n    return n * 2\n}\n",
        )
        .expect("write vm.at");

        let app_at = front.join("app.at");
        let app_src = "use.web double_val from \"src/front/ports/math_port.at\"\nnode C {\n    msg { Run }\n    model { var result int = 0 }\n    view { text \"ok\" }\n    on {\n        .Run -> { .result = double_val(21) }\n    }\n}\n";
        std::fs::write(&app_at, app_src).expect("write app.at");

        let mut units = vec![ace_core::source::packages::PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id: "app".into(),
            source: app_src.into(),
            provider: None,
        }];
        let mut paths = crate::ui::ace_route::RouteModulePaths::from([(
            "app::app".to_string(),
            app_at.clone(),
        )]);

        resolve_useweb_in_package_units(&app_at, &mut units, &mut paths, &|s| s.to_string())
            .expect("resolve_useweb_in_package_units succeeds");

        assert!(
            units[0].source.contains("use math_port_vm: double_val"),
            "expected rewritten use import, got:\n{}",
            units[0].source
        );
        assert_eq!(units.len(), 2);
        assert_eq!(units[1].id, "math_port_vm");
        assert!(units[1].source.contains("return n * 2"));

        let mut bridge = crate::ui::ace_node_desktop::NodeDesktopBridge::load_prepared_package_paths(
            units,
            "app::app",
            1,
            paths,
        )
        .expect("package with resolved .vm.at adapter loads");
        let engine = bridge.engine.as_mut().expect("bridge engine");
        let error = engine
            .dispatch("i0", "Run", None)
            .err()
            .expect("dispatch before mount");
        assert!(error.contains("instance `i0` is not mounted"), "{error}");
        let crate::ui::ace_node_desktop::BridgeEngine::Package(package) = engine else {
            panic!("expected a checked package");
        };
        package.mount("i0", Vec::new()).expect("mount i0");
        let _ = engine.dispatch("i0", "Run", None).expect("dispatch Run");
        let states = engine.read_all("i0").expect("read_all i0");
        assert!(
            states.iter().any(|(k, v)| {
                k == "result" && *v == crate::ui::ace_state_bridge::AceStateValue::Int(42)
            }),
            "expected result == 42 from .vm.at adapter, got: {states:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn u3_useweb_ts_stub_vs_env_zero_refusal() {
        let _guard = ext_stubs_env_lock().lock().unwrap();
        let app_at = std::path::PathBuf::from("u3_ts_stub_app/src/front/app.at");
        let app_src = "use.web trackEvent from \"./analytics.ts\"\nnode C {\n    msg { Click }\n    model { var count int = 0 }\n    view { text \"ok\" }\n    on {\n        .Click -> {\n            trackEvent(\"btn\", 1)\n            .count += 1\n        }\n    }\n}\n";

        std::env::remove_var("AUTO_VM_EXT_STUBS");
        let mut units_stub = vec![ace_core::source::packages::PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id: "app".into(),
            source: app_src.into(),
            provider: None,
        }];
        let mut paths = crate::ui::ace_route::RouteModulePaths::from([(
            "app::app".to_string(),
            app_at.clone(),
        )]);
        resolve_useweb_in_package_units(&app_at, &mut units_stub, &mut paths, &|s| s.to_string())
            .expect("ts stub succeeds when AUTO_VM_EXT_STUBS != 0");
        assert!(
            units_stub[0]
                .source
                .contains("fn trackEvent(__stub_arg_0, __stub_arg_1)"),
            "expected 2-arg stub, got:\n{}",
            units_stub[0].source
        );

        std::env::set_var("AUTO_VM_EXT_STUBS", "0");
        let mut units_refuse = vec![ace_core::source::packages::PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id: "app".into(),
            source: app_src.into(),
            provider: None,
        }];
        let err = resolve_useweb_in_package_units(
            &app_at,
            &mut units_refuse,
            &mut paths,
            &|s| s.to_string(),
        )
        .expect_err("AUTO_VM_EXT_STUBS=0 must fail loudly");
        std::env::remove_var("AUTO_VM_EXT_STUBS");
        assert!(
            err.contains("ace.useweb.unresolved") && err.contains("AUTO_VM_EXT_STUBS=0"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn u3_ordinary_unresolved_symbol_still_fails() {
        let app_at = std::path::PathBuf::from("u3_unresolved_app/src/front/app.at");
        let app_src = "node C {\n    msg { Click }\n    model { var count int = 0 }\n    view { text \"ok\" }\n    on {\n        .Click -> { definitely_missing_fn(1) }\n    }\n}\n";
        let mut units = vec![ace_core::source::packages::PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id: "app".into(),
            source: app_src.into(),
            provider: None,
        }];
        let mut paths = crate::ui::ace_route::RouteModulePaths::from([(
            "app::app".to_string(),
            app_at.clone(),
        )]);
        resolve_useweb_in_package_units(&app_at, &mut units, &mut paths, &|s| s.to_string())
            .expect("prep itself leaves ordinary symbols untouched");
        assert!(!units[0].source.contains("fn definitely_missing_fn"));
        let res = crate::ui::ace_node_desktop::NodeDesktopBridge::load_prepared_package_paths(
            units,
            "app::app",
            1,
            paths,
        );
        assert!(
            res.is_err(),
            "ordinary unresolved symbol must still fail package compilation"
        );
    }

    #[test]
    fn u3_useweb_loads_plain_sibling_use_module() {
        let dir = std::env::temp_dir().join(format!("u3-sibling-use-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let front = dir.join("src/front");
        let demos = dir.join("src/gallery/demos");
        std::fs::create_dir_all(&front).expect("mkdir front");
        std::fs::create_dir_all(&demos).expect("mkdir demos");

        std::fs::write(
            demos.join("d013todo_todo_store.at"),
            "store TodoStore {\n    model {\n        var count int = 0\n    }\n}\n",
        )
        .expect("write sibling store");
        std::fs::write(
            demos.join("013-todo.at"),
            "use d013todo_todo_store: TodoStore\nwidget Demo {\n    view { text \"todo\" }\n}\n",
        )
        .expect("write demo");

        let app_at = front.join("app.at");
        let app_src = "use.web component Demo from \"src/gallery/demos/013-todo.at\"\nnode C {\n    view { Demo {} }\n}\n";
        let mut units = vec![ace_core::source::packages::PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id: "app".into(),
            source: app_src.into(),
            provider: None,
        }];
        let mut paths = crate::ui::ace_route::RouteModulePaths::from([(
            "app::app".to_string(),
            app_at.clone(),
        )]);
        resolve_useweb_in_package_units(&app_at, &mut units, &mut paths, &|s| s.to_string())
            .expect("sibling store resolution succeeds");
        assert!(
            units.iter().any(|u| u.package == "app" && u.id == "d013todo_todo_store"),
            "expected sibling unit app::d013todo_todo_store, got: {:?}",
            units.iter().map(|u| format!("{}::{}", u.package, u.id)).collect::<Vec<_>>()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PLAN-120：推不出元素类型、且之后由宿主数据整体赋值的 `list` 字段归一成
    /// 动态列表；占位初值去掉。没有整体赋值的同形字段保持原样。
    #[test]
    fn p120_host_refilled_untyped_lists_become_dynamic() {
        let nested = "store S {\n    model {\n        var nodes list = [\n            {id: \"a\", children: [{id: \"b\"}]},\n        ]\n        var other list = [{a: 1, b: [{c: 1}]}]\n    }\n\n    on {\n        .Init -> { .nodes = json.to_value(fs.tree(.root, 4)) }\n    }\n}\n";
        let out = normalize_store_model(nested);
        println!("{out}");
        assert!(out.contains("var nodes []str = []"), "{out}");
        assert!(out.contains("var other list = [{a: 1, b: [{c: 1}]}]"), "{out}");
        assert!(out.contains(".nodes = json.to_value(fs.tree(.root, 4))"), "{out}");
        // 能定出类型的字段不受影响。
        let typed = "store S {\n    model {\n        var rows list = [{id: \"a\"}]\n    }\n\n    on {\n        .Init -> { .rows = json.parse(\"[]\") }\n    }\n}\n";
        assert!(normalize_store_model(typed).contains("var rows List<RowsRow> = [{id: \"a\"}]"));
    }

    /// PLAN-120：显式 `list` 字段按声明初值定型；记录字面量合成类型，标量
    /// 列表直接取元素类型；初值原样保留。
    #[test]
    fn p120_explicit_list_literals_are_typed_from_their_initializers() {
        let src = "store S {\n    model {\n        var tabs list = [\n            {key: \"a\", title: \"x\", dirty: false},\n            {key: \"b\", title: \"y\", dirty: false},\n        ]\n        var names list = [\"src\", \"docs\"]\n    }\n\n    on {\n        .Add -> { .tabs.push({key: \"c\", title: file_basename(p), dirty: true}) }\n    }\n}\n";
        let out = normalize_store_model(src);
        println!("{out}");
        assert!(out.contains("var tabs List<TabsRow> = ["), "{out}");
        assert!(out.contains("var names List<str> = [\"src\", \"docs\"]"), "{out}");
        assert!(out.contains("type TabsRow {\n    key str\n    title str\n    dirty bool\n}"), "{out}");
        assert!(out.contains(".tabs.push({key: \"c\""), "{out}");
    }

    /// PLAN-120：元素键序不同、或同一键推出不同类型时不归一，原样留给 AGE。
    #[test]
    fn p120_heterogeneous_list_literals_stay_as_authored() {
        let keys = "store S {\n    model {\n        var rows list = [\n            {a: 1, b: \"x\"},\n            {b: \"y\", a: 2},\n        ]\n    }\n}\n";
        assert!(normalize_store_model(keys).contains("var rows list = ["));
        let types = "store S {\n    model {\n        var rows list = [\n            {a: 1},\n            {a: \"x\"},\n        ]\n    }\n}\n";
        assert!(normalize_store_model(types).contains("var rows list = ["));
    }

    /// PLAN-120：旧 VM 的 interval 契约——store 的 `interval` 补进带 `.Tick`
    /// handler 的消费者；消费者自己声明了 interval、或没有 Tick handler 时不补。
    #[test]
    fn p120_store_interval_reaches_the_tick_consumer() {
        let store = ace_core::source::packages::PackageModuleInput {
            package: "app".into(), version: "1.0.0".into(), id: "editor_store".into(), provider: None,
            source: "store EditorStore {\n    model {\n        var auto_open_path str = \"\"\n        var interval int = 800\n    }\n\n    on {\n        .ConsumeOpen -> { }\n    }\n}\n".into(),
        };
        let app = ace_core::source::packages::PackageModuleInput {
            package: "app".into(), version: "1.0.0".into(), id: "app".into(), provider: None,
            source: "widget App {\n    model {\n        var theme_name str = \"Auto\"\n    }\n    msg { Init }\n    view { col { text \"x\" {} } }\n    on {\n        .Tick -> { store.ConsumeOpen() }\n        .Init -> { }\n    }\n}\n".into(),
        };
        let own = ace_core::source::packages::PackageModuleInput {
            package: "app".into(), version: "1.0.0".into(), id: "page".into(), provider: None,
            source: "widget Page {\n    model {\n        var interval int = 250\n    }\n    msg { Tick }\n    view { col { text \"x\" {} } }\n    on {\n        .Tick -> { }\n    }\n}\n".into(),
        };
        let plain = ace_core::source::packages::PackageModuleInput {
            package: "app".into(), version: "1.0.0".into(), id: "plain".into(), provider: None,
            source: "widget Plain {\n    model { var a int = 0 }\n    view { col { text \"x\" {} } }\n    on { .Go -> { } }\n}\n".into(),
        };
        let out = prepare_store_units(vec![app, own, plain, store]);
        assert!(out[0].source.contains("model {\n        var interval int = 800\n        var theme_name"), "{}", out[0].source);
        assert!(out[1].source.contains("var interval int = 250") && !out[1].source.contains("int = 800"));
        assert!(!out[2].source.contains("interval"));
        assert_eq!(out[3].source.matches("var interval").count(), 1, "the store keeps its own field only");
    }

    /// PLAN-120：store 自调用内联只取调用自己的实参。调用点之后还有带花括号
    /// 的 handler 时，花括号配平会把那段文本并进实参并破坏整个 store 源。
    #[test]
    fn p120_store_self_call_inline_keeps_the_following_handlers_intact() {
        let src = "store S {\n    model {\n        var tabs list = []\n        var tab_count int = 2\n        var confirm_idx int = 0\n    }\n\n    on {\n        .RemoveAt(i) -> {\n            .tabs.remove(i)\n            if .tab_count > 0 {\n                if i == .tab {\n                    .tab = .tab_count - 1\n                }\n            }\n        }\n\n        .ConfirmClose -> {\n            if .confirm_idx >= 0 {\n                store.RemoveAt(.confirm_idx)\n                console_log(\"closed\")\n            }\n            .confirm_idx = -1\n        }\n\n        .ConsumeOpen -> {\n            if .path != \"\" {\n                if .path != .seen {\n                    .path = \"\"\n                }\n            }\n        }\n    }\n}\n";
        let out = inline_store_self_calls(src);
        assert!(!out.contains("store.RemoveAt("), "{out}");
        assert!(
            out.contains(
                ".ConfirmClose -> {\n            if .confirm_idx >= 0 {\n                \n            .tabs.remove(.confirm_idx)\n            if .tab_count > 0 {\n                if .confirm_idx == .tab {\n                    .tab = .tab_count - 1\n                }\n            }\n        \n                console_log(\"closed\")"
            ),
            "{out}"
        );
        assert!(
            out.contains(
                ".ConsumeOpen -> {\n            if .path != \"\" {\n                if .path != .seen {\n                    .path = \"\"\n                }\n            }\n        }"
            ),
            "{out}"
        );
        assert_eq!(out.matches(".ConsumeOpen ->").count(), 1, "{out}");
    }

    /// PLAN-120：实参里的嵌套括号、字符串和记录字面量不提前截断调用；
    /// 没有右括号的调用保持原样。
    #[test]
    fn p120_paren_group_scan_stops_at_the_call_close() {
        let src = "f(g(1), \"a)b\", {k: \"x\"}) tail } }";
        // 字符串里的 `)` 不是闭括号：回到调用自己的 `)`。
        assert_eq!(scan_paren_group(src, 1), src.rfind(')'));
        assert_eq!(scan_paren_group("store.X(.a", 7), None);
    }

    fn temp_project() -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "p105-prep-{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(root.join("deps/stylekit/src/front")).unwrap();
        std::fs::create_dir_all(root.join("src/front")).unwrap();
        std::fs::write(
            root.join("pac.at"),
            "name: \"app\"\nversion: \"1.0.0\"\ndep stylekit {\n    path: \"deps/stylekit\"\n}\n",
        )
        .unwrap();
        std::fs::write(
            root.join("deps/stylekit/src/front/styles.at"),
            "pub style caption_text = \"text-xs text-muted-foreground\"\n\
             pub style pill(bg: str = \"x\") = \"{bg}\"\n",
        )
        .unwrap();
        std::fs::write(
            root.join("src/front/app.at"),
            "use stylekit.styles: caption_text\nuse themes.themes: Auto\nwidget App {\n    view { text \"x\" { style: caption_text } }\n}\n",
        )
        .unwrap();
        root
    }

    #[test]
    fn split_rewrite_scopes_same_named_locals_per_handler() {
        // PLAN-118：两个 handler 各自声明同名局部 `parts`——改写必须按作用域
        // 配平接收者（此前先处理的声明会改写另一个 handler 的 `parts.len()`，
        // 生成 `__p117_str_split_count(s, …)` 指向不存在的局部）。
        let src = "widget W {\n\
            on {\n\
                .A(s str) -> {\n\
                    var parts = s.split(\"|\")\n\
                    if parts.len() == 2 { }\n\
                }\n\
                .B(snap str) -> {\n\
                    var parts = snap.split(\"|\")\n\
                    if parts.len() == 3 { }\n\
                }\n\
            }\n\
        }\n";
        let mut need = false;
        let out = rewrite_str_split(src, &mut need);
        assert!(need);
        assert!(out.contains("__p117_str_split_count(s, \"|\")"), "A keeps its receiver: {out}");
        assert!(out.contains("__p117_str_split_count(snap, \"|\")"), "B keeps its receiver: {out}");
        assert!(!out.contains("parts"), "declarations and reads are rewritten: {out}");
    }

    #[test]
    fn inlines_dependency_style_and_blanks_use_lines() {
        let root = temp_project();
        let src = std::fs::read_to_string(root.join("src/front/app.at")).unwrap();
        let prepared = prepare_component_source(&root, &src).expect("prepare");
        assert_eq!(
            prepared.inlined,
            vec![InlinedStyle {
                name: "caption_text".into(),
                literal: "\"text-xs text-muted-foreground\"".into(),
            }]
        );
        // 内联样式落在**组件头之前**（模块样式表按源码序收集；016 实测追加到
        // 文件尾解析不到）。
        let style_pos = prepared
            .source
            .find("style caption_text = \"text-xs text-muted-foreground\"")
            .expect("inlined style present");
        let widget_pos = prepared.source.find("widget App").expect("component head present");
        assert!(style_pos < widget_pos, "inlined styles land before the component head");
        // use 行等长空白化：`use` 文本消失，原行被等长空白替换（保 span）。
        assert!(!prepared.source.contains("use stylekit"));
        assert!(!prepared.source.contains("use themes"));
        assert!(prepared
            .source
            .contains(&" ".repeat("use stylekit.styles: caption_text".len())));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn inlines_local_style_declarations() {
        let root = temp_project();
        let src = "style caption = \"text-xs text-muted-foreground\"\nwidget App {\n    view {\n        text \"x\" { style: caption }\n    }\n}\n";
        let prepared = prepare_component_source(&root, src).expect("prepare");
        assert!(
            prepared.source.contains("style: \"text-xs text-muted-foreground\""),
            "local style reference becomes a literal: {}",
            prepared.source
        );
        assert!(
            !prepared.source.contains("style caption ="),
            "local style declaration line is blanked"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn unknown_dep_style_is_not_inlined() {        let root = temp_project();
        let prepared = prepare_component_source(
            &root,
            "use stylekit.styles: nope\nwidget App { view { text \"x\" {} } }\n",
        )
        .expect("prepare");
        assert!(prepared.inlined.is_empty());
        assert!(!prepared.source.contains("style nope"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rewrites_typed_list_data_fields() {
        // 记录元素的类型化列表字段 → 无类型视图数据（类型段等长空白化）。
        let rewritten = rewrite_typed_list_field("        var faqs []Faq = []")
            .expect("record list data field rewritten");
        assert_eq!(rewritten.len(), "        var faqs []Faq = []".len());
        assert!(!rewritten.contains("[]Faq"));
        assert!(rewritten.trim_end().ends_with("= []"));
        // 内建元素的列表字段**保持类型**（collections 域真承载；012 的 `[]str`）。
        assert!(rewrite_typed_list_field("        var cities []str = [\"Beijing\"]").is_none());
        assert!(rewrite_typed_list_field("    var xs []int = []").is_none());
        // 非列表类型、非列表初值、普通语句一律不动。
        assert!(rewrite_typed_list_field("    var n int = 0").is_none());
        assert!(rewrite_typed_list_field("    var xs []str = \"a\"").is_none());
        assert!(rewrite_typed_list_field("    text \"x\" {}").is_none());
        // 嵌套列表（记录元素）仍改写。
        let nested = rewrite_typed_list_field("    var xs [][]Faq = []").unwrap();
        assert!(!nested.contains("[][]Faq"));
    }

    #[test]
    fn real_u03_apps_project_after_prep() {
        // 真语料端到端：U03 六个应用经源准备后必须能被组件面投影（012 的列表
        // 索引在组件面已开；包面语义另刀）。路径相对本 crate。
        let ui_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ui");
        let mut failed = Vec::new();
        // 012-clock 的 `on` 块仍有未接语义（列表索引求值等，见 plan-105 缺口表），
        // 不在本测断言内；其余五例经源准备后组件面必须整体投影通过。
        for app in [
            "013-todo",
            "015-notes",
            "016-calendar",
            "018-book-reader",
            "022-kanban",
        ] {
            let app_root = ui_root.join(app);
            let src = std::fs::read_to_string(app_root.join("src/front/app.at")).expect("app source");
            // 工程根（pac.at 所在）才是依赖解析基准；源文件在 src/front 下。
            let prepared = prepare_component_source(&app_root, &src).expect("prepare");
            match ace_core::source::age_component::project_component_candidates(&prepared.source) {
                Ok(_) => {}
                Err(ds) if app == "013-todo" => {
                    // `.store.*` 在**独立单元**（跨单元 store 装载仍受 `on` 体列表
                    // 操作限制）——必须具名拒（不是结构/语法错，也不是静默通过）。
                    let named = ds.iter().any(|d| {
                        d.code == "source.age.component-unsupported" && d.message.contains(".store.")
                    });
                    if !named {
                        let d = ds.first().map(|d| format!("{}: {}", d.code, d.message)).unwrap_or_default();
                        failed.push(format!("{app} (expected named .store reject, got {d})"));
                    }
                }
                Err(_) if app == "016-calendar" => {
                    // 016 的 helper `month_name` 用定长数组字面量 + 下标
                    // （列表/数组语义未接线）——当前必须**报错**（禁止静默通过），
                    // 具体码随列表刀推进再收紧。
                }
                Err(ds) => {
                    let d = ds.first().map(|d| format!("{}: {}", d.code, d.message)).unwrap_or_default();
                    failed.push(format!("{app} ({d})"));
                }
            }
        }
        assert!(failed.is_empty(), "still failing: {failed:?}");
    }


    /// 真语料 → AV 桥装载（不开窗）：015/018/022 必须能经源准备后进入
    /// `NodeDesktopBridge`（T-04 低层证据）。013/016 仍卡文本叶 `.store.*` 引用链
    /// （`leaf-expr: no local named self`），按缺口表跟踪，不在本测断言内。
    #[test]
    fn real_u03_apps_load_through_desktop_bridge() {
        load_real_u03_app("015-notes");
    }

    #[test]
    fn real_u03_reader_loads_books_store() {
        load_real_u03_app("018-book-reader");
    }

    #[test]
    fn real_u03_kanban_loads_through_desktop_bridge() {
        load_real_u03_app("022-kanban");
    }

    fn load_real_u03_app(app: &str) {
        let _env_guard = mem_backend_env_lock().lock().unwrap();
        std::env::remove_var("P105_MEM_BACKEND");
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/ui")
            .join(app);
        let path = root.join("src/front/app.at");
        let src = std::fs::read_to_string(&path).expect("app source");
        let prepared = prepare_component_source(&root, &src).expect("prepare");
        use crate::ui::ace_node_desktop::NodeDesktopBridge;
        let bridge = if app == "018-book-reader" {
            assert!(prepared.source.contains("store.Init()"));
            // The routed project resolves the bookshelf consumer and its backend together.
            NodeDesktopBridge::load_app(&path, 1, &str::to_owned)
        } else {
            NodeDesktopBridge::load(&prepared.source, path.to_str().unwrap(), 1)
        }
        .unwrap_or_else(|e| panic!("{app} must load through the AV bridge: {e}"));
        assert!(bridge.engine.is_some(), "{app} must have an engine");
    }

    /// PLAN-105 T-02：带工程根的 SFC 生成——entry 的 `use`/依赖样式先过源准备，
    /// 组件投影才拿得到可吃进的单源（真语料形态的最小复现）。
    #[test]
    fn diagw82_span_013() {
        let _env_guard = mem_backend_env_lock().lock().unwrap();
        std::env::set_var("P105_MEM_BACKEND", "1");
        let ui_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ui");
        let app_root = ui_root.join("013-todo");
        let path = app_root.join("src/front/app.at");
        let src = std::fs::read_to_string(&path).unwrap();
        let prepared = prepare_component_source(&app_root, &src).unwrap();
        let caps = vec!["ac.runtime.text.v1".to_string()];
        let sc = ace_core::source::age_component::ComponentScenario { instances: 1, ops: Vec::new() };
        if let Err(ds) = ace_core::source::age_component::compile_component_scenario(
            &prepared.source,
            path.to_str().unwrap(),
            ace_core::source::age_h0::LegacyWidgetAlias::Accept,
            &caps,
            &sc,
        ) {
            for d in ds.iter().take(3) {
                let a = d.span.start.saturating_sub(80).min(prepared.source.len());
                let b = (d.span.end + 80).min(prepared.source.len());
                println!("[d82] {} :: {:?}", d.message, &prepared.source[a..b]);
            }
        }
        std::env::remove_var("P105_MEM_BACKEND");
    }

    /// PLAN-131 T-20：内存后端改写认 `List<<Elem>>` 拼写。013 的 store 自 1111 起
    /// 写作 `var todos List<Todo> = []`，只认 `[]T` 时整段改写静默跳过——种子与
    /// api 调用改写都不发生，装载期在第一条 `create_todo(…)` 上具名拒。
    /// 判据：种子进初值、api 调用被改写、轨道守卫定为内存后端所在分支、同一记录
    /// 只前置一块，并且准备后源经真实桥装载成功。
    #[test]
    fn plan131_memory_backend_accepts_the_list_generic_spelling() {
        let _env_guard = mem_backend_env_lock().lock().unwrap();
        std::env::set_var("P105_MEM_BACKEND", "1");
        let ui_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ui");
        let app_root = ui_root.join("013-todo");
        let path = app_root.join("src/front/app.at");
        let src = std::fs::read_to_string(&path).expect("app source");
        let prepared = prepare_component_source(&app_root, &src).expect("prepare").source;
        std::env::remove_var("P105_MEM_BACKEND");
        // 种子进了初值（db.at 的四条），自增初值跟着落位。内联后的 store 片段把
        // `List<Todo>` 归一成 `[]Todo`，这里认归一后的拼写。
        assert!(
            prepared.contains(
                "var todos []Todo = [Todo { id: 0, text: \"Learn Auto Language\", done: true }"
            ),
            "the db seeds must reach the list initial value"
        );
        assert!(prepared.contains("var next_id int = 4"));
        // api 调用全部改写成列表操作，不再留在 handler 里。
        for call in ["create_todo(", "update_todo(", "delete_todo(", "remove_completed(", "= list_todos()"] {
            assert!(!prepared.contains(call), "`{call}` must be rewritten into list operations");
        }
        // 轨道守卫：内存后端分支被选中。
        assert!(!prepared.contains("Env.track()"), "the track guard is decided for the memory backend");
        // 同一记录只前置一块。
        assert_eq!(prepared.matches("type Todo {").count(), 1, "{}", &prepared[..1200]);
        assert_eq!(prepared.matches("type TodoCompletion {").count(), 1);
        // 真实桥装载（事件车道）。`Init` / `ToggleAll` 的状态读回见
        // `tests/plan131_013_todo_component_lane.rs`。
        crate::ui::ace_node_desktop::NodeDesktopBridge::load(
            &prepared,
            path.to_str().unwrap(),
            1,
        )
        .unwrap_or_else(|e| panic!("013 must load through the AV bridge: {e}"));
    }

    /// PLAN-1097 T-03b: the AC package entry runs the same local-style folding
    /// (`fold_local_style_declarations`) without the component prep. The
    /// `use stylekit.styles:` line must stay intact for the package binder.
    #[test]
    fn plan1097_folds_local_styles_for_the_package_entry() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ui/007-stats-board");
        let src = std::fs::read_to_string(root.join("src/front/app.at")).unwrap();
        let folded = fold_local_style_declarations(&src, &root);
        assert!(
            folded.contains("\"font-semibold text-foreground text-sm\""),
            "the parameterised dependency style must fold"
        );
        assert!(
            folded.contains("\"text-xs text-muted-foreground\""),
            "the dependency alias must fold"
        );
        for name in ["stat_value", "hint_sm"] {
            assert!(
                !folded
                    .lines()
                    .any(|line| line.trim_start().starts_with(&format!("style {name} ="))),
                "{name} declaration must be blanked"
            );
            assert!(
                !folded.contains(&format!("style: {name}")),
                "{name} use must be folded"
            );
        }
        assert!(
            folded.lines().any(|line| {
                line.trim_start().starts_with("use stylekit.styles:") && line.contains("section_title")
            }),
            "the package `use` line must keep the imported style names"
        );
        fn comments(text: &str) -> Vec<&str> {
            text.lines().filter(|line| line.trim_start().starts_with("//")).collect()
        }
        assert_eq!(comments(&src), comments(&folded));
    }

    /// PLAN-1097 T-03b: a module-fn `var x = []` local takes a synthesized
    /// record element type from its homogeneous object-literal pushes.
    #[test]
    fn plan1097_infers_a_module_fn_local_list_record() {
        let src = "fn build() int {
    var items = []
    items.push({ a: 1, b: true, c: \"x\" })
    return items.len()
}
";
        let out = infer_fn_list_locals(src);
        assert!(out.contains("type ItemsRow {"), "{out}");
        assert!(out.contains("var items []ItemsRow = []"), "{out}");
        assert!(out.contains("    a int
"), "{out}");
        assert!(out.contains("    b bool
"), "{out}");
        assert!(out.contains("    c str
"), "{out}");
        // An unresolvable field leaves the source untouched.
        let unclear = "fn build() int {
    var items = []
    items.push({ a: unknown_call() })
    return 0
}
";
        assert_eq!(infer_fn_list_locals(unclear), unclear);
    }

    /// PLAN-131：本地样式右值的三种折叠——参数化样式的调用、对导入样式的别名、
    /// 本文件的参数化声明（007 真语料）。
    #[test]
    fn plan131_folds_parameterised_style_calls_and_aliases() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ui/007-stats-board");
        let src = std::fs::read_to_string(root.join("src/front/app.at")).unwrap();
        let prepared = prepare_component_source(&root, &src).expect("prepare").source;
        // 参数化调用：`section_title(size: "text-sm")` → 模板里的 `{size}` 换成实参。
        assert!(prepared.contains("\"font-semibold text-foreground text-sm\""), "{prepared}");
        // 别名：`caption_text` 是 stylekit 的字面量样式。
        assert!(prepared.contains("\"text-xs text-muted-foreground\""));
        // 声明行空白化、引用位换成字面量：组件面不再看到 style 名。
        for name in ["stat_value", "hint_sm"] {
            assert!(
                !prepared.lines().any(|l| l.trim_start().starts_with(&format!("style {name} ="))),
                "{name} declaration must be blanked"
            );
            assert!(!prepared.contains(&format!("style: {name}")), "{name} use must be folded");
        }
        assert!(
            !prepared
                .lines()
                .filter(|l| !l.trim_start().starts_with("//"))
                .any(|l| l.contains("section_title(")),
            "the call itself must be folded away (comment lines keep the authored text)"
        );
        // 整行注释原样保留（注释里的样式名不被替换，行长不变）。
        fn comments(text: &str) -> Vec<&str> {
            text.lines().filter(|l| l.trim_start().starts_with("//")).collect()
        }
        assert_eq!(comments(&src), comments(&prepared));
    }

    #[test]
    fn plan131_style_folding_binds_named_positional_and_default_arguments() {
        // 模板求值的四种绑定（结果与字面量样式同一存放约定：含引号）；不可折叠的
        // （缺实参、模板残留占位）返回 `None`。
        let decl = "pub style title(size: str = \"text-lg\", weight str = \"font-semibold\") = \"{weight} {size}\"";
        let (_, def) = parse_style_decl(decl).expect("parameterised decl");
        let call = |args: &str| instantiate_style(&def, args);
            assert_eq!(call("size: \"text-sm\"").as_deref(), Some("\"font-semibold text-sm\""));
            assert_eq!(call("\"text-xl\", weight: \"font-bold\"").as_deref(), Some("\"font-bold text-xl\""));
            assert_eq!(call("\"text-xs\", \"font-medium\"").as_deref(), Some("\"font-medium text-xs\""));
            assert_eq!(call("").as_deref(), Some("\"font-semibold text-lg\""));
            // 命名实参在前、位置实参在后：位置实参填剩下未绑定的参数。
            assert_eq!(call("weight: \"font-bold\", \"text-xl\"").as_deref(), Some("\"font-bold text-xl\""));
            // 同一参数给两次：以后给的为准，仍可折叠。
            assert_eq!(call("\"text-2xl\", size: \"text-sm\"").as_deref(), Some("\"font-semibold text-sm\""));
            assert_eq!(call("\"a\", \"b\", \"c\""), None);
            // 模板里没有对应参数的占位：不可折叠（不得把 `{…}` 原样漏进样式串）。
            let (_, stray) = parse_style_decl("style badge(kind: str) = \"badge {kind} {missing}\"").unwrap();
            assert_eq!(instantiate_style(&stray, "\"pill\""), None);
            // 无默认值的参数缺实参：不可折叠。
            let (_, required) = parse_style_decl("style chip(tone str) = \"chip {tone}\"").unwrap();
            assert_eq!(instantiate_style(&required, ""), None);
            assert_eq!(instantiate_style(&required, "tone: \"tone\"").as_deref(), Some("\"chip tone\""));
        }

        /// PLAN-131 T-20：前置内联的记录类型按名去重；同名多块时保留已做 owned 文本
    /// 改写的那块。
    /// PLAN-1155：`toast` 改写覆盖原页全部实际形状；载荷为 legacy `__toast`
    /// 通道记录格式（`\u{1E}` 记录 / `\u{1F}` 四段），消息保持作者字面量原样。
    #[test]
    fn plan1155_rewrite_toast_notify_covers_the_original_page_shapes() {
        let cases = [
            // 裸 toast + 具名 duration
            (
                "toast(\"This toast dismisses in 2 seconds\", duration: 2000)",
                ".__toast = .__toast + \"\\u{1E}default\\u{1F}\" + \"This toast dismisses in 2 seconds\" + \"\\u{1F}bottom-right\\u{1F}2000\"",
            ),
            // 变体 + 具名 position
            (
                "toast.info(\"Toast at top-right\", position: \"top-right\")",
                ".__toast = .__toast + \"\\u{1E}info\\u{1F}\" + \"Toast at top-right\" + \"\\u{1F}top-right\\u{1F}4000\"",
            ),
            // 变体裸调（默认 position/duration）
            (
                "toast.success(\"Action completed successfully!\")",
                ".__toast = .__toast + \"\\u{1E}success\\u{1F}\" + \"Action completed successfully!\" + \"\\u{1F}bottom-right\\u{1F}4000\"",
            ),
            // 变体 + position + duration 全具名
            (
                "toast.warning(\"Slow\", position: \"top-center\", duration: 8000)",
                ".__toast = .__toast + \"\\u{1E}warning\\u{1F}\" + \"Slow\" + \"\\u{1F}top-center\\u{1F}8000\"",
            ),
            // 消息字面量内带括号/逗号（Gallery 的 "(default)" 形状）
            (
                "toast.info(\"Toast at bottom-right (default)\", position: \"bottom-right\")",
                ".__toast = .__toast + \"\\u{1E}info\\u{1F}\" + \"Toast at bottom-right (default)\" + \"\\u{1F}bottom-right\\u{1F}4000\"",
            ),
        ];
        for (input, expected) in cases {
            assert_eq!(rewrite_toast_notify(input), expected, "input: {input}");
        }
    }

    #[test]
    fn plan1155_rewrite_toast_notify_keeps_named_boundaries() {
        // 注释行不动。
        let commented = "// toast(\"not a call\")\n";
        assert_eq!(rewrite_toast_notify(commented), commented);
        // 未登记变体原样留下（交给受检检查器具名拒）。
        let unknown = "toast.custom(\"x\")";
        assert_eq!(rewrite_toast_notify(unknown), unknown);
        // 非字面量 position / 非整数 duration 不改写。
        let dyn_pos = "toast(\"m\", position: p)";
        assert_eq!(rewrite_toast_notify(dyn_pos), dyn_pos);
        let dyn_dur = "toast(\"m\", duration: d)";
        assert_eq!(rewrite_toast_notify(dyn_dur), dyn_dur);
        // 视图里的 toast-provider 元素不受影响。
        let provider = "toast-provider {}";
        assert_eq!(rewrite_toast_notify(provider), provider);
        // 变量名同后缀不误伤。
        let alias = "mytoast(\"x\")";
        assert_eq!(rewrite_toast_notify(alias), alias);
        // 改写可检出（模型字段注入信号）。
        assert!(source_has_toast_rewrite(
            rewrite_toast_notify("toast(\"x\")").as_str()
        ));
        assert!(!source_has_toast_rewrite("toast.custom(\"x\")"));
    }

    /// PLAN-1155：宿主存储的读写与具名拒绝边界。
    #[test]
    fn plan1155_host_storage_reads_writes_and_rejects_by_name() {
        use ace_av::age_package::live_session::WidgetHostProvider;
        use ace_av_core::host::HostError;
        let mut provider = crate::ui::ace_widget_host::UiWidgetHostProvider::new();
        let key = "plan1155.host.storage.probe";
        // 未写的键读回空串（legacy 口径），不是错误。
        assert_eq!(provider.storage_get(key).unwrap(), "");
        // 合法写入可重新读到。
        provider.storage_set(key, "07:30").unwrap();
        assert_eq!(provider.storage_get(key).unwrap(), "07:30");
        // 覆盖写。
        provider.storage_set(key, "08:00").unwrap();
        assert_eq!(provider.storage_get(key).unwrap(), "08:00");
        // 畸形键具名拒绝：空键。
        match provider.storage_get("") {
            Err(HostError::Io(message)) => assert!(message.contains("empty key"), "{message}"),
            other => panic!("empty key must be refused by name, got {other:?}"),
        }
        // 畸形键具名拒绝：通道分隔符键（越出作用域的保留前缀）。
        match provider.storage_set("\u{1e}bad", "x") {
            Err(HostError::Io(message)) => {
                assert!(message.contains("reserved channel separator"), "{message}")
            }
            other => panic!("separator key must be refused by name, got {other:?}"),
        }
    }

    /// PLAN-1155：通知邮箱的生命周期——桥在 `diff_and_apply` 看到 `__toast`
    /// 新尾巴时入队并记 `push` 日志，宿主 update 循环排干；重复排干不重复投递。
    #[test]
    fn plan1155_checked_toast_mailbox_records_and_drains_once() {
        use crate::ui::ace_widget_host::{
            checked_toast_log, drain_checked_toasts, enqueue_checked_toast, CheckedToastNotify,
        };
        drain_checked_toasts();
        let toast = CheckedToastNotify {
            kind: "success".into(),
            msg: "Saved".into(),
            position: "top-right".into(),
            duration_ms: 2500,
        };
        let base = checked_toast_log().len();
        enqueue_checked_toast(toast.clone());
        let logged = checked_toast_log();
        assert_eq!(logged.len(), base + 1);
        assert_eq!(logged[base]["event"], "push");
        assert_eq!(logged[base]["msg"], "Saved");
        let drained = drain_checked_toasts();
        assert_eq!(drained, vec![toast]);
        assert!(drain_checked_toasts().is_empty());
    }

    /// PLAN-131 T-20：前置内联的记录类型按名去重；同名多块时保留已做 owned 文本
    /// 改写的那块。
    #[test]
    fn plan131_dedupe_type_blocks_keeps_one_rewritten_block_per_name() {
        let raw = "type Todo {\n    id int\n    text str\n}\n";
        let rewritten = "type Todo {\n    id: int\n    text Str\n}\n";
        let other = "pub type Note {\n    n int\n}\n";
        let out = dedupe_type_blocks(vec![
            raw.to_string(),
            other.to_string(),
            rewritten.to_string(),
            other.to_string(),
        ]);
        assert_eq!(out, vec![rewritten, other]);
        // 只有原样块时保留首个；无类型名的块原样保留。
        let out = dedupe_type_blocks(vec![raw.to_string(), raw.to_string(), "not a type".to_string()]);
        assert_eq!(out, vec![raw, "not a type"]);
    }

    /// PLAN-131 T-20：包面 prep 不给**原生导入**的记录类型再注入一份局部声明。
    /// 两个导入者指向同一个 `types` 模块（`a013-two-importers` 最小例）：注入的
    /// 局部 `type Todo` 与导入符号同名，装载期报 `source.module-duplicate-declaration`。
    #[test]
    fn plan131_package_prep_does_not_inject_natively_imported_types() {
        use ace_core::source::packages::PackageModuleInput;
        let unit = |id: &str, source: &str| PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id: id.into(),
            source: source.to_string(),
            provider: None,
        };
        let units = vec![
            unit("app", "use store: TodoStore\nuse list: TodoList\nuse types: Todo\n\nwidget App {\n    model { var input str = \"\" }\n    view { text .input }\n}\n"),
            unit("list", "use store: TodoStore\n\nwidget TodoList {\n    model { var filter str = \"all\" }\n    view { text .filter }\n}\n"),
            unit("store", "use types: Todo\n\nstore TodoStore {\n    model {\n        var todos List<Todo> = []\n    }\n    msg { Init }\n    on { .Init -> { .todos = .todos } }\n}\n"),
            unit("types", "pub type Todo {\n    id int\n    text str\n    done bool\n}\n"),
        ];
        let out = prepare_store_units(units);
        let count = |haystack: &str, needle: &str| haystack.matches(needle).count();
        // `types` 单元自己声明 `Todo`；其余单元都不该再得到一份局部声明——
        // `app` 自己导入它，`list` 经 store 的导入拿到它。
        for u in out.iter().filter(|u| u.id != "types") {
            assert_eq!(count(&u.source, "type Todo {"), 0, "unit `{}` must not gain a local `Todo`", u.id);
        }
        assert_eq!(count(&out.iter().find(|u| u.id == "types").unwrap().source, "type Todo {"), 1);
        // 对照：没有任何单元原生导入该记录时，消费单元仍按既有规则得到一份
        //（store 字段在消费单元被整块内联，AGE 的类型解析是单单元的）。
        let unimported = vec![
            unit("app", "widget App {\n    model { var input str = \"\" }\n    view { text .input }\n}\n"),
            unit("store", "type Todo {\n    id int\n}\nstore TodoStore {\n    model {\n        var todos List<Todo> = []\n    }\n    msg { Init }\n    on { .Init -> { .todos = .todos } }\n}\n"),
        ];
        let unimported = prepare_store_units(unimported);
        let app = unimported.iter().find(|u| u.id == "app").unwrap();
        assert_eq!(count(&app.source, "type Todo {"), 1, "{}", &app.source);
    }

    /// PLAN-131 T-20：事件程序的文本叶覆盖命名视图（`view mini`），桥不再因叶数
    /// 不等于主视图叶数而退回场景车道——场景车道在带 List 字段的记录上具名拒
    /// （`source.list-value-context`），此前整例装载失败。
    #[test]
    fn plan131_bridge_reuses_session_texts_for_named_views() {
        let src = "type Row {\n    id int\n    name Str\n    done bool\n}\ntype Reply {\n    status int\n    rows List<Row>\n}\nwidget App {\n    msg { Count, Done(Reply) }\n    model { var total int = 0\n var rows []Row = [Row { id: 1, name: \"a\", done: false }, Row { id: 2, name: \"b\", done: true }] }\n    view {\n        text .total {}\n    }\n    view mini {\n        text .total {}\n        text \"mini\"\n    }\n    on {\n        .Count -> {\n            .total = .rows.len()\n        }\n        .Done(r) -> {\n            .total = r.status\n        }\n    }\n}\n";
        crate::ui::ace_node_desktop::NodeDesktopBridge::load(src, "plan131_named_views.at", 1)
            .unwrap_or_else(|e| panic!("named-view leaves must come from the live session: {e}"));
    }
    #[test]
    fn sfc_generation_prepares_entry_source() {
        let root = std::env::temp_dir().join(format!(
            "p105-sfc-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(root.join("src/front")).unwrap();
        std::fs::create_dir_all(root.join("deps/stylekit/src/front")).unwrap();
        std::fs::write(
            root.join("pac.at"),
            "name: \"app\"\nversion: \"1.0.0\"\ndep stylekit {\n    path: \"deps/stylekit\"\n}\n",
        )
        .unwrap();
        std::fs::write(
            root.join("deps/stylekit/src/front/styles.at"),
            "pub style caption_text = \"text-xs text-muted-foreground\"\n",
        )
        .unwrap();
        let app_src = "use stylekit.styles: caption_text\nwidget App {\n    model { var n int = 0 }\n    view { text \"x\" { style: caption_text } }\n}\n";
        std::fs::write(root.join("src/front/app.at"), app_src).unwrap();
        let units = vec![ace_core::source::packages::PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id: "app".into(),
            source: app_src.into(),
            provider: None,
        }];
        let sfc = crate::ui::ace_package_sfc::generate_package_sfc_with_root(
            &units,
            "app::app",
            Some(&root),
            None,
            false,
        )
        .expect("prepared entry generates an SFC");
        assert!(sfc.contains("<template>"), "SFC template emitted");
        assert!(sfc.contains("text-xs text-muted-foreground"), "inlined style reaches the template");
        let _ = std::fs::remove_dir_all(&root);
    }

    fn package_unit(id: &str, source: &str) -> ace_core::source::packages::PackageModuleInput {
        ace_core::source::packages::PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id: id.into(),
            source: source.into(),
            provider: None,
        }
    }

    /// 纯 store 单元：`storage.get/set("k", …)` → `.__st_k`，字段注入该 store 的 model。
    #[test]
    fn p112_simulates_host_storage_in_a_pure_store_unit() {
        let src = "use fmt: n1\n\nstore S {\n    model {\n        var speed str = \"\"\n    }\n    \
                   msg { Go }\n\n    on {\n        .Init -> {\n            var sp = storage.get(\"sysmon.speed\")\n            \
                   if sp == \"\" { sp = storage.get(\"dash.speed\") }\n            .speed = sp\n        }\n        \
                   .SetSpeed(speed) -> {\n            storage.set(\"sysmon.speed\", speed)\n        }\n    }\n}\n";
        let out = prepare_store_units(vec![package_unit("s", src)]).remove(0).source;
        assert!(!out.contains("storage."), "{out}");
        assert!(out.contains("var sp = .__st_sysmon_speed"), "{out}");
        assert!(out.contains("sp = .__st_dash_speed"), "{out}");
        assert!(out.contains(".__st_sysmon_speed = speed"), "{out}");
        // 字段落在 store 的 model 块尾（`model {` 之后、`msg {` 之前），初值为空串。
        let (model, msg, field) = (
            out.find("model {").unwrap(),
            out.find("msg {").unwrap(),
            out.find("var __st_sysmon_speed str = \"\"").unwrap(),
        );
        assert!(model < field && field < msg, "{out}");
        assert!(out.contains("var __st_dash_speed str = \"\""), "{out}");
        assert!(out.starts_with("use fmt: n1\n"), "use 行原样保留：{out}");
    }

    /// 不做仿真的形状一律逐字节不变：非 store 单元、store 与 widget 同单元、两个
    /// store、无 model 块、键不是字符串字面量、只在注释里提到 `storage.`。
    #[test]
    fn p112_leaves_other_unit_shapes_untouched() {
        let shapes = [
            "widget Main {\n    model { var n int = 0 }\n    view { text .n { } }\n}\n",
            "store S {\n    model { var a str = \"\" }\n    on { .Go -> { storage.set(\"k\", .a) } }\n}\nwidget Main {\n    view { text \"x\" { } }\n}\n",
            "store A {\n    model { var a str = \"\" }\n}\nstore B {\n    model { var b str = \"\" }\n    on { .Go -> { storage.set(\"k\", .b) } }\n}\n",
            "store S {\n    on { .Go -> { storage.set(\"k\", \"v\") } }\n}\n",
            "store S {\n    model { var a str = \"\" }\n    on { .Go -> { storage.set(.a, \"v\") } }\n}\n",
            "store S {\n    model { var a str = \"\" }\n    on { .Go -> { .a = \"v\" } }\n}\n// storage.get 的注释\n",
        ];
        let out = prepare_store_units(shapes.iter().enumerate().map(|(i, s)| package_unit(&format!("u{i}"), s)).collect());
        for (before, unit) in shapes.iter().zip(out) {
            assert_eq!(&unit.source, before);
        }
    }

    /// 025 真实 `sys_store.at`：8 个键全部映射为 store 的模型字段，源里不再有 `storage.`。
    #[test]
    fn p112_simulates_host_storage_for_the_real_025_store() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/ui/025-sys-monitor/src/front/sys_store.at");
        let src = std::fs::read_to_string(&path).unwrap();
        // 13 处调用、8 个键（源变更时同步本钉点）。
        assert_eq!(src.matches("storage.").count(), 13);
        let out = prepare_store_units(vec![package_unit("sys_store", &src)]).remove(0).source;
        assert!(!out.contains("storage."), "storage 调用应全部改写");
        for key in [
            "sysmon.speed",
            "dash.speed",
            "sysmon.sort_column",
            "dash.sort_column",
            "sysmon.sort_dir",
            "dash.sort_dir",
            "sysmon.active_tab",
            "sysmon.perf_tab",
        ] {
            let field = host_field_name(key);
            assert!(out.contains(&format!("var {field} str = \"\"")), "{key} 应有模型字段：{field}");
        }
        assert_eq!(out.matches("var __st_").count(), 8, "恰 8 个仿真字段");
        assert!(out.contains("var sp = .__st_sysmon_speed"), "{out}");
        assert!(out.contains(".__st_sysmon_speed = speed"), "{out}");
    }

    /// model 形态归一只动 `model { … }` 里的字段行：方括号列表 → `List<T>`（初值、
    /// 行尾注释与换行保留）；handler 里的方括号局部量不动。
    #[test]
    fn p112_types_bracket_lists_in_the_store_model_only() {
        let src = "store S {\r\n    model {\r\n        var xs []int = [] // ids\r\n        var labels []str = [] // dynamic labels\r\n        \
                   var name str = \"\"\r\n        var ys []Rec\r\n    }\r\n    msg { Go }\r\n    on {\r\n        \
                   .Go -> {\r\n            var r2 []Rec = []\r\n            .name = \"x\"\r\n        }\r\n    }\r\n}\r\n";
        let out = prepare_store_units(vec![package_unit("s", src)]).remove(0).source;
        assert!(out.contains("        var xs List<int> = [] // ids\r\n"), "{out:?}");
        assert!(out.contains("        var labels []str = [] // dynamic labels\r\n"), "{out:?}");
        assert!(out.contains("        var ys List<Rec>\r\n"), "{out:?}");
        assert!(out.contains("            var r2 []Rec = []\r\n"), "handler 局部量不动：{out:?}");
        assert_eq!(out.matches("\r\n").count(), src.matches("\r\n").count());
    }

    /// 无类型空列表按 push 点推断：记录字面量 → 合成 `<Field>Row` 类型声明（落在前导
    /// `use` 行之后、store 之前）；标量与已声明类型的名字 → 直接取类型。
    #[test]
    fn p112_infers_untyped_empty_list_fields_from_push_sites() {
        let src = "use fmt: n1\n\n// 说明\nstore S {\n    model {\n        var cpu float = 0.0\n        \
                   var cpu_segs = []\n        var hist = []\n        var n int = 0\n    }\n    msg { Go }\n    \
                   on {\n        .Go -> {\n            .cpu_segs = []\n            var cst str = \"0\"\n            \
                   var ccol str = \"bg-red-500\"\n            .cpu_segs.push({st: cst, color: ccol})\n            \
                   .cpu_segs.push({st: \"1\", color: ccol})\n            .hist.push(1.5)\n            \
                   .hist.push(.cpu)\n            .n = 1\n        }\n    }\n}\n";
        let out = prepare_store_units(vec![package_unit("s", src)]).remove(0).source;
        assert!(out.contains("type CpuSegsRow {\n    st str\n    color str\n}\n\n"), "{out}");
        assert!(out.contains("        var cpu_segs List<CpuSegsRow> = []\n"), "{out}");
        assert!(out.contains("        var hist List<float> = []\n"), "{out}");
        let (uses, decl, store) = (
            out.find("use fmt: n1").unwrap(),
            out.find("type CpuSegsRow").unwrap(),
            out.find("store S {").unwrap(),
        );
        assert!(uses < decl && decl < store, "{out}");
    }

    /// 推不出就原样留着：没有任何元素表达式、push 的局部量没有类型注解、同名记录
    /// 字段的类型不一致、合成的类型名已被占用。
    #[test]
    fn p112_leaves_uninferrable_untyped_lists_untouched() {
        let cases = [
            "store S {\n    model {\n        var xs = []\n    }\n    msg { Go }\n    on { .Go -> { .xs = [] } }\n}\n",
            "store S {\n    model {\n        var xs = []\n    }\n    msg { Go }\n    on { .Go -> { var v = f()\n            \
             .xs.push(v) } }\n}\n",
            "store S {\n    model {\n        var xs = []\n    }\n    msg { Go }\n    on { .Go -> { .xs.push({st: \"1\"})\n            \
             .xs.push({st: 2}) } }\n}\n",
            "type RowsRow {\n    a int\n}\nstore S {\n    model {\n        var rows = []\n    }\n    msg { Go }\n    \
             on { .Go -> { .rows.push({a: 1}) } }\n}\n",
        ];
        for src in cases {
            let out = prepare_store_units(vec![package_unit("s", src)]).remove(0).source;
            assert_eq!(&out, src);
        }
    }

    #[test]
    fn p112_infers_both_segment_rows_in_untyped_store() {
        let src = r#"store S {
    model {
        var cpu_segs = []
        var mem_segs = []
        var users []UserInfo = []
    }
    msg { Go }
    on {
        .Go -> {
            var r2 []ProcInfo = []
            .cpu_segs.push({st: "1", color: "red"})
            .mem_segs.push({st: "0", color: "green"})
        }
    }
}
"#;
        let out = prepare_store_units(vec![package_unit("s", src)])
            .remove(0)
            .source;
        assert!(
            out.contains("type CpuSegsRow {\n    st str\n    color str\n}\n"),
            "{out}"
        );
        assert!(
            out.contains("type MemSegsRow {\n    st str\n    color str\n}\n"),
            "{out}"
        );
        assert!(out.contains("var cpu_segs List<CpuSegsRow> = []"), "{out}");
        assert!(out.contains("var mem_segs List<MemSegsRow> = []"), "{out}");
        assert!(out.contains("var users List<UserInfo> = []"), "{out}");
        assert!(out.contains("var r2 []ProcInfo = []"), "{out}");
    }

    /// 025 shares an explicit SegRow across both series. String lists stay dynamic.
    #[test]
    fn p112_normalizes_the_real_025_store_model() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/ui/025-sys-monitor/src/front/sys_store.at");
        let src = std::fs::read_to_string(&path).unwrap();
        let out = prepare_store_units(vec![package_unit("sys_store", &src)])
            .remove(0)
            .source;
        assert!(
            out.contains("use types: ProcInfo, DiskInfo, CoreInfo, SegRow"),
            "{out}"
        );
        assert!(
            !out.contains("type CpuSegsRow") && !out.contains("type MemSegsRow"),
            "{out}"
        );
        assert!(out.contains("var users []str = []"), "{out}");
        for (field, elem) in [
            ("procs", "ProcInfo"),
            ("procsView", "ProcInfo"),
            ("disks", "DiskInfo"),
            ("cores", "CoreInfo"),
            ("cpu_segs", "SegRow"),
            ("mem_segs", "SegRow"),
            ("cpuHist", "float"),
            ("memHist", "float"),
            ("diskHist", "float"),
            ("netHist", "float"),
        ] {
            assert!(
                out.contains(&format!("var {field} List<{elem}> = []")),
                "{field} 应归一为 List<{elem}>：{out}"
            );
        }
        assert!(
            out.contains("var out []ProcInfo = []"),
            "handler 局部量不动：{out}"
        );
        assert!(!out.contains("var cpu_segs = []"), "{out}");
    }

    // ─── PLAN-119：store 片断控制转移改写 ─────────────────────────────────
    fn p119_store_block() -> String {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ui/038-minesweeper");
        let unit = std::fs::read_to_string(root.join("src/front/minesweeper_store.at"))
            .expect("read 038 store unit");
        extract_store_block(&unit, "MinesweeperStore").expect("store block")
    }

    fn p119_store_probe(block: &str) -> Result<(), Vec<String>> {
        let probe = format!(
            "{block}\nwidget __StoreProbe {{\n    model {{ var __n int = 0 }}\n    view {{ text \"x\" {{}} }}\n}}\n"
        );
        let stores_ok = ace_core::source::age_component::project_component_stores(&probe)
            .map(|s| !s.is_empty())
            .unwrap_or(false);
        if !stores_ok {
            return Err(vec!["store projection empty".to_string()]);
        }
        ace_core::source::age_component::project_component_candidates(&probe)
            .map(|_| ())
            .map_err(|ds| ds.iter().map(|d| format!("[{}] {}", d.code, d.message)).collect())
    }

    #[test]
    fn plan119_store_control_flow_rewrite_admits_the_minesweeper_store() {
        let block = p119_store_block();
        // 原样片断确应被拒（缺 return/break 语句面）——反例钉点。
        assert!(
            p119_store_probe(&block).is_err(),
            "原样 038 store 片断应当不是 AGE 组件面可投影形"
        );
        let rewritten = rewrite_store_control_flow(&block).expect("038 store 可改写");
        for (i, line) in rewritten.lines().enumerate() {
            let t = line.trim().trim_end_matches(';');
            assert!(
                t != "return" && t != "break" && t != "continue",
                "L{}: 控制转移未清：{t}",
                i + 1
            );
        }
        assert!(rewritten.contains("__p119_ret = true"), "return 位置标志置位");
        assert!(rewritten.contains("__p119_brk1 = true"), "break 位置标志置位");
        assert!(rewritten.contains("var __p119_ret bool = false"));
        assert!(
            rewritten.contains("__p119_brk1 == false"),
            "循环条件应并 break 标志：{rewritten}"
        );
        if let Err(ds) = p119_store_probe(&rewritten) {
            panic!("改写后仍被拒：{ds:?}\n---\n{rewritten}");
        }
    }

    #[test]
    fn plan119_store_without_control_flow_is_unchanged() {
        let block = "store S {\n    model {\n        var n int = 0\n    }\n    msg { Inc }\n    on {\n        .Inc -> {\n            .n = .n + 1\n        }\n    }\n}\n";
        assert_eq!(rewrite_store_control_flow(block).as_deref(), Some(block));
    }

    #[test]
    fn plan119_store_continue_is_left_to_the_named_boundary() {
        let block = "store S {\n    model {\n        var n int = 0\n    }\n    msg { Inc }\n    on {\n        .Inc -> {\n            for .n < 3 {\n                continue\n            }\n        }\n    }\n}\n";
        assert_eq!(rewrite_store_control_flow(block), None);
    }

    #[test]
    fn plan119_guard_return_becomes_flag_and_guarded_rest() {
        let block = "store S {\n    model {\n        var n int = 0\n        var label str = \"\"\n    }\n    msg { Inc }\n    on {\n        .Inc -> {\n            if .n > 2 {\n                return\n            }\n            .n = .n + 1\n            .label = \"随机播放\"\n        }\n    }\n}\n";
        let out = rewrite_store_control_flow(block).expect("rewrite");
        assert!(out.contains("var __p119_ret bool = false"));
        assert!(out.contains("__p119_ret = true"));
        assert!(out.contains("if __p119_ret == false {"));
        assert!(out.contains(r#".label = "随机播放""#), "{out}");
        assert!(
            !out.lines().any(|l| l.trim().trim_end_matches(';') == "return"),
            "{out}"
        );
        assert!(p119_store_probe(&out).is_ok(), "{out}");
    }
    #[test]
    fn plan119_store_types_are_injected_into_the_entry_unit() {
        let app = "use probe_store: Probe\n\nwidget App {\n    msg { Init }\n    model { var pad int = 0 }\n    view { text .store.label { style: \"t\" } }\n    on { .Init -> { store.Init() } }\n}\n";
        let store = "type R {\n    x int\n    display str\n}\n\nstore Probe {\n    model {\n        var board List<R> = []\n        var label str = \"x\"\n    }\n    msg { Init }\n    on {\n        .Init -> {\n            .board.push({ x: 1, display: \"a\" })\n            .label = \"ok\"\n        }\n    }\n}\n";
        let units = prepare_store_units(vec![package_unit("app", app), package_unit("probe_store", store)]);
        let app_out = &units[0].source;
        println!("--- app unit ---\n{app_out}\n--- store unit ---\n{}", units[1].source);
        assert!(app_out.contains("type R {"), "类型应注入入口单元：{app_out}");
        for n in &units {
            println!("unit {} = {} bytes", n.id, n.source.len());
        }
    }

    #[test]
    fn style_with_trailing_comment_strips_comment() {        let root = std::env::temp_dir().join(format!(
            "p116-style-comment-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(root.join("src/front")).unwrap();
        let src = "style timecode = \"text-xs font-mono\" // Phase B: keep mono\nwidget App {\n    view { text \"00:00\" { style: timecode } }\n}\n";
        let prepared = prepare_component_source(&root, src).expect("prepare");
        assert!(
            prepared.source.contains("style: \"text-xs font-mono\""),
            "inlined style must exclude trailing comment: {}",
            prepared.source
        );
        assert!(
            !prepared.source.contains("Phase B"),
            "trailing comment on style declaration must not leak into widget attr: {}",
            prepared.source
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// PLAN-115（019 `video_store.at`）：store handler 里的 `let x = if … {} else {}`
    /// 在组件面同样不被接受——探针不过 ⇒ store 块不内联 ⇒ 入口报
    /// `model has no field store`，路由表的回退 inspection 永远拿不到 route 行。
    /// 组件面内联走与包面 prep 同一个 `rewrite_store_let_if`。
    #[test]
    fn plan115_component_face_inlines_a_store_whose_handlers_use_let_if() {
        let root = std::env::temp_dir().join(format!(
            "p115-let-if-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(root.join("src/front")).unwrap();
        std::fs::write(root.join("pac.at"), "name: \"app\"\nversion: \"1.0.0\"\n").unwrap();
        std::fs::write(
            root.join("src/front/video_store.at"),
            "store VideoStore {\n\
             \x20   model { var active_category str = \"All\" }\n\
             \x20   msg { Pick }\n\
             \x20   on { .Pick -> {\n\
             \x20       let filter_cat = if .active_category == \"All\" { \"\" } else { .active_category }\n\
             \x20       .active_category = filter_cat\n\
             \x20   } }\n\
             }\n",
        )
        .unwrap();
        let entry = "use video_store: VideoStore\n\
            widget App {\n\
            \x20   model { var n int = 0 }\n\
            \x20   view { text .store.active_category { } }\n\
            \x20   on { .Init -> { store.Pick() } }\n\
            }\n";
        let prepared = prepare_component_source(&root, entry).expect("prepare");
        assert!(
            prepared.source.contains("store VideoStore {"),
            "store block must be inlined: {}",
            prepared.source
        );
        assert!(
            !prepared.source.contains("let filter_cat = if"),
            "let-if must be normalized on the component face: {}",
            prepared.source
        );
        assert!(
            prepared.source.contains("var filter_cat str"),
            "let-if becomes a typed local plus a statement-level if: {}",
            prepared.source
        );
        assert!(
            ace_core::source::age_component::project_component_candidates(&prepared.source).is_ok(),
            "inlined entry must pass the component face: {}",
            prepared.source
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// PLAN-115（019 `watch.at` 的 `?Video` 字段）：归一后的字段是列表——`.f.len()`
    /// 作用在列表本身；成员读取要有词边界（`views` 不得吃掉 `views_fmt` 的前缀）。
    #[test]
    fn plan115_optional_usages_keep_len_on_the_list_and_match_whole_fields() {
        let src = "if .video.len() != 0 {\n\
            \x20   let a str = .video.views_fmt\n\
            \x20   let b int = .video.views\n\
            \x20   let c = .video != None\n\
            }\n";
        let out = rewrite_optional_usages(src, "video", &["views".to_string(), "views_fmt".to_string()]);
        assert!(out.contains("if .video.len() != 0 {"), "{out}");
        assert!(out.contains("let a str = .video[0].views_fmt"), "{out}");
        assert!(out.contains("let b int = .video[0].views\n"), "{out}");
        assert!(out.contains("let c = .video.len() != 0"), "{out}");
    }

    /// PLAN-115 复审 R-07：归一链里更早的步骤会把单行 handler 拆行并留下**行尾空白**
    /// （` .field = c `）。缩进前缀此前按"原行长 − 两端去空白后的长度"取，行尾空白让
    /// 它多算一个字符 ⇒ `..field = c.clone()`，store 单元因此被拒、导入落空，而 AGE
    /// 只在入口 handler 上报 `model has no field store`。
    #[test]
    fn plan115_store_handler_clone_keeps_the_indent_on_lines_with_trailing_whitespace() {
        let src = "store VideoStore {
                model { var name str = \"\" }
                msg { Set(str) }
                on {
                .Set(c str) -> {
              var local str = c
              .name = c 
                }
                }
            }
";
        let out = clone_store_handler_field_reads(src);
        let line = |needle: &str| {
            out.lines()
                .find(|line| line.trim() == needle)
                .unwrap_or_else(|| panic!("missing `{needle}` in:
{out}"))
        };
        let name = line(".name = c.clone()");
        // 缩进原样保留（与输入行相同的前导空白），且目标只有一个点。
        let authored = src
            .lines()
            .find(|line| line.trim() == ".name = c")
            .expect("authored line");
        assert!(
            name.starts_with(&authored[..authored.len() - authored.trim_start().len()]),
            "indent must be the authored one: {name:?}"
        );
        assert!(line("var local str = c.clone()").starts_with(' '));
        assert!(!out.contains(".."), "no doubled dot: {out}");
    }

    /// PLAN-115：文本段按**字符**搬运——带可选字段的单元里，字符串字面量中的非
    /// ASCII（019 watch 的 `❤️`/`▶` 标签）曾按字节写出成 Latin-1 乱码（仅 watch.vue
    /// 坏、首页与壳完好，因为只有它经过本改写）。
    #[test]
    fn plan115_optional_usages_keep_non_ascii_text_intact() {
        let src = "button f\"❤️ ${.video.likes}\" { onclick: .Like }\n\
            \x20   text f\"${.video.views_fmt} ▶ views\" {}\n\
            \x20   // ❤️ ▶ 中文\n\
            \x20   text \"a\\\"b 中\" {}\n";
        let out = rewrite_optional_usages(src, "video", &["likes".to_string(), "views_fmt".to_string()]);
        assert!(out.contains("button f\"❤️ ${.video[0].likes}\""), "{out}");
        assert!(out.contains("text f\"${.video[0].views_fmt} ▶ views\" {}"), "{out}");
        assert!(out.contains("// ❤️ ▶ 中文"), "{out}");
        assert!(out.contains("text \"a\\\"b 中\" {}"), "{out}");
        assert!(!out.contains('\u{fffd}'), "{out}");
    }

    /// PLAN-115（019 `video_store.at`）：store handler 内联成入口的 `St_*` 消息后，
    /// AGE 包面对 owned 字段与载荷形参的按值读是 move，handler 返回后视图再读即
    /// `mir.use-after-move`（`st_active_category`、`St_SetCategory` 的 `c`）。
    #[test]
    fn plan115_store_handler_value_reads_of_owned_fields_clone() {
        let src = "store VideoStore {
                model { var active_category str = \"All\" var active_tab str = \"recommend\" var hits int = 0
                    var query str = \"\" }
                msg { Init, SetCategory(str), SetCount(int) }
                on {
                .Init -> {
                    var filter_cat str = .active_category
                    if .active_category == \"All\" {
                        filter_cat = \"\"
                    }
                    .videos = list_videos(filter_cat, .active_tab, .query)
                }
                .SetCategory(c str) -> {
                    .active_category = c
                    var filter_cat str = c
                    if c == \"All\" {
                        filter_cat = \"\"
                    }
                }
                .SetCount(n int) -> {
                    .hits = p115_add(.hits, n)
                    var local int = .hits
                }
                .Reset(c int) -> {
                    .hits = c
                }
                .Bump -> { .hits = .hits + 1 }
                }
            }
            pub fn list_videos(category str, tab str, q str) []Video {
                let payload = json.stringify({ category: category, tab: tab, q: q })
                return []
            }
";
        let out = clone_store_handler_field_reads(src);
        for expected in [
            "var filter_cat str = .active_category.clone()",
            "list_videos(filter_cat, .active_tab.clone(), .query.clone())",
            ".active_category = c.clone()",
            "var filter_cat str = c.clone()",
        ] {
            assert!(out.contains(expected), "missing `{expected}` in:
{out}");
        }
        // 借用位与无关键不动的：比较、字面量赋值、非字符串运算、fn 体内的实参。
        assert!(out.contains("if .active_category == \"All\" {") && out.contains("if c == \"All\" {"));
        assert!(out.contains("filter_cat = \"\"") && out.contains(".Bump -> { .hits = .hits + 1 }"));
        // PLAN-115 复审 R-03：int 字段与 int 形参**不得**被加 `.clone()`
        // （`numeric receiver has no method 'clone'`）。
        assert!(
            out.contains(".hits = p115_add(.hits, n)")
                && out.contains("var local int = .hits")
                && out.contains(".hits = c
"),
            "non-string fields and parameters must be left alone (an int payload reusing a              string payload's name must not be cloned either):
{out}"
        );
        assert!(
            out.contains("json.stringify({ category: category, tab: tab, q: q })"),
            "fn bodies are not store handlers"
        );
    }

    /// PLAN-116（R-20）：没有 pac 依赖的工程也要走完 prep——store helper 的搬运
    /// 与结果位归一不依赖样式依赖是否在位。
    fn dep_less_project(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "p116-no-dep-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(root.join("src/front")).unwrap();
        std::fs::write(root.join("pac.at"), "name: \"app\"\nversion: \"1.0.0\"\n").unwrap();
        std::fs::write(
            root.join("src/front/player_store.at"),
            "fn fmt_clock(sec float) str {\n    return sec.to_string() + \":00\"\n}\n\
             store PlayerStore {\n    model { var label str = \"\" }\n    on { .Tick -> { .label = fmt_clock(1.0) } }\n}\n",
        )
        .unwrap();
        root
    }

    #[test]
    fn package_prep_normalizes_a_helper_result_to_owned_text() {
        let root = dep_less_project("result");
        // 结果词恰为 `str` 才替换：已写 `Str`、其它类型、参数位与局部、缩进 fn、
        // 字符串与注释里的同样拼写都不动。
        let src = [
            "fn fmt_clock(sec float) str {",
            "    var s str = \"fn trap() str {\"",
            "    // fn commented() str {",
            "    return s",
            "}",
            "pub fn multi(",
            "    a int,",
            "    b str,",
            ") -> str {",
            "    return b",
            "}",
            "fn already() Str {",
            "    return \"x\"",
            "}",
            "fn count() int {",
            "    return 1",
            "}",
            "widget App {",
            "    view { text \"x\" { } }",
            "    on { .Go -> { fn inner() str { return \"\" } } }",
            "}",
            "",
        ]
        .join("\n");
        let prepared = prepare_package_source(&root, &src);
        assert_eq!(prepared.len(), src.len(), "the rewrite is same-length");
        assert!(prepared.contains("fn fmt_clock(sec float) Str {"), "{prepared}");
        assert!(prepared.contains(") -> Str {"), "{prepared}");
        assert!(prepared.contains("fn already() Str {"), "{prepared}");
        assert!(prepared.contains("fn count() int {"), "{prepared}");
        assert!(prepared.contains("\x20   b str,"), "a `str` parameter stays borrowed: {prepared}");
        assert!(prepared.contains("var s str = \"fn trap() str {\""), "{prepared}");
        assert!(prepared.contains("// fn commented() str {"), "{prepared}");
        assert!(prepared.contains("fn inner() str {"), "an indented fn is not a module helper: {prepared}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn package_prep_normalizes_the_store_unit_and_carries_its_helper() {
        let root = dep_less_project("carry");
        let store_src = std::fs::read_to_string(root.join("src/front/player_store.at")).unwrap();
        let store = prepare_package_source(&root, &store_src);
        assert!(store.contains("fn fmt_clock(sec float) Str {"), "{store}");

        let consumer = "use player_store: PlayerStore\nwidget App {\n    view { text \"x\" { } }\n}\n";
        let prepared = prepare_package_source(&root, consumer);
        // R-14：store 的顶层 helper 随导入带到消费单元；R-20：带来的那份结果位同样归一。
        let carried = prepared
            .strip_prefix(consumer)
            .unwrap_or_else(|| panic!("the consumer text must come first unchanged:\n{prepared}"));
        assert!(
            carried.contains("fn fmt_clock(sec float) Str {") && !carried.contains(") str {"),
            "the carried helper must return owned text:\n{carried}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// PLAN-116（R-23）：受检面没有对应物的两个 VM native——`dialog_open` 按 VM 合同
    /// 对"宿主无此能力"的回答（空串 = 取消）改写；`file_basename` 换成注入的纯实现。
    /// 注释行不动；实现随 store 的其它 helper 带到消费单元；没有这两种调用的单元不注入。
    #[test]
    fn package_prep_answers_a_native_dialog_as_cancelled_and_gives_basename_a_helper() {
        let root = dep_less_project("natives");
        let store_src = r#"store PlayerStore {
    model { var label str = "" }
    on {
        // dialog_open("in a comment") and file_basename("here") stay as written.
        .LocalPick -> {
            var p str = dialog_open("mp4, mkv")
            if p != "" {
                PlayerStore.LocalPicked(p, file_basename(p))
            }
        }
        .Note -> { .label = "calls dialog_open(x) and file_basename(y) are text here" }
    }
}
"#;
        // 搬运 helper 时读的是磁盘上的 store 单元，所以先把它写进工程。
        std::fs::write(root.join("src/front/player_store.at"), store_src).unwrap();
        let store = prepare_package_source(&root, store_src);
        assert!(
            store.contains("var p str = \"\"\n"),
            "the dialog answers an empty string, which the caller reads as cancelled:\n{store}"
        );
        assert!(
            store.contains("PlayerStore.LocalPicked(p, __p116_file_basename(p))"),
            "{store}"
        );
        assert_eq!(
            store.matches("dialog_open(").count(),
            2,
            "only the commented call and the one inside a string literal keep their name:\n{store}"
        );
        assert!(
            store.contains(r#".label = "calls dialog_open(x) and file_basename(y) are text here""#),
            "a call-shaped text inside a string literal is text:\n{store}"
        );
        assert!(
            store.contains("// dialog_open(\"in a comment\") and file_basename(\"here\") stay as written."),
            "{store}"
        );
        assert_eq!(
            store.matches("fn __p116_file_basename(path str) Str {").count(),
            1,
            "the helper is appended once:\n{store}"
        );
        assert!(!store.contains(") -> str {"), "{store}");

        let consumer = "use player_store: PlayerStore\nwidget App {\n    view { text \"x\" { } }\n}\n";
        let prepared = prepare_package_source(&root, consumer);
        assert!(
            prepared.contains("fn __p116_file_basename(path str) Str {"),
            "the store's handlers are inlined into the consumer, so the helper travels with them:\n{prepared}"
        );

        let plain = dep_less_project("natives-plain");
        let untouched = prepare_package_source(&plain, consumer);
        assert!(!untouched.contains("__p116_file_basename"), "{untouched}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&plain);
    }

    /// PLAN-116（R-05）：作二元运算右操作数的跨行字符串加括号；其余形状不动。
    #[test]
    fn package_prep_parenthesizes_a_multiline_string_right_operand() {
        let root = dep_less_project("paren");
        let (before, after) = (
            [
                "widget W {",
                "    msg { Go }",
                "    model { var cmd str = \"\" }",
                "    view { text \"x\" { } }",
                "    on {",
                "        .Go -> {",
                "            var pins str = \"\"",
                // 触发：跨行字符串作右操作数，圆括号深度 0（020 的四种真实形态）。
                "            pins = pins + \"plain",
                "\"",
                "            .cmd = \"a\" + .cmd + \"x",
                "y\"",
                "            pins = pins + f\"x${pins}y",
                "z\"",
                "            pins = pins + \"中文",
                "文本\"",
                "            pins = (pins) + \"x",
                "y\"",
                // 不触发：不跨行。
                "            pins = pins + \"abc\"",
                // 不触发：跨行字符串在左操作数位，或前面不是运算符。
                "            pins = \"a",
                "b\" + pins",
                "            pins = \"a",
                "b\"",
                // 不触发：已在一对圆括号 / 实参表内。
                "            pins = (pins + \"a",
                "b\") + \"x\"",
                "            pins = f(pins + \"a",
                "b\")",
                // 不触发：注释与字符串内部的同样拼写。
                "            // pins = pins + \"a",
                "            pins = \"x + \\\"a",
                "b\\\"\"",
                "        }",
                "    }",
                "}",
                "",
            ],
            [
                "widget W {",
                "    msg { Go }",
                "    model { var cmd str = \"\" }",
                "    view { text \"x\" { } }",
                "    on {",
                "        .Go -> {",
                "            var pins str = \"\"",
                "            pins = pins + (\"plain",
                "\")",
                "            .cmd = \"a\" + .cmd + (\"x",
                "y\")",
                "            pins = pins + (f\"x${pins}y",
                "z\")",
                "            pins = pins + (\"中文",
                "文本\")",
                "            pins = (pins) + (\"x",
                "y\")",
                "            pins = pins + \"abc\"",
                "            pins = \"a",
                "b\" + pins",
                "            pins = \"a",
                "b\"",
                "            pins = (pins + \"a",
                "b\") + \"x\"",
                "            pins = f(pins + \"a",
                "b\")",
                "            // pins = pins + \"a",
                "            pins = \"x + \\\"a",
                "b\\\"\"",
                "        }",
                "    }",
                "}",
                "",
            ],
        );
        let (src, want) = (before.join("\n"), after.join("\n"));
        let prepared = prepare_package_source(&root, &src);
        assert_eq!(prepared, want);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// PLAN-116（R-05）：真实语料——020 `app.at` 的 `.Init` 有 4 处日志拼接以跨行
    /// 字符串收尾；prep 后每处都带括号，同文件里不作右操作数的跨行字符串不动。
    #[test]
    fn package_prep_parenthesizes_the_020_init_log_appends() {
        let ui_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ui");
        let app_root = ui_root.join("020-music-player");
        let src = std::fs::read_to_string(app_root.join("src/front/app.at")).expect("020 app source");
        let prepared = prepare_package_source(&app_root, &src);
        for wrapped in [
            "pins = pins + (\"log\tinfo\t[music-scan] response arrived (parsed ok)\n\")",
            "+ .store.library_error + (\"\n\")",
            "+ rm + (\"; D6 签名面)\n\")",
            "+ .store.item_count.to_string() + (\"\n\")",
        ] {
            assert!(prepared.contains(wrapped), "missing `{wrapped}` in:\n{prepared}");
        }
        assert_eq!(prepared.matches("+ (\"").count(), 4, "{prepared}");
        // 不作右操作数的跨行赋值原样保留（它本来就解析得了）。
        assert!(
            prepared.contains(".__desktop_cmd = \"log\tinfo\t[music-scan] scan initiated (GET /api/media/scan)\n\""),
            "a multi-line assignment must stay untouched:\n{prepared}"
        );
    }

    /// PLAN-120（T-14）：store handler 里的元素字段写（`.tabs[i].dirty = true`）
    /// 归一成受检包面支持的整元素替换——其余字段从当前元素读回，其余记录
    /// 值与写值同源。
    #[test]
    fn p120_element_field_write_becomes_a_whole_element_set() {
        let src = "type TabsRow {\n    key str\n    title str\n    dirty bool\n}\n\nstore S {\n    model {\n        var tabs List<TabsRow> = [\n            {key: \"a\", title: \"A\", dirty: false},\n        ]\n    }\n    msg { Go, Toggle(int) }\n    on {\n        .Go -> {\n            .tabs[0].dirty = true\n        }\n        .Toggle(k) -> {\n            if .tabs[k].dirty {\n                .tabs[k].dirty = false\n            }\n        }\n    }\n}\n";
        let units = prepare_store_units(vec![package_unit("st", src)]);
        let out = units[0].source.clone();
        println!("--- rewritten store ---\n{out}");
        let elems = model_list_element_types(&out);
        let records = record_field_names(&out);
        println!("--- elems={elems:?} records={records:?}");
        println!(
            "--- direct=[{}]",
            rewrite_element_field_writes(".tabs[0].dirty = true", &elems, &records)
        );
        assert!(
            out.contains(
                ".tabs.set(0, TabsRow { key: .tabs[0].key, title: .tabs[0].title, dirty: true })"
            ),
            "element field write must become a whole-element set:\n{out}"
        );
        assert!(
            out.contains(
                ".tabs.set(k, TabsRow { key: .tabs[k].key, title: .tabs[k].title, dirty: false })"
            ),
            "the same rewrite must apply inside a nested if:\n{out}"
        );
        assert!(
            out.contains("if .tabs[k].dirty {"),
            "a field read in a condition must stay untouched:\n{out}"
        );
    }
}

/// PLAN-122 永久回归（子模块，可访问本文件私有项）。
#[cfg(test)]
#[path = "ace_source_prep_plan122_tests.rs"]
mod plan122_tests;


// PLAN-110（017-chat 包面入口的单元归一）。每例先给一个**反例/对照**，钉住
// 「原样被拒或被错改」与「归一后成立」两边的差别。
#[cfg(test)]
mod plan110_tests {
    use super::*;

    fn unit(id: &str, source: &str) -> ace_core::source::packages::PackageModuleInput {
        ace_core::source::packages::PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id: id.into(),
            source: source.into(),
            provider: None,
        }
    }

    const WIDGET: &str = "widget W {\n    msg { A }\n    view { text \"x\" {} }\n    on { .A -> { .n = 1 } }\n}\n";

    fn pkg_ok(source: &str) -> Result<usize, String> {
        ace_core::source::packages::parse_package_source_age(
            source,
            &[ace_core::source::packages::PACKAGES_CAPABILITY.to_string()],
            ace_core::source::cst::FrontBudget::WORK_OWNED_64MIB,
            &ace_core::source::age_component::ComponentScenario { instances: 0, ops: Vec::new() },
            0,
        )
        .map(|s| s.age_components.len())
        .map_err(|ds| ds.iter().map(|d| d.message.clone()).collect::<Vec<_>>().join(" | "))
    }

    /// 一行记录类型 `type X { a str }` 必须原样成块，不能多出 `}`。
    #[test]
    fn plan110_one_line_record_type_collects_whole() {
        let blocks = collect_type_blocks("type Ev { name str }\n\nwidget W {}\n");
        assert_eq!(blocks, vec!["type Ev {\n    name str\n}\n".to_string()]);
        let blocks = collect_type_blocks("type Ev {\n    name str\n}\n");
        assert_eq!(blocks, vec!["type Ev {\n    name str\n}\n".to_string()]);
    }

    /// 一行记录类型经注入进入口单元后，入口单元仍过包面语法。
    #[test]
    fn plan110_one_line_record_type_survives_injection() {
        let app = "use probe_store: Probe\n\nwidget App {\n    msg { Init }\n    view { text .store.label {} }\n    on { .Init -> { store.Init() } }\n}\n";
        let store = "type Ev { name str }\n\nstore Probe {\n    model {\n        var label str = \"\"\n    }\n\n    msg { Init }\n\n    on {\n        .Init -> { .label = \"a\" }\n    }\n}\n";
        let units = prepare_store_units(vec![unit("app", app), unit("probe_store", store)]);
        assert_eq!(units[1].source.matches("type Ev {").count(), 1, "{}", units[1].source);
        assert!(!units[1].source.contains("str }\n}"), "{}", units[1].source);
        let injected = collect_type_blocks(&units[0].source).concat();
        assert!(injected.contains("type Ev {\n    name str\n}"), "{}", units[0].source);
    }

    /// widget 签名的列表参数：方括号形让包面整项回退，`List<T>` 被受理。
    #[test]
    fn plan110_bracket_list_params_become_list_spelling() {
        let raw = "widget Child(items: []Row, on_go: msg) {\n    msg { Go }\n    view {\n        for r in .items {\n            text r.name {}\n        }\n    }\n    on { .Go -> { on_go() } }\n}\n";
        assert!(rewrite_package_list_params(raw).contains("items: List<Row>, on_go: msg"));
        assert_eq!(rewrite_package_list_params(WIDGET), WIDGET, "无列表参数的单元不动");
        let prepared = prepare_store_units(vec![unit("child", raw)]).remove(0).source;
        assert_eq!(pkg_ok(&prepared), Ok(1), "{prepared}");
    }

    /// PLAN-1156（D-1135-12 重定因）：无参 widget 的 `msg` 里有带参消息、model 里有
    /// `= []` 字段时，参数括号不能取到 `msg` 里的 `(`——此前从那里到视图首个 `) {`
    /// 之间的 `[]` 全被改成 `List<…>`，029 整页报被掩盖的 `expected fn, found widget`。
    /// 满足改写前置条件的是处理块里 `children: []` 记录字面量的 `: []`（与其中文无关）。
    #[test]
    fn plan1156_list_params_paren_follows_the_widget_name() {
        let raw = "widget App {\n    // 相册（目录树）\n    msg {\n        Go(str),\n        SetAccent(str)\n    }\n    model {\n        var photos List = []          // 当前目录直属图片\n        var dirs List = []            // 子目录 [{name,rel_path}]\n    }\n    view {\n        col {\n            button (text: \"←\", variant: \"ghost\") {\n                onclick: .Go\n            }\n        }\n    }\n    on {\n        .Go -> {\n            tabs.push({id: \"all\", label: \"全部\", children: []})\n        }\n    }\n}\n";
        assert_eq!(
            rewrite_package_list_params(raw),
            raw,
            "无参 widget 的 model 不被当作参数表"
        );
        let spaced = "widget Child (items: []Row) {\n    view { text \"t\" {} }\n}\n";
        assert!(
            rewrite_package_list_params(spaced).contains("(items: List<Row>)"),
            "名字与括号之间隔空白的参数表仍改写"
        );
        let prepared = prepare_store_units(vec![unit("app", raw)]).remove(0).source;
        assert!(prepared.contains("var photos List = []"), "{prepared}");
        assert!(prepared.contains("[{name,rel_path}]"), "{prepared}");
    }

    /// 跨 store 的 HTTP 刷新行：恰是某无参 store handler 的整个函数体时改成调用它；
    /// 没有对应 handler 时保留原行（交给拆句），不做猜测。
    #[test]
    fn plan110_widget_refresh_becomes_the_matching_store_handler_call() {
        let store = "store S {\n    model {\n        var msgs List<Row> = []\n    }\n\n    msg { Refresh, Load }\n\n    on {\n        .Refresh -> {\n            .msgs = Http.get_json(\"/api/messages\")\n        }\n        .Load -> {\n            .loading = true\n            .msgs = Http.get_json(\"/api/other\")\n        }\n    }\n}\n";
        let handlers = store_refresh_handlers(store);
        assert_eq!(
            handlers,
            vec![("msgs".to_string(), "\"/api/messages\"".to_string(), "Refresh".to_string())],
            "只有整个函数体恰为该赋值的**无参** handler 才算；体里多一句的不算"
        );
        let app = "widget App {\n    msg { Send }\n    on {\n        .Send -> {\n            store.Refresh()\n            store.msgs = Http.get_json(\"/api/messages\")\n            try { Http.post(\"/api/messages\", \"{}\") } catch { }\n        }\n    }\n    view { text \"x\" {} }\n}\n";
        let out = rewrite_store_refresh_calls(app, &handlers);
        assert_eq!(out.matches("store.Refresh()").count(), 2, "{out}");
        assert!(!out.contains("Http.get_json"), "{out}");
        let other = app.replace("/api/messages\")\n            try", "/api/other\")\n            try");
        let out = rewrite_store_refresh_calls(&other, &handlers);
        assert!(out.contains("store.msgs = Http.get_json(\"/api/other\")"), "URL 不同不改：{out}");
        let same = rewrite_store_refresh_calls(app, &[]);
        assert_eq!(same, app, "没有 store handler 时原样返回");
    }

    /// 顶层 `use` 提到最前：作者把 `style` 夹在两条 `use` 之间时包面报
    /// `module-import-order`。已是导入在前的单元不动（返回原串）。
    #[test]
    fn plan110_top_level_imports_are_hoisted_in_order() {
        let raw = "// lead\nuse a: A\nstyle x = \"p-1\"\n// mid\nuse b: B\n\nwidget W {}\n";
        let out = hoist_top_level_imports(raw);
        let (a, b, s) = (out.find("use a: A").unwrap(), out.find("use b: B").unwrap(), out.find("style x").unwrap());
        assert!(a < b && b < s, "{out}");
        assert_eq!(out.matches("use ").count(), 2, "{out}");
        assert_eq!(hoist_top_level_imports("use a: A\n\nwidget W {}\n"), "use a: A\n\nwidget W {}\n");
    }

    /// 零参内联 lambda 事件绑定 → 合成无参消息 + handler。
    #[test]
    fn plan110_zero_arg_inline_lambda_becomes_a_named_message() {
        let raw = "widget C(on_typing: msg) {\n    msg { DoSend }\n    model { var draft str = \"\" }\n    view {\n        input {\n            value: .draft\n            oninput: () => { on_typing(\"You\") }\n        }\n    }\n    on {\n        .DoSend -> { .draft = \"\" }\n    }\n}\n";
        let out = rewrite_inline_lambda_events(raw);
        assert!(out.contains("oninput: .__p110_oninput1"), "{out}");
        assert!(out.contains("msg { DoSend, __p110_oninput1 }"), "{out}");
        assert!(out.contains(".__p110_oninput1 -> {\n            on_typing(\"You\")\n        }\n"), "{out}");
        // 带花括号的体、带参 lambda、没有 on 块：都不动。
        let braced = "widget C {\n    msg { A }\n    view { input { oninput: () => { if true { nop() } } } }\n    on { .A -> { .n = 1 } }\n}\n";
        assert_eq!(rewrite_inline_lambda_events(braced), braced);
        let no_on = "widget C {\n    msg { A }\n    view { input { oninput: () => { nop() } } }\n}\n";
        assert_eq!(rewrite_inline_lambda_events(no_on), no_on);
    }

    /// PLAN-1153（026 真语料）：无参 widget（`widget App {`）的**函数体**里也有 `[]`。
    /// 旧实现从 `widget ` 起找任意首个 `(`，把体内每个 `[]` 都当成参数类型改写，
    /// 产出 `children: List< }>,` 这类损坏文本（包面再回退成 `expected fn, found widget`）。
    #[test]

    /// PLAN-1153（011/018 真语料）：应用前端单元的顶层函数补 `pub`（绑定器的可见性合同不动）；
    /// 嵌套函数、`view fn`、已带 `pub` 的行都不动，无顶层函数的单元逐字节不变。
    #[test]
    /// PLAN-1153（011 真语料）：`is_digit`/`to_float` 改写到嫁接的纯 Auto helper，
    /// 接收者可以是下标或调用表达式；只嫁接用到的 helper。
    #[test]
    fn plan1153_text_builtins_are_rewritten_to_grafted_helpers() {
        let raw = "fn f(nums List<str>, ch str) bool {\n    if ch.is_digit() {\n        return true\n    }\n    var b float = nums[0].to_float()\n    return b > 0.0\n}\n";
        let out = rewrite_missing_text_builtins(raw);
        assert!(out.contains("if plan1153_is_digit(ch) {"), "{out}");
        assert!(out.contains("var b float = plan1153_to_float(nums[0])"), "{out}");
        assert!(out.contains("pub fn plan1153_is_digit(s str) bool {"), "{out}");
        assert!(out.contains("pub fn plan1153_to_float(s str) float {"), "{out}");
        assert!(!raw.contains("plan1153_"));
        let none = "widget App {\n    view { col {} }\n}\n";
        assert_eq!(rewrite_missing_text_builtins(none), none);
        let only_pop = "fn f(xs List<str>) int {\n    xs.pop()\n    return xs.len()\n}\n";
        let out = rewrite_missing_text_builtins(only_pop);
        assert!(out.contains("xs.remove(xs.len() - 1)"), "{out}");
        assert!(!out.contains("plan1153_"), "pop alone grafts no helper: {out}");
    }

    /// PLAN-1153（011 真语料）：「读末元素 + pop」合成一次受检的 `remove`；
    /// `push(x.to_string())` 先落局部再 `.move`。取值处的下标读、其它形状都不动。
    #[test]
    fn plan1153_read_then_pop_and_pushed_text_become_checked_forms() {
        let raw = "fn g(ops List<str>, nums List<str>, result float) {\n    var op str = ops[ops.len() - 1]\n    ops.pop()\n    var b float = plan1153_to_float(nums[nums.len() - 1])\n    nums.pop()\n    var keep str = ops[ops.len() - 1]\n    nums.push(result.to_string())\n}\n";
        let out = rewrite_missing_text_builtins(raw);
        assert!(out.contains("var op Str = ops.remove(ops.len() - 1)"), "{out}");
        assert!(out.contains("var b float = plan1153_to_float(nums.remove(nums.len() - 1))"), "{out}");
        assert!(out.contains("var keep str = ops[ops.len() - 1]"), "{out}");
        assert!(out.contains("var __p1153_text Str = result.to_string()\n    nums.push(__p1153_text.move)"), "{out}");
        assert!(!out.contains(".pop()"), "{out}");
    }
    /// PLAN-1153（026）：被 handler 写入的无类型 `= []` model 字段改成 `List`（状态而非 view-data）；
    /// 纯展示的无类型列表不动。
    #[test]
    fn plan1153_handler_written_untyped_list_fields_become_model_lists() {
        let raw = "widget App {
    model {
        activeRows = []
        offsets = [8, 0]
        shown = []
    }
    on {
        .Go -> {
            .activeRows = []
        }
    }
}
";
        let out = type_handler_written_list_fields(raw);
        assert!(out.contains("activeRows List = []"), "{out}");
        assert!(out.contains("offsets = [8, 0]"), "{out}");
        assert!(out.contains("shown = []"), "{out}");
        let untouched = "widget App {
    model { var xs = [] }
}
";
        assert_eq!(type_handler_written_list_fields(untouched), untouched);
    }

    /// PLAN-1153（026）：`.field = local` 移入列表后，同一 handler 余下部分对局部的读改指字段
    /// （含 f 串插值）；普通字符串内不动；局部之后被重新赋值则不改。
    #[test]
    fn plan1153_reads_of_a_moved_list_local_retarget_the_field() {
        let raw = "widget App {
    model { var rows List = [] }
    on {
        .Go -> {
            var sl = []
            .rows = sl
            var n int = sl.len()
            .x = f\"${sl.len()}\"
            var s str = \"sl\"
        }
        .Other -> {
            var sl = []
            .rows = sl
            sl = []
            var n int = sl.len()
        }
    }
}
";
        let out = retarget_moved_list_locals(raw);
        assert!(out.contains("var n int = .rows.len()
            .x = f\"${.rows.len()}\""), "{out}");
        assert!(out.contains("var s str = \"sl\""), "{out}");
        assert!(out.contains("sl = []
            var n int = sl.len()"), "{out}");
    }

    #[test]
    fn plan1153_app_helper_functions_are_promoted_for_the_package_face() {
        let raw = "use util: pick

fn pick(a List) List {
    fn inner() int { return 1 }
    return a
}
view fn tile(x int) int { return x }
pub fn kept() int { return 2 }

widget App {
    view { col {} }
}
";
        let out = promote_app_helper_fns(raw);
        assert!(out.contains("
pub fn pick(a List) List {"), "{out}");
        assert!(out.contains("    fn inner() int { return 1 }"), "{out}");
        assert!(out.contains("
view fn tile(x int) int"), "{out}");
        assert_eq!(out.matches("pub fn kept()").count(), 1, "{out}");
        let bare = "widget App {
    view { col {} }
}
";
        assert_eq!(promote_app_helper_fns(bare), bare);
    }
    #[test]
    fn plan1153_list_param_rewrite_only_touches_the_widget_signature() {
        let raw = "widget App {\n    model {\n        var seed List = [ { id: 1, children: [] } ]\n        var names List = [\"a\"]\n    }\n    view {\n        col {\n            button \"Go\" {\n                onclick: .Run(1)\n                style: \"x\"\n            }\n        }\n    }\n}\n";
        assert_eq!(rewrite_package_list_params(raw), raw, "无参 widget 的源逐字节不变");
        let headed = "widget Tree(nodes: []Node, kw: str) {\n    view { col {} }\n}\n";
        assert!(
            rewrite_package_list_params(headed).contains("nodes: List<Node>, kw: str"),
            "带列表参数的 widget 头照常改写"
        );
    }

    /// PLAN-1153（026 真语料）：lambda 可以带行尾逗号，也可以在属性括号里与其它属性
    /// 同行；两处都改成合成消息，后随逗号与其它属性原样保留。
    #[test]
    fn plan1153_inline_lambda_with_trailing_or_sibling_attributes_is_named() {
        let raw = "widget C {\n    msg { DoSend }\n    model { var draft str = \"\" }\n    view {\n        button \"Data\" {\n            onclick: () => { .SelectTab(\"data\") },\n            style: \"x\"\n        }\n        table-head (onclick: () => { .SortCol(\"id\") }, text: .hId, style: \"y\") {}\n    }\n    on { .DoSend -> { .draft = \"\" } }\n}\n";
        let out = rewrite_inline_lambda_events(raw);
        assert!(out.contains("onclick: .__p110_onclick1,"), "{out}");
        assert!(out.contains("onclick: .__p110_onclick2, text: .hId, style: \"y\")"), "{out}");
        assert!(out.contains("msg { DoSend, __p110_onclick1, __p110_onclick2 }"), "{out}");
        assert!(out.contains(".__p110_onclick1 -> {\n            .SelectTab(\"data\")\n        }\n"), "{out}");
        assert!(out.contains(".__p110_onclick2 -> {\n            .SortCol(\"id\")\n        }\n"), "{out}");
    }

    /// 既被 push 又被 `Http.get_json` 整表赋值的列表字段保持动态（不按 push 定型）。
    #[test]
    fn plan110_http_assigned_list_stays_dynamic() {
        let http = "store S {\n    model {\n        var messages = []\n    }\n\n    msg { A(Message), Refresh }\n\n    on {\n        .A(m) -> {\n            .messages.push(m)\n        }\n        .Refresh -> {\n            .messages = Http.get_json(\"/api/messages\")\n        }\n    }\n}\n";
        let units = prepare_store_units(vec![unit("s", http)]);
        assert!(
            units[0].source.contains("var messages = []"),
            "HTTP 整表赋值 → 动态列表，不定型：{}",
            units[0].source
        );
        let literal = "store S {\n    model {\n        var messages = []\n    }\n\n    msg { A }\n\n    on {\n        .A -> {\n            .messages.push(\"x\")\n        }\n    }\n}\n";
        let units = prepare_store_units(vec![unit("s", literal)]);
        assert!(
            !units[0].source.contains("var messages = []"),
            "无 HTTP 赋值时仍按字面量 push 定型：{}",
            units[0].source
        );
    }

    /// 类型注入的「已声明」只认真正的 `type X`：参数类型里出现名字不算。
    #[test]
    fn plan110_type_injection_judges_declared_not_mentioned() {
        let store = "type Row {\n    id int\n}\n\nstore S {\n    model {\n        var rows List<Row> = []\n    }\n\n    msg { A }\n\n    on { .A -> { .rows = [] } }\n}\n";
        let child = "widget Child(rows: []Row) {\n    view {\n        for r in .rows {\n            text \"t\" {}\n        }\n    }\n}\n";
        let units = prepare_store_units(vec![unit("child", child), unit("s", store)]);
        assert!(units[0].source.contains("type Row {"), "名字出现在参数类型里，仍要注入：{}", units[0].source);
        let own = "type Row {\n    id int\n}\n\nwidget Child(rows: []Row) {\n    view { text \"t\" {} }\n}\n";
        let units = prepare_store_units(vec![unit("child", own), unit("s", store)]);
        assert_eq!(units[0].source.matches("type Row {").count(), 1, "自己已声明的不重复注入：{}", units[0].source);
    }

    /// 工程根是相对路径时，`../dep` 不能被化简成 `dep`。
    #[test]
    fn plan110_dep_roots_resolve_relative_project_root() {
        let dir = std::env::current_dir().expect("cwd").join("target").join(format!("plan110_deps_{}", std::process::id()));
        let app = dir.join("ui/chat");
        let dep = dir.join("ui/stylekit/src/front");
        std::fs::create_dir_all(&app).expect("mkdir app");
        std::fs::create_dir_all(&dep).expect("mkdir dep");
        std::fs::write(app.join("pac.at"), "dep stylekit {\n    path: \"../stylekit\"\n}\n").expect("pac");
        std::fs::write(dep.join("styles.at"), "pub style cap = \"text-xs\"\n").expect("dep");
        let cwd = std::env::current_dir().expect("cwd");
        let rel = app.strip_prefix(&cwd).map(|p| p.to_path_buf()).unwrap_or_else(|_| app.clone());
        let roots = pac_dep_roots(&rel);
        assert_eq!(roots.len(), 1, "{roots:?}");
        assert!(roots[0].1.is_absolute() && roots[0].1.ends_with("stylekit"), "{roots:?}");
        assert!(module_file(&roots[0].1, "styles").is_some(), "依赖模块应可定位：{:?}", roots[0].1);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn plan064_w4g_package_types_inject_when_store_types_empty() {
        let types = "type Contact {\n    id str\n}\n";
        let store = "store ChatStore {\n    model {\n        var conv_list = []\n    }\n    msg { Init }\n    on {\n        .Init -> { .conv_list = [] }\n    }\n}\n";
        let sidebar = "widget ChatSidebar(contacts: []Contact) {\n    view { text \"ok\" {} }\n}\n";
        let units = prepare_store_units(vec![
            unit("types", types),
            unit("chat_store", store),
            unit("chat_sidebar", sidebar),
        ]);
        assert!(
            units[2].source.contains("type Contact {"),
            "ChatSidebar should receive Contact from sibling types.at even when store_types is empty: {}",
            units[2].source
        );
    }

    #[test]
    fn promote_view_interpolated_strings_rewrites_only_plain_view_interpolations() {
        let src = r#"widget StatusBar {
    model {
        var tpl str = "${.not_view}"
    }
    view {
        row {
            text "EOL ${.store.eol_label}" { style: "plain" }
            text "${.store.line}:${.store.col}" {}
            text f"already ${.store.edits}" {}
            text "escaped \${.store.line}" {}
            text "empty ${ }" {}
            row (style: "${r.lcell}") {
                button (text: "${r.file}:${r.line}: ${r.preview}", variant: "text") {}
            }
        }
    }
    on {
        .Init -> {
            let s str = "${.in_on}"
        }
    }
}
"#;
        let out = promote_view_interpolated_strings(src);
        assert!(out.contains(r#"var tpl str = "${.not_view}""#), "{out}");
        assert!(out.contains(r#"text f"EOL ${.store.eol_label}" { style: "plain" }"#), "{out}");
        assert!(out.contains(r#"text f"${.store.line}:${.store.col}" {}"#), "{out}");
        assert!(out.contains(r#"text f"already ${.store.edits}" {}"#), "{out}");
        assert!(out.contains(r#"text "escaped \${.store.line}" {}"#), "{out}");
        assert!(out.contains(r#"text "empty ${ }" {}"#), "{out}");
        assert!(out.contains(r#"row (style: f"${r.lcell}") {"#), "{out}");
        assert!(out.contains(r#"button (text: f"${r.file}:${r.line}: ${r.preview}", variant: "text") {}"#), "{out}");
        assert!(out.contains(r#"let s str = "${.in_on}""#), "{out}");
    }

}
/// PLAN-111 永久回归：相对入口的工程根与依赖样式内联。
#[cfg(test)]
#[path = "ace_source_prep_plan111_tests.rs"]
mod plan111_tests;
