//! Expand connected projection charts only across safe, front-facing edges.
//! Each insertion has a bounded convex overlap test. Atlas packing preserves
//! relative scale and leaves a separate gutter on every side of every chart.
use super::{adjacent, Polygon};
use glam::{DVec2, DVec3};

const CHART_LIMIT: usize = 96;

pub(super) struct Chart {
    pub faces: Vec<usize>,
    origin: DVec3,
    u: DVec3,
    v: DVec3,
    low: DVec2,
    extent: DVec2,
    offset: DVec2,
    scale: f64,
    area: f64,
}

impl Chart {
    fn project(&self, p: DVec3) -> DVec2 {
        let d = p - self.origin;
        DVec2::new(d.dot(self.u), d.dot(self.v))
    }
    pub fn uv(&self, p: DVec3) -> [f32; 2] {
        let mut local = self.project(p) - self.low;
        if self.extent.y > self.extent.x {
            local = DVec2::new(local.y, self.extent.x - local.x);
        }
        (self.offset + local * self.scale).as_vec2().to_array()
    }
}

struct Flat {
    points: [DVec2; 4],
    n: usize,
    low: DVec2,
    high: DVec2,
    area: f64,
}
impl Flat {
    fn new(chart: &Chart, p: &[DVec3], poly: Polygon) -> Option<Self> {
        let n = poly.ids().len();
        let mut points = [DVec2::ZERO; 4];
        let (mut low, mut high) = (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY));
        for (i, &v) in poly.ids().iter().enumerate() {
            let q = chart.project(p[v as usize]);
            points[i] = q;
            low = low.min(q);
            high = high.max(q);
        }
        let mut area = 0.;
        for k in 0..n {
            let a = points[k];
            let b = points[(k + 1) % n];
            if (b - a).perp_dot(points[(k + n - 1) % n] - a) <= 0. {
                return None;
            }
            area += (a - points[0]).perp_dot(b - points[0]) * 0.5;
        }
        Some(Self {
            points,
            n,
            low,
            high,
            area,
        })
    }

    fn separates(&self, other: &Self) -> bool {
        (0..self.n).any(|k| {
            let a = self.points[k];
            let edge = self.points[(k + 1) % self.n] - a;
            other.points[..other.n]
                .iter()
                .all(|&p| edge.perp_dot(p - a) <= 0.)
        })
    }
    fn overlaps(&self, other: &Self) -> bool {
        self.high.cmpgt(other.low).all()
            && other.high.cmpgt(self.low).all()
            && !self.separates(other)
            && !other.separates(self)
    }
}

pub(super) fn partition(
    p: &[DVec3],
    polys: &[Polygon],
    charts: &mut Vec<Chart>,
) -> Result<(), String> {
    let mut neighbours = vec![[usize::MAX; 4]; polys.len()];
    adjacent(polys, |a, u, b, v| {
        neighbours[a][u] = b;
        neighbours[b][v] = a;
    });
    let mut assigned = vec![false; polys.len()];
    let mut visited = vec![usize::MAX; polys.len()];
    let mut queue = vec![];
    let mut placed = vec![];
    for (seed, poly) in polys.iter().enumerate() {
        if assigned[seed] {
            continue;
        }
        let normal = poly.normal(p);
        let origin = p[poly.0[0] as usize];
        let x = p[poly.0[1] as usize] - origin;
        let v = normal.cross(x).normalize();
        let mut chart = Chart {
            faces: vec![],
            origin,
            u: v.cross(normal),
            v,
            low: DVec2::splat(f64::INFINITY),
            extent: DVec2::ZERO,
            offset: DVec2::ZERO,
            scale: 0.,
            area: 0.,
        };
        let mut high = DVec2::splat(f64::NEG_INFINITY);
        queue.clear();
        placed.clear();
        queue.push(seed);
        let mut cursor = 0;
        while cursor < queue.len() && chart.faces.len() < CHART_LIMIT {
            let f = queue[cursor];
            cursor += 1;
            if assigned[f] || visited[f] == seed {
                continue;
            }
            visited[f] = seed;
            if polys[f].normal(p).dot(normal) < 0.75 {
                continue;
            }
            let Some(candidate) = Flat::new(&chart, p, polys[f]) else {
                continue;
            };
            if placed.iter().any(|other| candidate.overlaps(other)) {
                continue;
            }
            chart.low = chart.low.min(candidate.low);
            high = high.max(candidate.high);
            chart.area += candidate.area;
            placed.push(candidate);
            assigned[f] = true;
            chart.faces.push(f);
            queue.extend(
                neighbours[f]
                    .into_iter()
                    .filter(|&j| j != usize::MAX && !assigned[j]),
            );
        }
        chart.extent = high - chart.low;
        if chart.faces.is_empty() || !chart.extent.is_finite() || chart.extent.min_element() <= 0. {
            return Err(format!("unable to project face {seed} without folding"));
        }
        charts.push(chart);
    }
    Ok(())
}

pub(super) fn pack(charts: &mut [Chart], padding: f64) -> Result<f64, String> {
    if charts.is_empty() {
        return Err("missing UV charts".into());
    }
    let mut order: Vec<_> = (0..charts.len()).collect();
    order.sort_unstable_by(|&a, &b| {
        let h = |i: usize| charts[i].extent.min_element();
        h(b).total_cmp(&h(a)).then(a.cmp(&b))
    });
    let mut upper = 1.
        / charts
            .iter()
            .map(|c| c.extent.max_element())
            .fold(0., f64::max);
    let mut place = |scale: f64| {
        let (mut x, mut y, mut height) = (0., 0., 0f64);
        for &i in &order {
            let chart = &mut charts[i];
            let w = chart.extent.max_element() * scale + 2. * padding;
            let h = chart.extent.min_element() * scale + 2. * padding;
            if x + w > 1. {
                x = 0.;
                y += height;
                height = 0.;
            }
            if w > 1. || y + h > 1. {
                return false;
            }
            chart.offset = DVec2::new(x + padding, y + padding);
            chart.scale = scale;
            x += w;
            height = height.max(h);
        }
        true
    };
    let mut lower = 0.;
    for _ in 0..32 {
        let mid = (lower + upper) * 0.5;
        if place(mid) {
            lower = mid
        } else {
            upper = mid
        }
    }
    if lower <= 0. || !place(lower) {
        return Err("UV charts cannot fit this padding, reduce padding or split the asset".into());
    }
    Ok(charts.iter().map(|c| c.area * lower * lower).sum())
}
