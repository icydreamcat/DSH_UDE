struct Uniforms {
    count: f32,
    pad0: f32,
    pad1: f32,
    pad2: f32,
    points: array<vec4<f32>, 16>,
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
fn curve(x: f32) -> f32 {
    let n = u32(max(uniforms.count, 1.0));
    if (n < 2u) { return x; }
    var y = uniforms.points[0].y;
    for (var i = 1u; i < n; i = i + 1u) {
        let x0 = uniforms.points[i - 1u].x;
        let y0 = uniforms.points[i - 1u].y;
        let x1 = uniforms.points[i].x;
        let y1 = uniforms.points[i].y;
        if (x >= x0 && x <= x1) {
            y = y0 + (y1 - y0) * ((x - x0) / max(x1 - x0, 0.0001));
            break;
        }
        if (x > x1) { y = y1; }
    }
    return clamp(y, 0.0, 1.0);
}
@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let c = textureSample(source_tex, samp, clamp(in.uv, vec2<f32>(0.0), vec2<f32>(1.0)));
    let srgb = linear_to_srgb(c.rgb);
    let mapped = vec3<f32>(curve(srgb.r), curve(srgb.g), curve(srgb.b));
    return vec4<f32>(srgb_to_linear(mapped), c.a);
}
