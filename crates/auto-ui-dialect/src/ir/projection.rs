//! Stable text and value projections of the public UI IR.
//! Conversions operate on the current data model, without a parser or VM.
use super::*;
use auto_val::{Arg as AutoValArg, Array, AutoResult};
use std::io;

pub trait ToAtom {
    fn to_atom(&self) -> AutoStr;
}

pub trait AtomWriter {
    fn write_atom(&self, f: &mut impl io::Write) -> AutoResult<()>;
}

/// Helper trait to convert any AtomWriter implementer to AutoStr
///
/// This trait provides a convenience method `to_atom_str()` that converts
/// any type implementing `AtomWriter` directly to `AutoStr` without needing
/// to manually manage the buffer.
pub trait ToAtomStr {
    fn to_atom_str(&self) -> AutoStr;
}

// Blanket implementation for all AtomWriter types
impl<T: AtomWriter> ToAtomStr for T {
    fn to_atom_str(&self) -> AutoStr {
        let mut buf = Vec::new();
        let _ = self.write_atom(&mut buf);
        String::from_utf8(buf).unwrap_or_default().into()
    }
}

/// Converts AST node to ATOM format Node directly (for complex structures)
///
/// # When to Implement ToNode vs ToAtom
///
/// - **ToNode**: For AST types that are naturally represented as nodes
///   with children, properties, and arguments (If, For, Fn, Store, etc.)
///
/// - **ToAtom**: For primitive/atomic types that map to simple values
///   (Type → Value::Str, Key → Value::Int/Bool/Str, Pair → Value::Pair)
///
/// ```
pub trait ToNode {
    fn to_node(&self) -> AutoNode;
}

impl AtomWriter for Alias {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        write!(
            f,
            "alias(name(\"{}\"), target(\"{}\"))",
            self.alias, self.target
        )?;
        Ok(())
    }
}

impl ToNode for Alias {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("alias");
        node.set_prop("name", Value::str(self.alias.as_str()));
        node.set_prop("target", Value::str(self.target.as_str()));
        node
    }
}

impl ToAtom for Alias {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl AtomWriter for Body {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        write!(f, "{{")?;
        for stmt in &self.stmts {
            write!(f, " {}", stmt.to_atom_str())?;
        }
        if !self.stmts.is_empty() {
            write!(f, " ")?;
        }
        write!(f, "}}")?;
        Ok(())
    }
}

impl ToNode for Body {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("body");
        // Convert statements to an array
        let stmts: Vec<Value> = self
            .stmts
            .iter()
            .map(|stmt| Value::str(&*stmt.to_atom()))
            .collect();
        node.add_arg(AutoValArg::Pos(Value::array(Array::from_vec(stmts))));
        node
    }
}

impl ToAtom for Body {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl AtomWriter for Branch {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        // Output condition, opening brace, body statements, and closing brace
        write!(f, " {} {{", self.cond.to_atom_str())?;
        if !self.body.stmts.is_empty() {
            write!(f, " ")?;
            self.body.write_statements(f)?;
            write!(f, " ")?;
        }
        write!(f, "}}")?;
        Ok(())
    }
}

impl ToNode for Branch {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("branch");
        node.add_kid(self.cond.to_node()); // Changed from cond.to_atom().to_node()
        node.add_kid(self.body.to_node());
        node
    }
}

impl ToAtom for Branch {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl AtomWriter for Arg {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        match self {
            Arg::Pos(expr) => write!(f, "{}", expr.to_atom_str())?,
            Arg::Name(name) => write!(f, "{}", name)?,
            Arg::Pair(key, expr) => write!(f, "pair({}, {})", key, expr.to_atom_str())?,
        }
        Ok(())
    }
}

impl ToNode for Arg {
    fn to_node(&self) -> AutoNode {
        match self {
            Arg::Pos(expr) => expr.to_node(), // Changed from expr.to_atom().to_node()
            Arg::Name(name) => {
                let mut node = AutoNode::new("name");
                node.add_arg(AutoValArg::Pos(Value::Str(name.clone())));
                node
            }
            Arg::Pair(key, expr) => {
                let mut node = AutoNode::new("pair");
                node.add_arg(AutoValArg::Pos(Value::str(key.as_str())));
                node.add_arg(AutoValArg::Pos(Value::str(&*expr.to_atom())));
                node
            }
        }
    }
}

impl ToAtom for Arg {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl AtomWriter for Args {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        if self.args.is_empty() {
            write!(f, "()")?;
        } else {
            write!(f, "args(")?;
            for (i, arg) in self.args.iter().enumerate() {
                write!(f, "{}", arg.to_atom_str())?;
                if i < self.args.len() - 1 {
                    write!(f, ", ")?;
                }
            }
            write!(f, ")")?;
        }
        Ok(())
    }
}

impl ToNode for Args {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("args");
        let items: Vec<Value> = self
            .args
            .iter()
            .map(|arg| Value::str(&*arg.to_atom()))
            .collect();
        node.add_arg(AutoValArg::Pos(Value::array(Array::from_vec(items))));
        node
    }
}

impl ToAtom for Args {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl AtomWriter for Call {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        // Get the function name
        let name_str = match self.name.as_ref() {
            Expr::Ident(name) => name.clone(),
            _ => self.name.to_atom_str(),
        };
        write!(f, "call {}", name_str)?;
        // Plan 395: explicit generic type args (turbofish) — `<T1, T2>`
        if !self.generic_args.is_empty() {
            let types_str = self
                .generic_args
                .iter()
                .map(|t| t.to_atom().to_string())
                .collect::<Vec<_>>()
                .join(", ");
            write!(f, "<{}>", types_str)?;
        }
        // Output arguments in parentheses with space before (
        write!(f, " (")?;
        for (i, arg) in self.args.args.iter().enumerate() {
            match arg {
                Arg::Pos(expr) => write!(f, "{}", expr.to_atom_str())?,
                Arg::Name(name) => write!(f, "{}", name)?,
                Arg::Pair(name, expr) => write!(f, "{}: {}", name, expr.to_atom_str())?,
            }
            if i < self.args.args.len() - 1 {
                write!(f, ", ")?;
            }
        }
        write!(f, ")")?;
        Ok(())
    }
}

impl ToNode for Call {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("call");
        node.add_kid(self.name.to_node()); // Changed from name.to_atom().to_node()
        node.add_kid(self.args.to_node());

        if !matches!(self.ret, Type::Unknown) {
            node.set_prop("return", Value::str(&*self.ret.to_atom()));
        }

        // Plan 061: Add type args if present (for debugging)
        if !self.type_args.is_empty() {
            for (param_name, concrete_type) in &self.type_args {
                let mut type_arg_node = AutoNode::new("type_arg");
                type_arg_node.set_prop("param", Value::str(param_name.as_str()));
                type_arg_node.set_prop("type", Value::str(&*concrete_type.to_atom()));
                node.add_kid(type_arg_node);
            }
        }

        // Plan 395: Add explicit generic args (turbofish) if present (debugging)
        if !self.generic_args.is_empty() {
            for concrete_type in &self.generic_args {
                let mut gen_arg_node = AutoNode::new("generic_arg");
                gen_arg_node.set_prop("type", Value::str(&*concrete_type.to_atom()));
                node.add_kid(gen_arg_node);
            }
        }

        node
    }
}

impl ToAtom for Call {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl ToNode for TagCover {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("tag-cover");
        let mut kind_node = AutoNode::new("kind");
        kind_node.add_arg(auto_val::Arg::Pos(Value::Str(self.kind.clone())));
        node.add_kid(kind_node);

        let mut tag_node = AutoNode::new("tag");
        tag_node.add_arg(auto_val::Arg::Pos(Value::Str(self.tag.clone())));
        node.add_kid(tag_node);

        let mut bindings_node = AutoNode::new("bindings");
        for binding in &self.bindings {
            bindings_node.add_arg(auto_val::Arg::Pos(Value::Str(binding.clone())));
        }
        node.add_kid(bindings_node);

        node
    }
}

impl ToNode for Cover {
    fn to_node(&self) -> AutoNode {
        match self {
            Cover::Tag(tag) => tag.to_node(),
        }
    }
}

impl ToNode for TagUncover {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("tag-uncover");
        node.set_prop("src", Value::Str(self.src.clone()));
        node.set_prop("binding", Value::Str(self.binding.clone()));
        node.add_kid(self.cover.to_node());
        node
    }
}

impl ToNode for OptionCover {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("option-cover");
        node.set_prop("variant", Value::Str(self.variant.to_string().into()));
        if let Some(b) = &self.binding {
            node.set_prop("binding", Value::Str(b.clone()));
        }
        node
    }
}

impl ToNode for ResultCover {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("result-cover");
        node.set_prop("variant", Value::Str(self.variant.to_string().into()));
        if let Some(b) = &self.binding {
            node.set_prop("binding", Value::Str(b.clone()));
        }
        node
    }
}

impl ToNode for OptionUncover {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("option-uncover");
        node.set_prop("src", Value::Str(self.src.clone()));
        node.set_prop("binding", Value::Str(self.binding.clone()));
        node.set_prop("variant", Value::Str(self.variant.to_string().into()));
        node
    }
}

impl ToNode for ResultUncover {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("result-uncover");
        node.set_prop("src", Value::Str(self.src.clone()));
        node.set_prop("binding", Value::Str(self.binding.clone()));
        node.set_prop("variant", Value::Str(self.variant.to_string().into()));
        node
    }
}

impl ToNode for FieldBinding {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("field-binding");
        node.set_prop("field", Value::Str(self.field.clone()));
        node.set_prop("binding", Value::Str(self.binding.clone()));
        node
    }
}

impl ToNode for StructCover {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("struct-cover");
        node.set_prop("type_name", Value::Str(self.type_name.clone()));
        if let Some(ref v) = self.variant {
            node.set_prop("variant", Value::Str(v.clone()));
        }
        for fb in &self.fields {
            node.add_kid(fb.to_node());
        }
        node
    }
}

impl ToNode for DepStmt {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("dep");

        node.set_prop("name", Value::str(self.name.as_str()));

        if let Some(ref v) = self.version {
            node.set_prop("version", Value::str(v.as_str()));
        }

        if !self.features.is_empty() {
            let features: Vec<Value> = self
                .features
                .iter()
                .map(|s| Value::str(s.as_str()))
                .collect();
            node.set_prop("features", Value::array(Array::from_vec(features)));
        }

        if let Some(ref p) = self.path {
            node.set_prop("path", Value::str(p.as_str()));
        }

