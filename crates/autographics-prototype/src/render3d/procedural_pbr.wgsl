struct BakeUniform {
    params: vec4<f32>,    // x=preset_id, y=seed, z=bump_strength, w=wear
    tint_size: vec4<f32>, // xyz=tint, w=global texel size
    extra: vec4<f32>,     // x=full edge, yz=tile origin including halo, w=halo width
};

@group(0) @binding(0) var<uniform> bake: BakeUniform;
@group(0) @binding(1) var height_tex: texture_2d<f32>;

struct FsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_fs(@builtin(vertex_index) vi: u32) -> FsOut {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let xy = pos[vi];
    let uv = vec2<f32>(xy.x * 0.5 + 0.5, 0.5 - xy.y * 0.5);
    return FsOut(vec4<f32>(xy, 0.0, 1.0), uv);
}

fn wrap_cell(p: vec2<f32>, period: vec2<f32>) -> vec2<f32> {
    return p - period * floor(p / period);
}

fn hash21(p: vec2<f32>, period: vec2<f32>, seed: f32) -> f32 {
    let q = wrap_cell(p, period);
    let h = sin(dot(q, vec2<f32>(127.1, 311.7)) + seed * 19.37) * 43758.5453;
    return fract(h);
}

fn hash22(p: vec2<f32>, period: vec2<f32>, seed: f32) -> vec2<f32> {
    let q = wrap_cell(p, period);
    let x = sin(dot(q, vec2<f32>(127.1, 311.7)) + seed * 17.13) * 43758.5453;
    let y = sin(dot(q, vec2<f32>(269.5, 183.3)) + seed * 31.71) * 43758.5453;
    return fract(vec2<f32>(x, y));
}

