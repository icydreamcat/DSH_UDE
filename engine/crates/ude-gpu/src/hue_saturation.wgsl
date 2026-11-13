struct Uniforms {
    hue: f32,
    saturation: f32,
    lightness: f32,
    pad: f32,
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
        vec2<f32>(-1.0, -1.0), vec2<f32>(3.0, -1.0), vec2<f32>(-1.0, 3.0)
    );
    let p = positions[index];
    var out: VsOut;
    out.position = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>((p.x + 1.0) * 0.5, (1.0 - p.y) * 0.5);
    return out;
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let lo = c * 12.92;
    let hi = 1.055 * pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
    let hi = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

fn rgb_to_hsl(c: vec3<f32>) -> vec3<f32> {
    let maxc = max(max(c.r, c.g), c.b);
    let minc = min(min(c.r, c.g), c.b);
    let l = (maxc + minc) * 0.5;
    let d = maxc - minc;
    if (d < 0.00001) { return vec3<f32>(0.0, 0.0, l); }
    var s = d / (1.0 - abs(2.0 * l - 1.0));
    if (s < 0.0) { s = 0.0; }
    var h = 0.0;
    if (maxc == c.r) { h = (((c.g - c.b) / d) + 6.0) % 6.0; }
    else if (maxc == c.g) { h = (c.b - c.r) / d + 2.0; }
    else { h = (c.r - c.g) / d + 4.0; }
    h = h * 60.0;
    if (h < 0.0) { h = h + 360.0; }
    return vec3<f32>(h, s, l);
}

fn hsl_to_rgb(hsl: vec3<f32>) -> vec3<f32> {
    let c = (1.0 - abs(2.0 * hsl.z - 1.0)) * hsl.y;
    let hp = hsl.x / 60.0;
    let x = c * (1.0 - abs((hp % 2.0) - 1.0));
    var rgb = vec3<f32>(0.0);
    if (hp < 1.0) { rgb = vec3<f32>(c, x, 0.0); }
    else if (hp < 2.0) { rgb = vec3<f32>(x, c, 0.0); }
    else if (hp < 3.0) { rgb = vec3<f32>(0.0, c, x); }
    else if (hp < 4.0) { rgb = vec3<f32>(0.0, x, c); }
    else if (hp < 5.0) { rgb = vec3<f32>(x, 0.0, c); }
    else { rgb = vec3<f32>(c, 0.0, x); }
    let m = hsl.z - c * 0.5;
    return rgb + vec3<f32>(m);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let c = textureSample(source_tex, samp, clamp(in.uv, vec2<f32>(0.0), vec2<f32>(1.0)));
    let srgb = linear_to_srgb(c.rgb);
    var hsl = rgb_to_hsl(srgb);
    hsl.x = (hsl.x + uniforms.hue) % 360.0;
    hsl.y = clamp(hsl.y * (1.0 + uniforms.saturation), 0.0, 1.0);
    hsl.z = clamp(hsl.z + uniforms.lightness, 0.0, 1.0);
    let rgb = clamp(hsl_to_rgb(hsl), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(srgb_to_linear(rgb), c.a);
}