        if let Some(ref g) = self.git {
            node.set_prop("git", Value::str(g.as_str()));
        }

        if let Some(ref r) = self.git_ref {
            node.set_prop("git_ref", Value::str(r.as_str()));
        }

        node
    }
}

impl AtomWriter for DepStmt {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        write!(f, "dep({}", self.name)?;

        if let Some(ref v) = self.version {
            write!(f, ", version(\"{}\")", v)?;
        }

        if !self.features.is_empty() {
            write!(f, ", features([{}])", self.features.join(", "))?;
        }

        if let Some(ref p) = self.path {
            write!(f, ", path(\"{}\")", p)?;
        }

        if let Some(ref g) = self.git {
            write!(f, ", git(\"{}\")", g)?;
        }

        write!(f, ")")?;
        Ok(())
    }
}

impl ToAtom for DepStmt {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl ToNode for EnumDecl {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("enum");
        node.set_prop("name", Value::str(self.name.as_str()));

        for item in &self.items {
            node.add_kid(item.to_node());
        }

        node
    }
}

impl AtomWriter for EnumDecl {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        write!(f, "enum(name(\"{}\")) {{", self.name)?;
        for item in &self.items {
            write!(f, " {}", item.to_atom_str())?;
        }
        write!(f, " }}")?;
        Ok(())
    }
}

impl ToAtom for EnumDecl {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl AtomWriter for EnumItem {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        write!(
            f,
            "item(name(\"{}\"), value(int({})))",
            self.name,
            self.value()
        )?;
        Ok(())
    }
}

impl ToNode for EnumItem {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("item");
        node.set_prop("name", Value::str(self.name.as_str()));
        node.set_prop("value", Value::Int(self.value()));
        node
    }
}

impl ToAtom for EnumItem {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl AtomWriter for Ext {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        write!(f, "ext({}, ", self.target)?;

        if let Some(ref trait_name) = self.trait_name {
            write!(f, "for:{}, ", trait_name)?;
        }

        // Write fields if present
        if !self.fields.is_empty() {
            write!(f, "fields: [")?;
            for (i, field) in self.fields.iter().enumerate() {
                write!(f, "({}:{})", field.name, field.ty)?;
                if i < self.fields.len() - 1 {
                    write!(f, ", ")?;
                }
            }
            write!(f, "], ")?;
        }

        // Write consts if present (C8)
        if !self.consts.is_empty() {
            write!(f, "consts: [")?;
            for (i, c) in self.consts.iter().enumerate() {
                write!(f, "({}:{} = {})", c.name, c.ty, c.expr)?;
                if i < self.consts.len() - 1 {
                    write!(f, ", ")?;
                }
            }
            write!(f, "], ")?;
        }

        // Write methods
        for (i, method) in self.methods.iter().enumerate() {
            method.write_atom(f)?;
            if i < self.methods.len() - 1 {
                write!(f, ", ")?;
            }
        }
        write!(f, ")")?;
        Ok(())
    }
}

impl ToNode for Ext {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("ext");
        node.set_prop("target", auto_val::Value::Str(self.target.clone()));

        if let Some(ref trait_name) = self.trait_name {
            node.set_prop("trait_name", auto_val::Value::Str(trait_name.clone()));
        }

        // Add fields if present
        if !self.fields.is_empty() {
            let mut fields_node = AutoNode::new("fields");
            for field in &self.fields {
                fields_node.add_kid(field.to_node());
            }
            node.add_kid(fields_node);
        }

        // Add consts if present (C8)
        if !self.consts.is_empty() {
            let mut consts_node = AutoNode::new("consts");
            for c in &self.consts {
                consts_node.add_kid(c.to_node());
            }
            node.add_kid(consts_node);
        }

        // Add methods
        for method in &self.methods {
            node.add_kid(method.to_node());
        }

        // Add metadata
        node.set_prop(
            "module_path",
            auto_val::Value::Str(self.module_path.clone()),
        );
        node.set_prop("is_same_module", auto_val::Value::Bool(self.is_same_module));

        node
    }
}

impl ToNode for For {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("for");

        // Add iterator based on type
        match &self.iter {
            Iter::Indexed(index, iter_name) => {
                let mut iter_node = AutoNode::new("iter");
                iter_node.set_prop("index", Value::str(index.as_str()));
                iter_node.set_prop("name", Value::str(iter_name.as_str()));
                node.add_kid(iter_node);
            }
            Iter::Named(name) => {
                let mut iter_node = AutoNode::new("iter");
                iter_node.set_prop("name", Value::str(name.as_str()));
                node.add_kid(iter_node);
            }
            Iter::Destructured(key, val) => {
                let mut iter_node = AutoNode::new("iter");
                iter_node.set_prop("key", Value::str(key.as_str()));
                iter_node.set_prop("value", Value::str(val.as_str()));
                node.add_kid(iter_node);
            }
            Iter::Call(call) => {
                node.add_kid(call.to_node());
            }
            Iter::Ever => {
                let iter_node = AutoNode::new("ever");
                node.add_kid(iter_node);
            }
            Iter::Cond => {
                let iter_node = AutoNode::new("cond");
                node.add_kid(iter_node);
            }
        }

        node.add_kid(self.range.to_node()); // Changed from range.to_atom().to_node()
        node.add_kid(self.body.to_node());
        node
    }
}

impl AtomWriter for For {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        write!(f, "for ")?;

        // Handle initializer if present
        if let Some(init) = &self.init {
            // Output: for (init, condition) { ... }
            write!(f, "({}, {})", init.to_atom_str(), self.range.to_atom_str())?;
        } else {
            match &self.iter {
                Iter::Cond => {
                    // Conditional for loop: for condition { ... }
                    write!(f, "{}", self.range.to_atom_str())?;
                }
                _ => {
                    write!(f, "in(")?;
                    match &self.iter {
                        Iter::Indexed(index, _iter_name) => {
                            // Special handling for Call expressions in range - output as "name(args)" not "call name (args)"
                            let mut range_str = if let Expr::Call(call) = &self.range {
                                if let Expr::Ident(name) = call.name.as_ref() {
                                    format!("{}(", name)
                                } else {
                                    format!("{}", call.name.to_atom_str())
                                }
                            } else {
                                self.range.to_atom_str().to_string()
                            };

                            // Add arguments if it's a Call
                            if let Expr::Call(call) = &self.range {
                                for (i, arg) in call.args.args.iter().enumerate() {
                                    match arg {
                                        Arg::Pos(expr) => range_str.push_str(&expr.to_atom_str()),
                                        Arg::Name(name) => range_str.push_str(name),
                                        Arg::Pair(name, expr) => range_str.push_str(&format!(
                                            "{}: {}",
                                            name,
                                            expr.to_atom_str()
                                        )),
                                    }
                                    if i < call.args.args.len() - 1 {
                                        range_str.push_str(", ");
                                    }
                                }
                                range_str.push(')');
                                write!(f, "{}, {}", index, range_str)?;
                            } else {
                                write!(f, "{}, {}", index, range_str)?;
                            }
                        }
                        Iter::Named(name) => {
                            // Special handling for Call expressions in range
                            let range_str = if let Expr::Call(call) = &self.range {
                                if let Expr::Ident(func_name) = call.name.as_ref() {
                                    let mut s = format!("{}(", func_name);
                                    for (i, arg) in call.args.args.iter().enumerate() {
                                        match arg {
                                            Arg::Pos(expr) => s.push_str(&expr.to_atom_str()),
                                            Arg::Name(arg_name) => s.push_str(arg_name),
                                            Arg::Pair(pair_name, expr) => s.push_str(&format!(
                                                "{}: {}",
                                                pair_name,
                                                expr.to_atom_str()
                                            )),
                                        }
                                        if i < call.args.args.len() - 1 {
                                            s.push_str(", ");
                                        }
                                    }
                                    s.push(')');
                                    s
                                } else {
                                    call.to_atom_str().to_string()
                                }
                            } else {
                                self.range.to_atom_str().to_string()
                            };
                            write!(f, "{}, {}", name, range_str)?;
                        }
                        Iter::Destructured(key, val) => {
                            write!(f, "({}, {}), {}", key, val, self.range.to_atom_str())?;
                        }
                        Iter::Call(call) => {
                            write!(f, "{}", call.to_atom_str())?;
                        }
                        Iter::Ever => {
                            write!(f, "ever")?;
                        }
                        Iter::Cond => {
                            unreachable!("Cond handled in outer match");
                        }
                    }
                    write!(f, ")")?;
                }
            }
        }

        write!(f, " {{")?;
        if !self.body.stmts.is_empty() {
            write!(f, " ")?;
            self.body.write_statements(f)?;
            write!(f, " ")?;
        }
        write!(f, "}}")?;
        Ok(())
    }
}

impl ToAtom for For {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl ToNode for Iter {
    fn to_node(&self) -> AutoNode {
        match self {
            Iter::Indexed(index, iter_name) => {
                let mut node = AutoNode::new("iter");
                node.set_prop("index", Value::str(index.as_str()));
                node.set_prop("name", Value::str(iter_name.as_str()));
                node
            }
            Iter::Named(name) => {
                let mut node = AutoNode::new("iter");
                node.set_prop("name", Value::str(name.as_str()));
                node
            }
            Iter::Destructured(key, val) => {
                let mut node = AutoNode::new("iter");
                node.set_prop("key", Value::str(key.as_str()));
                node.set_prop("value", Value::str(val.as_str()));
                node
            }
            Iter::Call(call) => call.to_node(),
            Iter::Ever => AutoNode::new("ever"),
            Iter::Cond => AutoNode::new("cond"),
        }
    }
}

impl AtomWriter for Iter {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        match self {
            Iter::Indexed(index, iter_name) => {
                write!(f, "iter(name(\"{}\"), name(\"{}\"))", index, iter_name)?;
            }
            Iter::Named(name) => {
                write!(f, "iter(name(\"{}\"))", name)?;
            }
            Iter::Destructured(key, val) => {
                write!(f, "iter(name(\"{}\"), name(\"{}\"))", key, val)?;
            }
            Iter::Call(call) => {
                write!(f, "iter({})", call.to_atom_str())?;
            }
            Iter::Ever => {
                write!(f, "iter(ever)")?;
            }
            Iter::Cond => {
                write!(f, "cond")?;
            }
        }
        Ok(())
    }
}

impl ToAtom for Iter {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl AtomWriter for Break {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        write!(f, "break")?;
        Ok(())
    }
}

impl ToNode for Break {
    fn to_node(&self) -> AutoNode {
        AutoNode::new("break")
    }
}

