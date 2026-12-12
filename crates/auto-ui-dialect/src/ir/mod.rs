mod alias;
pub use alias::*;
mod body;
pub use body::*;
mod branch;
pub use branch::*;
mod call;
pub use call::*;
pub mod cover;
pub use cover::*;
mod dep_;
pub use dep_::*;
mod enums;
pub use enums::*;
mod ext;
pub use ext::*;
mod fun;
pub use fun::*;
pub mod fstr;
pub use fstr::*;
mod grid;
pub use grid::*;
mod hold;
pub use hold::*;
mod if_;
pub use if_::*;
mod is;
pub use is::*;
mod for_;
pub use for_::*;
mod node;
pub use node::*;
mod scene;
pub use scene::*;
mod module_path;
pub use module_path::{ModulePath, PathPrefix};
mod on;
pub use on::*;
mod store;
pub use store::*;
mod tag;
pub use tag::*;
mod try_;
pub use try_::*;
mod task;
pub use task::*;
mod spec;
pub use spec::*;
mod types;
pub use types::*;
mod type_alias;
pub use type_alias::*;
mod union;
pub use union::*;
mod use_;
pub use use_::*;
mod range;
pub use range::*;
mod serde_shared;

// Plan 095: Compile-time execution AST nodes


// PLAN-799：轻值原语的同源 re-export——独立消费方（V01 fixture manifest
// 仅依赖 auto-ast）构造 AST 值（Op/AutoStr）与消费 产物（Node/
// Value）所需。**仅限经审计的同一 item/无撞名集**：这些名字在
// auto_lang 全部常用 glob 面（error/token/lexer/parser/vm）无不同 item
// 撞名（Pos 与 auto_lang::token::Pos 同为 auto_lex 同一 item，同 item 不
// 歧义）。`auto_val::AutoResult` **保持模型内部私有**（F-799-R1-01）：
// `auto_diagnostics::error::AutoResult`（富 AutoError 版）是不同 item，
// 公开会破坏 SDK `ast::* + error::*` glob 兼容（E0659）——永久回归测试
// crates/auto-lang/tests/ast_facade_glob_compat.rs 钉住。语法级
// Type/Node/Arg 保持模型原名；auto_val::Arg/Type 因模型已有同名项不导出。
pub use auto_diagnostics::error::Pos;
#[allow(hidden_glob_reexports)]
pub use auto_val::{AutoStr, Node as AutoNode, Op, Shared, Value};
use std::fmt;

pub type Name = AutoStr;

/// Converts AST node to ATOM format Value (for primitive/atomic types)
///
/// # When to Implement vs
///
/// - ****: For AST types that are naturally represented as nodes
///   with children, properties, and arguments (If, For, Fn, Store, etc.)
///
/// - ****: For primitive/atomic types that map to simple values
///   (Type → Value::Str, Key → Value::Int/Bool/Str, Pair → Value::Pair)
///
/// # Example
///
/// ```ignore
/// use auto_ui_dialect::ir::*;
///
/// let ty = Type::Int;
/// let value = ty.to_atom();  // Returns Value::Str("int")
/// ```


/// Helper trait to convert any implementer to AutoStr
///
/// This trait provides a convenience method `to_atom_str()` that converts
/// any type implementing `` directly to `AutoStr` without needing
/// to manually manage the buffer.

// Blanket implementation for all types

/// Converts AST node to ATOM format Node directly (for complex structures)
///
/// # When to Implement vs
///
/// - ****: For AST types that are naturally represented as nodes
///   with children, properties, and arguments (If, For, Fn, Store, etc.)
///
/// - ****: For primitive/atomic types that map to simple values
///   (Type → Value::Str, Key → Value::Int/Bool/Str, Pair → Value::Pair)
///
/// ```

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Code {
    pub stmts: Vec<Stmt>,
    /// Source line numbers for each statement (parallel to stmts)
    pub source_lines: Vec<usize>,
    /// Plan 306 Phase 3: Script-level (file-wide) annotations captured verbatim
    /// (e.g. `tool` from `#[tool]`, `icon("res://icon.png")` from `#[icon(...)]`).
    /// Transpiler metadata only — NOT serialized by Display//, since it
    /// is reconstructed from source on every parse and is irrelevant to the VM/IR.
    /// GDScript emits these as `@tool` / `@icon(...)` at the script top.
    pub file_attrs: Vec<Name>,
}

