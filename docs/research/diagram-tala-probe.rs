// Standalone research fixture for d2-rs-tala 0.1.14. No D2 parser or SVG renderer.
use d2_rs_tala::{Edge, Engine, Graph, LayoutOptions, Node, Size};

fn main() {
    let mut graph = Graph::default();
    let mut nodes = Vec::new();
    for (name, width, parent) in [
        ("services", 100., None),
        ("stores", 100., None),
        ("ui", 80., None),
        ("api", 90., Some(0)),
        ("worker", 100., Some(0)),
        ("db", 110., Some(1)),
        ("mq", 120., Some(1)),
    ] {
        let mut node = Node::new(name, Size { width, height: 44. });
        node.parent = parent.map(|i| nodes[i]);
        let id = graph.add_node(node);
        if nodes.len() < 2 {
            graph.set_container_flag(id, true);
        }
        nodes.push(id);
    }
    let mut ids = std::collections::BTreeMap::new();
    for (name, a, b) in [
        ("submit", 2, 3),
        ("read", 3, 5),
        ("write", 3, 5),
        ("notify", 3, 6),
        ("consume", 6, 4),
        ("retry", 4, 4),
        ("update", 4, 5),
    ] {
        let id = graph.add_edge(Edge {
            source: nodes[a],
            target: nodes[b],
        });
        ids.insert(name, id);
    }
    let opts = LayoutOptions {
        seeds: vec![1],
        max_concurrency: 0,
    };
    let r = Engine.layout(&graph, &opts).unwrap();
    let second = Engine.layout(&graph, &opts).unwrap();
    assert_eq!(r.boxes, second.boxes);
    assert_eq!(r.routes, second.routes);
    assert_eq!(r.boxes.len(), nodes.len());
    assert_eq!(r.routes.len(), ids.len());
    for (parent, child) in [(0, 3), (0, 4), (1, 5), (1, 6)] {
        let p = &r.boxes[&nodes[parent]];
        let c = &r.boxes[&nodes[child]];
        assert!(p.origin.x <= c.origin.x && p.origin.y <= c.origin.y);
        assert!(p.origin.x + p.size.width >= c.origin.x + c.size.width);
        assert!(p.origin.y + p.size.height >= c.origin.y + c.size.height);
    }
    assert_ne!(r.routes[&ids["read"]], r.routes[&ids["write"]]);
    for (name, id) in ids {
        let route = &r.routes[&id];
        assert!(route.len() >= 2 && route.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
        assert!(route.iter().any(|p| *p != route[0]));
        println!("{name} {} points", route.len());
    }
    println!("{} boxes, {} routes", r.boxes.len(), r.routes.len());
}
