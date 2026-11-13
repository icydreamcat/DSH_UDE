struct Uniforms {
    shadows: vec4<f32>,
    midtones: vec4<f32>,
    highlights: vec4<f32>,
    params: vec4<f32>, // strength, pad, pad, pad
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
    let c = textureSample(source_tex, samp, clamp(in.uv, vec2<f32>(0.0), vec2<f32>(1.0)));
    let srgb = linear_to_srgb(c.rgb);
    let luma = dot(srgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    var mapped: vec3<f32>;
    if (luma < 0.5) {
        mapped = mix(uniforms.shadows.rgb, uniforms.midtones.rgb, luma * 2.0);
    } else {
        mapped = mix(uniforms.midtones.rgb, uniforms.highlights.rgb, (luma - 0.5) * 2.0);
    }
    let out_srgb = mix(srgb, mapped, clamp(uniforms.params.x, 0.0, 1.0));
    return vec4<f32>(srgb_to_linear(clamp(out_srgb, vec3<f32>(0.0), vec3<f32>(1.0))), c.a);
}