impl Code {
    pub fn new() -> Self {
        Self {
            stmts: Vec::new(),
            source_lines: Vec::new(),
            file_attrs: Vec::new(),
        }
    }
}

impl Default for Code {
    fn default() -> Self {
        Self {
            stmts: Vec::default(),
            source_lines: Vec::default(),
            file_attrs: Vec::default(),
        }
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "(code ")?;
        let last = self.stmts.len();
        let last = if last > 0 { last - 1 } else { 0 };
        for (i, stmt) in self.stmts.iter().enumerate() {
            write!(f, "{}", stmt)?;
            if i < last {
                write!(f, " ")?;
            }
        }
        write!(f, ")")
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum Stmt {
    Expr(Expr),
    If(If),
    For(For),
    Try(Try), // Plan 010 (MS3-A): try/catch
    Is(Is),
    Store(Store),
    Block(Body),
    Fn(Fn),
    EnumDecl(EnumDecl),
    TypeDecl(TypeDecl),
    Union(Union),
    Tag(Tag),
    SpecDecl(SpecDecl),
    Node(Node),
    Use(Use),

    Dep(DepStmt), // Plan 092: Dependency declaration
    OnEvents(OnEvents),
    Comment(AutoStr),
    Alias(Alias),
    TypeAlias(TypeAlias), // Type alias: type List<T> = List<T, DefaultStorage>
    EmptyLine(usize),
    Break,
    Continue,
    Return(Box<Expr>), // Return statement with value
    Reply(Box<Expr>),  // Plan 124 Phase 2.3: reply statement for ask/reply RPC
    Ext(Ext),          // Type extension (like Rust's impl)
    SceneDecl(SceneDecl),
    // Plan 121: Task/Msg system
    TaskDef(TaskDef),
    // Plan 095: Compile-time execution
    // Plan 212 Phase 2.4: Macro invocation
}

impl Stmt {
    pub fn is_decl(&self) -> bool {
        match self {
            Stmt::Fn(_)
            | Stmt::TypeDecl(_)
            | Stmt::EnumDecl(_)
            | Stmt::Store(_)
            | Stmt::Union(_)
            | Stmt::Tag(_)
            | Stmt::SpecDecl(_)
            | Stmt::Alias(_)
            | Stmt::TypeAlias(_)
            | Stmt::Ext(_)  // Plan 035 Phase 5.2: Ext statement is a declaration
            | Stmt::TaskDef(_) => true,  // Plan 387: task definition is a declaration
            _ => false,
        }
    }

