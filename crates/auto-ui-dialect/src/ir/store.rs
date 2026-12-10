use super::{Expr, Name, Type};
use std::{fmt, io as stdio};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum StoreKind {
    Let,
    Var,
    Const,  // const declaration (Plan 6B-3.4)
    Shared, // shared = static storage (Plan 6B-4.19)
    CVar,   // C variable declaration
    Field,  // field of struct
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Store {
    pub kind: StoreKind,
    pub name: Name,
    pub ty: Type,
    pub expr: Expr,
    /// Source-level annotations (e.g. `export` from `#[export] var ...`).
    /// Transpiler metadata only — NOT serialized by to_atom/to_node, since it
    /// is reconstructed from source on every parse and is irrelevant to the
    /// VM/IR. GDScript reads `attrs` to emit `@export` and similar prefixes.
    pub attrs: Vec<Name>,
    /// C8: `pub const` (top-level const or ext-block associated const) →
    /// emits `pub const` in Rust. Metadata only, not serialized.
    pub is_pub: bool,
}

impl fmt::Display for Store {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let ty_str = if matches!(self.ty, Type::Unknown) {
            " ".to_string()
        } else {
            format!(" (type {}) ", self.ty)
        };
        match self.kind {
            StoreKind::Let => write!(f, "(let (name {}){}{})", self.name, ty_str, self.expr),
            StoreKind::Var => write!(f, "(var (name {}) {})", self.name, self.expr),
            StoreKind::Const => write!(f, "(const (name {}){}{})", self.name, ty_str, self.expr),
            StoreKind::Shared => write!(f, "(shared (name {}){}{})", self.name, ty_str, self.expr),
            StoreKind::Field => write!(f, "(field (name {}) {})", self.name, self.expr),
            StoreKind::CVar => write!(f, "(cvar (name {}))", self.name),
        }
    }
}

impl fmt::Display for StoreKind {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            StoreKind::Let => write!(f, "let"),
            StoreKind::Var => write!(f, "var"),
            StoreKind::Const => write!(f, "const"),
            StoreKind::Shared => write!(f, "shared"),
            StoreKind::Field => write!(f, "field"),
            StoreKind::CVar => write!(f, "cvar"),
        }
    }
}

// and implementations

use auto_val::{AutoStr, Node as AutoNode, Value};