fn vnoise_tile(uv: vec2<f32>, period: vec2<f32>, seed: f32) -> f32 {
    let p = uv * period;
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash21(i, period, seed);
    let b = hash21(i + vec2<f32>(1.0, 0.0), period, seed);
    let c = hash21(i + vec2<f32>(0.0, 1.0), period, seed);
    let d = hash21(i + vec2<f32>(1.0, 1.0), period, seed);
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn fbm_tile(uv: vec2<f32>, base_period: vec2<f32>, seed: f32) -> f32 {
    var sum = 0.0;
    var amp = 0.5;
    var per = base_period;
    for (var o = 0; o < 4; o = o + 1) {
        sum += amp * vnoise_tile(uv, per, seed + f32(o) * 7.13);
        per *= 2.0;
        amp *= 0.5;
    }
    return sum;
}

fn voronoi_tile(uv: vec2<f32>, period: vec2<f32>, seed: f32) -> vec2<f32> {
    let p = uv * period;
    let i = floor(p);
    let f = fract(p);
    var d1 = 8.0;
    var d2 = 8.0;
    for (var oy = -1; oy <= 1; oy = oy + 1) {
        for (var ox = -1; ox <= 1; ox = ox + 1) {
            let g = vec2<f32>(f32(ox), f32(oy));
            let rnd = hash22(i + g, period, seed);
            let r = g + rnd - f;
            let d = dot(r, r);
            if d < d1 {
                d2 = d1;
                d1 = d;
            } else if d < d2 {
                d2 = d;
            }
        }
    }
    return vec2<f32>(sqrt(d1), sqrt(d2) - sqrt(d1));
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let clamped = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    let lo = clamped * 12.92;
    let hi = 1.055 * pow(max(clamped, vec3<f32>(0.0031308)), vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, clamped <= vec3<f32>(0.0031308));
}

struct BakeFragOut {
    @location(0) albedo_srgb: vec4<f32>,
    @location(1) orm: vec4<f32>,
    @location(2) height_out: vec4<f32>,
};

@fragment
fn fs_bake_surface(in: FsOut) -> BakeFragOut {
    // Fragment coordinates are local pixel centers. Wrap the outer halo to the
    // opposite side of the full material, never to the opposite side of a tile.
    let uv = fract((in.clip.xy + bake.extra.yz) * bake.tint_size.w);
    let preset = u32(bake.params.x + 0.5);
    let seed = bake.params.y;
    let wear = clamp(bake.params.w, 0.0, 1.0);

    let f_coarse = fbm_tile(uv, vec2<f32>(6.0, 6.0), seed);
    let f_med = fbm_tile(uv, vec2<f32>(16.0, 16.0), seed + 13.7);
    let f_fine = vnoise_tile(uv, vec2<f32>(64.0, 64.0), seed + 29.1);
    let grain = vnoise_tile(uv, vec2<f32>(128.0, 128.0), seed + 47.3);

    var albedo = vec3<f32>(0.5);
    var ao = 1.0;
    var roughness = 0.7;
    var metallic = 0.0;
    var height = 0.5;

    if preset == 0u {
        // SandstoneBrick: Dust2 staggered sandstone masonry
        let cols = 4.0;
        let rows = 8.0;
        let row_idx = floor(uv.y * rows);
        let stagger = (row_idx - 2.0 * floor(row_idx * 0.5)) * 0.5;
        let bx = uv.x * cols + stagger;
        let by = uv.y * rows;
        let cell = vec2<f32>(floor(bx) - cols * floor(bx / cols), row_idx);
        let lf = fract(vec2<f32>(bx, by));
        let edge_x = min(lf.x, 1.0 - lf.x) * (rows / cols);
        let edge_y = min(lf.y, 1.0 - lf.y);
        let edge = min(edge_x, edge_y);
        let mortar = 1.0 - smoothstep(0.035, 0.11, edge + (f_fine - 0.5) * 0.045 * (0.4 + wear));
        let cid = hash21(cell, vec2<f32>(cols, rows), seed);

        let sand_a = vec3<f32>(0.68, 0.56, 0.39);
        let sand_b = vec3<f32>(0.56, 0.44, 0.30);
        let stone = mix(sand_a, sand_b, cid * 0.65 + f_coarse * 0.35);
        let pit = smoothstep(0.58, 0.85, f_med) * (0.25 + 0.5 * wear);
        let stone_final = stone * (0.86 + 0.24 * f_fine) * (1.0 - pit * 0.22);
        let mortar_col = vec3<f32>(0.34, 0.29, 0.22) * (0.85 + 0.3 * grain);

        albedo = mix(stone_final, mortar_col, mortar);
        height = mix(0.68 + 0.18 * f_med + 0.08 * f_fine - pit * 0.22, 0.18 + 0.06 * grain, mortar);
        roughness = mix(0.76 + 0.14 * f_med, 0.94, mortar);
        ao = mix(1.0 - pit * 0.18, 0.42, mortar);
    } else if preset == 1u {
        // PaintedPlaster: Dust2 warm cream/ochre stucco with peeling brick patches
        let patch_mask = smoothstep(0.76 - wear * 0.26, 0.86 - wear * 0.20, f_coarse * 0.7 + f_med * 0.3);
        let plaster = mix(vec3<f32>(0.76, 0.67, 0.52), vec3<f32>(0.66, 0.57, 0.43), f_coarse)
            * (0.90 + 0.18 * grain);
        let under = vec3<f32>(0.47, 0.35, 0.24) * (0.82 + 0.35 * f_fine);
        albedo = mix(plaster, under, patch_mask);
        height = mix(0.72 + 0.09 * f_fine + 0.05 * grain, 0.36 + 0.14 * f_med, patch_mask);
        roughness = mix(0.78 + 0.10 * f_fine, 0.92, patch_mask);
        ao = mix(0.96 - 0.10 * f_coarse, 0.64, patch_mask);
    } else if preset == 2u {
        // WeatheredConcrete: architectural poured panels + tie-rod holes + grime
        let gx = abs(fract(uv.x * 2.0) - 0.5);
        let gy = abs(fract(uv.y * 4.0) - 0.5);
        let seam = 1.0 - smoothstep(0.47, 0.495, max(gx, gy));
        let hole_d = length(vec2<f32>(gx - 0.32, gy - 0.28));
        let hole = 1.0 - smoothstep(0.025, 0.055, hole_d);
        let vor = voronoi_tile(uv, vec2<f32>(8.0, 8.0), seed + 5.0);
        let streak = fbm_tile(vec2<f32>(uv.x * 3.0, uv.y * 0.5), vec2<f32>(12.0, 4.0), seed + 19.0);
        let base_c = mix(vec3<f32>(0.42, 0.43, 0.42), vec3<f32>(0.29, 0.30, 0.29), f_coarse * 0.6 + streak * 0.4);
        albedo = base_c * (0.90 + 0.18 * grain) * (1.0 - seam * 0.32) * (1.0 - hole * 0.45);
        albedo *= 1.0 - smoothstep(0.55, 0.85, vor.x) * 0.14 * wear;
        height = 0.62 + 0.12 * f_med + 0.06 * grain - seam * 0.24 - hole * 0.30;
        roughness = clamp(0.72 + 0.18 * f_med + seam * 0.12, 0.55, 0.96);
        ao = clamp(1.0 - seam * 0.38 - hole * 0.50 - streak * 0.12, 0.35, 1.0);
    } else if preset == 3u {
        // AsphaltWet: speckled road aggregate + glossy puddle/damp variations
        let specs = step(0.78, grain) * 0.14;
        let crack_v = voronoi_tile(uv, vec2<f32>(5.0, 5.0), seed + 2.0);
        let crack = (1.0 - smoothstep(0.0, 0.035, crack_v.y)) * wear;
        let puddle = smoothstep(0.54 - wear * 0.18, 0.68 - wear * 0.15, f_coarse);
        let dry_col = vec3<f32>(0.11, 0.115, 0.125) * (0.85 + 0.35 * f_fine) + vec3<f32>(specs);
        albedo = mix(dry_col, dry_col * 0.55, puddle) * (1.0 - crack * 0.55);
        height = mix(0.50 + 0.14 * f_fine + specs * 0.4, 0.46, puddle) - crack * 0.30;
        roughness = mix(0.76 + 0.14 * grain, 0.14 + 0.06 * f_fine, puddle);
        ao = 1.0 - crack * 0.55;
    } else if preset == 4u {
        // CorrugatedSteel: vertical industrial ribs + chipped paint + rust
        let rib_phase = sin(uv.x * 6.2831853 * 12.0);
        let rib_h = 0.5 + 0.34 * rib_phase;
        let chip = smoothstep(0.68 - wear * 0.25, 0.82 - wear * 0.20, f_med * 0.6 + abs(rib_phase) * 0.4);
        let rust_s = smoothstep(0.60, 0.84, fbm_tile(vec2<f32>(uv.x, uv.y * 0.25), vec2<f32>(16.0, 4.0), seed + 31.0)) * wear;
        let paint = vec3<f32>(0.18, 0.28, 0.36) * (0.88 + 0.22 * f_coarse);
        let bare = vec3<f32>(0.54, 0.56, 0.58) * (0.90 + 0.18 * f_fine);
        let rust_c = vec3<f32>(0.36, 0.16, 0.07) * (0.82 + 0.35 * grain);
        albedo = mix(mix(paint, bare, chip), rust_c, rust_s);
        metallic = mix(mix(0.25, 0.90, chip), 0.12, rust_s);
        roughness = mix(mix(0.46 + 0.12 * f_med, 0.28 + 0.10 * f_fine, chip), 0.88, rust_s);
        height = clamp(rib_h + (f_fine - 0.5) * 0.06 + rust_s * 0.05, 0.05, 0.98);
        ao = clamp(0.74 + 0.26 * rib_phase - rust_s * 0.18, 0.45, 1.0);
    } else if preset == 5u {
        // WoodCrate: staggered horizontal planks + stretched grain + nails
        let planks = 6.0;
        let py = uv.y * planks;
        let pid = floor(py);
        let pf = fract(py);
        let stagger_x = hash21(vec2<f32>(pid, 0.0), vec2<f32>(planks, 1.0), seed);
        let px = fract(uv.x * 2.0 + stagger_x);
        let seam_y = 1.0 - smoothstep(0.015, 0.05, min(pf, 1.0 - pf));
        let seam_x = 1.0 - smoothstep(0.01, 0.035, min(px, 1.0 - px));
        let seam = max(seam_y, seam_x);
        let grain_w = fbm_tile(vec2<f32>(uv.x * 0.5, uv.y * 3.0), vec2<f32>(4.0, 24.0), seed + pid * 3.1);
        let ring = 0.5 + 0.5 * sin(grain_w * 28.0 + uv.y * 40.0);
        let pvar = 0.86 + 0.24 * hash21(vec2<f32>(pid, floor(uv.x * 2.0 + stagger_x)), vec2<f32>(planks, 2.0), seed + 9.0);
        let nail_d = min(length(vec2<f32>(px - 0.08, pf - 0.25)), length(vec2<f32>(px - 0.08, pf - 0.75)));
        let nail = 1.0 - smoothstep(0.015, 0.032, nail_d);

        let wood = mix(vec3<f32>(0.48, 0.33, 0.18), vec3<f32>(0.34, 0.22, 0.11), ring * 0.7 + f_coarse * 0.3) * pvar;
        albedo = mix(wood * (1.0 - seam * 0.55), vec3<f32>(0.18, 0.19, 0.21), nail);
        metallic = nail * 0.85;
        roughness = mix(clamp(0.68 + 0.20 * ring + seam * 0.18, 0.5, 0.96), 0.36, nail);
        height = clamp(0.60 + 0.10 * ring + nail * 0.12 - seam * 0.35, 0.08, 0.95);
        ao = clamp(1.0 - seam * 0.52 - 0.08 * ring, 0.40, 1.0);
    } else if preset == 6u {
        // GunmetalPhosphate: dark brushed weapon receiver steel
        let brush = fbm_tile(vec2<f32>(uv.x * 0.25, uv.y * 4.0), vec2<f32>(8.0, 48.0), seed + 11.0);
        let smudge = smoothstep(0.56, 0.82, f_coarse) * wear;
        let micro_s = vnoise_tile(uv, vec2<f32>(96.0, 96.0), seed + 51.0);
        albedo = mix(vec3<f32>(0.095, 0.102, 0.112), vec3<f32>(0.16, 0.165, 0.175), brush * 0.55 + smudge * 0.45);
        metallic = clamp(0.84 + 0.12 * brush - smudge * 0.08, 0.72, 0.98);
        roughness = clamp(0.32 + 0.18 * micro_s + (brush - 0.5) * 0.14 - smudge * 0.10, 0.16, 0.65);
        height = 0.5 + 0.06 * brush + 0.04 * micro_s;
        ao = 0.94 + 0.06 * brush;
    } else if preset == 7u {
        // TacticalPolymer: stippled matte charcoal polymer grip/stock
        let vor_dot = voronoi_tile(uv, vec2<f32>(32.0, 32.0), seed + 17.0);
        let stipple = 1.0 - smoothstep(0.18, 0.42, vor_dot.x);
        let scuff = smoothstep(0.72, 0.88, f_med) * wear;
        albedo = mix(vec3<f32>(0.055, 0.058, 0.063), vec3<f32>(0.105, 0.110, 0.118), stipple * 0.35 + scuff * 0.5);
        metallic = 0.0;
        roughness = clamp(0.58 + 0.14 * (1.0 - stipple) - scuff * 0.14 + (grain - 0.5) * 0.06, 0.35, 0.88);
        height = 0.48 + 0.18 * stipple + 0.04 * grain;
        ao = 0.84 + 0.16 * stipple;
    } else if preset == 8u {
        // KevlarFabric: crisp 2x2 ballistic weave
        let wuv = uv * 24.0;
        let wi = floor(wuv);
        let wf = fract(wuv);
        let parity = (wi.x + wi.y) - 2.0 * floor((wi.x + wi.y) * 0.5);
        let strand = mix(sin(wf.x * 3.1415926), sin(wf.y * 3.1415926), parity);
        let warp = smoothstep(0.10, 0.95, strand);
        let base_f = mix(vec3<f32>(0.11, 0.13, 0.16), vec3<f32>(0.17, 0.20, 0.24), warp);
        albedo = base_f * (0.90 + 0.20 * f_coarse);
        metallic = 0.0;
        roughness = clamp(0.74 + 0.16 * (1.0 - warp) + 0.06 * grain, 0.55, 0.95);
        height = 0.42 + 0.32 * warp + 0.04 * grain;
        ao = 0.72 + 0.28 * warp;
    } else {
        // RustMetal (9): pitted dark steel + oxidized iron oxide patches
        let rust_m = smoothstep(0.38 - wear * 0.18, 0.72 - wear * 0.12, f_coarse * 0.65 + f_med * 0.35);
        let steel_c = vec3<f32>(0.34, 0.36, 0.39) * (0.85 + 0.25 * f_fine);
        let rust_dark = vec3<f32>(0.24, 0.10, 0.05);
        let rust_bright = vec3<f32>(0.50, 0.22, 0.08);
        let rust_c = mix(rust_dark, rust_bright, f_med) * (0.84 + 0.32 * grain);
        albedo = mix(steel_c, rust_c, rust_m);
        metallic = mix(0.88, 0.10, rust_m);
        roughness = mix(0.34 + 0.14 * f_fine, 0.84 + 0.12 * grain, rust_m);
        height = 0.55 - rust_m * 0.14 + (grain - 0.5) * 0.16 * (0.4 + 0.6 * rust_m);
        ao = clamp(0.95 - rust_m * 0.28, 0.5, 1.0);
    }

    let final_albedo = clamp(albedo * bake.tint_size.xyz, vec3<f32>(0.0), vec3<f32>(1.0));
    return BakeFragOut(
        vec4<f32>(linear_to_srgb(final_albedo), 1.0),
        vec4<f32>(clamp(ao, 0.0, 1.0), clamp(roughness, 0.04, 1.0), clamp(metallic, 0.0, 1.0), 1.0),
        vec4<f32>(height, height, height, 1.0),
    );
}

@fragment
fn fs_height_to_normal(in: FsOut) -> @location(0) vec4<f32> {
    // Exact Sobel taps. A full texture wraps at its edge. A retained tile pixel
    // reads only interior/halo neighbours, and the halo itself is discarded.
    let p = vec2<i32>(in.clip.xy);
    let edge = vec2<i32>(textureDimensions(height_tex, 0));
    let lo = (p + edge - vec2<i32>(1)) % edge;
    let hi = (p + vec2<i32>(1)) % edge;
    let tl = textureLoad(height_tex, lo, 0).r;
    let t = textureLoad(height_tex, vec2<i32>(p.x, lo.y), 0).r;
    let tr = textureLoad(height_tex, vec2<i32>(hi.x, lo.y), 0).r;
    let l = textureLoad(height_tex, vec2<i32>(lo.x, p.y), 0).r;
    let r = textureLoad(height_tex, vec2<i32>(hi.x, p.y), 0).r;
    let bl = textureLoad(height_tex, vec2<i32>(lo.x, hi.y), 0).r;
    let b = textureLoad(height_tex, vec2<i32>(p.x, hi.y), 0).r;
    let br = textureLoad(height_tex, hi, 0).r;

    let dx = (tr + 2.0 * r + br) - (tl + 2.0 * l + bl);
    let dy = (bl + 2.0 * b + br) - (tl + 2.0 * t + tr);
    let scale = bake.params.z * 2.5;
    let n = normalize(vec3<f32>(-dx * scale, -dy * scale, 1.0));
    return vec4<f32>(n * 0.5 + 0.5, 1.0);
}