impl ToAtom for Break {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl ToNode for FStr {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("fstr");
        for part in &self.parts {
            node.add_kid(part.to_node());
        }
        node
    }
}

impl AtomWriter for FStr {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        write!(f, "fstr(")?;
        for (i, part) in self.parts.iter().enumerate() {
            part.write_atom(f)?;
            if i < self.parts.len() - 1 {
                write!(f, ", ")?;
            }
        }
        write!(f, ")")?;
        Ok(())
    }
}

impl ToAtom for FStr {
    fn to_atom(&self) -> auto_val::AutoStr {
        self.to_atom_str()
    }
}

impl AtomWriter for Param {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        write!(f, "({}, {})", self.name, self.ty.to_atom_str())?;
        // Plan 088: Only write mode if not default (View)
        if self.mode != ParamMode::default() {
            write!(f, " {}", self.mode)?;
        }
        if let Some(default) = &self.default {
            write!(f, " = {}", default.to_atom_str())?;
        }
        Ok(())
    }
}

impl ToNode for Param {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("param");
        node.set_prop("name", Value::str(self.name.as_str()));
        node.set_prop("type", Value::str(&*self.ty.to_atom()));
        // Plan 088: Store mode in node
        node.set_prop("mode", Value::str(self.mode.to_string().as_str()));
        if let Some(default) = &self.default {
            node.set_prop("default", Value::str(&*default.to_atom()));
        }
        node
    }
}

impl ToAtom for Param {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl AtomWriter for Fn {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        match self.kind {
            FnKind::Lambda => {
                // Lambda format: lambda(x, y) { body }
                write!(f, "lambda(")?;
                for (i, param) in self.params.iter().enumerate() {
                    write!(f, "{}", param.name)?;
                    if i < self.params.len() - 1 {
                        write!(f, ", ")?;
                    }
                }
                write!(f, ") {{")?;
                if !self.body.stmts.is_empty() {
                    write!(f, " ")?;
                    self.body.write_statements(f)?;
                    write!(f, " }}")?;
                } else {
                    write!(f, "}}")?;
                }
            }
            FnKind::CFunction => {
                // C Function format: fn.c name (n, double) double
                write!(f, "fn.c {}", self.name)?;
                write!(f, " (")?;
                for (i, param) in self.params.iter().enumerate() {
                    write!(f, "{}", param.name)?;
                    if i < self.params.len() - 1 || !matches!(self.ret, Type::Unknown) {
                        write!(f, ", ")?;
                    }
                    write!(f, "{}", param.ty)?;
                }
                write!(f, ")")?;
                if !matches!(self.ret, Type::Unknown) {
                    write!(f, " {}", self.ret.to_atom_str())?;
                }
            }
            _ => {
                // Function format: fn name ((a, int), (b, int)) int { body }
                write!(f, "fn {}", self.name)?;
                write!(f, " (")?;
                for (i, param) in self.params.iter().enumerate() {
                    write!(f, "({}, {})", param.name, param.ty)?;
                    if i < self.params.len() - 1 {
                        write!(f, ", ")?;
                    }
                }
                write!(f, ")")?;
                // Output return type: use ret_name if ret is Unknown, otherwise use ret.to_atom_str()
                if matches!(self.ret, Type::Unknown) {
                    if let Some(ret_name) = &self.ret_name {
                        write!(f, " {}", ret_name)?;
                    }
                } else if !matches!(self.ret, Type::Unknown) {
                    write!(f, " {}", self.ret.to_atom_str())?;
                }
                write!(f, " {{")?;
                if !self.body.stmts.is_empty() {
                    write!(f, " ")?;
                    self.body.write_statements(f)?;
                    write!(f, " }}")?;
                } else {
                    write!(f, "}}")?;
                }
            }
        }
        Ok(())
    }
}

impl ToNode for Fn {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("fn");
        node.set_prop("name", Value::str(self.name.as_str()));
        node.set_prop("kind", Value::str(format!("{:?}", self.kind).as_str()));

        if let Some(parent) = &self.parent {
            node.set_prop("parent", Value::str(parent.as_str()));
        }

        if !matches!(self.ret, Type::Unknown) {
            node.set_prop("return", Value::str(&*self.ret.to_atom()));
        }

        // Add type params if present (Plan 061)
        if !self.type_params.is_empty() {
            for type_param in &self.type_params {
                let mut param_node = AutoNode::new("type_param");
                param_node.set_prop("name", Value::str(type_param.name.as_str()));
                for constraint in &type_param.constraint {
                    param_node.set_prop("constraint", Value::str(&*constraint.to_atom()));
                }
                node.add_kid(param_node);
            }
        }

        // Add params as children
        for param in &self.params {
            node.add_kid(param.to_node());
        }

        // Add body
        node.add_kid(self.body.to_node());

        node
    }
}

impl ToAtom for Fn {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl AtomWriter for ClosureParam {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        write!(f, "{}", self.name)?;
        if let Some(ty) = &self.ty {
            write!(f, ":{}", ty.to_atom_str())?;
        }
        Ok(())
    }
}

impl AtomWriter for Closure {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        write!(f, "|")?;
        for (i, param) in self.params.iter().enumerate() {
            if i > 0 {
                write!(f, " ")?;
            }
            param.write_atom(f)?;
        }
        write!(f, "|")?;

        if let Some(ret) = &self.ret {
            write!(f, ":{}", ret.to_atom_str())?;
        }

        write!(f, " {}", self.body.to_atom_str())?;
        Ok(())
    }
}

impl ToAtom for Closure {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl ToNode for Closure {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("closure");

        // Add return type if explicit
        if let Some(ret) = &self.ret {
            node.set_prop("return", Value::str(&*ret.to_atom()));
        }

        // Add params as children
        for param in &self.params {
            let mut param_node = AutoNode::new("param");
            param_node.set_prop("name", Value::str(param.name.as_str()));
            if let Some(ty) = &param.ty {
                param_node.set_prop("type", Value::str(&*ty.to_atom()));
            }
            node.add_kid(param_node);
        }

        // Add body
        node.add_kid(self.body.to_node());

        node
    }
}

impl ToNode for Grid {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("grid");

        // Add head
        let mut head_node = AutoNode::new("head");
        for arg in &self.head.args {
            head_node.add_kid(arg.to_node());
        }
        if !self.head.is_empty() {
            node.add_kid(head_node);
        }

        // Add data
        if !self.data.is_empty() {
            let mut data_node = AutoNode::new("data");
            for row in &self.data {
                let mut row_node = AutoNode::new("row");
                for cell in row {
                    row_node.add_kid(cell.to_node());
                }
                data_node.add_kid(row_node);
            }
            node.add_kid(data_node);
        }

        node
    }
}

impl ToAtom for Hold {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl AtomWriter for Hold {
    fn write_atom(&self, f: &mut impl io::Write) -> AutoResult<()> {
        write!(f, "(hold {} as {})", self.path, self.name)?;
        write!(f, "{}", self.body)?;
        write!(f, ")")?;
        Ok(())
    }
}

impl AtomWriter for If {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        write!(f, "if {{")?;
        for (i, branch) in self.branches.iter().enumerate() {
            // Output branch without leading space for first branch
            let branch_str = branch.to_atom_str();
            // Branch format: " condition { body }"
            // We need to remove the leading space from branch.to_atom_str()
            let branch_str = branch_str.trim_start();
            write!(f, " {}", branch_str)?;
            // Add semicolon between branches
            if i < self.branches.len() - 1 || self.else_.is_some() {
                write!(f, ";")?;
            }
        }
        if let Some(else_body) = &self.else_ {
            // else is inside the if braces, output body without wrapping
            write!(f, " else {{")?;
            if !else_body.stmts.is_empty() {
                write!(f, " ")?;
                else_body.write_statements(f)?;
                write!(f, " ")?;
            }
            write!(f, "}}")?;
        }
        write!(f, " }}")?;
        Ok(())
    }
}

impl ToNode for If {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("if");
        for branch in &self.branches {
            node.add_kid(branch.to_node());
        }
        if let Some(else_body) = &self.else_ {
            let mut else_node = AutoNode::new("else");
            else_node.add_kid(else_body.to_node());
            node.add_kid(else_node);
        }
        node
    }
}

impl ToAtom for If {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl AtomWriter for Is {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        write!(f, "is({}) {{", self.target.to_atom_str())?;
        for branch in &self.branches {
            write!(f, " {}", branch.to_atom_str())?;
        }
        write!(f, " }}")?;
        Ok(())
    }
}

impl ToNode for Is {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("is");
        node.add_kid(self.target.to_node()); // Changed from target.to_atom().to_node()

        for branch in &self.branches {
            node.add_kid(branch.to_node());
        }

        node
    }
}

impl ToAtom for Is {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl AtomWriter for IsBranch {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        match self {
            IsBranch::EqBranch(patterns, body) => {
                let pats: Vec<String> = patterns
                    .iter()
                    .map(|p| p.to_atom_str().to_string())
                    .collect();
                write!(f, "eq({}) {{ {} }}", pats.join(" | "), body.to_atom_str())?;
            }
            IsBranch::IfBranch(expr, body) => {
                write!(f, "if({}) {{ {} }}", expr.to_atom_str(), body.to_atom_str())?;
            }
            IsBranch::ElseBranch(body) => {
                write!(f, "else {{ {} }}", body.to_atom_str())?;
            }
        }
        Ok(())
    }
}

impl ToNode for IsBranch {
    fn to_node(&self) -> AutoNode {
        match self {
            IsBranch::EqBranch(patterns, body) => {
                let mut node = AutoNode::new("eq");
                for p in patterns {
                    node.add_kid(p.to_node());
                }
                node.add_kid(body.to_node());
                node
            }
            IsBranch::IfBranch(expr, body) => {
                let mut node = AutoNode::new("if");
                node.add_kid(expr.to_node()); // Changed from expr.to_atom().to_node()
                node.add_kid(body.to_node());
                node
            }
            IsBranch::ElseBranch(body) => {
                let mut node = AutoNode::new("else");
                node.add_kid(body.to_node());
                node
            }
        }
    }
}

