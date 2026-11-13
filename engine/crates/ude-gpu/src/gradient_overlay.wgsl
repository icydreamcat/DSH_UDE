struct Uniforms {
    stops: array<vec4<f32>, 16>,
    params: vec4<f32>, // count, angle(rad), scale, reverse
    extra: vec4<f32>,  // opacity, width, height, pad
}
@group(0) @binding(0) var source_tex: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var<uniform> uniforms: Uniforms;
struct VsOut { @builtin(position) position: vec4<f32>, @location(0) uv: vec2<f32> }
@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VsOut {
    var positions = array<vec2<f32>, 3>(vec2<f32>(-1.0,-1.0), vec2<f32>(3.0,-1.0), vec2<f32>(-1.0,3.0));
    let p = positions[index]; var out: VsOut; out.position = vec4<f32>(p,0.0,1.0);
    out.uv = vec2<f32>((p.x+1.0)*0.5, (1.0-p.y)*0.5); return out;
}
fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let lo = c*12.92; let hi = 1.055*pow(max(c,vec3<f32>(0.0)),vec3<f32>(1.0/2.4))-0.055;
    return select(hi,lo,c<=vec3<f32>(0.0031308));
}
fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let lo = c/12.92; let hi = pow((c+0.055)/1.055,vec3<f32>(2.4));
    return select(hi,lo,c<=vec3<f32>(0.04045));
}
@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let base = textureSample(source_tex, samp, clamp(in.uv, vec2<f32>(0.0), vec2<f32>(1.0)));
    let count = u32(max(uniforms.params.x, 2.0));
    let angle = uniforms.params.y;
    let cos_a = cos(angle);
    let sin_a = sin(angle);
    let w = uniforms.extra.y;
    let h = uniforms.extra.z;
    let half = max((abs(cos_a)*w + abs(sin_a)*h) * 0.5, 0.001);
    let cx = w * 0.5;
    let cy = h * 0.5;
    var t = ((in.uv.x*w - cx)*cos_a + (in.uv.y*h - cy)*sin_a) / half / 2.0 + 0.5;
    if (abs(uniforms.params.z - 1.0) > 0.0001) { t = (t - 0.5) / uniforms.params.z + 0.5; }
    if (uniforms.params.w > 0.5) { t = 1.0 - t; }
    t = clamp(t, 0.0, 1.0);
    let pos = t * f32(count - 1u);
    let i0 = u32(floor(pos));
    let i1 = min(i0 + 1u, count - 1u);
    let f = pos - floor(pos);
    let a = uniforms.stops[i0];
    let b = uniforms.stops[i1];
    let stop = mix(a, b, f);
    let sa = stop.a * uniforms.extra.x * base.a;
    let da = base.a;
    let ao = sa + da - sa * da;
    if (ao <= 0.0001) { return vec4<f32>(0.0,0.0,0.0,0.0); }
    let cb = linear_to_srgb(base.rgb);
    let cs = stop.rgb;
    let out = (sa * cs + da * cb * (1.0 - sa)) / ao;
    return vec4<f32>(srgb_to_linear(clamp(out, vec3<f32>(0.0), vec3<f32>(1.0))), ao);
}
