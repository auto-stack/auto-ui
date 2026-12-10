//! Plan 121: Task/Msg AST structures
//! Plan 125: Phase 3 - Polymorphic routing with implicit unions
//!
//! Task definition and message handling structures for the Actor model.

use crate::ir::{Body, Expr, Fn, Name, Type};
pub use auto_diagnostics::error::Pos;
use auto_val::{AutoStr, Node as AutoNode, Value};
use std::{fmt, io as stdio};

/// Task annotation attributes
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub enum TaskAttr {
    /// `#[single]` - singleton task (only one instance)
    Single,
}

impl fmt::Display for TaskAttr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TaskAttr::Single => write!(f, "single"),
        }
    }
}

/// Task definition
///
/// ```auto
/// #[single]
/// task CounterTask {
///     count mut = 0
///
///     fn start() ! { self.count = 0 }
///     fn stop() ! { print("stopping") }
///
///     on {
///         Add(val) => { self.count += val }
///         Reset => { self.count = 0 }
///         else => { }
///     }
/// }
/// ```
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TaskDef {
    /// Task name (e.g., "CounterTask")
    pub name: Name,
    /// Annotations (e.g., #[single])
    pub attrs: Vec<TaskAttr>,
    /// Private state fields (name -> (mutable, initial_value))
    pub state: Vec<(Name, bool, Expr)>,
    /// Lifecycle hook: start()
    pub start_hook: Option<Fn>,
    /// Lifecycle hook: stop()
    pub stop_hook: Option<Fn>,
    /// Message handler block
    pub on_block: TaskOnBlock,
    /// Source position
    pub pos: Pos,
}

impl PartialEq for TaskDef {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
            && self.attrs == other.attrs
            && self.state.len() == other.state.len()
            && self.start_hook == other.start_hook
            && self.stop_hook == other.stop_hook
            && self.on_block == other.on_block
        // Note: pos not compared for equality
    }
}

impl TaskDef {
    /// Create a new TaskDef
    pub fn new(name: Name, attrs: Vec<TaskAttr>, pos: Pos) -> Self {
        Self {
            name,
            attrs,
            state: Vec::new(),
            start_hook: None,
            stop_hook: None,
            on_block: TaskOnBlock::new(pos),
            pos,
        }
    }

    /// Check if this is a singleton task
    pub fn is_single(&self) -> bool {
        self.attrs.contains(&TaskAttr::Single)
    }

    /// Add a state field
    pub fn add_state(&mut self, name: Name, mutable: bool, initial: Expr) {
        self.state.push((name, mutable, initial));
    }

    /// Set the start hook
    pub fn set_start_hook(&mut self, hook: Fn) {
        self.start_hook = Some(hook);
    }

    /// Set the stop hook
    pub fn set_stop_hook(&mut self, hook: Fn) {
        self.stop_hook = Some(hook);
    }
}

/// Task on block - message handlers
///
/// Similar to OnEvents but specific to task message handling.
/// Includes pattern matching on message variants.
///
/// ## Phase 3 Extensions (Plan 125)
///
/// Supports optional context parameter for reply capability:
///
/// ```auto
/// on(ctx) {                    // context_param: Some("ctx")
///     "ping" => { ctx.reply("pong") }
/// }
/// ```
///
/// Also supports guard expressions:
///
/// ```auto
/// on {
///     amount int if amount > 10000 => { approve() }
/// }
/// ```
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TaskOnBlock {
    /// Context parameter name (e.g., "ctx", "req", "origin")
    /// None means no context parameter (Phase 1/2 style)
    pub context_param: Option<Name>,

    /// Message handlers: (pattern, guard_expression, body)
    /// Guard expression is optional (None means always match)
    pub handlers: Vec<(TaskMsgPattern, Option<Expr>, Body)>,

    /// Fallback handler (else => { ... })
    pub else_handler: Option<Body>,

    /// Source position
    pub pos: Pos,
}

impl PartialEq for TaskOnBlock {
    fn eq(&self, other: &Self) -> bool {
        // Compare context_param
        if self.context_param != other.context_param {
            return false;
        }
        // Compare handlers by pattern only (Body doesn't implement PartialEq)
        if self.handlers.len() != other.handlers.len() {
            return false;
        }
        for ((p1, g1, _), (p2, g2, _)) in self.handlers.iter().zip(other.handlers.iter()) {
            if p1 != p2 {
                return false;
            }
            // Compare guard presence only (Expr comparison is complex)
            if g1.is_some() != g2.is_some() {
                return false;
            }
        }
        // Compare else_handler presence only
        self.else_handler.is_some() == other.else_handler.is_some()
        // Note: pos not compared for equality
    }
}

impl TaskOnBlock {
    /// Create a new TaskOnBlock (Phase 1/2 style, no context parameter)
    pub fn new(pos: Pos) -> Self {
        Self {
            context_param: None,
            handlers: Vec::new(),
            else_handler: None,
            pos,
        }
    }

