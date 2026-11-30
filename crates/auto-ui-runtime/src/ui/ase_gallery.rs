//! PLAN-1128 AutoScape 原生 Gallery 首批整合：轻量目录身份、教程/只读源码
//! 预览与来源修订核验。
//!
//! 合同（T-01/T-02/T-04 冻结）：
//!
//! - **目录只描述应用**：三条首批条目（Counter/Clock/Todo）的身份、标题、
//!   分类/关键词、发布版本、来源修订与可预览文件均来自登记元数据。目录显示、
//!   搜索和预览阶段不读取 Todo 运行闭包、不装配包单元、不创建会话或服务；
//!   Todo 的运行闭包只在首次显式导航时由 [`crate::ui::ase_m0_sessions`]
//!   按需准备。
//! - **来源修订冻结**：Todo 的闭包摘要（`pac.at` + `src/front/app.at` +
//!   front 模块声明序 + `src/back/{api,db}.at`）在计划冻结时登记为常量；
//!   首次导航准备时重算并与登记值比对，不符则具名拒载（不把新闭包装成旧
//!   版本）。教程与只读源码逐文件登记摘要，预览时只读该一份文件并核摘要；
//!   不符/缺失具名报告"预览不可用"，不冒充当前版本。
//! - **零隐式装载**：预览返回内容或具名拒绝，绝不创建 guest/服务/监听；
//!   真实读取字节由外壳证据计量（与 Todo 准备计量分开）。

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// 冻结的 Todo 演示身份（`.ase` 本地绑定登记身份，1111/1112 同源）。
pub const TODO_IDENTITY: &str = "auto.demo.todo";
/// Todo 在会话层的 app key（1111/1112 既有登记；身份与 key 的映射在此
/// 单点维护，外壳导航统一走 [`TODO_IDENTITY`]）。
pub const TODO_SESSION_KEY: &str = "todo";
/// 冻结的 Todo 发布版本（pac.at `version`，三条入口共用）。
pub const TODO_VERSION: &str = "1.0.0";
/// Todo 来源闭包修订（本计划冻结的七个文件，见 [`todo_closure_files`]）。
pub const TODO_REVISION: &str = "482f0c2c879055915592bd1b7b99e5f755cb1b8920dc7fc4b8bbfee45d74759a";
/// Todo 教程相对路径与摘要（原 013 README）。
pub const TODO_TUTORIAL_PATH: &str = "README.md";
pub const TODO_TUTORIAL_SHA256: &str =
    "4825e18e625ef2792e52e1bf2fd933ef0fba9920116450e0678228dec0447d51";
/// Todo 只读源码登记（标签、相对路径、sha256）。首批要求至少一份实际运行的
/// Store 或后端源码——本表含 Store、后端与前端入口。
pub const TODO_SOURCES: &[(&str, &str, &str)] = &[
    (
        "前端 app.at",
        "src/front/app.at",
        "055e5418980d773b13fd4c763494a1f4e14d669de7276d8e1744517ad8fed155",
    ),
    (
        "共享 Store todo_store.at",
        "src/front/todo_store.at",
        "e20c0b9985863b6d78f3bf71f445a94080a482b750c09bf8e203bcb0f705c81d",
    ),
    (
        "后端 db.at",
        "src/back/db.at",
        "b1fec8905fda20dd9ea3cbcbfab10fa15d6e3fad08f337b2913ba188c541737d",
    ),
    (
        "后端 api.at",
        "src/back/api.at",
        "3e9c2bc6fede2b1967e014e3503828f6280da50fdf514cb0c5de4fe89089e13d",
    ),
];

fn sha256_hex(bytes: &[u8]) -> String {
    let digest: [u8; 32] = Sha256::new().chain_update(bytes).finalize().into();
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|error| format!("read {}: {error}", path.display()))?;
    Ok(sha256_hex(&bytes))
}

/// 一条可预览资料（教程或只读源码）。
#[derive(Clone, Debug)]
pub struct CatalogDoc {
    pub label: String,
    /// 相对应用根的路径（展示与审计用；不接受绝对路径）。
    pub path: String,
    pub sha256: String,
}

/// 一条目录登记（轻量元数据；不内嵌运行闭包）。
#[derive(Clone, Debug)]
pub struct CatalogEntry {
    pub identity: String,
    pub title: String,
    pub category: String,
    pub keywords: Vec<String>,
    pub summary: String,
    pub version: String,
    pub revision: String,
    pub tutorial: Option<CatalogDoc>,
    pub sources: Vec<CatalogDoc>,
    /// 该条目的可信应用根（fixture 根或 013 工程根；预览只在此根内解析）。
    pub root: PathBuf,
}

impl CatalogEntry {
    pub fn canonical(&self) -> String {
        format!("app://{}/", self.identity)
    }

    /// 标题/分类/关键词/身份/摘要的大小写不敏感包含匹配。
    pub fn matches(&self, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return true;
        }
        let haystack = format!(
            "{} {} {} {} {}",
            self.title,
            self.category,
            self.keywords.join(" "),
            self.identity,
            self.summary
        )
        .to_lowercase();
        haystack.contains(&query)
    }
}