impl ToAtom for IsBranch {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl AtomWriter for Node {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        write!(f, "node {}", self.name)?;
        if !self.args.args.is_empty() {
            // Constructor call format: node name (arg1, arg2)
            write!(f, " (")?;
            for (i, arg) in self.args.args.iter().enumerate() {
                match arg {
                    crate::ir::call::Arg::Pos(expr) => write!(f, "{}", expr.to_atom_str())?,
                    crate::ir::call::Arg::Name(name) => write!(f, "{}", name)?,
                    crate::ir::call::Arg::Pair(key, value) => {
                        write!(f, "{}: {}", key, value.to_atom_str())?
                    }
                }
                if i < self.args.args.len() - 1 {
                    write!(f, ", ")?;
                }
            }
            write!(f, ")")?;
        }
        if !self.id.is_empty() {
            write!(f, " id(\"{}\")", self.id)?;
        }
        // Only add braces if there's a body with statements or additional props
        if !self.body.stmts.is_empty()
            || self
                .args
                .args
                .iter()
                .any(|a| matches!(a, crate::ir::call::Arg::Pair(_, _)))
        {
            write!(f, " {{")?;
            if !self.body.stmts.is_empty() {
                write!(f, " {}", self.body.to_atom_str())?;
            }
            write!(f, " }}")?;
        }
        Ok(())
    }
}

impl ToNode for Node {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("node");
        node.set_prop("name", Value::str(self.name.as_str()));

        if !self.id.is_empty() {
            node.set_prop("id", Value::str(self.id.as_str()));
        }

        if !self.args.is_empty() {
            node.add_kid(self.args.to_node());
        }

        if !self.body.stmts.is_empty() {
            node.add_kid(self.body.to_node());
        }

        node
    }
}

impl ToAtom for Node {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl ToNode for OnEvents {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("on");

        for branch in &self.branches {
            node.add_kid(branch.to_node());
        }

        node
    }
}

impl AtomWriter for OnEvents {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        write!(f, "on {{")?;
        for branch in &self.branches {
            write!(f, " {}", branch.to_atom_str())?;
        }
        write!(f, " }}")?;
        Ok(())
    }
}

impl ToAtom for OnEvents {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl AtomWriter for Event {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        match self {
            Event::Arrow(arrow) => arrow.write_atom(f),
            Event::CondArrow(cond_arrow) => cond_arrow.write_atom(f),
        }
    }
}

impl ToNode for Event {
    fn to_node(&self) -> AutoNode {
        match self {
            Event::Arrow(arrow) => arrow.to_node(),
            Event::CondArrow(cond_arrow) => cond_arrow.to_node(),
        }
    }
}

impl ToAtom for Event {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl ToNode for Arrow {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("arrow");

        if let Some(src) = &self.src {
            node.set_prop("from", Value::str(&*src.to_atom()));
        }
        if let Some(dest) = &self.dest {
            node.set_prop("to", Value::str(&*dest.to_atom()));
        }
        if let Some(with) = &self.with {
            node.set_prop("with", Value::str(&*with.to_atom()));
        }

        node
    }
}

impl AtomWriter for Arrow {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        write!(f, "arrow(")?;
        if let Some(src) = &self.src {
            write!(f, "from({})", src.to_atom_str())?;
        }
        if let Some(dest) = &self.dest {
            if self.src.is_some() {
                write!(f, ", ")?;
            }
            write!(f, "to({})", dest.to_atom_str())?;
        }
        write!(f, ")")?;
        Ok(())
    }
}

impl ToAtom for Arrow {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl ToNode for CondArrow {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("cond-arrow");

        if let Some(src) = &self.src {
            node.set_prop("from", Value::str(&*src.to_atom()));
        }

        node.set_prop("cond", Value::str(&*self.cond.to_atom()));

        for sub in &self.subs {
            node.add_kid(sub.to_node());
        }

        node
    }
}

impl AtomWriter for CondArrow {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        write!(f, "cond-arrow(")?;
        if let Some(src) = &self.src {
            write!(f, "from({}), ", src.to_atom_str())?;
        }
        write!(f, "cond({})) {{", self.cond.to_atom_str())?;
        for sub in &self.subs {
            write!(f, " {}", sub.to_atom_str())?;
        }
        write!(f, " }}")?;
        Ok(())
    }
}

impl ToAtom for CondArrow {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl AtomWriter for Range {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        write!(
            f,
            "range(start({}), end({})",
            self.start.to_atom_str(),
            self.end.to_atom_str()
        )?;
        if self.eq {
            write!(f, ", eq(true)")?;
        } else {
            write!(f, ", eq(false)")?;
        }
        write!(f, ")")?;
        Ok(())
    }
}

impl ToNode for Range {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("range");
        node.set_prop("eq", Value::Bool(self.eq));
        node.add_kid(self.start.to_node()); // Changed from start.to_atom().to_node()
        node.add_kid(self.end.to_node()); // Changed from end.to_atom().to_node()
        node
    }
}

impl ToAtom for Range {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl AtomWriter for SpecDecl {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        write!(f, "spec(name(\"{}\"), params([", self.name)?;
        // Plan 057: Write generic parameters
        for (i, param) in self.generic_params.iter().enumerate() {
            if i > 0 {
                write!(f, ", ")?;
            }
            match param {
                GenericParam::Type(tp) => {
                    write!(f, "type(name(\"{}\"))", tp.name)?;
                }
                GenericParam::Const(cp) => {
                    write!(
                        f,
                        "const(name(\"{}\"), type({}))",
                        cp.name,
                        cp.typ.to_atom_str()
                    )?;
                }
            }
        }
        // Plan 417-E2: associated types only when declared — specs without
        // them keep their pre-E2 atom shape (mirrors bounds, which never
        // enters the atom form).
        if !self.associated_types.is_empty() {
            write!(f, "]), assoc_types([")?;
            for (i, at) in self.associated_types.iter().enumerate() {
                if i > 0 {
                    write!(f, ", ")?;
                }
                write!(f, "assoc_type(name(\"{}\"))", at.name)?;
            }
        }
        write!(f, "]), methods([")?;
        for (i, method) in self.methods.iter().enumerate() {
            if i > 0 {
                write!(f, ", ")?;
            }
            write!(f, "{}", method.to_atom_str())?;
        }
        write!(f, "]))")?;
        Ok(())
    }
}

impl ToAtom for SpecDecl {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl ToNode for SpecDecl {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("spec");
        node.set_prop("name", Value::str(self.name.as_str()));

        // Plan 057: Add generic parameters to node
        if !self.generic_params.is_empty() {
            let mut params_node = AutoNode::new("generic_params");
            for param in &self.generic_params {
                params_node.add_kid({
                    let mut param_node = AutoNode::new("generic_param");
                    match param {
                        GenericParam::Type(tp) => {
                            param_node.set_prop("kind", Value::str("type"));
                            param_node.set_prop("name", Value::str(tp.name.as_str()));
                        }
                        GenericParam::Const(cp) => {
                            param_node.set_prop("kind", Value::str("const"));
                            param_node.set_prop("name", Value::str(cp.name.as_str()));
                            param_node.set_prop("type", Value::str(&*cp.typ.to_atom()));
                        }
                    }
                    param_node
                });
            }
            node.add_kid(params_node);
        }

        for at in &self.associated_types {
            let mut at_node = AutoNode::new("associated_type");
            at_node.set_prop("name", Value::str(at.name.as_str()));
            node.add_kid(at_node);
        }

        for method in &self.methods {
            node.add_kid(method.to_node());
        }

        node
    }
}

impl AtomWriter for SpecMethod {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        write!(f, "method(name(\"{}\"), params([", self.name)?;
        for (i, param) in self.params.iter().enumerate() {
            if i > 0 {
                write!(f, ", ")?;
            }
            write!(f, "{}", param.to_atom_str())?;
        }
        write!(f, "]), ret({}))", self.ret.to_atom_str())?;
        Ok(())
    }
}

impl ToAtom for SpecMethod {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl ToNode for SpecMethod {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("spec-method");
        node.set_prop("name", Value::str(self.name.as_str()));
        node.set_prop("return", Value::str(&*self.ret.to_atom()));

        let mut params_node = AutoNode::new("params");
        for param in &self.params {
            params_node.add_kid({
                let mut param_node = AutoNode::new("param");
                param_node.set_prop("name", Value::str(param.name.as_str()));
                param_node.set_prop("type", Value::str(&*param.ty.to_atom()));
                param_node
            });
        }
        node.add_kid(params_node);

        node
    }
}

impl AtomWriter for Store {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        // Output format: kind(name, type, expr) or kind(name, expr) for var
        let kind_name = match self.kind {
            StoreKind::Let => "let",
            StoreKind::Var => "var",
            StoreKind::Const => "const",
            StoreKind::Shared => "shared",
            StoreKind::Field => "field",
            StoreKind::CVar => "cvar",
        };

        write!(f, "{}({}", kind_name, self.name)?;

        if !matches!(self.ty, Type::Unknown) {
            write!(f, ", {}", self.ty.to_atom_str())?;
        }

        write!(f, ", {})", self.expr.to_atom_str())?;
        Ok(())
    }
}

impl ToNode for Store {
    fn to_node(&self) -> AutoNode {
        let node_name = match &self.kind {
            StoreKind::Let => "let",
            StoreKind::Var => "var",
            StoreKind::Const => "const",
            StoreKind::Shared => "shared",
            StoreKind::CVar => "cvar",
            StoreKind::Field => "field",
        };

        let mut node = AutoNode::new(node_name);
        node.set_prop("name", Value::str(self.name.as_str()));

        if !matches!(self.ty, Type::Unknown) {
            node.set_prop("type", Value::str(&*self.ty.to_atom()));
        }

        node.add_kid(self.expr.to_node()); // Changed from expr.to_atom().to_node()
        node
    }
}

impl ToAtom for Store {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl ToNode for Tag {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("tag");
        node.set_prop("name", Value::str(self.name.as_str()));

        // Add generic parameters if present
        if !self.generic_params.is_empty() {
            let params: Vec<String> = self
                .generic_params
                .iter()
                .map(|p| format!("{}", p))
                .collect();
            node.set_prop("generic_params", Value::str(params.join(", ").as_str()));
        }

        for field in &self.fields {
            node.add_kid(field.to_node());
        }

        for method in &self.methods {
            node.add_kid(method.to_node());
        }

        node
    }
}

impl AtomWriter for Tag {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        write!(f, "tag(name(\"{}\")", self.name)?;
        if !self.generic_params.is_empty() {
            write!(f, "<")?;
            for (i, param) in self.generic_params.iter().enumerate() {
                if i > 0 {
                    write!(f, ", ")?;
                }
                write!(f, "{}", param)?;
            }
            write!(f, ">")?;
        }
        write!(f, ") {{")?;
        for field in &self.fields {
            write!(f, " {}", field.to_atom_str())?;
        }
        write!(f, " }}")?;
        Ok(())
    }
}

