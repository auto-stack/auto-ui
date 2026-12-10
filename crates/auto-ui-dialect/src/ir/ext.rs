use super::{Fn, GenericParam, Member, Name, Store, Type};
use auto_val::AutoStr;
use std::{fmt, io as stdio};

// Re-export AutoNode from auto_val for convenience
pub use auto_val::Node as AutoNode;

/// Type extension statement (like Rust's impl)
///
/// Allows adding methods to a type AFTER its initial definition.
/// This enables extending built-in types (str, cstr, int, etc.) that
/// are defined in the Rust compiler implementation.
///
/// With the enhanced ext mechanism, same-module extensions can also
/// add private fields to enable platform-specific memory layouts.
///
/// # Example
///
/// ```auto
/// // Method extension (always allowed)
/// ext str {
///     fn len() int {
///         return .size  // .prop accesses self.prop
///     }
///
///     static fn new(data *char, size int) str {
///         return str_new(data, size)
///     }
/// }
///
/// // Field extension (only in same module)
/// // In io.c.at:
/// ext File {
///     _fp *FILE  // Private field for C platform
///
///     fn read() str {
///         // Use ._fp here
///     }
/// }
///
/// // Plan 059: Generic impl blocks
/// impl<T, S> ListIter<T, S> {
///     fn new(list *const List<T, S>) ListIter<T, S> { ... }
/// }
/// ```
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Ext {
    /// Type being extended (e.g., "str", "Point", "File", "ListIter<T, S>")
    pub target: Name,

    /// External trait name (None = inherent impl, Some = trait impl)
    /// e.g., `ext Point for Display` → trait_name = Some("Display")
    pub trait_name: Option<Name>,

    /// Generic arguments on the trait name (Plan 6B-2.7)
    /// e.g., `ext Name for From<String>` → trait_generic_args = [Type::Str]
    pub trait_generic_args: Vec<Type>,

    /// Generic parameters for the impl block (Plan 059)
    /// e.g., ["T", "S"] for `impl<T, S> ListIter<T, S>`
    pub generic_params: Vec<GenericParam>,

    /// Private fields to add to the type (same-module only)
    pub fields: Vec<Member>,

    /// Associated consts (`const NAME TYPE = value` / `pub const`), emitted as
    /// `const` items inside the impl block (C8).
    pub consts: Vec<Store>,

    /// Methods to add to the type
    pub methods: Vec<Fn>,

    /// Module path where this ext is defined (e.g., "auto.io")
    pub module_path: AutoStr,

    /// Whether this ext is defined in the same module as the target type
    pub is_same_module: bool,

    /// Plan 364 W1: pass-through attribute macros for the impl block —
    /// `#[zbus.interface(...)]`, `#[allow(...)]`, etc. Emitted verbatim
    /// before `impl ... {`.
    pub attrs: Vec<AutoStr>,
}

impl Ext {
    /// Create a new type extension
    pub fn new(target: Name, methods: Vec<Fn>) -> Self {
        Self {
            target,
            trait_name: None,
            trait_generic_args: Vec::new(),
            generic_params: Vec::new(),
            fields: Vec::new(),
            consts: Vec::new(),
            methods,
            module_path: AutoStr::from(""),
            is_same_module: false,
            attrs: Vec::new(),
        }
    }

    /// Create a new type extension with fields
    pub fn with_fields(
        target: Name,
        fields: Vec<Member>,
        methods: Vec<Fn>,
        module_path: AutoStr,
        is_same_module: bool,
    ) -> Self {
        Self {
            target,
            trait_name: None,
            trait_generic_args: Vec::new(),
            generic_params: Vec::new(),
            fields,
            consts: Vec::new(),
            methods,
            module_path,
            is_same_module,
            attrs: Vec::new(),
        }
    }

    /// Create a new type extension with generic parameters (Plan 059)
    pub fn with_generic_params(
        target: Name,
        generic_params: Vec<GenericParam>,
        methods: Vec<Fn>,
    ) -> Self {
        Self {
            target,
            trait_name: None,
            trait_generic_args: Vec::new(),
            generic_params,
            fields: Vec::new(),
            consts: Vec::new(),
            methods,
            module_path: AutoStr::from(""),
            is_same_module: false,
            attrs: Vec::new(),
        }
    }
}

impl PartialEq for Ext {
    fn eq(&self, other: &Self) -> bool {
        self.target == other.target
            && self.trait_name == other.trait_name
            // Note: generic_params comparison omitted (GenericParam doesn't impl PartialEq)
            && self.fields.len() == other.fields.len()
            && self.methods == other.methods
            && self.module_path == other.module_path
            && self.is_same_module == other.is_same_module
    }
}

impl fmt::Display for Ext {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "(ext (target {}", self.target)?;

        if let Some(ref trait_name) = self.trait_name {
            write!(f, " (for {})", trait_name)?;
        }

        // Add generic params if present (Plan 059)
        if !self.generic_params.is_empty() {
            write!(f, " (for<")?;
            for (i, param) in self.generic_params.iter().enumerate() {
                if i > 0 {
                    write!(f, ", ")?;
                }
                write!(f, "{}", param)?;
            }
            write!(f, ">)")?;
        }

        // Add fields if present
        if !self.fields.is_empty() {
            write!(f, " (fields")?;
            for field in &self.fields {
                write!(f, " {}", field)?;
            }
            write!(f, ")")?;
        }

        // Add consts if present (C8)
        if !self.consts.is_empty() {
            write!(f, " (consts")?;
            for c in &self.consts {
                write!(f, " {}", c)?;
            }
            write!(f, ")")?;
        }

        // Add methods
        write!(f, " (methods")?;
        for method in &self.methods {
            write!(f, " {}", method)?;
        }
        write!(f, "))")
    }
}



