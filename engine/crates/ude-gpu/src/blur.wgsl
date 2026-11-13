struct Uniforms { dir: f32, radius: f32, width: f32, height: f32 }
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
    let size = vec2<i32>(i32(uniforms.width), i32(uniforms.height));
    let base = vec2<i32>(floor(in.uv * vec2<f32>(uniforms.width, uniforms.height)));
    let r = i32(max(uniforms.radius, 0.0));
    var sum = vec3<f32>(0.0);
    var sum_a = 0.0;
    var count = 0.0;
    for (var i = -r; i <= r; i = i + 1) {
        var p = base;
        if (uniforms.dir < 0.5) { p.x = p.x + i; } else { p.y = p.y + i; }
        p = clamp(p, vec2<i32>(0), size - vec2<i32>(1));
        let texel = textureLoad(source_tex, p, 0);
        sum = sum + linear_to_srgb(texel.rgb);
        sum_a = sum_a + texel.a;
        count = count + 1.0;
    }
    let avg = sum / max(count, 1.0);
    return vec4<f32>(srgb_to_linear(avg), sum_a / max(count, 1.0));
}