impl ToAtom for Tag {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl AtomWriter for TagField {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        write!(
            f,
            "field(name(\"{}\"), type({}))",
            self.name,
            self.ty.to_atom_str()
        )?;
        Ok(())
    }
}

impl ToNode for TagField {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("field");
        node.set_prop("name", Value::str(self.name.as_str()));
        node.set_prop("type", Value::str(&*self.ty.to_atom()));
        node
    }
}

impl ToAtom for TagField {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl ToAtom for TaskAttr {
    fn to_atom(&self) -> AutoStr {
        self.to_string().into()
    }
}

impl AtomWriter for TaskAttr {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        write!(f, "{}", self)?;
        Ok(())
    }
}

impl ToNode for TaskAttr {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("attr");
        node.set_prop("kind", Value::str(self.to_string().as_str()));
        node
    }
}

impl AtomWriter for TaskDef {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        // Write annotations
        for attr in &self.attrs {
            write!(f, "#[{}] ", attr)?;
        }

        write!(f, "task {} {{", self.name)?;

        // Write state fields
        for (name, mutable, value) in &self.state {
            write!(f, "\n    {}", name)?;
            if *mutable {
                write!(f, " mut")?;
            }
            write!(f, " = {}", value.to_atom_str())?;
        }

        // Write lifecycle hooks
        if let Some(start) = &self.start_hook {
            write!(f, "\n\n    fn start() ! {}", start.body.to_atom_str())?;
        }

        if let Some(stop) = &self.stop_hook {
            write!(f, "\n    fn stop() ! {}", stop.body.to_atom_str())?;
        }

        // Write on block
        write!(f, "\n\n    on {{")?;
        // Phase 3: context parameter
        if let Some(ctx) = &self.on_block.context_param {
            write!(f, "({})", ctx)?;
        }
        // Phase 3: handlers with optional guard
        for (pattern, guard, body) in &self.on_block.handlers {
            write!(f, "\n        {}", pattern)?;
            if let Some(g) = guard {
                write!(f, " if {}", g.to_atom_str())?;
            }
            write!(f, " -> {}", body.to_atom_str())?;
        }
        if let Some(else_body) = &self.on_block.else_handler {
            write!(f, "\n        else -> {}", else_body.to_atom_str())?;
        }
        write!(f, "\n    }}")?;

        write!(f, "\n}}")?;
        Ok(())
    }
}

impl ToNode for TaskDef {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("task");
        node.set_prop("name", Value::str(self.name.as_str()));

        // Add attrs
        for attr in &self.attrs {
            node.add_kid(attr.to_node());
        }

        // Add state fields as children
        for (name, mutable, value) in &self.state {
            let mut state_node = AutoNode::new("state");
            state_node.set_prop("name", Value::str(name.as_str()));
            state_node.set_prop("mutable", Value::Bool(*mutable));
            state_node.set_prop("initial", Value::str(&*value.to_atom()));
            node.add_kid(state_node);
        }

        // Add lifecycle hooks
        if let Some(start) = &self.start_hook {
            node.add_kid(start.to_node());
        }

        if let Some(stop) = &self.stop_hook {
            node.add_kid(stop.to_node());
        }

        // Add on block
        node.add_kid(self.on_block.to_node());

        node
    }
}

impl ToAtom for TaskDef {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl AtomWriter for TaskOnBlock {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        // Phase 3: context parameter
        if let Some(ctx) = &self.context_param {
            write!(f, "({}) ", ctx)?;
        }

        write!(f, "{{")?;

        // Phase 3: handlers with optional guard
        for (pattern, guard, body) in &self.handlers {
            write!(f, "{} -> ", pattern)?;
            if let Some(g) = guard {
                write!(f, " if {} ", g.to_atom_str())?;
            }
            write!(f, " {}", body.to_atom_str())?;
        }

        if let Some(else_body) = &self.else_handler {
            write!(f, "else -> {}", else_body.to_atom_str())?;
        }

        write!(f, "}}")?;
        Ok(())
    }
}

impl ToNode for TaskOnBlock {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("on");

        // Phase 3: context parameter
        if let Some(ctx) = &self.context_param {
            node.set_prop("context_param", Value::str(ctx.as_str()));
        }

        // Phase 3: handlers with optional guard
        for (pattern, guard, body) in &self.handlers {
            let mut handler_node = AutoNode::new("handler");
            handler_node.set_prop("pattern", Value::str(pattern.to_string().as_str()));
            if let Some(g) = guard {
                handler_node.set_prop("guard", Value::str(g.to_atom().as_str()));
            }
            handler_node.add_kid(body.to_node());
            node.add_kid(handler_node);
        }

        if let Some(else_body) = &self.else_handler {
            let mut else_node = AutoNode::new("else");
            else_node.add_kid(else_body.to_node());
            node.add_kid(else_node);
        }

        node
    }
}

impl ToAtom for TaskOnBlock {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl AtomWriter for TaskMsgPattern {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        write!(f, "{}", self)?;
        Ok(())
    }
}

impl ToNode for TaskMsgPattern {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("pattern");

        match self {
            TaskMsgPattern::Simple(name) => {
                node.set_prop("kind", Value::str("simple"));
                node.set_prop("variant", Value::str(name.as_str()));
            }
            TaskMsgPattern::WithBindings { variant, bindings } => {
                node.set_prop("kind", Value::str("with_bindings"));
                node.set_prop("variant", Value::str(variant.as_str()));
                for (binding, _bty) in bindings {
                    let mut binding_node = AutoNode::new("binding");
                    binding_node.set_prop("name", Value::str(binding.as_str()));
                    node.add_kid(binding_node);
                }
            }
            TaskMsgPattern::Literal(v) => {
                node.set_prop("kind", Value::str("literal"));
                // Store the literal value based on type
                match v {
                    LiteralValue::String(s) => {
                        node.set_prop("literal_type", Value::str("string"));
                        node.set_prop("value", Value::str(s.as_str()));
                    }
                    LiteralValue::Int(n) => {
                        node.set_prop("literal_type", Value::str("int"));
                        node.set_prop("value", Value::Int(*n as i32));
                    }
                    LiteralValue::Uint(n) => {
                        node.set_prop("literal_type", Value::str("uint"));
                        node.set_prop("value", Value::Uint(*n as u32));
                    }
                    LiteralValue::Float(i, f) => {
                        node.set_prop("literal_type", Value::str("float"));
                        node.set_prop(
                            "value",
                            Value::Float((*i as f64 + *f as f64) / 1000000000.0),
                        );
                    }
                    LiteralValue::Bool(b) => {
                        node.set_prop("literal_type", Value::str("bool"));
                        node.set_prop("value", Value::Bool(*b));
                    }
                    LiteralValue::Char(c) => {
                        node.set_prop("literal_type", Value::str("char"));
                        node.set_prop("value", Value::Char(*c));
                    }
                }
            }
            TaskMsgPattern::TypeBinding { name, type_expr } => {
                node.set_prop("kind", Value::str("type_binding"));
                node.set_prop("binding_name", Value::str(name.as_str()));
                node.set_prop("type", Value::str(type_expr.unique_name().as_str()));
            }
        }

        node
    }
}

impl ToAtom for TaskMsgPattern {
    fn to_atom(&self) -> AutoStr {
        self.to_string().into()
    }
}

impl AtomWriter for Try {
    fn write_atom(&self, f: &mut impl std::io::Write) -> auto_val::AutoResult<()> {
        write!(f, "try {} catch ", self.body)?;
        if let Some(p) = &self.catch_param {
            write!(f, "({}) ", p)?;
        }
        write!(f, "{}", self.catch_body)?;
        if let Some(fb) = &self.finally_body {
            write!(f, " finally {}", fb)?;
        }
        Ok(())
    }
}

impl AtomWriter for TypeAlias {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        write!(f, "type_alias(name(\"{}\"), params([", self.name)?;
        for (i, p) in self.params.iter().enumerate() {
            if i > 0 {
                write!(f, ", ")?;
            }
            write!(f, "\"{}\"", p)?;
        }
        write!(f, "]), target({}))", self.target)?;
        Ok(())
    }
}

impl ToNode for TypeAlias {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("type_alias");
        node.set_prop("name", Value::str(self.name.as_str()));

        let params: Vec<Value> = self.params.iter().map(|p| Value::str(p.as_str())).collect();
        node.set_prop("params", Value::array_of(params));

        node.set_prop("target", self.target.to_node());
        node
    }
}

impl ToAtom for TypeAlias {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl ToNode for Type {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("type");
        node.set_prop("name", Value::str(self.unique_name().as_str()));
        node
    }
}

