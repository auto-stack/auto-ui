//! Data model and projections for authored compile-time directives.
use super::{AtomWriter, Body, Expr, Name, ToNode};
use auto_val::{AutoResult, Node as AutoNode, Value};
use std::{fmt, io};

/// #if - Conditional compilation
///
/// Evaluates condition at compile time and prunes false branches.
///
/// # Example
///
/// ```auto
/// #if DEBUG {
///     say("Debug mode enabled")
/// }
///
/// #if target == "web" {
///     // web-specific code
/// } else {
///     // native code
/// }
/// ```
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct HashIf {
    /// Condition expression (must be evaluatable at compile time)
    pub cond: Expr,
    /// True branch
    pub then_block: Body,
    /// Optional else branch (could be #if or regular block)
    pub else_block: Option<HashIfElse>,
}

/// Else branch for #if - can be another #if (elif) or a regular block
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum HashIfElse {
    /// `else { ... }` - regular else block
    Block(Body),
    /// `else #if ...` - elif chain
    ElseIf(Box<HashIf>),
}

impl fmt::Display for HashIf {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "(#if {} {}", self.cond, self.then_block)?;
        if let Some(else_block) = &self.else_block {
            write!(f, " else {}", else_block)?;
        }
        write!(f, ")")
    }
}

impl fmt::Display for HashIfElse {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            HashIfElse::Block(body) => write!(f, "{}", body),
            HashIfElse::ElseIf(hash_if) => write!(f, "{}", hash_if),
        }
    }
}

impl ToNode for HashIf {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("hash_if");
        node.add_kid(self.cond.to_node());
        node.add_kid(self.then_block.to_node());
        if let Some(else_block) = &self.else_block {
            let else_node = match else_block {
                HashIfElse::Block(body) => body.to_node(),
                HashIfElse::ElseIf(hash_if) => hash_if.to_node(),
            };
            node.add_kid(else_node);
        }
        node
    }
}

impl AtomWriter for HashIf {
    fn write_atom(&self, f: &mut impl io::Write) -> AutoResult<()> {
        write!(f, "{}", self)?;
        Ok(())
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct MacroCall {
    /// Macro name (without # prefix), e.g., "debug"
    pub name: Name,
    /// Arguments
    pub args: Vec<Expr>,
}

impl fmt::Display for MacroCall {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "(#{} (", self.name)?;
        for (i, arg) in self.args.iter().enumerate() {
            if i > 0 {
                write!(f, " ")?;
            }
            write!(f, "{}", arg)?;
        }
        write!(f, "))")
    }
}

impl ToNode for MacroCall {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("macro_call");
        node.set_prop("name", Value::Str(self.name.clone()));
        for arg in &self.args {
            node.add_kid(arg.to_node());
        }
        node
    }
}

impl AtomWriter for MacroCall {
    fn write_atom(&self, f: &mut impl io::Write) -> AutoResult<()> {
        write!(f, "{}", self)?;
        Ok(())
    }
}
