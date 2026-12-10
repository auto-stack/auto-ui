use crate::ir::{Name};
use crate::ir::{GenericParam, Param, Type};
use auto_val::AutoStr;
use auto_val::{Node as AutoNode, Value};
use std::{fmt, io as stdio};

/// Spec implementation with type arguments
/// Plan 057: Track which spec a type implements with concrete type arguments
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SpecImpl {
    pub spec_name: Name,
    pub type_args: Vec<Type>,
    /// Plan 417-E2 (DIV-TRAIT-LANG-1): named associated-type bindings from
    /// `type Stack as Container<Item=int>` — Item → int. Named bindings are
    /// the assoc-type syntax; positional `type_args` keep binding the spec's
    /// generic parameters only.
    pub assoc_bindings: Vec<(Name, Type)>,
}

impl SpecImpl {
    pub fn new(spec_name: Name, type_args: Vec<Type>) -> Self {
        Self {
            spec_name,
            type_args,
            assoc_bindings: Vec::new(),
        }
    }
}

/// Plan 417-E2 (DIV-TRAIT-LANG-1): associated type declared inside a spec
/// body, `spec Container { type Item }`. References in method signatures
/// parse as bare `Type::User(name)`; implementers bind them at the impl
/// clause (`as Container<Item=int>`) and each consumer (trait checker, VM
/// codegen, a2r) substitutes via `Type::substitute` before use.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AssociatedType {
    pub name: Name,
    /// Reserved for a future `type Item has Bound` extension. Always None
    /// today; the parser does not accept a bound yet.
    pub bound: Option<Type>,
}

/// Trait 声明 - 定义类型可以实现契约
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SpecDecl {
    pub name: Name,
    pub generic_params: Vec<GenericParam>, // Plan 057: Generic parameters
    pub methods: Vec<SpecMethod>,
    pub is_pub: bool,
    /// Plan 397: supertrait bounds, e.g. `spec Tool: Send + Sync { }` → ["Send", "Sync"].
    /// Stored as opaque identifier strings (verbatim output); `Send`/`Sync` etc. are
    /// not Auto types, so no marker-trait concept is introduced.
    pub bounds: Vec<String>,
    /// Plan 417-E2: associated types declared in the spec body
    /// (`type Item` members), in declaration order.
    pub associated_types: Vec<AssociatedType>,
}

impl SpecDecl {
    pub fn new(name: Name, methods: Vec<SpecMethod>) -> Self {
        Self {
            name,
            generic_params: Vec::new(),
            methods,
            is_pub: false,
            bounds: Vec::new(),
            associated_types: Vec::new(),
        }
    }

    pub fn with_generic_params(
        name: Name,
        generic_params: Vec<GenericParam>,
        methods: Vec<SpecMethod>,
    ) -> Self {
        Self {
            name,
            generic_params,
            methods,
            is_pub: false,
            bounds: Vec::new(),
            associated_types: Vec::new(),
        }
    }

    pub fn has_method(&self, name: &Name) -> bool {
        self.methods.iter().any(|m| m.name == *name)
    }

    pub fn get_method(&self, name: &Name) -> Option<&SpecMethod> {
        self.methods.iter().find(|m| m.name == *name)
    }

    /// Plan 417-E2: does the spec declare an associated type with this name?
    pub fn has_associated_type(&self, name: &str) -> bool {
        self.associated_types
            .iter()
            .any(|at| at.name.as_str() == name)
    }
}

/// Trait 声明中的方法签名
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SpecMethod {
    pub name: Name,
    pub params: Vec<Param>,
    pub ret: Type,
    pub body: Option<Box<crate::ir::Expr>>, // Plan 019 Stage 8.5: Default method implementation
}

impl SpecMethod {
    pub fn new(name: Name, params: Vec<Param>, ret: Type) -> Self {
        Self {
            name,
            params,
            ret,
            body: None,
        }
    }
}

impl fmt::Display for SpecDecl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "spec {}", self.name)?;
        // Plan 057: Show generic parameters if present
        if !self.generic_params.is_empty() {
            write!(f, "<")?;
            for (i, param) in self.generic_params.iter().enumerate() {
                if i > 0 {
                    write!(f, ", ")?;
                }
                match param {
                    GenericParam::Type(tp) => write!(f, "{}", tp.name)?,
                    GenericParam::Const(cp) => write!(f, "{} {}", cp.name, cp.typ)?,
                }
            }
            write!(f, ">")?;
        }
        // Plan 397: supertrait bounds, e.g. ": Send + Sync"
        if !self.bounds.is_empty() {
            write!(f, ": ")?;
            for (i, b) in self.bounds.iter().enumerate() {
                if i > 0 {
                    write!(f, " + ")?;
                }
                write!(f, "{}", b)?;
            }
        }
        write!(f, " {{")?;
        for at in &self.associated_types {
            write!(f, "\n    type {}", at.name)?;
            if let Some(ref bound) = at.bound {
                write!(f, " has {}", bound)?;
            }
        }
        for method in &self.methods {
            write!(f, "\n    {}", method)?;
        }
        write!(f, "\n}}")
    }
}

impl fmt::Display for SpecMethod {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "fn {}(", self.name)?;
        for (i, param) in self.params.iter().enumerate() {
            if i > 0 {
                write!(f, ", ")?;
            }
            write!(f, "{}", param)?;
        }
        write!(f, ")")?;

        if !matches!(self.ret, Type::Void) {
            write!(f, " {}", self.ret)?;
        }

        // Show if there's a default implementation
        if self.body.is_some() {
            write!(f, " {{ ... }}")?;
        }

        Ok(())
    }
}

// and implementations






