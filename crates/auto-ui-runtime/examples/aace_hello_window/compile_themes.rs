//! Build tool: parse and expand the selected theme package once, before linking.
mod palette;
use auto_ui_compiler::design_tokens::theme_tree::{collect_named_themes, compose_mode, Tree};
use palette::{Palettes, Token};
use std::{fs, path::PathBuf};

fn pack(value: Tree) -> Result<Token, String> {
    Ok(match value {
        Tree::Str(s) => Token::Str(s),
        Tree::Num(n) if n.is_finite() => Token::Num(n),
        Tree::Num(_) => return Err("non-finite theme value".into()),
        Tree::Bool(b) => Token::Bool(b),
        Tree::Ref(path) => Token::Ref(path),
        Tree::Object(items) => Token::Object(
            items
                .into_iter()
                .map(|(key, item)| pack(item).map(|value| (key, value)))
                .collect::<Result<_, _>>()?,
        ),
        Tree::Array(items) => Token::Array(items.into_iter().map(pack).collect::<Result<_, _>>()?),
        Tree::Extend(_) => return Err("unresolved theme extension".into()),
    })
}

fn main() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let source = PathBuf::from(args.next().ok_or("missing theme source")?);
    let dest = PathBuf::from(args.next().ok_or("missing palette destination")?);
    let text = fs::read_to_string(&source).map_err(|e| e.to_string())?;
    let trees = collect_named_themes(&source, &text).map_err(|e| e.to_string())?;
    if trees.is_empty() {
        return Err("theme package contains no named themes".into());
    }
    let mut packed = Palettes::new();
    for (name, tree) in trees {
        for dark in [false, true] {
            compose_mode(&tree, dark).map_err(|e| e.to_string())?;
        }
        packed.insert(name, pack(tree.raw)?);
    }
    let bytes = serde_json::to_vec(&packed).map_err(|e| e.to_string())?;
    fs::write(dest, bytes).map_err(|e| e.to_string())
}
