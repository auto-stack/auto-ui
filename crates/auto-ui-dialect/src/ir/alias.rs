use super::Name;
use std::{fmt, io as stdio};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Alias {
    pub alias: Name,
    pub target: Name,
}

impl fmt::Display for Alias {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "(alias (name {}) (target {}))", self.alias, self.target)
    }
}

// and implementations

use auto_val::{AutoStr, Node as AutoNode, Value};



