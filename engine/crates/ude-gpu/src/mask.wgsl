struct Uniforms {
    mode: u32,
    shape: u32,
    invert: u32,
    pad0: u32,
    opacity: f32,
    feather: f32,
    radius: f32,
    pad1: f32,
    rect: vec4<f32>,
    size: vec2<f32>,
    pad2: vec2<f32>,
}

@group(0) @binding(0) var before_tex: texture_2d<f32>;
@group(0) @binding(1) var after_tex: texture_2d<f32>;
@group(0) @binding(2) var mask_tex: texture_2d<f32>;
@group(0) @binding(3) var samp: sampler;
@group(0) @binding(4) var<uniform> uniforms: Uniforms;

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

fn soft_coverage(distance: f32) -> f32 {
    let feather = max(uniforms.feather, 0.0001);
    return 1.0 - smoothstep(-feather * 0.5, feather * 0.5, distance);
}

fn rect_coverage(uv: vec2<f32>) -> f32 {
    let p = uv * uniforms.size;
    let center = uniforms.rect.xy + uniforms.rect.zw * 0.5;
    let half = uniforms.rect.zw * 0.5;
    let radius = clamp(uniforms.radius, 0.0, min(half.x, half.y));
    let q = abs(p - center) - (half - vec2<f32>(radius));
    let distance = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - radius;
    return soft_coverage(distance);
}

fn ellipse_coverage(uv: vec2<f32>) -> f32 {
    let p = uv * uniforms.size;
    let center = uniforms.rect.xy + uniforms.rect.zw * 0.5;
    let half = max(uniforms.rect.zw * 0.5, vec2<f32>(0.0001));
    let normalized = (p - center) / half;
    let distance = (length(normalized) - 1.0) * min(half.x, half.y);
    return soft_coverage(distance);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let uv = clamp(in.uv, vec2<f32>(0.0), vec2<f32>(1.0));
    var coverage = 0.0;
    if (uniforms.shape == 1u) {
        coverage = rect_coverage(uv);
    } else if (uniforms.shape == 2u) {
        coverage = ellipse_coverage(uv);
    } else {
        coverage = clamp(textureSample(mask_tex, samp, uv).a, 0.0, 1.0);
    }
    if (uniforms.invert != 0u) {
        coverage = 1.0 - coverage;
    }
    coverage = clamp(coverage * uniforms.opacity, 0.0, 1.0);
    let before = textureSample(before_tex, samp, uv);
    if (uniforms.mode == 0u) {
        return before * coverage;
    }
    let after = textureSample(after_tex, samp, uv);
    return mix(before, after, coverage);
}
