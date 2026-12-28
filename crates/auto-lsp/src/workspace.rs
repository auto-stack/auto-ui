//! Workspace-level state management for cross-file resolution
//!
//! This module builds a combined view of all modules in the workspace
//! by resolving `use` statements and merging their TypeStores.

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use auto_host_runtime::resolver::ModulePath;
use crate::index::Database;
use crate::index::Indexer;
use auto_ui_dialect::UiParser as Parser;
use auto_host_runtime::resolver::FilesystemResolver;
use auto_host_runtime::resolver::ModuleResolver;
use auto_ui_dialect::frontend::types::TypeStore;
use auto_host_runtime::use_scanner::scan_use_statements;
use auto_val::AutoStr;

/// Build workspace state for a given document
///
/// Parses the document, scans its `use` statements, resolves them to file paths,
/// parses dependency modules, and merges all symbols into a unified TypeStore
/// and Database.
pub fn build_workspace_state(
    content: &str,
    document_path: &Path,
    resolver: &FilesystemResolver,
) -> WorkspaceState {
    build_workspace_state_in_root(content, document_path, resolver, None)
}

/// Build workspace state scoped to an explicit `workspace_root` so synthetic
/// package prefixes (e.g. `use ws.util.hello`) only match the actual root.
pub fn build_workspace_state_in_root(
    content: &str,
    document_path: &Path,
    resolver: &FilesystemResolver,
    workspace_root: Option<&Path>,
) -> WorkspaceState {
    let mut workspace_db = Database::new();
    let mut workspace_store = TypeStore::new();

    // Insert the current document
    let doc_path_str = document_path.to_string_lossy().to_string();
    let doc_file_id = workspace_db.insert_source(&doc_path_str, AutoStr::from(content));

    // Parse current document and register its symbols
    let mut parser = Parser::from(content);
    if let Ok(ast) = parser.parse() {
        // Register symbols in workspace store
        register_ast_symbols(&ast, &mut workspace_store);

        // Index current document
        let mut indexer = Indexer::new(&mut workspace_db);
        let _ = indexer.index_ast(&ast, doc_file_id);

        // Scan and resolve use statements
        let use_statements = scan_use_statements(content);
        for use_stmt in use_statements {
            if use_stmt.is_c_import || use_stmt.is_rust_import || use_stmt.is_python_import {
                continue;
            }

            // Resolve module path to file path
            let resolved =
                resolve_use_statement(resolver, &use_stmt.module, document_path, workspace_root);

            if let Some(module_file_path) = resolved {
                if let Ok(module_source) = std::fs::read_to_string(&module_file_path) {
                    let module_path_str = module_file_path.to_string_lossy().to_string();
                    let module_file_id =
                        workspace_db.insert_source(&module_path_str, AutoStr::from(&module_source));

                    let mut module_parser = Parser::from(module_source.as_str());
                    if let Ok(module_ast) = module_parser.parse() {
                        // Register module symbols
                        register_ast_symbols(&module_ast, &mut workspace_store);

                        // Index module
                        let mut module_indexer = Indexer::new(&mut workspace_db);
                        let _ = module_indexer.index_ast(&module_ast, module_file_id);
                    }
                }
            }
        }
    }

    WorkspaceState {
        db: workspace_db,
        type_store: Arc::new(RwLock::new(workspace_store)),
    }
}

/// Register all top-level symbols from an AST into a TypeStore
fn register_ast_symbols(ast: &auto_ui_dialect::ir::Code, store: &mut TypeStore) {
    for stmt in &ast.stmts {
        match stmt {
            auto_ui_dialect::ir::Stmt::Fn(fn_decl) => store.register_fn_decl(fn_decl),
            auto_ui_dialect::ir::Stmt::TypeDecl(type_decl) => store.register_type_decl(type_decl),
            auto_ui_dialect::ir::Stmt::SpecDecl(spec_decl) => store.register_spec_decl(spec_decl),
            auto_ui_dialect::ir::Stmt::Ext(ext) => store.register_ext_methods(ext),
            _ => {}
        }
    }
}

