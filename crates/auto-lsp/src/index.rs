//! Lightweight local AST fragment index for `auto-lsp` (PLAN-1320 Wave 3).
//!
//! Replaces `auto_lang_core::{database, indexer}` without pulling in the legacy
//! `Database` query engine.

use auto_ui_dialect::ir::{Code, Name, Stmt};
use auto_val::AutoStr;
use std::collections::HashMap;

pub type FileId = usize;
pub type FragId = usize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FragKind {
    Function,
    Struct,
    Enum,
    Const,
    Spec,
    Impl,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FragSpan {
    pub offset: usize,
    pub length: usize,
    pub line: usize,
    pub column: usize,
}

#[derive(Debug, Clone)]
pub struct FragMeta {
    pub name: AutoStr,
    pub kind: FragKind,
    pub file_id: FileId,
    pub span: FragSpan,
}

#[derive(Debug, Default)]
pub struct Database {
    files: Vec<(String, AutoStr)>,
    path_to_id: HashMap<String, FileId>,
    fragments: Vec<FragMeta>,
    file_fragments: HashMap<FileId, Vec<FragId>>,
}

impl Database {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert_source(&mut self, path: &str, source: AutoStr) -> FileId {
        if let Some(&id) = self.path_to_id.get(path) {
            self.files[id].1 = source;
            if let Some(ids) = self.file_fragments.get_mut(&id) {
                ids.clear();
            }
            return id;
        }
        let id = self.files.len();
        self.files.push((path.to_string(), source));
        self.path_to_id.insert(path.to_string(), id);
        self.file_fragments.insert(id, Vec::new());
        id
    }

    pub fn get_file_path(&self, file_id: FileId) -> Option<&str> {
        self.files.get(file_id).map(|(p, _)| p.as_str())
    }

    pub fn get_source(&self, file_id: FileId) -> Option<&AutoStr> {
        self.files.get(file_id).map(|(_, s)| s)
    }

    pub fn get_fragments_in_file(&self, file_id: FileId) -> Vec<FragId> {
        self.file_fragments
            .get(&file_id)
            .cloned()
            .unwrap_or_default()
    }

    pub fn all_fragment_ids(&self) -> Vec<FragId> {
        (0..self.fragments.len()).collect()
    }

    pub fn get_fragment_meta(&self, frag_id: &FragId) -> Option<&FragMeta> {
        self.fragments.get(*frag_id)
    }

    fn push_fragment(&mut self, meta: FragMeta) -> FragId {
        let id = self.fragments.len();
        let file_id = meta.file_id;
        self.fragments.push(meta);
        self.file_fragments.entry(file_id).or_default().push(id);
        id
    }
}

pub struct Indexer<'a> {
    db: &'a mut Database,
}

impl<'a> Indexer<'a> {
    pub fn new(db: &'a mut Database) -> Self {
        Self { db }
    }

    pub fn index_ast(&mut self, ast: &Code, file_id: FileId) -> Result<Vec<FragId>, String> {
        let source = self
            .db
            .get_source(file_id)
            .map(|s| s.to_string())
            .unwrap_or_default();
        let mut frag_ids = Vec::new();
        for stmt in &ast.stmts {
            match stmt {
                Stmt::Fn(fn_decl) => {
                    frag_ids.push(self.add(&source, file_id, &fn_decl.name, FragKind::Function, &["fn"]));
                }
                Stmt::TypeDecl(type_decl) => {
                    frag_ids.push(self.add(&source, file_id, &type_decl.name, FragKind::Struct, &["type"]));
                }
                Stmt::EnumDecl(enum_decl) => {
                    frag_ids.push(self.add(&source, file_id, &enum_decl.name, FragKind::Enum, &["enum"]));
                }
                Stmt::SpecDecl(spec_decl) => {
                    frag_ids.push(self.add(&source, file_id, &spec_decl.name, FragKind::Spec, &["spec"]));
                }
                Stmt::Ext(ext) => {
                    if ext.methods.is_empty() {
                        frag_ids.push(self.add(&source, file_id, &ext.target, FragKind::Impl, &["ext"]));
                    } else {
                        for method in &ext.methods {
                            frag_ids.push(self.add(&source, file_id, &method.name, FragKind::Impl, &["fn"]));
                        }
                    }
                }
                Stmt::Store(store) => {
                    frag_ids.push(self.add(
                        &source,
                        file_id,
                        &store.name,
                        FragKind::Const,
                        &["const", "let", "var", "mut"],
                    ));
                }
                Stmt::Tag(tag) => {
                    frag_ids.push(self.add(&source, file_id, &tag.name, FragKind::Enum, &["tag"]));
                }
                Stmt::Union(union_decl) => {
                    frag_ids.push(self.add(&source, file_id, &union_decl.name, FragKind::Struct, &["union"]));
                }
                _ => {}
            }
        }
        Ok(frag_ids)
    }

    fn add(
        &mut self,
        source: &str,
        file_id: FileId,
        name: &Name,
        kind: FragKind,
        keywords: &[&str],
    ) -> FragId {
        let name_str = name.as_str();
        let span = find_decl_span(source, name_str, keywords);
        self.db.push_fragment(FragMeta {
            name: AutoStr::from(name_str),
            kind,
            file_id,
            span,
        })
    }
}

fn find_decl_span(source: &str, name: &str, keywords: &[&str]) -> FragSpan {
    if !name.is_empty() {
        let mut offset = 0usize;
        for (line_idx, raw_line) in source.split('\n').enumerate() {
            let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
            let trimmed = line.trim_start();
            for kw in keywords {
                if let Some(after_kw) = trimmed.strip_prefix(kw) {
                    if after_kw.starts_with(char::is_whitespace) {
                        let rest = after_kw.trim_start();
                        if rest.starts_with(name)
                            && !rest[name.len()..]
                                .chars()
                                .next()
                                .is_some_and(|c| c.is_alphanumeric() || c == '_')
                        {
                            let col = line.find(name).unwrap_or(0);
                            return FragSpan {
                                offset: offset + col,
                                length: name.len(),
                                line: line_idx + 1,
                                column: col + 1,
                            };
                        }
                    }
                }
            }
            offset += raw_line.len() + 1;
        }
    }
    FragSpan {
        offset: 0,
        length: name.len(),
        line: 1,
        column: 1,
    }
}
