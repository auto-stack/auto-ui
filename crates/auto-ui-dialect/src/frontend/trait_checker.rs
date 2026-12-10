//! Trait Consistency Checker
//!
//! This module provides functionality to check if a type correctly implements a spec/trait.
//! It verifies that all required methods are implemented with matching signatures.

use crate::ir::{SpecDecl, Type, TypeDecl};
use auto_diagnostics::error::{AutoError, SyntaxError};
use miette::SourceSpan;
use std::rc::Rc;

/// Trait checker for verifying spec conformance
pub struct TraitChecker;

impl TraitChecker {
    /// Check if a type correctly implements a spec
    ///
    /// Verifies that:
    /// - All required methods from the spec are implemented
    /// - Method signatures match (parameter count, return type)
    ///
    /// # Arguments
    /// * `type_decl` - The type declaration to check
    /// * `spec_decl` - The spec declaration to check against
    ///
    /// # Returns
    /// * `Ok(())` if the type correctly implements the spec
    /// * `Err(Vec<AutoError>)` with a list of conformance errors
    pub fn check_conformance(
        type_decl: &TypeDecl,
        spec_decl: &SpecDecl,
    ) -> Result<(), Vec<AutoError>> {
        let mut errors = Vec::new();

        // Plan 417-E2 (DIV-TRAIT-LANG-1): collect the associated-type
        // bindings the implementer declared for THIS spec
        // (`type Stack as Container<Item=int>`), then substitute them into
        // the spec method signature before comparison, so `fn get(i int) Item`
        // checks against the concrete binding. References parse as bare
        // `Type::User(name)`, exactly what Type::substitute replaces.
        //
        // Plan 417-followup (DIV-TRAIT-A2R-2, checker side): POSITIONAL type
        // args (`type ScoreCmp as Comparable<int>`) bind the spec's generic
        // params the same way — collected separately (subst_names/types)
        // because they must NOT pass through the unknown-associated-type
        // gate below (T is a generic param, not an assoc type).
        let (mut subst_names, mut subst_types): (Vec<crate::ir::Name>, Vec<Type>) = {
            let mut names = Vec::new();
            let mut types = Vec::new();
            for spec_impl in &type_decl.spec_impls {
                if spec_impl.spec_name == spec_decl.name {
                    for (gp, arg) in spec_decl.generic_params.iter().zip(&spec_impl.type_args) {
                        if let crate::ir::GenericParam::Type(tp) = gp {
                            names.push(tp.name.clone());
                            types.push(arg.clone());
                        }
                    }
                }
            }
            (names, types)
        };
        let (assoc_names, assoc_types): (Vec<crate::ir::Name>, Vec<Type>) = {
            let mut names = Vec::new();
            let mut types = Vec::new();
            for spec_impl in &type_decl.spec_impls {
                if spec_impl.spec_name == spec_decl.name {
                    for (n, t) in &spec_impl.assoc_bindings {
                        names.push(n.clone());
                        types.push(t.clone());
                    }
                }
            }
            (names, types)
        };
        subst_names.extend(assoc_names.iter().cloned());
        subst_types.extend(assoc_types.iter().cloned());
        let subst_names = &subst_names[..];
        let subst_types = &subst_types[..];
        if !spec_decl.associated_types.is_empty() || !assoc_names.is_empty() {
            // Every declared associated type must be bound (Rust semantics),
            // and every binding must name a declared associated type —
            // mismatches are reported explicitly, never silently ignored.
            // The unknown-name check runs first: a typo'd binding name is the
            // more actionable diagnostic.
            for n in &assoc_names {
                if !spec_decl.has_associated_type(n.as_str()) {
                    errors.push(
                        SyntaxError::Generic {
                            message: format!(
                                "Type '{}' binds '{}' on spec '{}' but the spec declares no such associated type",
                                type_decl.name, n, spec_decl.name
                            ),
                            span: Self::empty_span(),
                        }
                        .into(),
                    );
                }
            }
            for at in &spec_decl.associated_types {
                if !assoc_names.contains(&at.name) {
                    errors.push(
                        SyntaxError::Generic {
                            message: format!(
                                "Type '{}' implements spec '{}' but does not bind associated type '{}' (expected 'as {}<{}=...>')",
                                type_decl.name,
                                spec_decl.name,
                                at.name,
                                spec_decl.name,
                                at.name
                            ),
                            span: Self::empty_span(),
                        }
                        .into(),
                    );
                }
            }
        }

        for spec_method in &spec_decl.methods {
            let spec_ret = spec_method.ret.substitute(subst_names, subst_types);
            let implemented = type_decl
                .methods
                .iter()
                .find(|m| m.name == spec_method.name);

            match implemented {
                Some(method) => {
                    // Plan 417-E2 followup (F1): the implementer may write the
                    // assoc name in its own signature (`fn first() Item`) —
                    // substitute both sides before comparing so it checks
                    // against the binding, not the bare name.
                    let impl_ret = method.ret.substitute(subst_names, subst_types);
                    // Check parameter count
                    if method.params.len() != spec_method.params.len() {
                        errors.push(
                            SyntaxError::Generic {
                                message: format!(
                                    "Method '{}' has {} parameter(s) but spec '{}' requires {}",
                                    method.name,
                                    method.params.len(),
                                    spec_decl.name,
                                    spec_method.params.len()
                                ),
                                span: Self::empty_span(),
                            }
                            .into(),
                        );
                    }

                    // Check return type compatibility
                    // For now, we just check if return types match exactly
                    // TODO: Add more sophisticated type compatibility checking
                    // Plan 057: Unknown (generic params) is compatible with any concrete type
                    // Plan 417-E2: spec_ret is the spec signature after
                    // associated-type substitution (identical when the spec
                    // declares none).
                    let is_compatible = matches!(
                        (&impl_ret, &spec_ret),
                        // Exact match for same types
                        (Type::Void, Type::Void)
                            | (Type::Int, Type::Int)
                            | (Type::Uint, Type::Uint)
                            | (Type::Float, Type::Float)
                            | (Type::Double, Type::Double)
                            | (Type::Bool, Type::Bool)
                            | (Type::StrFixed(_), Type::StrFixed(_))
                            | (Type::StrFixed(_), Type::StrSlice)
                            | (Type::StrSlice, Type::StrFixed(_))
                            | (Type::StrSlice, Type::StrSlice)
                            | (Type::StrFixed(_), Type::StrOwned)
                            | (Type::StrOwned, Type::StrFixed(_))
                            | (Type::StrOwned, Type::StrOwned)
                            | (Type::StrSlice, Type::StrOwned)
                            | (Type::StrOwned, Type::StrSlice)
                            | (Type::Unknown, Type::Void)  // Unknown is compatible with Void
                            | (Type::Void, Type::Unknown)  // Void is compatible with Unknown
                            // Plan 057: Unknown is compatible with any concrete type (generic params)
                            | (Type::Int, Type::Unknown)
                            | (Type::Uint, Type::Unknown)
                            | (Type::Float, Type::Unknown)
                            | (Type::Double, Type::Unknown)
                            | (Type::Bool, Type::Unknown)
                            | (Type::StrFixed(_), Type::Unknown)
                            | (Type::StrSlice, Type::Unknown)
                            | (Type::StrOwned, Type::Unknown)
                    ) || {
                        // Plan 380 P5/P5b: fallback for types not covered by the matches!
                        // enumeration above — GenericInstance (Future<T>, List<T>), User
                        // (external types like serde_json::Value), Spec, Enum, Tag, etc.
                        // These Type variants don't implement PartialEq, so two identical
                        // types compare as unequal. Use unique_name() string comparison as
                        // a universal fallback: two Future<str> both produce "Future<str>",
                        // two Value both produce "Value", etc.
                        impl_ret.unique_name() == spec_ret.unique_name()
                    };

                    if !is_compatible {
                        errors.push(
                            SyntaxError::Generic {
                                message: format!(
                                    "Method '{}' has return type {:?} but spec '{}' requires {:?}",
                                    method.name, impl_ret, spec_decl.name, spec_ret
                                ),
                                span: Self::empty_span(),
                            }
                            .into(),
                        );
                    }
                }
                None => {
                    // Plan 417-E4 (DIV-TRAIT-VM-2): a spec method with a
                    // DEFAULT body is INHERITED by the implementer — the VM
                    // codegen synthesizes `Type.method` from the default at
                    // the TypeDecl arm, so it must not be reported missing.
                    // Previously every default-bodied method had to be
                    // re-declared by the implementer (workaround recorded in
                    // parity trait_advanced).
                    if spec_method.body.is_some() {
                        continue;
                    }
                    errors.push(
                        SyntaxError::Generic {
                            message: format!(
                                "Type '{}' does not implement required method '{}' from spec '{}'",
                                type_decl.name, spec_method.name, spec_decl.name
                            ),
                            span: Self::empty_span(),
                        }
                        .into(),
                    );
                }
            }
        }

        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    /// Check if a type implements all its declared specs
    ///
    /// # Arguments
    /// * `type_decl` - The type declaration to check
    /// * `get_spec` - A function to look up spec declarations by name
    ///
    /// # Returns
    /// * `Ok(())` if the type implements all its specs
    /// * `Err(Vec<AutoError>)` with a list of conformance errors

    /// Plan 057: Check if a type implements all its declared generic specs
    ///
    /// # Arguments
    /// * `type_decl` - The type declaration to check
    /// * `get_spec` - A function to look up spec declarations by name
    ///
    /// # Returns
    /// * `Ok(())` if the type implements all its generic specs correctly
    /// * `Err(Vec<AutoError>)` with a list of conformance errors
    pub fn check_all_spec_impls<F>(type_decl: &TypeDecl, get_spec: F) -> Result<(), Vec<AutoError>>
    where
        F: Fn(&str) -> Option<Rc<SpecDecl>>,
    {
        let mut all_errors = Vec::new();

        for spec_impl in &type_decl.spec_impls {
            if let Some(spec_decl) = get_spec(spec_impl.spec_name.as_str()) {
                // Plan 057: Validate type argument count matches generic parameter count
                if spec_impl.type_args.len() != spec_decl.generic_params.len() {
                    all_errors.push(
                        SyntaxError::Generic {
                            message: format!(
                                "Type '{}' implements spec '{}' with {} type argument(s) but spec expects {}",
                                type_decl.name,
                                spec_impl.spec_name,
                                spec_impl.type_args.len(),
                                spec_decl.generic_params.len()
                            ),
                            span: Self::empty_span(),
                        }
                        .into(),
                    );
                    continue; // Skip further checks if type arg count doesn't match
                }

                // Check conformance (TODO: Substitute type parameters in future)
                if let Err(errors) = Self::check_conformance(type_decl, &spec_decl) {
                    all_errors.extend(errors);
                }
            } else {
                // Spec not found - this is an error but not a conformance error
                all_errors.push(
                    SyntaxError::Generic {
                        message: format!(
                            "Type '{}' declares generic spec '{}' but spec is not defined",
                            type_decl.name, spec_impl.spec_name
                        ),
                        span: Self::empty_span(),
                    }
                    .into(),
                );
            }
        }

        if all_errors.is_empty() {
            Ok(())
        } else {
            Err(all_errors)
        }
    }

    /// Create an empty span for error reporting
    ///
    /// TODO: Improve this to include actual source locations
    fn empty_span() -> SourceSpan {
        (0, 0).into()
    }
}