impl AtomWriter for Type {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        match self {
            Type::Byte => write!(f, "byte")?,
            Type::Int => write!(f, "int")?,
            Type::Uint => write!(f, "uint")?,
            Type::USize => write!(f, "usize")?,
            Type::I64 => write!(f, "i64")?,
            Type::U64 => write!(f, "u64")?,
            Type::Float => write!(f, "float")?,
            Type::Double => write!(f, "double")?,
            Type::Bool => write!(f, "bool")?,
            Type::Char => write!(f, "char")?,
            Type::StrFixed(_) => write!(f, "str")?,
            Type::CStrLit => write!(f, "cstr")?,
            Type::StrSlice => write!(f, "str")?,
            Type::StrOwned => write!(f, "String")?,
            Type::Array(array_type) => {
                write!(
                    f,
                    "array({}, {})",
                    array_type.elem.to_atom_str(),
                    array_type.len
                )?;
            }
            Type::RuntimeArray(rta) => {
                write!(
                    f,
                    "runtime_array({}, {})",
                    rta.elem.to_atom_str(),
                    rta.size_expr.to_atom_str()
                )?;
            }
            Type::List(elem) => {
                write!(f, "list({})", elem.to_atom_str())?;
            }
            Type::Map(k, v) => {
                write!(f, "map({}, {})", k.to_atom_str(), v.to_atom_str())?;
            }
            Type::Slice(slice_type) => {
                write!(f, "slice({})", slice_type.elem.to_atom_str())?;
            }
            Type::Ptr(ptr_type) => {
                write!(f, "ptr({})", ptr_type.of.borrow().to_atom_str())?;
            }
            Type::Reference(inner) => {
                // Plan 052
                write!(f, "ref({})", inner.to_atom_str())?;
            }
            Type::User(type_decl) => write!(f, "{}", type_decl.name)?,
            Type::Enum(enum_decl) => write!(f, "{}", enum_decl.borrow().name)?,
            Type::Spec(spec_decl) => write!(f, "spec {}", spec_decl.borrow().name)?,
            Type::Union(u) => write!(f, "{}", u.name)?,
            Type::Tag(t) => write!(f, "{}", t.borrow().name)?,
            Type::Linear(inner) => {
                write!(f, "linear({})", inner.to_atom_str())?;
            }
            Type::Variadic => write!(f, "...")?,
            Type::Fn(params, ret) => {
                // Format: fn(param1, param2) ret
                let param_str: Vec<String> = params.iter().map(|p| p.to_string()).collect();
                write!(f, "fn({}) {}", param_str.join(", "), ret.to_string())?
            }
            Type::Void => write!(f, "void")?,
            Type::Unknown => write!(f, "unknown")?,
            Type::CStruct(type_decl) => write!(f, "struct {}", type_decl.name)?,
            Type::Storage(storage) => match &storage.kind {
                StorageKind::Fixed { capacity } => {
                    write!(f, "Fixed<{}>", capacity)?;
                }
                StorageKind::Dynamic => write!(f, "Dynamic")?,
            },
            Type::GenericInstance(inst) => {
                write!(f, "{}", inst.base_name)?;
                if !inst.args.is_empty() {
                    write!(f, "<")?;
                    for (i, arg) in inst.args.iter().enumerate() {
                        if i > 0 {
                            write!(f, ", ")?;
                        }
                        write!(f, "{}", arg.to_atom_str())?;
                    }
                    write!(f, ">")?;
                }
            }
            Type::Option(inner) => {
                write!(f, "option({})", inner.to_atom_str())?;
            }
            Type::Result(inner) => {
                write!(f, "result({})", inner.to_atom_str())?;
            }
            Type::Handle { task_type } => {
                write!(f, "handle({})", task_type.to_atom_str())?;
            }
            Type::Rust(source) => {
                write!(f, "rust({})", source.full_path)?;
            }
            Type::Tuple(ts) => {
                write!(f, "tuple(")?;
                for (i, t) in ts.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{}", t.to_atom_str())?;
                }
                write!(f, ")")?;
            }
        }
        Ok(())
    }
}

impl ToAtom for Type {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl ToAtom for Key {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl AtomWriter for Key {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        match self {
            Key::NamedKey(name) => write!(f, "{}", name)?,
            Key::IntKey(i) => write!(f, "{}", i)?,
            Key::BoolKey(b) => write!(f, "{}", b)?,
            Key::StrKey(s) => write!(f, "\"{}\"", s)?,
        }
        Ok(())
    }
}

impl ToNode for Key {
    fn to_node(&self) -> AutoNode {
        match self {
            Key::NamedKey(name) => {
                let mut node = AutoNode::new("name");
                node.add_arg(auto_val::Arg::Pos(Value::Str(name.clone())));
                node
            }
            Key::IntKey(i) => {
                let mut node = AutoNode::new("int");
                node.add_arg(auto_val::Arg::Pos(Value::Int(*i)));
                node
            }
            Key::BoolKey(b) => {
                let mut node = AutoNode::new("bool");
                node.add_arg(auto_val::Arg::Pos(Value::Bool(*b)));
                node
            }
            Key::StrKey(s) => {
                let mut node = AutoNode::new("str");
                node.add_arg(auto_val::Arg::Pos(Value::Str(s.clone())));
                node
            }
        }
    }
}

impl ToAtom for Pair {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl ToNode for Pair {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("pair");
        node.add_kid(self.key.to_node());
        node.add_kid(self.value.to_node());
        node
    }
}

impl AtomWriter for Member {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        write!(f, "member({}, {}", self.name, self.ty.to_atom_str())?;
        if let Some(value) = &self.value {
            write!(f, ", {}", value.to_atom_str())?;
        }
        write!(f, ")")?;
        Ok(())
    }
}

impl ToNode for Member {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("member");
        node.set_prop("name", Value::str(self.name.as_str()));
        node.set_prop("type", Value::str(&*self.ty.to_atom()));
        if let Some(value) = &self.value {
            node.set_prop("value", Value::str(&*value.to_atom()));
        }
        node
    }
}

impl ToAtom for Member {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl AtomWriter for TypeDecl {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        write!(f, "type {} {{", self.name)?;

        for (i, member) in self.members.iter().enumerate() {
            write!(f, " {}", member.to_atom_str())?;
            if i < self.members.len() - 1 || !self.methods.is_empty() {
                write!(f, ";")?;
            }
        }

        // Add methods if present
        for (i, method) in self.methods.iter().enumerate() {
            write!(f, " {}", method.to_atom_str())?;
            if i < self.methods.len() - 1 {
                write!(f, ";")?;
            }
        }

        write!(f, " }}")?;
        Ok(())
    }
}

impl ToNode for TypeDecl {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("type-decl");
        node.set_prop("name", Value::str(self.name.as_str()));
        node.set_prop(
            "kind",
            Value::str(match &self.kind {
                TypeDeclKind::UserType => "user",
                TypeDeclKind::CType => "c",
            }),
        );

        if !self.has.is_empty() {
            let has_types: Vec<Value> =
                self.has.iter().map(|t| Value::str(&*t.to_atom())).collect();
            node.set_prop("has", Value::array(auto_val::Array::from_vec(has_types)));
        }

        for member in &self.members {
            node.add_kid(member.to_node());
        }

        for method in &self.methods {
            node.add_kid(method.to_node());
        }

        node
    }
}

impl ToAtom for TypeDecl {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl ToNode for Union {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("union");
        node.set_prop("name", Value::str(self.name.as_str()));

        for field in &self.fields {
            node.add_kid(field.to_node());
        }

        node
    }
}

impl AtomWriter for Union {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        write!(f, "union(name(\"{}\")) {{", self.name)?;
        for field in &self.fields {
            write!(f, " {}", field.to_atom_str())?;
        }
        write!(f, " }}")?;
        Ok(())
    }
}

impl ToAtom for Union {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl AtomWriter for UnionField {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        write!(
            f,
            "field(name(\"{}\"), type({}))",
            self.name,
            self.ty.to_atom_str()
        )?;
        Ok(())
    }
}

impl ToNode for UnionField {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("field");
        node.set_prop("name", Value::str(self.name.as_str()));
        node.set_prop("type", Value::str(&*self.ty.to_atom()));
        node
    }
}

impl ToAtom for UnionField {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl ToNode for Use {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("use");

        // Only set kind property if not Auto (default)
        match self.kind {
            UseKind::C => node.set_prop("kind", Value::str("c")),
            UseKind::Rust => node.set_prop("kind", Value::str("rust")),
            UseKind::Py => node.set_prop("kind", Value::str("py")),
            UseKind::Auto => {} // Default, omit
        }

        // Plan 131: Include module_path if present
        if let Some(ref mp) = self.module_path {
            node.set_prop("module_path", Value::str(mp.display().as_str()));
        } else if !self.paths.is_empty() {
            let path_str = self.paths.join(".");
            node.set_prop("path", Value::str(path_str.as_str()));
        }

        if !self.items.is_empty() {
            let items: Vec<Value> = self.items.iter().map(|s| Value::str(s.as_str())).collect();
            node.add_arg(AutoValArg::Pos(Value::array(Array::from_vec(items))));
        }

        node
    }
}

impl AtomWriter for Use {
    fn write_atom(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        write!(f, "use(")?;
        match self.kind {
            UseKind::C => write!(f, "kind(\"c\"), ")?,
            UseKind::Rust => write!(f, "kind(\"rust\"), ")?,
            UseKind::Py => write!(f, "kind(\"py\"), ")?,
            UseKind::Auto => {}
        }
        // Plan 131: Include module_path if present
        if let Some(ref mp) = self.module_path {
            write!(f, "module_path(\"{}\")", mp.display())?;
        } else if !self.paths.is_empty() {
            write!(f, "path(\"{}\")", self.paths.join("."))?;
        }
        if !self.items.is_empty() {
            if self.module_path.is_some() || !self.paths.is_empty() {
                write!(f, ", ")?;
            }
            write!(f, "items([{}])", self.items.join(", "))?;
        }
        write!(f, ")")?;
        Ok(())
    }
}