/// 预览类别（教程或第 idx 份登记源码）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewKind {
    Tutorial,
    Source(usize),
}

impl PreviewKind {
    pub fn label(&self) -> String {
        match self {
            PreviewKind::Tutorial => "教程".to_string(),
            PreviewKind::Source(index) => format!("源码 #{index}"),
        }
    }
}

/// 已核验的预览内容（构建成功即 verified=true）。
#[derive(Clone, Debug)]
pub struct Preview {
    pub identity: String,
    pub title: String,
    pub kind: PreviewKind,
    pub kind_label: String,
    pub version: String,
    pub revision: String,
    pub path: String,
    pub declared_sha256: String,
    pub sha256: String,
    pub bytes: usize,
    pub body: String,
}

fn doc_for(entry: &CatalogEntry, kind: PreviewKind) -> Result<&CatalogDoc, String> {
    match kind {
        PreviewKind::Tutorial => entry
            .tutorial
            .as_ref()
            .ok_or_else(|| format!("教程未登记: {}", entry.identity)),
        PreviewKind::Source(index) => entry.sources.get(index).ok_or_else(|| {
            format!(
                "源码预览越界: {} 只登记 {} 份源码",
                entry.identity,
                entry.sources.len()
            )
        }),
    }
}

/// 读取并核验一份预览资料。只读该文件；摘要不符/缺失/越界具名拒绝，绝不
/// 返回可能冒充当前版本的内容。
pub fn open_preview(entry: &CatalogEntry, kind: PreviewKind) -> Result<Preview, String> {
    let doc = doc_for(entry, kind)?;
    let relative = Path::new(&doc.path);
    if relative.is_absolute()
        || relative
            .components()
            .any(|component| matches!(component, std::path::Component::ParentDir))
    {
        return Err(format!(
            "预览路径越界（只接受应用根内相对路径）: {}",
            doc.path
        ));
    }
    let path = entry.root.join(relative);
    let bytes = std::fs::read(&path)
        .map_err(|error| format!("预览不可用: 读取 {} 失败: {error}", path.display()))?;
    let sha256 = sha256_hex(&bytes);
    if sha256 != doc.sha256 {
        return Err(format!(
            "预览摘要不符: {}（登记 {} / 实读 {}）；拒绝作为当前版本展示",
            doc.path, doc.sha256, sha256
        ));
    }
    let body = String::from_utf8(bytes)
        .map_err(|error| format!("预览不可用: {} 不是 UTF-8 文本: {error}", doc.path))?;
    Ok(Preview {
        identity: entry.identity.clone(),
        title: entry.title.clone(),
        kind,
        kind_label: kind.label(),
        version: entry.version.clone(),
        revision: entry.revision.clone(),
        path: doc.path.clone(),
        declared_sha256: doc.sha256.clone(),
        sha256,
        bytes: body.len(),
        body,
    })
}

/// 一条已读取的 Todo 闭包文件（按准备顺序；`relative` 用 `/` 分隔）。
#[derive(Clone, Debug)]
pub struct ClosureFile {
    pub relative: String,
    pub bytes: Vec<u8>,
    pub sha256: String,
}

/// Todo 运行闭包的文件清单（顺序即摘要顺序，与冻结登记一致）：
/// `pac.at` → `src/front/app.at` → front 模块声明序（`front_route_modules`
/// 排序，排除 app.at/pac.at）→ `src/back/api.at` → `src/back/db.at`。
pub fn todo_closure_files(project: &Path) -> Result<Vec<ClosureFile>, String> {
    let app = project.join("src/front/app.at");
    // 路由模块枚举依赖 ACE 前端装载面（`ace-bridge`）；默认档下闭包只含固定文件。
    #[cfg(feature = "ace-bridge")]
    let modules = super::ace_route::front_route_modules(&app)?;
    #[cfg(not(feature = "ace-bridge"))]
    let modules: Vec<std::path::PathBuf> = Vec::new();
    let mut paths = vec![project.join("pac.at"), app];
    paths.extend(modules);
    paths.push(project.join("src/back/api.at"));
    paths.push(project.join("src/back/db.at"));
    let mut files = Vec::with_capacity(paths.len());
    for path in paths {
        let bytes = std::fs::read(&path)
            .map_err(|error| format!("Todo closure read {}: {error}", path.display()))?;
        let relative = path
            .strip_prefix(project)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let sha256 = sha256_hex(&bytes);
        files.push(ClosureFile {
            relative,
            bytes,
            sha256,
        });
    }
    Ok(files)
}

/// 闭包修订摘要：对按清单顺序的 `相对路径 + 空格 + 文件 sha256` 行（`\n`
/// 连接，无尾换行）取 SHA-256。与冻结的 [`TODO_REVISION`] 同一算法。
pub fn closure_digest(files: &[ClosureFile]) -> String {
    let text = files
        .iter()
        .map(|file| format!("{} {}", file.relative, file.sha256))
        .collect::<Vec<_>>()
        .join("\n");
    sha256_hex(text.as_bytes())
}

