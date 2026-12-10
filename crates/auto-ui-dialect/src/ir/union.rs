use super::{Name, Type};
use std::{fmt, io as stdio};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Union {
    pub name: Name,
    pub fields: Vec<UnionField>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct UnionField {
    pub name: Name,
    pub ty: Type,
}

impl fmt::Display for UnionField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.name, self.ty)
    }
}

impl fmt::Display for Union {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "union {} {{", self.name)?;
        for field in &self.fields {
            write!(f, "\n    {}", field)?;
        }
        write!(f, "\n}}")
    }
}

// and implementations

use auto_val::{AutoStr, Node as AutoNode, Value};






