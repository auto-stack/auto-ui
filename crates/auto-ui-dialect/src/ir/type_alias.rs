use super::{Name, Type};
use auto_val::{AutoStr, Node as AutoNode, Value};
use std::{fmt, io as stdio};

/// Type alias declaration: `type List<T> = List<T, DefaultStorage>`
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TypeAlias {
    /// Alias name (e.g., "List")
    pub name: Name,
    /// Generic parameters (e.g., ["T"])
    pub params: Vec<Name>,
    /// Target type (e.g., List<T, DefaultStorage>)
    pub target: Type,
}

impl fmt::Display for TypeAlias {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "type {}", self.name)?;
        if !self.params.is_empty() {
            write!(
                f,
                "<{}>",
                self.params
                    .iter()
                    .map(|p| p.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )?;
        }
        write!(f, " = {}", self.target)
    }
}




