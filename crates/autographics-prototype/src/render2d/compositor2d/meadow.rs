//! Original pixel-art foliage, drawn into a single atlas at pipeline creation.
//! Rows are species. Each column varies the canopy, posture and highlights.

pub(super) const CELL: usize = 26;
const VARIANTS: usize = 8;
pub(super) const WIDTH: usize = CELL * VARIANTS;
pub(super) const HEIGHT: usize = CELL * 4;

type Rgba = [u8; 4];
const LEAF: [Rgba; 8] = [
    [22, 65, 51, 255],
    [24, 89, 55, 255],
    [33, 116, 59, 255],
    [52, 150, 63, 255],
    [91, 178, 59, 255],
    [147, 204, 64, 255],
    [192, 221, 75, 255],
    [243, 238, 134, 255],
];
const REED: [Rgba; 8] = [
    [26, 63, 50, 255],
    [35, 86, 53, 255],
    [53, 111, 54, 255],
    [86, 139, 57, 255],
    [135, 164, 62, 255],
    [179, 191, 75, 255],
    [220, 206, 99, 255],
    [255, 232, 139, 255],
];

#[derive(Default)]
struct Cell([[Rgba; CELL]; CELL]);

impl Cell {
    fn dot(&mut self, x: i32, y: i32, color: Rgba) {
        if let Some(px) = self
            .0
            .get_mut(y as usize)
            .and_then(|row| row.get_mut(x as usize))
        {
            *px = color;
        }
    }

    // A curved ribbon with a shaded fold and a hooked, sunlit tip.
    fn blade(&mut self, root: i32, base: i32, bend: i32, len: i32, light: usize, reed: bool) {
        let palette = if reed { &REED } else { &LEAF };
        let mut previous = root;
        for k in 0..len {
            let t = k as f32 / (len - 1) as f32;
            let x = root + (bend as f32 * t * (0.3 + 0.7 * t)).round() as i32;
            let width = if t > 0.88 {
                1
            } else if reed || t > 0.65 {
                2
            } else if t < 0.4 {
                4
            } else {
                3
            };
            let left = (x - width / 2).min(previous);
            let right = (x + (width - 1) / 2).max(previous);
            let value = (t * 4.1) as usize + light;
            for px in left..=right {
                let shade = if px == left || t >= 0.92 {
                    value + 1
                } else if px == right {
                    value.saturating_sub(2)
                } else {
                    value
                };
                self.dot(px, base - k, palette[shade]);
            }
            previous = x;
        }
    }

    fn flower(&mut self, x: i32, y: i32, variant: usize) {
        let petals = [
            [255, 243, 194, 255],
            [255, 159, 117, 255],
            [203, 167, 250, 255],
        ];
        for k in 0..6 {
            self.dot(x + k / 4, y + k, LEAF[4]);
        }
        for (dx, dy) in [(-1, 0), (0, -1), (1, 0), (0, 1)] {
            self.dot(x + dx, y + dy + 1, [132, 80, 72, 255]);
        }
        for (dx, dy) in [(-1, 0), (0, -1), (1, 0), (0, 1)] {
            self.dot(x + dx, y + dy, petals[variant % 3]);
        }
        self.dot(x, y, [255, 196, 49, 255]);
    }