impl ToAtom for Use {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl AtomWriter for Pair {
    fn write_atom(&self, f: &mut impl io::Write) -> AutoResult<()> {
        write!(
            f,
            "pair({}, {})",
            self.key.to_atom_str(),
            self.value.to_atom_str()
        )?;
        Ok(())
    }
}

impl AtomWriter for Expr {
    fn write_atom(&self, f: &mut impl io::Write) -> AutoResult<()> {
        match self {
            Expr::Int(i) => write!(f, "{}", i)?,
            Expr::Uint(u) => write!(f, "{}", u)?,
            Expr::Float(fl, _) => write!(f, "{}", fl)?,
            Expr::Bool(b) => write!(f, "{}", b)?,
            Expr::Char(c) => write!(f, "{}", c)?,
            Expr::Str(s) => write!(f, "\"{}\"", s)?,
            Expr::Ident(n) => write!(f, "{}", n)?,
            Expr::Ref(n) => write!(f, "ref({})", n)?,
            Expr::Bina(l, op, r) => {
                // Special case for dot operator (field access): output as "bina(left, right)"
                if *op == auto_val::Op::Dot {
                    write!(f, "bina({}, {})", l.to_atom_str(), r.to_atom_str())?;
                } else if *op == auto_val::Op::Asn {
                    // Assignment: output as "asn left right" not "bina(asn, left, right)"
                    write!(f, "asn {} {}", l.to_atom_str(), r.to_atom_str())?;
                } else {
                    let op_str = match op {
                        auto_val::Op::Add => "+",
                        auto_val::Op::Sub => "-",
                        auto_val::Op::Mul => "*",
                        auto_val::Op::Div => "/",
                        auto_val::Op::Eq => "==",
                        auto_val::Op::Neq => "!=",
                        auto_val::Op::Lt => "<",
                        auto_val::Op::Le => "<=",
                        auto_val::Op::Gt => ">",
                        auto_val::Op::Ge => ">=",
                        auto_val::Op::AddEq => "+=",
                        auto_val::Op::SubEq => "-=",
                        auto_val::Op::MulEq => "*=",
                        auto_val::Op::DivEq => "/=",
                        auto_val::Op::Range => "..",
                        auto_val::Op::RangeEq => "..=",
                        _ => "?",
                    };
                    write!(
                        f,
                        "bina({}, {}, {})",
                        op_str,
                        l.to_atom_str(),
                        r.to_atom_str()
                    )?;
                }
            }
            Expr::Unary(op, e) => {
                let op_str = match op {
                    auto_val::Op::Not => "!",
                    auto_val::Op::Sub => "-",
                    auto_val::Op::Mul => "*",
                    auto_val::Op::Add => "&",
                    _ => "?",
                };
                write!(f, "una({}, {})", op_str, e.to_atom_str())?;
            }
            Expr::Array(elems) => {
                // Delegate to Vec<Expr> AtomWriter which outputs [elem1, elem2, ...]
                write!(f, "{}", elems.to_atom_str())?;
            }
            Expr::Pair(pair) => {
                write!(f, "pair({}, ", pair.key.to_atom_str())?;
                pair.value.write_atom(f)?;
                write!(f, ")")?;
            }
            Expr::Object(pairs) => {
                write!(f, "obj {{")?;
                for (i, pair) in pairs.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    } else {
                        write!(f, " ")?;
                    }
                    write!(
                        f,
                        "pair({}, {})",
                        pair.key.to_atom_str(),
                        pair.value.to_atom_str()
                    )?;
                }
                write!(f, " }}")?;
            }
            Expr::FStr(fstr) => fstr.write_atom(f)?,
            Expr::Index(array, index) => {
                // Check if this is a slice expression (index with range or range with step)
                match &**index {
                    Expr::Range(range) => {
                        // Check if end is a Range (step syntax: arr[0..10..2] → Range(0, Range(10, 2)))
                        if let Expr::Range(inner_range) = &*range.end {
                            let start_str = match &*range.start {
                                Expr::Int(i) => i.to_string(),
                                Expr::Nil => "0".to_string(),
                                _ => range.start.to_atom_str().to_string(),
                            };
                            let end_str = match &*inner_range.start {
                                Expr::Int(i) => i.to_string(),
                                _ => inner_range.start.to_atom_str().to_string(),
                            };
                            let step_str = match &*inner_range.end {
                                Expr::Int(i) => i.to_string(),
                                _ => inner_range.end.to_atom_str().to_string(),
                            };
                            write!(
                                f,
                                "slice({}, {}, {}, {})",
                                array.to_atom_str(),
                                start_str,
                                end_str,
                                step_str
                            )?;
                        } else if let Expr::Range(inner_range) = &*range.start {
                            // Old format: Range(Range(0, 10), 2) — step in start
                            let start_str = match &*inner_range.start {
                                Expr::Int(i) => i.to_string(),
                                _ => inner_range.start.to_atom_str().to_string(),
                            };
                            let end_str = match &*inner_range.end {
                                Expr::Int(i) => i.to_string(),
                                _ => inner_range.end.to_atom_str().to_string(),
                            };
                            let step_str = match &*range.end {
                                Expr::Int(i) => i.to_string(),
                                _ => range.end.to_atom_str().to_string(),
                            };
                            write!(
                                f,
                                "slice({}, {}, {}, {})",
                                array.to_atom_str(),
                                start_str,
                                end_str,
                                step_str
                            )?;
                        } else {
                            // Simple slice: arr[0..10] or arr[..5] or arr[5..]
                            let start_str = match &*range.start {
                                Expr::Nil => "0".to_string(),
                                Expr::Int(i) => i.to_string(),
                                _ => range.start.to_atom_str().to_string(),
                            };
                            let end_str = match &*range.end {
                                Expr::Nil => "len".to_string(),
                                Expr::Int(i) => i.to_string(),
                                _ => range.end.to_atom_str().to_string(),
                            };
                            write!(
                                f,
                                "slice({}, {}, {})",
                                array.to_atom_str(),
                                start_str,
                                end_str
                            )?;
                        }
                    }
                    _ => {
                        write!(f, "index({}, {})", array.to_atom_str(), index.to_atom_str())?;
                    }
                }
            }
            Expr::Lambda(lambda) => lambda.write_atom(f)?,
            Expr::Closure(closure) => closure.write_atom(f)?,
            Expr::Call(call) => call.write_atom(f)?,
            Expr::Node(node) => node.write_atom(f)?,
            Expr::Block(body) => body.write_atom(f)?,
            Expr::Range(range) => range.write_atom(f)?,
            _ => write!(f, "{}", self)?,
        }
        Ok(())
    }
}

impl ToAtom for Expr {
    fn to_atom(&self) -> AutoStr {
        // Use the ToAtomStr helper trait for cleaner implementation
        self.to_atom_str()
    }
}

impl ToNode for Expr {
    fn to_node(&self) -> AutoNode {
        match self {
            Expr::Byte(b) => {
                let mut node = AutoNode::new("byte");
                node.add_arg(auto_val::Arg::Pos(Value::Int(*b as i32)));
                node
            }
            Expr::Int(i) => {
                let mut node = AutoNode::new("int");
                node.add_arg(auto_val::Arg::Pos(Value::Int(*i)));
                node
            }
            Expr::Uint(u) => {
                let mut node = AutoNode::new("uint");
                node.add_arg(auto_val::Arg::Pos(Value::Uint(*u)));
                node
            }
            Expr::I8(i) => {
                let mut node = AutoNode::new("i8");
                node.add_arg(auto_val::Arg::Pos(Value::Int(*i as i32)));
                node
            }
            Expr::U8(u) => {
                let mut node = AutoNode::new("u8");
                node.add_arg(auto_val::Arg::Pos(Value::Int(*u as i32)));
                node
            }
            Expr::I64(i) => {
                let mut node = AutoNode::new("i64");
                node.add_arg(auto_val::Arg::Pos(Value::Int(*i as i32)));
                node
            }
            Expr::U64(u) => {
                let mut node = AutoNode::new("u64");
                // For u64 values that don't fit in i32, we need to handle them specially
                node.add_arg(auto_val::Arg::Pos(Value::Uint(*u as u32)));
                node
            }
            Expr::Float(v, _) => {
                let mut node = AutoNode::new("float");
                node.add_arg(auto_val::Arg::Pos(Value::Double(*v)));
                node
            }
            Expr::Double(v, _) => {
                let mut node = AutoNode::new("double");
                node.add_arg(auto_val::Arg::Pos(Value::Double(*v)));
                node
            }
            Expr::Bool(b) => {
                let mut node = AutoNode::new("bool");
                node.add_arg(auto_val::Arg::Pos(Value::Bool(*b)));
                node
            }
            Expr::Char(c) => {
                let mut node = AutoNode::new("char");
                node.add_arg(auto_val::Arg::Pos(Value::Int(*c as i32)));
                node
            }
            Expr::Str(s) => {
                let mut node = AutoNode::new("str");
                node.add_arg(auto_val::Arg::Pos(Value::Str(s.clone())));
                node
            }
            Expr::CStr(s) => {
                let mut node = AutoNode::new("cstr");
                node.add_arg(auto_val::Arg::Pos(Value::Str(s.clone())));
                node
            }
            Expr::Ident(n) => {
                let mut node = AutoNode::new("name");
                node.add_arg(auto_val::Arg::Pos(Value::Str(n.clone())));
                node
            }
            Expr::Ref(n) => {
                let mut node = AutoNode::new("ref");
                node.add_arg(auto_val::Arg::Pos(Value::Str(n.clone())));
                node
            }
            Expr::View(e) => {
                let mut node = AutoNode::new("view");
                node.add_kid(e.to_node());
                node
            }
            Expr::Mut(e) => {
                let mut node = AutoNode::new("mut");
                node.add_kid(e.to_node());
                node
            }
            Expr::Move(e) => {
                let mut node = AutoNode::new("move");
                node.add_kid(e.to_node());
                node
            }
            Expr::Take(e) => {
                let mut node = AutoNode::new("take");
                node.add_kid(e.to_node());
                node
            }
            Expr::Bina(l, op, r) => {
                let mut node = AutoNode::new("bina");
                node.add_kid(l.to_node());
                node.add_arg(auto_val::Arg::Pos(Value::str(&*op.repr())));
                node.add_kid(r.to_node());
                node
            }
            Expr::Unary(op, e) => {
                let mut node = AutoNode::new("una");
                node.add_arg(auto_val::Arg::Pos(Value::str(&*op.repr())));
                node.add_kid(e.to_node());
                node
            }
            Expr::Array(elems) => {
                let mut node = AutoNode::new("array");
                for elem in elems {
                    node.add_kid(elem.to_node());
                }
                node
            }
            Expr::Pair(pair) => pair.to_node(),
            Expr::Object(pairs) => {
                let mut node = AutoNode::new("object");
                for pair in pairs {
                    node.add_kid(pair.to_node());
                }
                node
            }
            Expr::Block(body) => body.to_node(),
            Expr::If(if_) => if_.to_node(),
            Expr::Call(call) => call.to_node(),
            Expr::Node(node) => node.to_node(),
            Expr::Index(array, index) => {
                let mut node = AutoNode::new("index");
                node.add_kid(array.to_node());
                node.add_kid(index.to_node());
                node
            }
            Expr::Lambda(lambda) => lambda.to_node(),
            Expr::Closure(closure) => closure.to_node(),
            Expr::FStr(fstr) => fstr.to_node(),
            Expr::Grid(grid) => grid.to_node(),
            Expr::Cover(cover) => cover.to_node(),
            Expr::Uncover(uncover) => uncover.to_node(),
            // Plan 120: Option/Result patterns for is statement
            Expr::OptionPattern(cover) => cover.to_node(),
            Expr::ResultPattern(cover) => cover.to_node(),
            Expr::OptionUncover(uncover) => uncover.to_node(),
            Expr::ResultUncover(uncover) => uncover.to_node(),
            // Plan 165: Struct destructuring pattern
            Expr::StructPattern(sc) => sc.to_node(),
            Expr::GenName(name) => {
                let mut node = AutoNode::new("gen-name");
                node.add_arg(auto_val::Arg::Pos(Value::Str(name.clone())));
                node
            }
            Expr::Hold(hold) => {
                let mut node = AutoNode::new("hold");
                node.add_kid(hold.path.to_node());
                node.add_arg(auto_val::Arg::Pos(Value::Str(hold.name.clone())));
                node.add_kid(hold.body.to_node());
                node
            }
            Expr::Nil => AutoNode::new("nil"),
            Expr::Null => AutoNode::new("null"),
            Expr::Range(r) => r.to_node(),
            Expr::NullCoalesce(l, r) => {
                let mut node = AutoNode::new("??");
                node.add_kid(l.to_node());
                node.add_kid(r.to_node());
                node
            }
            Expr::ErrorPropagate(e) => {
                let mut node = AutoNode::new("?.");
                node.add_kid(e.to_node());
                node
            }
            Expr::Cast { expr, target_type } => {
                let mut node = AutoNode::new("as");
                node.add_kid(expr.to_node());
                node.add_arg(auto_val::Arg::Pos(Value::str(format!("{:?}", target_type))));
                node
            }
            Expr::To { expr, target_type } => {
                let mut node = AutoNode::new("to");
                node.add_kid(expr.to_node());
                node.add_arg(auto_val::Arg::Pos(Value::str(format!("{:?}", target_type))));
                node
            }
            Expr::TupleDestruct { names, expr } => {
                let mut node = AutoNode::new("tuple_destruct");
                for n in names {
                    node.add_arg(auto_val::Arg::Pos(Value::str(n.as_str())));
                }
                node.add_kid(expr.to_node());
                node
            }
            Expr::Dot(object, field) => {
                let mut node = AutoNode::new("dot");
                node.add_kid(object.to_node());
                node.add_arg(auto_val::Arg::Pos(Value::str(field.as_str())));
                node
            }
            // Plan 105: Router navigation
            Expr::NavCall { path, params } => {
                let mut node = AutoNode::new("nav");
                node.add_kid(path.to_node());
                for pair in params {
                    node.add_kid(pair.to_node());
                }
                node
            }
            // Plan 120: Option and Result constructors
            Expr::Some(e) => {
                let mut node = AutoNode::new("Some");
                node.add_kid(e.to_node());
                node
            }
            Expr::None => AutoNode::new("None"),
            Expr::Ok(e) => {
                let mut node = AutoNode::new("Ok");
                node.add_kid(e.to_node());
                node
            }
            Expr::Err(e) => {
                let mut node = AutoNode::new("Err");
                node.add_kid(e.to_node());
                node
            }
            // Plan 6B-4.14: Smart pointer constructors
            Expr::BoxExpr(e) => {
                let mut node = AutoNode::new("Box");
                node.add_kid(e.to_node());
                node
            }
            Expr::ArcExpr(e) => {
                let mut node = AutoNode::new("Arc");
                node.add_kid(e.to_node());
                node
            }
            // Plan 124: Async/Future/Await
            Expr::AsyncBlock { body, return_type } => {
                let mut node = AutoNode::new("async");
                if let Some(ty) = return_type {
                    node.set_prop("return_type", Value::Str(ty.to_string().into()));
                }
                for stmt in &body.stmts {
                    node.add_kid(stmt.to_node());
                }
                node
            }
            Expr::Await { expr, .. } => {
                let mut node = AutoNode::new("await");
                node.add_kid(expr.to_node());
                node
            }
            // Plan 126: .go postfix operator for spawning background tasks
            Expr::Go { expr } => {
                let mut node = AutoNode::new("go");
                node.add_kid(expr.to_node());
                node
            }
            // Plan 321: yield expression
            Expr::Yield(expr) => {
                let mut node = AutoNode::new("yield");
                node.add_kid(expr.to_node());
                node
            }
            // Plan 095: Compile-time expression #{ expr }
            Expr::Tuple(elems) => {
                let mut node = AutoNode::new("tuple");
                for elem in elems {
                    node.add_kid(elem.to_node());
                }
                node
            }
            Expr::Is(is) => {
                let mut node = AutoNode::new("is-expr");
                node.add_kid(is.target.to_node());
                node
            }
        }
    }
}

