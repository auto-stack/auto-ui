use crate::ir::{Body, Expr};
use auto_val::{AutoResult, AutoStr};
use std::{fmt, io as stdio};

/// Hold expression - temporarily bind a path for modification (Phase 3)
///
/// # Syntax
///
/// ```auto
/// hold x.y.z as value {
///     value.field = new_value
/// }
/// ```
///
/// # Semantics
///
/// Hold is syntactic sugar for:
/// ```auto
/// {
///     let value = mut x.y.z
///     // body
///     // value's lifetime ends here
/// }
/// ```
///
/// The borrow is automatically released at the end of the hold block.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Hold {
    /// Path expression to borrow (e.g., x.y.z)
    pub path: Box<Expr>,
    /// Temporary binding name
    pub name: AutoStr,
    /// Body to execute with the borrow active
    pub body: Body,
    /// Span for error reporting (optional)
    pub span: Option<(usize, usize)>,
}

impl Hold {
    pub fn new(path: Expr, name: AutoStr, body: Body) -> Self {
        Self {
            path: Box::new(path),
            name,
            body,
            span: None,
        }
    }

    pub fn with_span(mut self, start: usize, end: usize) -> Self {
        self.span = Some((start, end));
        self
    }
}

impl fmt::Display for Hold {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "(hold {} as {} {})", self.path, self.name, self.body)
    }
}