    pub fn is_new_block(&self) -> bool {
        match self {
            Stmt::Block(_)
            | Stmt::Fn(_)
            | Stmt::TypeDecl(_)
            | Stmt::EnumDecl(_)
            | Stmt::SpecDecl(_) => true,
            _ => false,
        }
    }
}

impl fmt::Display for Stmt {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Stmt::Use(use_stmt) => write!(f, "{}", use_stmt),
            Stmt::Expr(expr) => write!(f, "{}", expr),
            Stmt::If(if_stmt) => write!(f, "{}", if_stmt),
            Stmt::For(for_stmt) => write!(f, "{}", for_stmt),
            Stmt::Is(is_stmt) => write!(f, "{}", is_stmt),
            Stmt::Block(body) => write!(f, "{}", body),
            Stmt::Store(store) => write!(f, "{}", store),
            Stmt::Fn(fn_decl) => write!(f, "{}", fn_decl),
            Stmt::TypeDecl(type_decl) => write!(f, "{}", type_decl),
            Stmt::EnumDecl(enum_decl) => write!(f, "{}", enum_decl),
            Stmt::Node(node) => write!(f, "{}", node),
            Stmt::OnEvents(on_events) => write!(f, "{}", on_events),
            Stmt::Comment(cmt) => write!(f, "{}", cmt),
            Stmt::Alias(alias) => write!(f, "{}", alias),
            Stmt::TypeAlias(type_alias) => write!(f, "{}", type_alias),
            Stmt::EmptyLine(n) => write!(f, "(nl*{})", n),
            Stmt::Union(u) => write!(f, "{}", u),
            Stmt::Tag(tag) => write!(f, "{}", tag),
            Stmt::SpecDecl(spec_decl) => write!(f, "{}", spec_decl),
            Stmt::Break => write!(f, "(break)"),
            Stmt::Continue => write!(f, "(continue)"),
            Stmt::Return(expr) => write!(f, "(return {})", expr),
            Stmt::Reply(expr) => write!(f, "(reply {})", expr), // Plan 124 Phase 2.3
            Stmt::Ext(ext) => write!(f, "{}", ext),
            Stmt::Dep(dep) => write!(f, "{}", dep),
            Stmt::Try(_) => write!(f, "(try)"),
            Stmt::SceneDecl(scene) => write!(f, "(scene {} : {})", scene.name, scene.node_type),
            // Plan 121: Task/Msg system
            Stmt::TaskDef(task) => write!(f, "{}", task),
            // Plan 095: Compile-time execution
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum Expr {
    // value exprs
    Int(i32),
    Uint(u32),
    I8(i8),
    U8(u8),
    I64(i64),
    U64(u64),
    Byte(u8),
    Float(f64, AutoStr),
    Double(f64, AutoStr),
    Bool(bool),
    Char(char),
    Str(AutoStr),
    CStr(AutoStr),
    Ident(Name),
    GenName(Name), // names that is generated during parsing or gen that need not to be stored in SymbolTable
    // composite exprs
    Ref(Name),
    // Borrow expressions (Phase 3)
    View(Box<Expr>), // Immutable borrow (like Rust &T)
    Mut(Box<Expr>),  // Mutable borrow (like Rust &mut T)
    Move(Box<Expr>), // Ownership transfer (Plan 122: renamed from Take)
    Take(Box<Expr>), // DEPRECATED - use Move instead
    Hold(Hold),      // Hold path binding (temporary borrow with syntax sugar)
    Unary(Op, Box<Expr>),
    Bina(Box<Expr>, Op, Box<Expr>),
    /// Dot expression: object.field or Type.method
    /// Used for both field access and method calls
    /// Examples:
    ///   - Field access: obj.field
    ///   - Static method: List.new()
    ///   - Instance method: list.push(1)
    Dot(Box<Expr>, Name),
    Range(Range),
    Array(Vec<Expr>),
    Pair(Pair),
    Block(Body),
    Object(Vec<Pair>),
    Call(Call),
    Node(Node),
    Index(/*array*/ Box<Expr>, /*index*/ Box<Expr>),
    Lambda(Fn),       // Named lambda function
    Closure(Closure), // Plan 060: Closure:  x => expr or (a, b) => expr
    FStr(FStr),
    Grid(Grid),
    Cover(Cover),
    Uncover(TagUncover),
    // Plan 120: Pattern matching for Option/Result in is statements
    OptionPattern(crate::ir::cover::OptionCover), // Some(x) or None in is branch
    ResultPattern(crate::ir::cover::ResultCover), // Ok(x) or Err(e) in is branch
    OptionUncover(crate::ir::cover::OptionUncover), // Extract value from Some
    ResultUncover(crate::ir::cover::ResultUncover), // Extract value from Ok/Err
    // Plan 165: Struct destructuring pattern for is statement
    StructPattern(crate::ir::cover::StructCover), // Point { x, y } in is branch
    // stmt exprs
    If(If),
    Nil,
    Null,
    // May type operators (Phase 1b.3)
    NullCoalesce(Box<Expr>, Box<Expr>), // left ?? right
    ErrorPropagate(Box<Expr>),          // expression.?
    Cast {
        expr: Box<Expr>,
        target_type: Type,
    }, // expr.as(Type) — type conversion (zero-cost reinterpret)
    To {
        expr: Box<Expr>,
        target_type: Type,
    }, // expr.to(Type) — explicit type conversion (may allocate)
    TupleDestruct {
        names: Vec<Name>,
        expr: Box<Expr>,
    }, // let (a, b) = expr
    // Plan 120: Option and Result constructors
    Some(Box<Expr>), // Some(value)
    None,            // None
    Ok(Box<Expr>),   // Ok(value)
    Err(Box<Expr>),  // Err(message)
    // Plan 6B-4.14: Smart pointer constructors
    BoxExpr(Box<Expr>), // Box(value) → Box::new(value) in Rust
    ArcExpr(Box<Expr>), // Arc(value) → Arc::new(value) in Rust
    // Router navigation (Plan 105)
    NavCall {
        path: Box<Expr>,
        params: Vec<Pair>, // key-value pairs for route params
    },
    // Plan 124: Async/Future/Await system
    /// Async block: ~{ stmts }
    /// Returns a Future<T> value
    AsyncBlock {
        body: Body,
        return_type: Option<Type>, // Type inference will fill this
    },
    /// Future completion through `expr.wait`, or a legacy explicit await.
    Await {
        expr: Box<Expr>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        property: bool,
    },
    /// Plan 126: Go expression: expr.go
    /// Spawns async block to background worker pool
    /// Returns void (fire-and-forget)
    Go {
        expr: Box<Expr>, // Must be ~T (Future)
    },
    /// Plan 321: Yield expression for generators.
    /// `yield expr` suspends the generator and sends expr's value to the caller.
    /// Returns nil when resumed (MVP; bidirectional yield is future work).
    Yield(Box<Expr>),
    /// Plan 095: Compile-time expression #{ expr }
    /// Evaluates expr at compile time and substitutes the result
    /// Plan 200: Tuple expression (expr1, expr2, ...)
    Tuple(Vec<Expr>),
    /// Plan 223: is as expression (e.g., `let x = is y { ... }`)
    Is(Box<crate::ir::is::Is>),
}

fn fmt_array(f: &mut fmt::Formatter, elems: &Vec<Expr>) -> fmt::Result {
    write!(f, "(array ")?;
    for (i, elem) in elems.iter().enumerate() {
        write!(f, "{}", elem)?;
        if i < elems.len() - 1 {
            write!(f, " ")?;
        }
    }
    write!(f, ")")
}

fn fmt_object(f: &mut fmt::Formatter, pairs: &Vec<Pair>) -> fmt::Result {
    write!(f, "(object ")?;
    for (i, pair) in pairs.iter().enumerate() {
        write!(f, "{}", pair)?;
        if i < pairs.len() - 1 {
            write!(f, " ")?;
        }
    }
    write!(f, ")")
}

fn fmt_block(f: &mut fmt::Formatter, body: &Body) -> fmt::Result {
    write!(f, "{}", body)
}

impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Expr::Byte(b) => write!(f, "(byte {})", b),
            Expr::Int(i) => write!(f, "(int {})", i),
            Expr::Uint(u) => write!(f, "(uint {})", u),
            Expr::I8(i) => write!(f, "(i8 {})", i),
            Expr::U8(u) => write!(f, "(u8 {})", u),
            Expr::I64(i) => write!(f, "(i64 {})", i),
            Expr::U64(u) => write!(f, "(u64 {})", u),
            Expr::Float(v, _) => write!(f, "(float {})", v),
            Expr::Double(v, _) => write!(f, "(double {})", v),
            Expr::Bool(b) => write!(f, "({})", b),
            Expr::Char(c) => write!(f, "(char '{}')", c),
            Expr::Str(s) => write!(f, "(str \"{}\")", s),
            Expr::CStr(s) => write!(f, "(cstr \"{}\")", s),
            Expr::Ident(n) => write!(f, "(name {})", n),
            Expr::Ref(n) => write!(f, "(ref {})", n),
            Expr::View(e) => write!(f, "({}.view)", e),
            Expr::Mut(e) => write!(f, "({}.mut)", e),
            Expr::Move(e) => write!(f, "({}.move)", e),
            Expr::Take(e) => write!(f, "({}.take)", e),
            Expr::Hold(hold) => write!(f, "{}", hold),
            Expr::Bina(l, op, r) => write!(f, "(bina {} {} {})", l, op, r),
            Expr::Dot(object, field) => write!(f, "(dot {}.{})", object, field),
            Expr::Unary(op, e) => write!(f, "(una {} {})", op, e),
            Expr::Array(elems) => fmt_array(f, elems),
            Expr::Pair(pair) => write!(f, "{}", pair),
            Expr::Object(pairs) => fmt_object(f, pairs),
            Expr::Block(body) => fmt_block(f, body),
            Expr::If(if_) => write!(f, "{}", if_),
            Expr::Call(call) => fmt_call(f, &call),
            Expr::Node(node) => write!(f, "{}", node),
            Expr::Index(array, index) => write!(f, "(index {} {})", array, index),
            Expr::Lambda(lambda) => write!(f, "{}", lambda),
            Expr::Closure(closure) => write!(f, "{}", closure),
            Expr::FStr(fstr) => write!(f, "{}", fstr),
            Expr::Grid(grid) => write!(f, "{}", grid),
            Expr::Cover(cover) => write!(f, "{}", cover),
            Expr::Uncover(uncover) => write!(f, "{}", uncover),
            // Plan 120: Option/Result patterns for is statement
            Expr::OptionPattern(cover) => write!(f, "{}", cover),
            Expr::ResultPattern(cover) => write!(f, "{}", cover),
            Expr::OptionUncover(uncover) => write!(f, "{}", uncover),
            Expr::ResultUncover(uncover) => write!(f, "{}", uncover),
            // Plan 165: Struct destructuring pattern
            Expr::StructPattern(sc) => write!(f, "{}", sc),
            Expr::GenName(name) => write!(f, "(gen-name {})", name),
            Expr::Nil => write!(f, "(nil)"),
            Expr::Null => write!(f, "(null)"),
            Expr::Range(r) => write!(f, "{}", r),
            Expr::NullCoalesce(l, r) => write!(f, "(?? {} {})", l, r),
            Expr::ErrorPropagate(e) => write!(f, "(?. {})", e),
            Expr::Cast { expr, target_type } => write!(f, "(as {} {})", expr, target_type),
            Expr::To { expr, target_type } => write!(f, "(to {} {})", expr, target_type),
            Expr::TupleDestruct { names, expr } => write!(
                f,
                "(destr ({}) {})",
                names
                    .iter()
                    .map(|n| n.as_str())
                    .collect::<Vec<_>>()
                    .join(" "),
                expr
            ),
            // Plan 120: Option and Result constructors
            Expr::Some(e) => write!(f, "(Some {})", e),
            Expr::None => write!(f, "None"),
            Expr::Ok(e) => write!(f, "(Ok {})", e),
            Expr::Err(e) => write!(f, "(Err {})", e),
            // Plan 6B-4.14: Smart pointer constructors
            Expr::BoxExpr(e) => write!(f, "(Box {})", e),
            Expr::ArcExpr(e) => write!(f, "(Arc {})", e),
            Expr::NavCall { path, params } => {
                write!(f, "(nav {} ", path)?;
                for (i, param) in params.iter().enumerate() {
                    write!(f, "{}", param)?;
                    if i < params.len() - 1 {
                        write!(f, " ")?;
                    }
                }
                write!(f, ")")
            }
            // Plan 124: Async/Future/Await
            Expr::AsyncBlock { body, return_type } => {
                write!(f, "(async {}", body)?;
                if let Some(ty) = return_type {
                    write!(f, " :{}", ty)?;
                }
                write!(f, ")")
            }
            Expr::Await { expr, property } => {
                let member = if *property { "wait" } else { "await" };
                write!(f, "({expr}.{member})")
            }
            // Plan 126: .go postfix operator for spawning background tasks
            Expr::Go { expr } => write!(f, "({}.go)", expr),
            // Plan 321: yield expression
            Expr::Yield(expr) => write!(f, "(yield {})", expr),
            Expr::Tuple(elems) => fmt_tuple(f, elems),
            Expr::Is(is) => write!(f, "(is-expr {})", is.target),
        }
    }
}

