struct Uniforms {
    size: vec2<f32>,
    pad: vec2<f32>,
    params: vec4<f32>, // blur, fill, reflection, 0
    tint: vec4<f32>,   // rgb, fill
    scope: vec4<f32>,  // x, y, w, h in UV space
    extra: vec4<f32>,  // reserved
}

@group(0) @binding(0) var source_tex: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var<uniform> uniforms: Uniforms;

struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VsOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let p = positions[index];
    var out: VsOut;
    out.position = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>((p.x + 1.0) * 0.5, (1.0 - p.y) * 0.5);
    return out;
}

fn sample_at(uv: vec2<f32>) -> vec4<f32> {
    return textureSample(source_tex, samp, clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)));
}

// Single-pass Gaussian approximation. Nine taps are scaled to the requested
// blur radius; this is a soft glass blur, not a separable two-pass filter.
fn gaussian(uv: vec2<f32>, radius: f32) -> vec3<f32> {
    if (radius <= 0.001) {
        return sample_at(uv).rgb;
    }
    let step = radius / max(uniforms.size.x, 1.0) * 0.30;
    let sigma = max(radius / 2.5, 0.5);
    var total = vec3<f32>(0.0);
    var weight = 0.0;
    for (var y = -4; y <= 4; y = y + 1) {
        for (var x = -4; x <= 4; x = x + 1) {
            let offset = vec2<f32>(f32(x), f32(y)) * step;
            let w = exp(-f32(x * x + y * y) / (2.0 * sigma * sigma));
            total = total + sample_at(uv + offset).rgb * w;
            weight = weight + w;
        }
    }
    return total / max(weight, 0.0001);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let base = sample_at(in.uv);
    let blur = uniforms.params.x;
    let fill = clamp(uniforms.params.y, 0.0, 1.0);
    let reflection = clamp(uniforms.params.z, 0.0, 1.0);

    let blurred = gaussian(in.uv, blur);
    var glass = mix(blurred, uniforms.tint.rgb, fill);

    // Reflection/sheen at the rounded card edge and a soft diagonal highlight.
    let scope = uniforms.scope;
    let radius = max(uniforms.extra.y, 0.0);
    let center = scope.xy + scope.zw * 0.5;
    let half_px = scope.zw * uniforms.size * 0.5;
    let p = abs((in.uv - center) * uniforms.size) - half_px + vec2<f32>(radius);
    let dist_px = length(max(p, vec2<f32>(0.0))) + min(max(p.x, p.y), 0.0) - radius;
    let edge_px = max(-dist_px, 0.0);
    let rim = (1.0 - smoothstep(0.0, 2.5, edge_px)) * reflection;
    let diagonal = abs((in.uv.x - scope.x) / max(scope.z, 0.0001)
        - (in.uv.y - scope.y) / max(scope.w, 0.0001));
    let sheen = (1.0 - smoothstep(0.0, 0.35, diagonal)) * reflection * 0.12;
    glass = glass + vec3<f32>(rim * 0.55 + sheen);

    let inside = 1.0 - step(0.0, dist_px);
    return vec4<f32>(mix(base.rgb, glass, inside), base.a);
}
