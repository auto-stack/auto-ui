use super::{Expr};
use auto_val::Node as AutoNode;
use std::{fmt, io as stdio};

/// A single part of an f-string: either a literal text segment or an expression.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum FStrPart {
    /// Literal text segment (no interpolation)
    Literal(String),
    /// Interpolated expression
    Expr(Expr),
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct FStr {
    pub parts: Vec<Expr>,
}

impl FStr {
    pub fn new(parts: Vec<Expr>) -> Self {
        Self { parts }
    }
}

impl fmt::Display for FStr {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "(fstr")?;
        for part in self.parts.iter() {
            write!(f, " {}", part)?;
        }
        write!(f, ")")
    }
}



