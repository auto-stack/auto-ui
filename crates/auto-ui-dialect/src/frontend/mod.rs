//! Self-contained UI/Auto frontend (PLAN-1320).

pub mod infer;
pub mod lexer;
pub mod parser;
pub mod parser_bridge;
pub mod parser_helpers;
mod scene_grammar;
pub mod scope;
pub mod scope_manager;
pub mod symbols;
pub mod trait_checker;
pub mod type_registry;
pub mod types;

pub use parser::Parser as UiParser;

use crate::{UiCode, UiDialect};
use auto_diagnostics::error::AutoResult;
use auto_host_runtime::session::CompilerSession;

pub fn parse_ui_code(src: &str) -> AutoResult<UiCode> {
    parse_ui_code_with_session(src, CompilerSession::ui())
}

pub fn parse_ui_code_with_session(src: &str, session: CompilerSession) -> AutoResult<UiCode> {
    let mut parser = UiParser::from(src).with_session(session);
    parser.parse_domain(&UiDialect).map(UiCode)
}

pub fn parse_core_code(src: &str) -> AutoResult<crate::ir::Code> {
    let mut parser = UiParser::from(src);
    parser.parse()
}