    fn draw(species: usize, variant: usize) -> Self {
        let mut cell = Self::default();
        let mut state = 173 + variant as u32 * 31;
        let mut roll = |n: u32| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            ((state >> 16) % n) as i32
        };
        let lean = [-3, 2, 0, 3, -2, 0, 1, -1][variant];
        if species == 3 {
            // Overlapping leaf rosettes for low, broad shrubs.
            for (cx, cy, r) in [
                (12, 11, 7),
                (7, 15, 6),
                (18, 14, 6),
                (13, 17, 6),
                (9, 19, 4),
                (18, 20, 3),
            ] {
                let cy = cy + roll(3) - 1;
                for dy in -r..=r {
                    for dx in -r..=r {
                        if dx * dx + dy * dy > r * r + roll(5) - 2 {
                            continue;
                        }
                        let v = ((r - dy - dx / 2) * 4 / (2 * r) + roll(2)).clamp(0, 5) as usize;
                        cell.dot(cx + dx, cy + dy, LEAF[v]);
                    }
                }
                for (dx, dy) in [(-2, -2), (-1, -3), (0, -3), (2, -1)] {
                    cell.dot(cx + dx, cy + dy, LEAF[6]);
                }
            }
        } else {
            let reed = species == 2;
            // Each row overlaps the next. Keep large areas of unbroken
            // shadow beneath the upper leaves, even in a dense meadow.
            for (i, (x, dx, len)) in [
                (9, -6, 14),
                (12, -3, 18),
                (17, 5, 15),
                (15, 2, 16),
                (9, -8, 10),
                (11, -5, 15),
                (17, 7, 11),
                (14, 5, 14),
                (8, -6, 6),
                (13, -3, 10),
                (17, 5, 7),
            ]
            .into_iter()
            .enumerate()
            {
                let row = i / 4;
                let base = 20 + row as i32 + roll(2);
                let len = (len + roll(6) - 2 + i32::from(reed)).clamp(5, base);
                let bend = (dx + roll(5) - 2 + lean).clamp(1 - x, 24 - x);
                let light = if row == 1 { 2 } else { 1 };
                cell.blade(x, base, bend, len, light, reed);
            }
            if reed || (species == 0 && variant == 3) {
                for x in [9, 16] {
                    let y = 2 + roll(5);
                    for k in 0..13 {
                        cell.dot(x + k / 6, y + k, REED[5]);
                    }
                    for k in 0..if reed { 5 } else { 3 } {
                        cell.dot(x, y + k, if reed { [165, 86, 39, 255] } else { REED[7] });
                        if reed || k == 1 {
                            cell.dot(
                                x - 1,
                                y + k,
                                if reed { [231, 156, 70, 255] } else { REED[6] },
                            );
                        }
                    }
                }
            }
            if species == 1 {
                cell.flower(7, 8 + roll(5), variant);
                cell.flower(14, 4 + roll(4), variant);
                cell.flower(19, 10 + roll(5), variant + 1);
            }
        }
        // A cool, one-pixel silhouette defines the tips against sunlit turf.
        let shape = cell.0;
        for y in 0..CELL {
            for x in 0..CELL {
                if shape[y][x][3] != 0 {
                    continue;
                }
                let near = [
                    (x.wrapping_sub(1), y),
                    (x + 1, y),
                    (x, y.wrapping_sub(1)),
                    (x, y + 1),
                ]
                .into_iter()
                .any(|(u, v)| u < CELL && v < CELL && shape[v][u][3] != 0);
                if near {
                    cell.0[y][x] = if y < 10 { [44, 99, 42, 130] } else { LEAF[0] };
                } else {
                    let d = ((x as f32 - 12.5) / 13.0).powi(2) + ((y as f32 - 22.0) / 4.0).powi(2);
                    if d < 1.0 {
                        cell.0[y][x] = [17, 52, 43, ((1.0 - d) * 188.0) as u8];
                    }
                }
            }
        }
        cell
    }
}

pub(super) fn atlas() -> Vec<u8> {
    let mut pixels = vec![0; WIDTH * HEIGHT * 4];
    for species in 0..4 {
        for variant in 0..VARIANTS {
            let cell = Cell::draw(species, variant);
            for (y, row) in cell.0.iter().enumerate() {
                let start = ((species * CELL + y) * WIDTH + variant * CELL) * 4;
                pixels[start..start + CELL * 4].copy_from_slice(row.as_flattened());
            }
        }
    }
    pixels
}

pub(super) fn tuft_uv(pos: [f32; 2], row: usize, [u0, v0, u1, v1]: [f32; 4]) -> [f32; 4] {
    // World anchored. Frustum culling and sorting must not change a tuft.
    let hash = (pos[0].to_bits() ^ pos[1].to_bits().rotate_left(11)).wrapping_mul(0x9e37_79b9);
    let frame = ((hash >> 16) as usize % VARIANTS) as f32;
    let (a, b) = if hash & 0x8000 == 0 {
        (u0, u1)
    } else {
        (1.0 - u0, 1.0 - u1)
    };
    [
        (frame + a) / VARIANTS as f32,
        (row as f32 + v0) / 4.0,
        (frame + b) / VARIANTS as f32,
        (row as f32 + v1) / 4.0,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tuft_frames_vary_and_stay_inside_their_cells() {
        let pixels = atlas();
        let mut frames = std::collections::BTreeSet::new();
        for row in 0..4 {
            for i in 0..512 {
                let pos = [i as f32 * 0.17, i as f32 * 0.23];
                let uv = tuft_uv(pos, row, [0.0, 0.0, 1.0, 1.0]);
                assert_eq!((uv[0] - uv[2]).abs(), 1.0 / VARIANTS as f32);
                assert_eq!([uv[1], uv[3]], [row as f32 / 4.0, (row + 1) as f32 / 4.0]);
                assert!(uv[0].min(uv[2]) >= 0.0 && uv[0].max(uv[2]) <= 1.0);
                frames.insert(((uv[0].min(uv[2]) * WIDTH as f32) as usize, row * CELL));
            }
        }
        assert_eq!(frames.len(), VARIANTS * 4);
        for (x, y) in frames {
            let colors: std::collections::BTreeSet<_> = pixels
                .chunks_exact(WIDTH * 4)
                .skip(y)
                .take(CELL)
                .flat_map(|row| row[x * 4..(x + CELL) * 4].chunks_exact(4))
                .filter(|rgba| rgba[3] == 255)
                .collect();
            assert!(colors.len() >= 6);
        }
    }
}
