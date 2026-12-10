use super::{Name, Type};
use crate::ir::GenericParam;
use auto_val::AutoStr;
use std::{fmt, io as stdio};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Tag {
    pub name: Name,
    pub generic_params: Vec<GenericParam>, // Generic parameters (Plan 052: type + const)
    pub fields: Vec<TagField>,
    pub methods: Vec<super::Fn>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TagField {
    pub name: Name,
    pub ty: Type,
}

impl Tag {
    pub fn new(name: Name, fields: Vec<TagField>) -> Self {
        Self {
            name,
            generic_params: Vec::new(),
            fields,
            methods: Vec::new(),
        }
    }

    pub fn enum_name(&self, field_name: &str) -> AutoStr {
        format!("{}_{}", self.name.to_uppercase(), field_name.to_uppercase()).into()
    }

    pub fn has_field(&self, name: &Name) -> bool {
        self.fields.iter().any(|f| f.name == *name)
    }

    pub fn get_field_type(&self, name: &Name) -> Type {
        self.fields
            .iter()
            .find(|f| f.name == *name)
            .map(|f| f.ty.clone())
            .unwrap_or(Type::Unknown)
    }
}

impl fmt::Display for Tag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "tag {}", self.name)?;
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
        write!(f, " {{")?;
        for field in &self.fields {
            write!(f, "\n    {}", field)?;
        }
        write!(f, "\n}}")
    }
}

impl fmt::Display for TagField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.name, self.ty)
    }
}

// and implementations

use auto_val::{Node as AutoNode, Value};