/// 读取并核对 Todo 闭包修订；返回摘要与文件（调用方据此准备包单元）。
pub fn todo_closure_digest(project: &Path) -> Result<(String, Vec<ClosureFile>), String> {
    let files = todo_closure_files(project)?;
    Ok((closure_digest(&files), files))
}

/// 冻结的 Todo 目录登记：零文件读取（摘要与路径均为登记常量）。
pub fn todo_entry(project: &Path) -> CatalogEntry {
    let docs = TODO_SOURCES
        .iter()
        .map(|(label, path, sha256)| CatalogDoc {
            label: (*label).to_string(),
            path: (*path).to_string(),
            sha256: (*sha256).to_string(),
        })
        .collect();
    CatalogEntry {
        identity: TODO_IDENTITY.to_string(),
        title: "Todo".to_string(),
        category: "应用/待办".to_string(),
        keywords: vec![
            "todo".into(),
            "待办".into(),
            "本地服务".into(),
            "持久化".into(),
        ],
        summary: "原 Gallery 013 TodoMVC：原生 Store、本地 typed 服务与独立数据根".to_string(),
        version: TODO_VERSION.to_string(),
        revision: TODO_REVISION.to_string(),
        tutorial: Some(CatalogDoc {
            label: "原 013 教程".to_string(),
            path: TODO_TUTORIAL_PATH.to_string(),
            sha256: TODO_TUTORIAL_SHA256.to_string(),
        }),
        sources: docs,
        root: project.to_path_buf(),
    }
}

fn node_entry(
    identity: &str,
    title: &str,
    category: &str,
    keywords: &[&str],
    summary: &str,
    fixture_root: &Path,
    file: &str,
) -> CatalogEntry {
    let path = fixture_root.join(file);
    let sha256 = sha256_file(&path).unwrap_or_default();
    CatalogEntry {
        identity: identity.to_string(),
        title: title.to_string(),
        category: category.to_string(),
        keywords: keywords.iter().map(|k| (*k).to_string()).collect(),
        summary: summary.to_string(),
        version: "1.0.0".to_string(),
        revision: if sha256.is_empty() {
            "unavailable".to_string()
        } else {
            sha256.clone()
        },
        tutorial: None,
        sources: vec![CatalogDoc {
            label: format!("{title} 源码"),
            path: file.to_string(),
            sha256,
        }],
        root: fixture_root.to_path_buf(),
    }
}

/// 示例目录的 shell 身份：来自浏览器壳（`ace-bridge`）；默认档给出与常量同值的
/// 字面量，保持目录登记可用。
#[cfg(feature = "ace-bridge")]
fn shell_identity_counter() -> &'static str {
    super::ase_browser_shell::SHELL_IDENTITY_COUNTER
}

#[cfg(not(feature = "ace-bridge"))]
fn shell_identity_counter() -> &'static str {
    "auto.demo.counter"
}

#[cfg(feature = "ace-bridge")]
fn shell_identity_clock() -> &'static str {
    super::ase_browser_shell::SHELL_IDENTITY_CLOCK
}

#[cfg(not(feature = "ace-bridge"))]
fn shell_identity_clock() -> &'static str {
    "auto.demo.clock"
}

/// 首批三条目录登记（Counter/Clock 的源码摘要按实际 fixture 源计算；
/// Todo 由 [`todo_entry`] 追加——目录构造不读取 Todo 闭包）。
pub fn fixture_entries(fixture_root: &Path) -> Vec<CatalogEntry> {
    vec![
        node_entry(
            shell_identity_counter(),
            "Counter",
            "应用/示例",
            &["counter", "计数", "按钮"],
            "最小计数器示例：真实 AV 按钮与状态回读",
            fixture_root,
            "counter-a/main.at",
        ),
        node_entry(
            shell_identity_clock(),
            "Clock",
            "应用/示例",
            &["clock", "时钟", "可见性"],
            "原生 Clock：一秒校时与隐藏/恢复语义",
            fixture_root,
            "clock/main.at",
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 冻结摘要锚：本模块的闭包顺序/算法必须与登记常量一致。
    #[cfg(feature = "ace-bridge")]
    #[test]
    fn todo_frozen_identity_matches_the_example_tree() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/ui/013-todo");
        let (digest, files) = todo_closure_digest(&root).expect("013 closure readable");
        assert_eq!(
            digest, TODO_REVISION,
            "closure digest drifted from the frozen revision"
        );
        assert_eq!(
            files
                .iter()
                .map(|f| f.relative.as_str())
                .collect::<Vec<_>>(),
            vec![
                "pac.at",
                "src/front/app.at",
                "src/front/todo_list.at",
                "src/front/todo_store.at",
                "src/front/types.at",
                "src/back/api.at",
                "src/back/db.at",
            ]
        );
        let entry = todo_entry(&root);
        let preview = open_preview(&entry, PreviewKind::Tutorial).expect("tutorial digest");
        assert_eq!(preview.sha256, TODO_TUTORIAL_SHA256);
        for (index, (_, path, sha)) in TODO_SOURCES.iter().enumerate() {
            let preview = open_preview(&entry, PreviewKind::Source(index)).expect(path);
            assert_eq!(&preview.sha256, sha);
        }
    }
}