fn fmt_tuple(f: &mut fmt::Formatter, elems: &Vec<Expr>) -> fmt::Result {
    write!(f, "(tuple ")?;
    for (i, elem) in elems.iter().enumerate() {
        write!(f, "{}", elem)?;
        if i < elems.len() - 1 {
            write!(f, " ")?;
        }
    }
    write!(f, ")")
}

impl Expr {
    pub fn repr(&self) -> AutoStr {
        match self {
            Expr::Int(i) => i.to_string().into(),
            Expr::Uint(u) => u.to_string().into(),
            Expr::Float(f, _) => f.to_string().into(),
            Expr::Bool(b) => b.to_string().into(),
            Expr::Char(c) => c.to_string().into(),
            Expr::Str(s) => s.clone(),
            Expr::Ident(n) => n.clone(),
            Expr::Ref(n) => n.clone(),
            Expr::Bina(l, op, r) => format!("{}{}{}", l.repr(), op.repr(), r.repr()).into(),
            Expr::Unary(op, e) => format!("{}{}", op.repr(), e.repr()).into(),
            Expr::Array(elems) => format!(
                "[{}]",
                elems
                    .iter()
                    .map(|e| e.repr())
                    .collect::<Vec<AutoStr>>()
                    .join(", ")
            )
            .into(),
            Expr::Pair(pair) => format!("{}:{}", pair.key.to_string(), pair.value.repr()).into(),
            Expr::Object(pairs) => format!(
                "{{{}}}",
                pairs
                    .iter()
                    .map(|p| p.repr().to_string())
                    .collect::<Vec<String>>()
                    .join(", ".into())
            )
            .into(),
            _ => self.to_string().into(),
        }
    }

