use crate::ast::{
    ActionsBlock, ExtImport, ModelBlock, MsgDecl, StoreDecl, StyleRecipeDecl, ViewBlock,
    ViewFragmentDecl, WidgetDecl,
};
use crate::port::{DomainCode, DomainStmt};
use std::fmt;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum UiStmt {
    WidgetDecl(WidgetDecl),
    StoreDecl(StoreDecl),
    ActionsDecl(ActionsBlock),
    ViewFragmentDecl(ViewFragmentDecl),
    StyleRecipeDecl(StyleRecipeDecl),
    ThemeDataDecl(crate::ast::ThemeDataDecl),
    MsgDecl(MsgDecl),
    ModelBlock(ModelBlock),
    ViewBlock(ViewBlock),
    UseWeb(Vec<ExtImport>),
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct UiCode(pub DomainCode<UiStmt>);

impl UiCode {
    pub fn new(items: Vec<DomainStmt<UiStmt>>) -> Self {
        Self(DomainCode {
            items,
            source_lines: Vec::new(),
            file_attrs: Vec::new(),
        })
    }

    pub fn from_domain(stmts: Vec<UiStmt>) -> Self {
        Self::new(stmts.into_iter().map(DomainStmt::Domain).collect())
    }

    pub fn from_core(stmts: Vec<crate::ir::Stmt>) -> Self {
        Self::new(stmts.into_iter().map(DomainStmt::Core).collect())
    }

    pub fn items(&self) -> &[DomainStmt<UiStmt>] {
        &self.0.items
    }

    pub fn core_stmts(&self) -> impl Iterator<Item = &crate::ir::Stmt> {
        self.0.items.iter().filter_map(|item| match item {
            DomainStmt::Core(stmt) => Some(stmt),
            DomainStmt::Domain(_) => None,
        })
    }

    pub fn domain_stmts(&self) -> impl Iterator<Item = &UiStmt> {
        self.0.items.iter().filter_map(|item| match item {
            DomainStmt::Domain(stmt) => Some(stmt),
            DomainStmt::Core(_) => None,
        })
    }
}

impl fmt::Display for UiStmt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WidgetDecl(widget) => write!(f, "(widget {})", widget.name),
            Self::StoreDecl(store) => write!(f, "(store {})", store.name),
            Self::ActionsDecl(_) => write!(f, "(actions)"),
            Self::ViewFragmentDecl(fragment) => write!(f, "(view fn {})", fragment.name),
            Self::StyleRecipeDecl(recipe) => write!(f, "(style-recipe {})", recipe.name),
            Self::ThemeDataDecl(theme) => write!(f, "(theme {})", theme.name),
            Self::MsgDecl(msg) => write!(f, "(msg {} variants)", msg.variants.len()),
            Self::ModelBlock(model) => write!(f, "(model {} fields)", model.fields.len()),
            Self::ViewBlock(_) => write!(f, "(view)"),
            Self::UseWeb(entries) => write!(
                f,
                "use.web ({} web import{})",
                entries.len(),
                if entries.len() == 1 { "" } else { "s" }
            ),
        }
    }
}
