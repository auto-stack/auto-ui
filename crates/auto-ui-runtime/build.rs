// Only a host built with an explicit language distribution embeds assets.
use std::{env, fs, path::PathBuf};
fn main() {
    println!("cargo:rerun-if-env-changed=AUTOEDIT_LANGUAGE_DIST");
    println!("cargo:rerun-if-changed=build.rs");
    let mut files = vec![];
    if let Some(root) = env::var_os("AUTOEDIT_LANGUAGE_DIST") {
        let dir = fs::canonicalize(root).expect("AUTOEDIT_LANGUAGE_DIST not found");
        println!("cargo:rerun-if-changed={}", dir.display());
        for f in fs::read_dir(dir).unwrap() {
            let path = f.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap();
            if name == "manifest.json" || name.ends_with(".apepkg") {
                files.push(format!("({name:?}, include_bytes!({path:?}) as &[u8])"));
            }
        }
        assert!(files.iter().any(|f| f.starts_with("(\"manifest.json\"")) && files.len() > 1,
            "AutoEdit requires the verified language distribution");
    }
    files.sort();
    let dest = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("autoedit_resources.rs");
    fs::write(dest, format!("&[{}]", files.join(",\n"))).unwrap();
}
