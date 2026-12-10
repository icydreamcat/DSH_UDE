fn hit_scene(origin: vec3<f32>, direction: vec3<f32>) -> Hit {
    if (uniforms.counts.x == 0u) { return miss(); }
    var best = miss();
    if (uniforms.counts.w == 0u) {
        for (var i = 0u; i < uniforms.counts.x; i = i + 1u) {
            let candidate = hit_object(i, origin, direction);
            if (candidate.found && (!best.found || candidate.t < best.t)) {
                best = candidate;
            }
        }
        return best;
    }
    var stack: array<u32, 64>;
    stack[0] = 0u;
    var top = 1u;
    loop {
        if (top == 0u) { break; }
        top = top - 1u;
        let node = bvh[stack[top]];
        if (!ray_box(origin, direction, node.bounds_min.xyz, node.bounds_max.xyz)) {
            continue;
        }
        if (node.data.w > 0u) {
            let candidate = hit_object(node.data.z, origin, direction);
            if (candidate.found && (!best.found || candidate.t < best.t)) {
                best = candidate;
            }
        } else if (node.data.x != 0xffffffffu) {
            if (top + 2u > 64u) { break; }
            stack[top] = node.data.x;
            top = top + 1u;
            stack[top] = node.data.y;
            top = top + 1u;
        }
    }
    return best;
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    return vec4<f32>(positions[index], 0.0, 1.0);
}

struct FragmentOut {
    @location(0) color: vec4<f32>,
    @location(1) world: vec4<f32>,
};

@fragment
fn fs_main(@builtin(position) position: vec4<f32>) -> FragmentOut {
    let resolution = uniforms.params.xy;
    var sum = vec3<f32>(0.0);
    var world_sum = vec3<f32>(0.0);
    var hit_count = 0u;
    let tile_x = min(u32(position.x) / max(uniforms.tile.x, 1u), uniforms.tile.y - 1u);
    let tile_y = min(u32(position.y) / max(uniforms.tile.x, 1u), uniforms.tile.z - 1u);
    let sample_budget = tile_samples[tile_y * uniforms.tile.y + tile_x];
    for (var sy = 0u; sy < 2u; sy = sy + 1u) {
        for (var sx = 0u; sx < 2u; sx = sx + 1u) {
            let offset = vec2<f32>(f32(sx), f32(sy)) * 0.5 - vec2<f32>(0.25);
            let sample_position = position.xy + offset;
            let ndc = vec2<f32>(
                (sample_position.x / resolution.x) * 2.0 - 1.0,
                1.0 - (sample_position.y / resolution.y) * 2.0,
            );
            let direction = normalize(
                uniforms.camera_forward.xyz
                    + uniforms.camera_right.xyz * ndc.x * uniforms.params.w * uniforms.params.z
                    + uniforms.camera_up.xyz * ndc.y * uniforms.params.z
            );
            let hit = hit_scene(uniforms.camera_position.xyz, direction);
            if (hit.found) {
                world_sum = world_sum + hit.point;
                hit_count = hit_count + 1u;
            }
            sum = sum + trace_hit(hit, direction, sx + sy * 2u, uniforms.counts.z == 1u, sample_budget);
        }
    }
    var out: FragmentOut;
    out.color = vec4<f32>(linear_to_srgb(aces(sum * 0.25)), 1.0);
    out.world = vec4<f32>(world_sum * 0.25, select(0.0, 1.0, hit_count > 0u));
    return out;
}
