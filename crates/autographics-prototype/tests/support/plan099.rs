use serde_json::{json, Value};

pub fn document(sha: &str) -> Value {
    let mut chunks = Vec::new();
    for layer in 0..2 {
        for y in -1..3 {
            for x in -1..3 {
                let cells: Vec<_> = (0..256)
                    .map(|index| {
                        let world_x = x * 16 + index % 16;
                        let world_y = y * 16 + index / 16;
                        let wall = (world_x, world_y) == (16, 15);
                        let tile = if layer == 0 {
                            0
                        } else if wall {
                            255
                        } else {
                            1
                        };
                        json!({
                            "visual": {"atlas": 0, "tile": tile},
                            "solid": layer == 1 && wall,
                        })
                    })
                    .collect();
                chunks.push(json!({"layer": layer, "x": x, "y": y, "cells": cells}));
            }
        }
    }
    json!({
        "version": 1,
        "origin": [-16,-16],
        "atlases": [{"path": "atlas.png", "sha256": sha, "width": 16, "height": 16}],
        "chunks": chunks,
    })
}
