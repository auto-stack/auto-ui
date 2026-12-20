//! Conservative triangle/box rasterization in a padded grid per surface
//! component. A six-neighbour exterior flood distinguishes enclosed volume.
//! Keep the surface graph for boundary detail, open sheets and thin parts.
use super::{Graph, Part, Regions, Stats, MAX_GRAPH};
use glam::Vec3;

const RESOLUTION: f32 = 48.;
const MAX_CELLS: usize = 2_000_000;
const MAX_BOX_TESTS: usize = 8_000_000;
const EMPTY: u32 = u32::MAX;
const SHELL: u32 = u32::MAX - 1;
const OUTSIDE: u32 = u32::MAX - 2;

struct Grid {
    low: Vec3,
    dims: [usize; 3],
    cells: Vec<u32>,
}

impl Grid {
    fn local(&self, p: Vec3) -> Vec3 {
        (p - self.low) * RESOLUTION + Vec3::ONE
    }
    fn cell(&self, p: Vec3) -> usize {
        let [x, y, z] = p.to_array().map(|x| x as usize);
        x + self.dims[0] * (y + self.dims[1] * z)
    }
    fn mark(&mut self, tri: [Vec3; 3], budget: &mut usize) -> Result<(), String> {
        let [a, b, c] = tri.map(|p| self.local(p));
        // A corner belongs to its own cell even for zero-area triangles
        // or near-coplanar separating axes at floating-point precision.
        for p in [a, b, c] {
            let i = self.cell(p);
            self.cells[i] = SHELL;
        }
        let low = a.min(b).min(c).to_array().map(|v| v as usize);
        let high = a.max(b).max(c).to_array().map(|v| v as usize);
        let work = (0..3).map(|i| high[i] - low[i] + 1).product::<usize>();
        *budget = budget
            .checked_sub(work)
            .ok_or("geodesic voxel triangle budget exceeded")?;
        // The box axes are covered by the loop bounds. Test the remaining
        // separating axes: triangle normal and the nine edge/axis crosses.
        let mut axes = [Vec3::ZERO; 10];
        axes[0] = (b - a).cross(c - a);
        for (i, e) in [b - a, c - b, a - c].into_iter().enumerate() {
            for (j, axis) in [Vec3::X, Vec3::Y, Vec3::Z].into_iter().enumerate() {
                axes[1 + i * 3 + j] = e.cross(axis);
            }
        }
        let intervals = axes.map(|axis| {
            let [x, y, z] = [a, b, c].map(|p| p.dot(axis));
            let r = axis.abs().element_sum() * 0.50001;
            (axis, x.min(y).min(z) - r, x.max(y).max(z) + r)
        });
        for z in low[2]..=high[2] {
            for y in low[1]..=high[1] {
                for x in low[0]..=high[0] {
                    let i = x + self.dims[0] * (y + self.dims[1] * z);
                    if self.cells[i] == SHELL {
                        continue;
                    }
                    let center = Vec3::new(x as f32, y as f32, z as f32) + Vec3::splat(0.5);
                    if intervals.iter().all(|&(axis, lo, hi)| {
                        let d = center.dot(axis);
                        d >= lo && d <= hi
                    }) {
                        self.cells[i] = SHELL;
                    }
                }
            }
        }
        Ok(())
    }
    fn fill(&mut self) -> usize {
        let [w, h, d] = self.dims;
        let mut pending = vec![0];
        self.cells[0] = OUTSIDE;
        while let Some(i) = pending.pop() {
            let mut visit = |n: usize| {
                if self.cells[n] == EMPTY {
                    self.cells[n] = OUTSIDE;
                    pending.push(n);
                }
            };
            for (v, max, step) in [(i % w, w, 1), (i / w % h, h, w), (i / (w * h), d, w * h)] {
                if v > 0 {
                    visit(i - step);
                }
                if v + 1 < max {
                    visit(i + step);
                }
            }
        }
        self.cells.iter().filter(|&&v| v == EMPTY).count()
    }
}

pub(super) fn augment(
    g: &mut Graph,
    parts: &[Part],
    faces: &[[usize; 3]],
    regions: &Regions,
    stats: &mut Stats,
) -> Result<(), String> {
    let mut by_part = vec![Vec::new(); parts.len()];
    for &f in faces {
        by_part[g.part[f[0]]].push(f);
    }
    let mut remaining = MAX_CELLS;
    let mut tests = MAX_BOX_TESTS;
    for (id, triangles) in by_part.into_iter().enumerate() {
        let p = &parts[id];
        let group = g.group[p.first];
        let span = (p.max - p.min) * RESOLUTION;
        if triangles.len() < 4 || span.min_element() < 2. || regions.bones[group].len() == 1 {
            continue;
        }
        let dims = span.to_array().map(|d| d as usize + 3);
        let count = dims.iter().product::<usize>();
        remaining = remaining
            .checked_sub(count)
            .ok_or("geodesic voxel grid budget exceeded")?;
        let mut grid = Grid {
            low: p.min,
            dims,
            cells: vec![EMPTY; count],
        };
        for tri in &triangles {
            grid.mark(tri.map(|v| g.points[v]), &mut tests)?;
        }
        let interior = grid.fill();
        if interior == 0 {
            continue;
        }
        stats.voxel_components += 1;
        stats.interior_voxels += interior;
        let [w, h, _] = dims;
        for i in 0..count {
            if grid.cells[i] == OUTSIDE {
                continue;
            }
            if g.points.len() >= MAX_GRAPH {
                return Err("geodesic voxel node budget exceeded".into());
            }
            let xyz = Vec3::new((i % w) as f32, (i / w % h) as f32, (i / (w * h)) as f32);
            let v = g.add(p.min + (xyz - Vec3::splat(0.5)) / RESOLUTION, group, id);
            stats.voxel_cells += 1;
            grid.cells[i] = v as u32;
            // Negative neighbours have already been assigned, and the outer
            // layer is always padding. Each undirected edge is emitted once.
            for delta in [1, w, w * h] {
                let n = grid.cells[i - delta];
                if n != OUTSIDE {
                    g.link(v, n as usize);
                }
            }
        }
        let mut vertices: Vec<_> = triangles.into_iter().flatten().collect();
        vertices.sort_unstable();
        vertices.dedup();
        for v in vertices {
            let cell = grid.cells[grid.cell(grid.local(g.points[v]))];
            if cell == OUTSIDE {
                return Err("geodesic voxel lost a surface vertex".into());
            }
            g.link(v, cell as usize);
        }
    }
    Ok(())
}
