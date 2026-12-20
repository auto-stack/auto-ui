use super::{smooth, Vec3, VertexInfluence};
use std::{collections::BTreeMap, sync::OnceLock};
pub(super) const DATA: &[u8] = include_bytes!("../hm08.hmq");

#[derive(Clone)]
pub(super) struct Cage {
    pub p: Vec<Vec3>,
    pub rows: Vec<VertexInfluence>,
    pub faces: Vec<[usize; 4]>,
    pub uv: Vec<[[f32; 2]; 4]>,
    pub digits: [Vec3; 20],
}
pub(super) fn source(subdivide: bool) -> &'static Cage {
    static LOW: OnceLock<Cage> = OnceLock::new();
    static HIGH: OnceLock<Cage> = OnceLock::new();
    let low = LOW.get_or_init(Cage::load);
    if subdivide {
        HIGH.get_or_init(|| low.subdivide())
    } else {
        low
    }
}

fn avg<'a>(values: impl Iterator<Item = &'a VertexInfluence>) -> VertexInfluence {
    let mut links = BTreeMap::<u16, f32>::new();
    for v in values {
        for (id, w) in v.joints.into_iter().zip(v.weights) {
            if w > 0. {
                *links.entry(id).or_default() += w;
            }
        }
    }
    let mut pairs: Vec<_> = links.into_iter().collect();
    pairs.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut r = VertexInfluence {
        joints: [0; 4],
        weights: [0.; 4],
    };
    let total = pairs.iter().take(4).map(|x| x.1).sum::<f32>();
    for (i, (j, w)) in pairs.into_iter().take(4).enumerate() {
        r.joints[i] = j;
        r.weights[i] = w / total;
    }
    r
}
pub(super) fn support(r: &mut VertexInfluence, p: Vec3) {
    let left = p.x > 0.;
    let side = if left { 5usize } else { 16 };
    let edge = if p.x.abs() > 0.3 && p.y > 1.30 {
        (side + 3, (p.x.abs() - 0.477).abs() / 0.052)
    } else if p.y < 0.62 {
        (side + 8, (p.y - 0.505).abs() / 0.064)
    } else {
        return;
    };
    let w = 0.67 * (1. - smooth(0., 1., edge.1));
    if w <= 0. {
        return;
    }
    let slot = r
        .weights
        .iter()
        .enumerate()
        .min_by(|a, b| a.1.total_cmp(b.1))
        .unwrap()
        .0;
    let factor = (1. - w) / (1. - r.weights[slot]);
    for a in &mut r.weights {
        *a *= factor;
    }
    r.joints[slot] = edge.0 as u16;
    r.weights[slot] = w;
}

impl Cage {
    // The input is a compile-time asset, never a user-provided buffer.
    fn load() -> Self {
        let mut src = DATA;
        fn take<const N: usize>(src: &mut &[u8]) -> [u8; N] {
            let (v, rest) = src.split_at(N);
            *src = rest;
            v.try_into().unwrap()
        }
        assert_eq!(take::<4>(&mut src), *b"HMQ1");
        let [n, nf, nt] = std::array::from_fn(|_| u32::from_le_bytes(take(&mut src)) as usize);
        assert_eq!([n, nf, nt], [13380, 13378, 14517]);
        let mut vector =
            || Vec3::from_array(std::array::from_fn(|_| f32::from_le_bytes(take(&mut src))));
        let digits = std::array::from_fn(|_| vector());
        let p = (0..n).map(|_| vector()).collect();
        let bones: Vec<_> = (0..n).map(|_| take::<4>(&mut src).map(u16::from)).collect();
        let mut word = || u16::from_le_bytes(take(&mut src));
        let rows = bones
            .into_iter()
            .map(|joints| VertexInfluence {
                joints,
                weights: std::array::from_fn(|_| f32::from(word()) / 65535.),
            })
            .collect();
        let uv: Vec<[f32; 2]> = (0..nt)
            .map(|_| std::array::from_fn(|_| f32::from(word()) / 65535.))
            .collect();
        let faces = (0..nf)
            .map(|_| std::array::from_fn(|_| word() as usize))
            .collect();
        let uv = (0..nf)
            .map(|_| std::array::from_fn(|_| uv[word() as usize]))
            .collect();
        assert!(src.is_empty());
        Self {
            p,
            rows,
            faces,
            uv,
            digits,
        }
    }
    pub fn normals(&self, p: &[Vec3]) -> Vec<Vec3> {
        let mut normals = vec![Vec3::ZERO; p.len()];
        for &[a, b, c, d] in &self.faces {
            let n = (p[c] - p[a]).cross(p[d] - p[b]);
            for i in [a, b, c, d] {
                normals[i] += n;
            }
        }
        normals
            .into_iter()
            .map(|v| v.try_normalize().unwrap_or(Vec3::Y))
            .collect()
    }
    // One Catmull-Clark step on the closed cage. Face-varying texture
    // coordinates are subdivided independently of welded control positions.
    pub(super) fn subdivide(&self) -> Self {
        let n = self.p.len();
        let mut p = self.p.clone();
        let mut rows = self.rows.clone();
        let mut edges = BTreeMap::<(usize, usize), usize>::new();
        let mut sums = vec![Vec3::ZERO; n];
        let mut count = vec![0u32; n];
        let mut faces = Vec::with_capacity(self.faces.len() * 4);
        let mut uv = Vec::with_capacity(faces.capacity());
        let mid = |a: [f32; 2], b: [f32; 2]| [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
        for (q, t) in self.faces.iter().zip(&self.uv) {
            let center = p.len();
            let c = q.iter().map(|&i| self.p[i]).sum::<Vec3>() * 0.25;
            p.push(c);
            rows.push(avg(q.iter().map(|&i| &self.rows[i])));
            let mut edge = [0; 4];
            let mut tex = [[0.; 2]; 4];
            for k in 0..4 {
                let a = q[k];
                let b = q[(k + 1) % 4];
                let key = (a.min(b), a.max(b));
                // Each incoming vertex is also an outgoing neighbor once.
                sums[a] += c + self.p[a] + self.p[b];
                count[a] += 1;
                let id = *edges.entry(key).or_insert_with(|| {
                    let id = p.len();
                    p.push((self.p[a] + self.p[b]) * 0.25);
                    rows.push(avg([&self.rows[a], &self.rows[b]].into_iter()));
                    id
                });
                p[id] += c * 0.25;
                edge[k] = id;
                tex[k] = mid(t[k], t[(k + 1) % 4]);
            }
            for k in 0..4 {
                faces.push([q[k], edge[k], center, edge[(k + 3) % 4]]);
                uv.push([t[k], tex[k], mid(tex[0], tex[2]), tex[(k + 3) % 4]]);
            }
        }
        for i in 0..n {
            let d = count[i] as f32;
            p[i] = (sums[i] / d + (d - 3.) * self.p[i]) / d;
        }
        Self {
            p,
            rows,
            faces,
            uv,
            digits: self.digits,
        }
    }
}
