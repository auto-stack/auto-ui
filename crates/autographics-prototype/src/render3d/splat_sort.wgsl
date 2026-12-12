// W3-4 3D Gaussian Splatting: 4-pass 4-bit GPU Radix Sort (16-bit depth keys).
// Strictly <= 4 storage buffers per entry point for wgpu downlevel_defaults().

struct SortParams {
    count: u32,
    shift: u32,
    wg_count: u32,
    _pad: u32,
};

struct SortPair {
    key: u32,
    index: u32,
};

@group(0) @binding(0) var<uniform> sort_params: SortParams;
@group(0) @binding(1) var<storage, read> pairs_in: array<SortPair>;
@group(0) @binding(2) var<storage, read_write> pairs_out: array<SortPair>;
@group(0) @binding(3) var<storage, read_write> histograms: array<u32>;
@group(0) @binding(4) var<storage, read_write> bucket_offsets: array<u32>;

var<workgroup> wg_hist: array<atomic<u32>, 16>;
var<workgroup> wg_totals: array<u32, 16>;
var<workgroup> wg_local_digits: array<u32, 64>;

@compute @workgroup_size(64)
fn cs_histogram(
    @builtin(global_invocation_id) gid3: vec3<u32>,
    @builtin(local_invocation_id) lid3: vec3<u32>,
    @builtin(workgroup_id) wg3: vec3<u32>,
) {
    let lid = lid3.x;
    if lid < 16u {
        atomicStore(&wg_hist[lid], 0u);
    }
    workgroupBarrier();

    let gid = gid3.x;
    if gid < sort_params.count {
        let digit = (pairs_in[gid].key >> sort_params.shift) & 0xFu;
        atomicAdd(&wg_hist[digit], 1u);
    }
    workgroupBarrier();

    if lid < 16u {
        histograms[lid * sort_params.wg_count + wg3.x] = atomicLoad(&wg_hist[lid]);
    }
}

@compute @workgroup_size(16)
fn cs_prefix_sum(@builtin(local_invocation_id) lid3: vec3<u32>) {
    let d = lid3.x;
    var running = 0u;
    let base = d * sort_params.wg_count;
    for (var wg = 0u; wg < sort_params.wg_count; wg = wg + 1u) {
        let c = histograms[base + wg];
        histograms[base + wg] = running;
        running = running + c;
    }
    wg_totals[d] = running;
    workgroupBarrier();

    if d == 0u {
        var bucket_acc = 0u;
        for (var i = 0u; i < 16u; i = i + 1u) {
            bucket_offsets[i] = bucket_acc;
            bucket_acc = bucket_acc + wg_totals[i];
        }
    }
}

@compute @workgroup_size(64)
fn cs_scatter(
    @builtin(global_invocation_id) gid3: vec3<u32>,
    @builtin(local_invocation_id) lid3: vec3<u32>,
    @builtin(workgroup_id) wg3: vec3<u32>,
) {
    let lid = lid3.x;
    let gid = gid3.x;
    let valid = gid < sort_params.count;
    let d = select(16u, (pairs_in[gid].key >> sort_params.shift) & 0xFu, valid);
    wg_local_digits[lid] = d;
    workgroupBarrier();

    if !valid {
        return;
    }

    var local_rank = 0u;
    for (var i = 0u; i < lid; i = i + 1u) {
        if wg_local_digits[i] == d {
            local_rank = local_rank + 1u;
        }
    }

    let dst = bucket_offsets[d] + histograms[d * sort_params.wg_count + wg3.x] + local_rank;
    pairs_out[dst] = pairs_in[gid];
}