/// Resolve a use statement module string to a file path.
///
/// Supports both module imports (`use util`, `use pac.lib.util`) and
/// single-item dotted imports (`use util.hello`, `use ws.util.hello`) where
/// the trailing segment names a symbol inside the parent module and the
/// leading segment may name the current workspace package.
fn resolve_use_statement(
    resolver: &FilesystemResolver,
    module: &str,
    current_file: &Path,
    workspace_root: Option<&Path>,
) -> Option<PathBuf> {
    // Handle std.* imports using the legacy resolve method
    if module.starts_with("std.") {
        return resolver.resolve(module).ok();
    }

    let try_local_or_parent = |segments: &[AutoStr], make: fn(Vec<AutoStr>) -> ModulePath| -> Option<PathBuf> {
        let exact = make(segments.to_vec());
        if let Ok(path) = resolver.resolve_with_prefix(&exact, current_file.to_path_buf()) {
            return Some(path);
        }
        // Single-item dotted import (`use util.hello` / `use pac.util.hello`):
        // retry without the trailing symbol segment.
        if segments.len() >= 2 {
            let parent = make(segments[..segments.len() - 1].to_vec());
            if let Ok(path) = resolver.resolve_with_prefix(&parent, current_file.to_path_buf()) {
                return Some(path);
            }
        }
        None
    };

    // Handle pac.* imports
    if let Some(rest) = module.strip_prefix("pac.") {
        let segments: Vec<AutoStr> = rest.split('.').map(AutoStr::from).collect();
        return try_local_or_parent(&segments, ModulePath::pac);
    }

    // Handle super.* imports
    if let Some(rest) = module.strip_prefix("super.") {
        let segments: Vec<AutoStr> = rest.split('.').map(AutoStr::from).collect();
        return try_local_or_parent(&segments, ModulePath::super_path);
    }

    // Handle local imports (no prefix)
    let segments: Vec<AutoStr> = module.split('.').map(AutoStr::from).collect();
    if let Some(path) = try_local_or_parent(&segments, ModulePath::local) {
        return Some(path);
    }

    // Handle synthetic/workspace-package qualified imports (`use ws.util.hello`,
    // `use mypkg.lib.util`) by stripping the leading segment when it matches
    // the workspace root directory's raw or sanitized synthetic package name.
    if segments.len() >= 2 {
        let first = segments[0].as_str();
        let pkg_dir = workspace_root.or_else(|| current_file.parent());
        if let Some(dir) = pkg_dir {
            let raw = dir.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if !raw.is_empty()
                && (raw == first || crate::diagnostics::synthetic_package(Some(dir)) == first)
            {
                return try_local_or_parent(&segments[1..], ModulePath::local);
            }
        }
    }

    None
}

/// Workspace state containing merged symbols from all resolved modules
pub struct WorkspaceState {
    pub db: Database,
    pub type_store: Arc<RwLock<TypeStore>>,
}

/// Create a FilesystemResolver for the given workspace root
pub fn create_resolver(workspace_root: &Path) -> FilesystemResolver {
    let std_root = find_std_root(workspace_root);
    let mut resolver = FilesystemResolver::new(std_root);
    resolver.add_search_path(workspace_root.to_path_buf());
    resolver
}

/// Find the stdlib root path
fn find_std_root(workspace_root: &Path) -> PathBuf {
    // Check if stdlib exists relative to workspace
    let local_std = workspace_root.join("stdlib").join("auto");
    if local_std.exists() {
        return local_std;
    }

    // Check if we're inside the auto-lang repo itself
    let repo_std = workspace_root.join("..").join("stdlib").join("auto");
    if repo_std.exists() {
        return repo_std.canonicalize().unwrap_or(repo_std);
    }

    // Fallback: just return workspace root
    workspace_root.to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_ws(label: &str) -> (PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!(
            "auto-lsp-ws-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let root = base.join("ws");
        std::fs::create_dir_all(root.join("lib")).unwrap();
        std::fs::write(root.join("util.at"), "pub fn hello() int { return 1 }\n").unwrap();
        std::fs::write(root.join("lib").join("util.at"), "fn hello() int { return 1 }\n").unwrap();
        (base, root)
    }

    #[test]
    fn resolve_use_supports_dotted_direct_and_rejects_unrelated_prefix() {
        let (base, root) = temp_ws("resolve");
        let main_path = root.join("main.at");
        let resolver = create_resolver(&root);
        let want_util = root.join("util.at");
        let want_lib = root.join("lib").join("util.at");

        assert_eq!(
            resolve_use_statement(&resolver, "util.hello", &main_path, Some(&root)),
            Some(want_util.clone())
        );
        assert_eq!(
            resolve_use_statement(&resolver, "ws.util.hello", &main_path, Some(&root)),
            Some(want_util.clone())
        );
        assert_eq!(
            resolve_use_statement(&resolver, "util", &main_path, Some(&root)),
            Some(want_util.clone())
        );
        assert_eq!(
            resolve_use_statement(&resolver, "pac.util", &main_path, Some(&root)),
            Some(want_util)
        );
        assert_eq!(
            resolve_use_statement(&resolver, "pac.lib.util", &main_path, Some(&root)),
            Some(want_lib)
        );
        // Unrelated package prefix must not be stripped blindly.
        assert_eq!(
            resolve_use_statement(&resolver, "otherpkg.util.hello", &main_path, Some(&root)),
            None
        );

        let _ = std::fs::remove_dir_all(&base);
    }
}
