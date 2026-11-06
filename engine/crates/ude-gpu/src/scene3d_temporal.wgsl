struct TemporalUniform {
    previous_view_proj: mat4x4<f32>,
};

@group(0) @binding(0) var current_color: texture_2d<f32>;
@group(0) @binding(1) var color_sampler: sampler;
@group(0) @binding(2) var current_world: texture_2d<f32>;
@group(0) @binding(3) var history_color: texture_2d<f32>;
@group(0) @binding(4) var<uniform> temporal: TemporalUniform;
@group(0) @binding(5) var history_world: texture_2d<f32>;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VertexOut {
    let positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    var out: VertexOut;
    out.position = vec4<f32>(positions[index], 0.0, 1.0);
    out.uv = positions[index] * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5, 0.5);
    return out;
}

@fragment
fn fs_main(input: VertexOut) -> @location(0) vec4<f32> {
    let current = textureSample(current_color, color_sampler, input.uv);
    let world = textureLoad(current_world, vec2<i32>(input.position.xy), 0);
    if (world.a < 0.5) { return current; }
    let previous = temporal.previous_view_proj * vec4<f32>(world.xyz, 1.0);
    if (previous.w <= 0.0) { return current; }
    let previous_uv = vec2<f32>(
        previous.x / previous.w * 0.5 + 0.5,
        1.0 - (previous.y / previous.w * 0.5 + 0.5),
    );
    if (previous_uv.x < 0.0 || previous_uv.x > 1.0 || previous_uv.y < 0.0 || previous_uv.y > 1.0) {
        return current;
    }
    let history_position = textureLoad(
        history_world,
        vec2<i32>(previous_uv * vec2<f32>(textureDimensions(history_world))),
        0,
    );
    if (distance(history_position.xyz, world.xyz) > 0.08) { return current; }
    let history = textureSample(history_color, color_sampler, previous_uv);
    let clamped = clamp(history.rgb, current.rgb * 0.8, current.rgb * 1.2);
    return vec4<f32>(mix(current.rgb, clamped, 0.25), current.a);
}
