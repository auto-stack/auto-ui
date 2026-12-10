use super::{Arg, Body, Call, Expr, Name, Stmt};
use std::{fmt, io as stdio};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct For {
    pub iter: Iter,
    pub range: Expr,
    pub body: Body,
    pub new_line: bool,
    pub init: Option<Box<Stmt>>, // Optional initializer: for let x = 0; x < 10 { ... }
                                 // TODO: maybe we could put mid block here
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum Iter {
    Indexed(/*index*/ Name, /*iter*/ Name),
    Named(/*iter*/ Name),
    Destructured(/*key*/ Name, /*value*/ Name),
    Call(Call),
    Ever,
    Cond, // Conditional for loop: for condition { ... }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum Break {
    // TODO: maybe we could put mid block here
}

impl fmt::Display for For {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "(for {} {} {})", self.iter, self.range, self.body)
    }
}

impl fmt::Display for Iter {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Iter::Indexed(index, iter) => write!(f, "((name {}) (name {}))", index, iter),
            Iter::Named(iter) => write!(f, "(name {})", iter),
            Iter::Destructured(key, val) => write!(f, "((name {}) (name {}))", key, val),
            Iter::Call(call) => write!(f, "(call {})", call),
            Iter::Ever => write!(f, "(ever)"),
            Iter::Cond => write!(f, "(cond)"),
        }
    }
}

impl fmt::Display for Break {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "(break)")
    }
}

// and implementations

use auto_val::{AutoStr, Node as AutoNode, Value};