    /// Create a TaskOnBlock with context parameter (Phase 3 style)
    pub fn with_context(context_param: Name, pos: Pos) -> Self {
        Self {
            context_param: Some(context_param),
            handlers: Vec::new(),
            else_handler: None,
            pos,
        }
    }

    /// Create a TaskOnBlock with handlers and optional else handler
    pub fn with_handlers(
        handlers: Vec<(TaskMsgPattern, Option<Expr>, Body)>,
        else_handler: Option<Body>,
        pos: Pos,
    ) -> Self {
        Self {
            context_param: None,
            handlers,
            else_handler,
            pos,
        }
    }

    /// Create a TaskOnBlock with context parameter and handlers (Phase 3 full)
    pub fn with_context_and_handlers(
        context_param: Option<Name>,
        handlers: Vec<(TaskMsgPattern, Option<Expr>, Body)>,
        else_handler: Option<Body>,
        pos: Pos,
    ) -> Self {
        Self {
            context_param,
            handlers,
            else_handler,
            pos,
        }
    }

    /// Add a message handler (Phase 1/2 style, no guard)
    pub fn add_handler(&mut self, pattern: TaskMsgPattern, body: Body) {
        self.handlers.push((pattern, None, body));
    }

    /// Add a message handler with guard expression (Phase 3 style)
    pub fn add_handler_with_guard(
        &mut self,
        pattern: TaskMsgPattern,
        guard: Option<Expr>,
        body: Body,
    ) {
        self.handlers.push((pattern, guard, body));
    }

    /// Set the context parameter name

    /// Check if this on block has a context parameter
    pub fn has_context(&self) -> bool {
        self.context_param.is_some()
    }

    /// Set the else handler
    pub fn set_else(&mut self, body: Body) {
        self.else_handler = Some(body);
    }
}

/// Message pattern for task on block
///
/// ## Phase 1/2 Patterns
///
/// - `Simple` - Simple variant without data: `Reset`, `Print`
/// - `WithBindings` - Variant with bindings: `Add(val)`, `Log(msg)`
///
/// ## Phase 3 Patterns (Plan 125)
///
/// - `Literal` - Literal exact match: `"start"`, `404`, `true`
/// - `TypeBinding` - Type capture binding: `msg string`, `u User`
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum TaskMsgPattern {
    // === Phase 1/2 Patterns ===
    /// Simple variant without data: Reset, Print
    Simple(Name),
    /// Variant with bindings: Add(val), Log(msg)
    /// Each binding is `(name, optional_declared_type)` — `Add(val)` →
    /// `(val, None)`; `Add(val: String)` / `Add(val String)` → `(val, Some(String))`
    /// (Plan 387 follow-up P3: declared binding types drive the generated enum).
    WithBindings {
        variant: Name,
        bindings: Vec<(Name, Option<Type>)>,
    },

    // === Phase 3 Patterns (Plan 125) ===
    /// Literal exact match: "start", 404, true
    Literal(LiteralValue),
    /// Type capture binding: msg string, u User
    TypeBinding {
        /// Binding variable name
        name: Name,
        /// Type expression (Box because Type doesn't implement Eq)
        type_expr: Box<Type>,
    },
}

impl PartialEq for TaskMsgPattern {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (TaskMsgPattern::Simple(a), TaskMsgPattern::Simple(b)) => a == b,
            (
                TaskMsgPattern::WithBindings {
                    variant: v1,
                    bindings: b1,
                },
                TaskMsgPattern::WithBindings {
                    variant: v2,
                    bindings: b2,
                },
            ) => {
                // Compare variant + binding NAMES only (declared types are not
                // part of the pattern's identity; Type has no PartialEq).
                v1 == v2
                    && b1.len() == b2.len()
                    && b1.iter().zip(b2.iter()).all(|((n1, _), (n2, _))| n1 == n2)
            }
            (TaskMsgPattern::Literal(a), TaskMsgPattern::Literal(b)) => a == b,
            (
                TaskMsgPattern::TypeBinding {
                    name: n1,
                    type_expr: t1,
                },
                TaskMsgPattern::TypeBinding {
                    name: n2,
                    type_expr: t2,
                },
            ) => {
                // Compare names only for TypeBinding (Type doesn't implement PartialEq)
                n1 == n2
                    && std::mem::discriminant(t1.as_ref()) == std::mem::discriminant(t2.as_ref())
            }
            _ => false,
        }
    }
}

impl Eq for TaskMsgPattern {}

/// Literal value for Phase 3 pattern matching
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub enum LiteralValue {
    /// String literal: "start", "ping"
    String(AutoStr),
    /// Integer literal: 404, 200
    Int(i64),
    /// Unsigned integer literal
    Uint(u64),
    /// Float literal (stored as integer and fractional parts)
    Float(i64, i64),
    /// Boolean literal: true, false
    Bool(bool),
    /// Character literal: 'a', 'Z'
    Char(char),
}

