//! PLAN-111 永久回归：**相对入口**的工程根与依赖样式内联。
//!
//! 023 的冻结入口是相对路径 `--project src/front/app.at`。相对入口会让
//! `project_root_of` 得到空/相对根，`pac_dep_roots` 的 `normalize` 又把 `dep path`
//! 的前导 `..` 吃掉（`../stylekit` → `stylekit`），依赖样式静默丢失，页面在
//! `style: input_field` 处报未定义名。本用例钉住：相对入口与绝对入口得到同一个
//! 依赖根，且 `prepare_package_source` 内联依赖样式。

use super::*;

fn scratch(name: &str) -> PathBuf {
    std::env::current_dir()
        .unwrap()
        .join("target")
        .join(format!(
            "p111-rel-{}-{}-{name}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
}

#[test]
fn plan111_a_relative_entry_keeps_the_parent_of_a_dependency_path() {
    let base = scratch("app");
    let project = base.join("app");
    let dep = base.join("stylekit");
    std::fs::create_dir_all(project.join("src/front")).unwrap();
    std::fs::create_dir_all(dep.join("src/front")).unwrap();
    std::fs::write(
        project.join("pac.at"),
        "name: \"app\"\nversion: \"0.1.0\"\ndep stylekit {\n    path: \"../stylekit\"\n}\n",
    )
    .unwrap();
    std::fs::write(
        dep.join("src/front/styles.at"),
        "pub style input_field = \"w-full px-3 py-2 border rounded\"\n",
    )
    .unwrap();
    let app = project.join("src/front/app.at");
    std::fs::write(&app, "widget App {\n    view { text \"a\" {} }\n}\n").unwrap();

    // 相对路径（从当前工作目录出发）就是 `--project src/front/app.at` 的形态。
    let cwd = std::env::current_dir().unwrap();
    let relative = app.strip_prefix(&cwd).expect("scratch is under the working directory");

    let root_from_relative = project_root_of(relative);
    let root_from_absolute = project_root_of(&app);
    assert!(
        root_from_relative.is_absolute(),
        "a relative entry resolves to an absolute project root, got {root_from_relative:?}"
    );
    assert_eq!(
        root_from_relative, root_from_absolute,
        "relative and absolute entries name the same project root"
    );

    let deps = pac_dep_roots(&root_from_relative);
    let (_, dep_root) = deps.iter().find(|(name, _)| name == "stylekit").expect("stylekit dep");
    assert!(dep_root.is_absolute(), "the dependency root keeps the leading `..` resolved");
    assert!(
        dep_root.join("src/front/styles.at").is_file(),
        "the dependency root names the real sibling package, got {dep_root:?}"
    );

    let prepared = prepare_package_source(
        &root_from_relative,
        "use stylekit.styles: input_field\nwidget App {\n    view { text \"a\" {} }\n}\n",
    );
    assert!(
        prepared.contains("style input_field = \"w-full px-3 py-2 border rounded\""),
        "the dependency style is inlined for a relative entry: {prepared}"
    );

    let _ = std::fs::remove_dir_all(&base);
}
