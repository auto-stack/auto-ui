//! Serialized, fully expanded theme values. The order of object entries and
//! token references is retained, including per-mode overrides.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type Palettes = BTreeMap<String, Token>;

#[derive(Serialize, Deserialize)]
pub enum Token {
    Str(String),
    Num(f64),
    Bool(bool),
    Ref(Vec<String>),
    Object(Vec<(String, Token)>),
    Array(Vec<Token>),
}