    pub fn to_code(&self) -> AutoStr {
        match self {
            Expr::Int(i) => i.to_string().into(),
            Expr::Uint(u) => u.to_string().into(),
            Expr::Float(f, _) => f.to_string().into(),
            Expr::Bool(b) => b.to_string().into(),
            Expr::Char(c) => c.to_string().into(),
            Expr::Str(s) => format!("\"{}\"", s).into(),
            Expr::Ident(n) => n.clone(),
            Expr::Ref(n) => n.clone(),
            Expr::Bina(l, op, r) => format!("{}{}{}", l.to_code(), op.repr(), r.to_code()).into(),
            Expr::Unary(op, e) => format!("{}{}", op.repr(), e.to_code()).into(),
            Expr::Array(elems) => format!(
                "[{}]",
                elems
                    .iter()
                    .map(|e| e.to_code())
                    .collect::<Vec<AutoStr>>()
                    .join(", ")
            )
            .into(),
            Expr::Pair(pair) => format!("{}:{}", pair.key.to_string(), pair.value.to_code()).into(),
            Expr::Object(pairs) => format!(
                "{{{}}}",
                pairs
                    .iter()
                    .map(|p| p.repr().to_string())
                    .collect::<Vec<String>>()
                    .join(", ")
            )
            .into(),
            _ => self.to_string().into(),
        }
    }
}




// implementations









// ============================================================
// Markdown Test Infrastructure for to_atom() tests
// ============================================================
