use crate::ir::module_path::ModulePath;
use auto_val::AutoStr;
use std::{fmt, io as stdio};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum UseKind {
    Auto,
    C,
    Rust,
    Py, // Plan 214: Python FFI import
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Use {
    pub kind: UseKind,
    /// Plan 131: Structured module path (new syntax)
    pub module_path: Option<ModulePath>,
    /// Legacy: dotted path segments (for backward compat)
    pub paths: Vec<AutoStr>,
    /// Symbols to import (after `:`)
    pub items: Vec<AutoStr>,
    /// Plan 167: pub use re-export
    pub is_pub: bool,
    /// Plan 167: wildcard import (use module: *)
    pub is_wildcard: bool,
}

impl fmt::Display for Use {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "(use")?;
        match self.kind {
            UseKind::C => write!(f, " (kind c)")?,
            UseKind::Rust => write!(f, " (kind rust)")?,
            UseKind::Py => write!(f, " (kind py)")?,
            _ => (),
        }
        // Plan 131: Display module_path if present
        if let Some(ref mp) = self.module_path {
            write!(f, " (module_path {})", mp.display())?;
        } else if !self.paths.is_empty() {
            write!(f, " (path {})", self.paths.join("."))?;
        }
        if !self.items.is_empty() {
            write!(f, " (items {})", self.items.join(","))?;
        }
        if self.is_pub {
            write!(f, " (pub)")?;
        }
        if self.is_wildcard {
            write!(f, " (wildcard)")?;
        }
        write!(f, ")")
    }
}

// and implementations

use auto_val::{Arg as AutoValArg, Array, Node as AutoNode, Value};