impl fmt::Display for LiteralValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LiteralValue::String(s) => write!(f, "\"{}\"", s),
            LiteralValue::Int(n) => write!(f, "{}", n),
            LiteralValue::Uint(n) => write!(f, "{}u", n),
            LiteralValue::Float(i, frac) => write!(f, "{}.{}", i, frac),
            LiteralValue::Bool(b) => write!(f, "{}", b),
            LiteralValue::Char(c) => write!(f, "'{}'", c),
        }
    }
}

impl fmt::Display for TaskMsgPattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TaskMsgPattern::Simple(name) => write!(f, "{}", name),
            TaskMsgPattern::WithBindings { variant, bindings } => {
                write!(f, "{}(", variant)?;
                for (i, (binding, bty)) in bindings.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{}", binding)?;
                    if let Some(ty) = bty {
                        write!(f, ": {}", ty.unique_name())?;
                    }
                }
                write!(f, ")")
            }
            TaskMsgPattern::Literal(v) => match v {
                LiteralValue::String(s) => write!(f, "\"{}\"", s),
                LiteralValue::Int(n) => write!(f, "{}", n),
                LiteralValue::Uint(n) => write!(f, "{}u", n),
                LiteralValue::Float(i, frac) => write!(f, "{}.{}", i, frac),
                LiteralValue::Bool(b) => write!(f, "{}", b),
                LiteralValue::Char(c) => write!(f, "'{}'", c),
            },
            TaskMsgPattern::TypeBinding { name, type_expr } => {
                write!(f, "{} ", name)?;
                write!(f, "{}", type_expr.unique_name())
            }
        }
    }
}

impl TaskMsgPattern {
    /// Create a simple pattern (no bindings)
    pub fn simple(name: Name) -> Self {
        TaskMsgPattern::Simple(name)
    }

    /// Create a pattern with bindings (Plan 387 follow-up: each binding may
    /// carry an optional declared type — `Add(val: String)`).
    pub fn with_bindings(variant: Name, bindings: Vec<(Name, Option<Type>)>) -> Self {
        TaskMsgPattern::WithBindings { variant, bindings }
    }

    /// Get the variant name (Phase 1/2 only, returns None for Literal/TypeBinding)
    pub fn variant_name(&self) -> Option<&Name> {
        match self {
            TaskMsgPattern::Simple(name) => Some(name),
            TaskMsgPattern::WithBindings { variant, .. } => Some(variant),
            TaskMsgPattern::Literal(_) => None,
            TaskMsgPattern::TypeBinding { .. } => None,
        }
    }

    /// Check if this pattern has bindings
    pub fn has_bindings(&self) -> bool {
        matches!(self, TaskMsgPattern::WithBindings { .. })
    }

    /// Check if this is a Phase 3 literal pattern
    pub fn is_literal(&self) -> bool {
        matches!(self, TaskMsgPattern::Literal(_))
    }

    /// Check if this is a Phase 3 type binding pattern
    pub fn is_type_binding(&self) -> bool {
        matches!(self, TaskMsgPattern::TypeBinding { .. })
    }

    /// Get the type expression (only for TypeBinding)
    pub fn type_expr(&self) -> Option<&Type> {
        match self {
            TaskMsgPattern::TypeBinding { type_expr, .. } => Some(type_expr.as_ref()),
            _ => None,
        }
    }

    /// Get the binding name (only for TypeBinding)
    pub fn binding_name(&self) -> Option<&Name> {
        match self {
            TaskMsgPattern::TypeBinding { name, .. } => Some(name),
            _ => None,
        }
    }
}

// ============================================================================
// Display implementations
// ============================================================================

impl fmt::Display for TaskDef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "(task {}", self.name)?;

        if !self.attrs.is_empty() {
            write!(f, " (attrs")?;
            for attr in &self.attrs {
                write!(f, " {}", attr)?;
            }
            write!(f, ")")?;
        }

        if !self.state.is_empty() {
            write!(f, " (state")?;
            for (name, mutable, value) in &self.state {
                if *mutable {
                    write!(f, " ({} mut {})", name, value)?;
                } else {
                    write!(f, " ({} {})", name, value)?;
                }
            }
            write!(f, ")")?;
        }

        if let Some(start) = &self.start_hook {
            write!(f, " (start {})", start)?;
        }

        if let Some(stop) = &self.stop_hook {
            write!(f, " (stop {})", stop)?;
        }

        write!(f, " {})", self.on_block)
    }
}

impl fmt::Display for TaskOnBlock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "(on")?;
        // Phase 3: context parameter
        if let Some(ctx) = &self.context_param {
            write!(f, "({})", ctx)?;
        }
        // Phase 3: handlers with optional guard
        for (pattern, guard, body) in &self.handlers {
            write!(f, " ({}", pattern)?;
            if let Some(g) = guard {
                write!(f, " if {}", g)?;
            }
            write!(f, " -> {})", body)?;
        }
        if let Some(else_body) = &self.else_handler {
            write!(f, " (else -> {})", else_body)?;
        }
        write!(f, ")")
    }
}

// ============================================================================
// and implementations
// ============================================================================