impl ToNode for Stmt {
    fn to_node(&self) -> AutoNode {
        match self {
            Stmt::Expr(expr) => expr.to_node(), // Changed from expr.to_atom().to_node()
            Stmt::If(if_) => if_.to_node(),
            Stmt::For(for_) => for_.to_node(),
            Stmt::Is(is) => is.to_node(),
            Stmt::Store(store) => store.to_node(),
            Stmt::Block(body) => body.to_node(),
            Stmt::Fn(fn_) => fn_.to_node(),
            Stmt::EnumDecl(enum_decl) => enum_decl.to_node(),
            Stmt::TypeDecl(type_decl) => type_decl.to_node(),
            Stmt::Union(union) => union.to_node(),
            Stmt::Tag(tag) => tag.to_node(),
            Stmt::SpecDecl(spec_decl) => spec_decl.to_node(),
            Stmt::Node(node) => node.to_node(),
            Stmt::Use(use_) => use_.to_node(),
            Stmt::OnEvents(on_events) => on_events.to_node(),
            Stmt::Comment(comment) => {
                let mut node = AutoNode::new("comment");
                node.add_arg(auto_val::Arg::Pos(Value::str(comment.as_str())));
                node
            }
            Stmt::Alias(alias) => alias.to_node(),
            Stmt::TypeAlias(type_alias) => type_alias.to_node(),
            Stmt::EmptyLine(n) => {
                let mut node = AutoNode::new("nl");
                node.set_prop("count", Value::Int(*n as i32));
                node
            }
            Stmt::Break => AutoNode::new("break"),
            Stmt::Continue => AutoNode::new("continue"),
            Stmt::Return(_) => AutoNode::new("return"),
            Stmt::Ext(ext) => ext.to_node(),
            Stmt::Dep(dep) => dep.to_node(),
            Stmt::Try(_) => AutoNode::new("try"),
            // Plan 306: Godot scene declaration
            Stmt::SceneDecl(scene) => {
                let mut node = AutoNode::new("scene");
                node.add_arg(auto_val::Arg::Pos(Value::str(scene.name.as_str())));
                node.set_prop("type", Value::str(scene.node_type.as_str()));
                node
            }
            // Plan 121: Task/Msg system
            Stmt::TaskDef(task) => task.to_node(),
            // Plan 124 Phase 2.3: reply statement for ask/reply RPC
            Stmt::Reply(expr) => {
                let mut node = AutoNode::new("reply");
                node.add_arg(auto_val::Arg::Pos(Value::node(expr.to_node())));
                node
            }
            // Plan 095: Compile-time execution
            Stmt::HashIf(hash_if) => hash_if.to_node(),

            Stmt::MacroCall(macro_call) => macro_call.to_node(),
        }
    }
}

impl AtomWriter for Stmt {
    fn write_atom(&self, f: &mut impl io::Write) -> AutoResult<()> {
        // Delegate to each variant's to_atom_str
        write!(f, "{}", self.to_atom())?;
        Ok(())
    }
}

impl ToAtom for Stmt {
    fn to_atom(&self) -> AutoStr {
        match self {
            Stmt::Expr(expr) => expr.to_atom(),
            Stmt::If(if_) => if_.to_atom(),
            Stmt::For(for_) => for_.to_atom(),
            Stmt::Is(is) => is.to_atom(),
            Stmt::Store(store) => store.to_atom(),
            Stmt::Block(body) => body.to_atom(),
            Stmt::Fn(fn_) => fn_.to_atom(),
            Stmt::EnumDecl(enum_decl) => enum_decl.to_atom(),
            Stmt::TypeDecl(type_decl) => type_decl.to_atom(),
            Stmt::Union(union) => union.to_atom(),
            Stmt::Tag(tag) => tag.to_atom(),
            Stmt::SpecDecl(spec_decl) => spec_decl.to_atom(),
            Stmt::Node(node) => node.to_atom(),
            Stmt::Use(use_) => use_.to_atom(),
            Stmt::OnEvents(on_events) => on_events.to_atom(),
            Stmt::Comment(comment) => comment.clone(),
            Stmt::Alias(alias) => alias.to_atom(),
            Stmt::TypeAlias(type_alias) => type_alias.to_atom(),
            Stmt::EmptyLine(n) => format!("(nl (count {}))", n).into(),
            Stmt::Break => "(break)".into(),
            Stmt::Continue => "(continue)".into(),
            Stmt::Return(expr) => format!("(return {})", expr.to_atom()).into(),
            Stmt::Ext(ext) => ext.to_atom(),
            Stmt::Dep(dep) => dep.to_atom(),
            Stmt::Try(_) => "(try)".into(),
            // Plan 306: Godot scene declaration
            Stmt::SceneDecl(scene) => {
                format!("(scene {} : {})", scene.name, scene.node_type).into()
            }
            // Plan 121: Task/Msg system
            Stmt::TaskDef(task) => task.to_atom(),
            // Plan 124 Phase 2.3: reply statement for ask/reply RPC
            Stmt::Reply(expr) => format!("(reply {})", expr.to_atom()).into(),
            // Plan 095: Compile-time execution
            Stmt::HashIf(hash_if) => hash_if.to_atom_str(),

            Stmt::MacroCall(macro_call) => macro_call.to_atom_str(),
        }
    }
}

impl ToNode for Code {
    fn to_node(&self) -> AutoNode {
        let mut node = AutoNode::new("code");
        for stmt in &self.stmts {
            node.add_kid(stmt.to_node()); // Changed from stmt.to_atom().to_node()
        }
        node
    }
}

impl AtomWriter for Code {
    fn write_atom(&self, f: &mut impl io::Write) -> AutoResult<()> {
        write!(f, "(code")?;
        for stmt in &self.stmts {
            write!(f, " {}", stmt.to_atom_str())?;
        }
        write!(f, ")")?;
        Ok(())
    }
}

impl ToAtom for Code {
    fn to_atom(&self) -> AutoStr {
        self.to_atom_str()
    }
}

impl<T: AtomWriter> AtomWriter for Vec<T> {
    fn write_atom(&self, f: &mut impl io::Write) -> AutoResult<()> {
        write!(f, "array(")?;
        for (i, elem) in self.iter().enumerate() {
            elem.write_atom(f)?;
            if i < self.len() - 1 {
                write!(f, ", ")?;
            }
        }
        write!(f, ")")?;
        Ok(())
    }
}

impl ToAtom for Ext {
    fn to_atom(&self) -> AutoStr {
        // Use the Display representation as atom format
        self.to_string().into()
    }
}

impl Body {
    pub fn write_statements(&self, f: &mut impl io::Write) -> auto_val::AutoResult<()> {
        let non_void_stmts: Vec<&Stmt> = self
            .stmts
            .iter()
            .filter(|stmt| {
                // Filter out void expressions (used as return statements for void functions)
                let atom_str = stmt.to_atom_str();
                !matches!(atom_str.as_str(), "(nil)" | "(null)" | "void")
            })
            .collect();

        for (i, stmt) in non_void_stmts.iter().enumerate() {
            write!(f, "{}", stmt.to_atom_str())?;
            if i < non_void_stmts.len() - 1 {
                write!(f, "; ")?;
            }
        }
        Ok(())
    }
}
