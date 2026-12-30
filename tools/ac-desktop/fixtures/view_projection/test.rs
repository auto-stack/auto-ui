// Run with an AC desktop fixture generated from a sibling .at file.
fn labels(view: &View<AppMsg>) -> Vec<String> {
    match view {
        View::Column { children, .. } => children.iter().flat_map(labels).collect(),
        View::Text { content, .. } => vec![content.to_string()],
        other => panic!("unexpected view {other:?}"),
    }
}

fn main() {
    let kind = std::env::args().nth(1).unwrap();
    let initial: Vec<String> = if kind == "scalar" {
        vec!["empty".into()]
    } else {
        vec![]
    };
    let peer = App::new();
    let mut app = App::new();
    for _ in 0..4 {
        let mut expected = initial.clone();
        assert_eq!(labels(&app.view()), expected);
        for id in [7, -2, 0] {
            app.on(AppMsg::Set(id));
            match kind.as_str() {
                "scalar" => expected = vec![format!("selected {id}")],
                "tree" => expected.extend(["hello".into(), "标题".into()]),
                "rowstyped" => expected.extend([
                    format!("hello / {id}"),
                    "blue".into(),
                    "可选 😃".into(),
                ]),
                _ => panic!("unknown fixture {kind}"),
            }
            let rendered = labels(&app.view());
            println!("{id} {rendered:?}");
            assert_eq!(rendered, expected);
            assert_eq!(labels(&peer.view()), initial);
        }
        app.on(AppMsg::Clear);
        assert_eq!(labels(&app.view()), initial);
    }
}
