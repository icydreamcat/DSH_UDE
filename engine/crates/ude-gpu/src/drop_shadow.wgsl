struct Uniforms { color: vec4<f32>, params: vec4<f32> } // dx,dy,spread,pad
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
    let texel = vec2<f32>(1.0) / vec2<f32>(textureDimensions(source_tex));
    let shifted = in.uv - vec2<f32>(uniforms.params.x, uniforms.params.y) * texel;
    let r = i32(max(uniforms.params.z, 0.0));
    var shadow_a = 0.0;
    for (var y = -r; y <= r; y = y + 1) {
        for (var x = -r; x <= r; x = x + 1) {
            let s = textureSample(source_tex, samp, clamp(shifted + vec2<f32>(f32(x),f32(y))*texel, vec2<f32>(0.0), vec2<f32>(1.0)));
            shadow_a = max(shadow_a, s.a);
        }
    }
    let sa = shadow_a * uniforms.color.a;
    let da = base.a;
    let ao = sa + da - sa * da;
    if (ao <= 0.0001) { return vec4<f32>(0.0,0.0,0.0,0.0); }
    let cb = linear_to_srgb(base.rgb);
    // layer over shadow
    let out = (da * cb + sa * uniforms.color.rgb * (1.0 - da)) / ao;
    return vec4<f32>(srgb_to_linear(clamp(out, vec3<f32>(0.0), vec3<f32>(1.0))), ao);
}
