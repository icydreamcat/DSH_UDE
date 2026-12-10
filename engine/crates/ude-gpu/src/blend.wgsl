struct Uniforms {
    mode: u32,
    opacity: f32,
    pad0: u32,
    pad1: u32,
    rect: vec4<f32>,
}

@group(0) @binding(0) var backdrop: texture_2d<f32>;
@group(0) @binding(1) var source_tex: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var<uniform> uniforms: Uniforms;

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

fn lum(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.3, 0.59, 0.11));
}

fn clip_color(c: vec3<f32>) -> vec3<f32> {
    let l = lum(c);
    let n = min(min(c.r, c.g), c.b);
    let x = max(max(c.r, c.g), c.b);
    var out = c;
    if (n < 0.0) {
        out = l + ((out - vec3<f32>(l)) * l) / (l - n);
    }
    if (x > 1.0) {
        out = l + ((out - vec3<f32>(l)) * (1.0 - l)) / (x - l);
    }
    return out;
}

fn set_lum(c: vec3<f32>, l: f32) -> vec3<f32> {
    return clip_color(c + vec3<f32>(l - lum(c)));
}

fn sat(c: vec3<f32>) -> f32 {
    return max(max(c.r, c.g), c.b) - min(min(c.r, c.g), c.b);
}

fn set_sat(c: vec3<f32>, s: f32) -> vec3<f32> {
    let mn = min(min(c.r, c.g), c.b);
    let mx = max(max(c.r, c.g), c.b);
    let d = mx - mn;
    if (d <= 0.0001) {
        return vec3<f32>(0.0);
    }
    return (c - vec3<f32>(mn)) * s / d;
}

fn overlay_channel(b: f32, s: f32) -> f32 {
    if (b <= 0.5) {
        return 2.0 * b * s;
    }
    return 1.0 - 2.0 * (1.0 - b) * (1.0 - s);
}

fn hard_light_channel(b: f32, s: f32) -> f32 {
    if (s <= 0.5) {
        return 2.0 * b * s;
    }
    return 1.0 - 2.0 * (1.0 - b) * (1.0 - s);
}

fn color_dodge_channel(b: f32, s: f32) -> f32 {
    if (s >= 1.0) {
        return 1.0;
    }
    return min(1.0, b / (1.0 - s));
}

fn color_burn_channel(b: f32, s: f32) -> f32 {
    if (s <= 0.0) {
        return 0.0;
    }
    return 1.0 - min(1.0, (1.0 - b) / s);
}

fn soft_light_channel(b: f32, s: f32) -> f32 {
    if (s <= 0.5) {
        return b - (1.0 - 2.0 * s) * b * (1.0 - b);
    }
    var d: f32;
    if (b <= 0.25) {
        d = ((16.0 * b - 12.0) * b + 4.0) * b;
    } else {
        d = sqrt(b);
    }
    return b + (2.0 * s - 1.0) * (d - b);
}

fn blend(cb: vec3<f32>, cs: vec3<f32>, mode: u32) -> vec3<f32> {
    switch mode {
        case 0u: {
            return cs;
        }
        case 1u: {
            return cb * cs;
        }
        case 2u: {
            return cb + cs - cb * cs;
        }
        case 3u: {
            return vec3<f32>(
                overlay_channel(cb.r, cs.r),
                overlay_channel(cb.g, cs.g),
                overlay_channel(cb.b, cs.b),
            );
        }
        case 4u: {
            return min(cb, cs);
        }
        case 5u: {
            return max(cb, cs);
        }
        case 6u: {
            return vec3<f32>(
                color_dodge_channel(cb.r, cs.r),
                color_dodge_channel(cb.g, cs.g),
                color_dodge_channel(cb.b, cs.b),
            );
        }
        case 7u: {
            return vec3<f32>(
                color_burn_channel(cb.r, cs.r),
                color_burn_channel(cb.g, cs.g),
                color_burn_channel(cb.b, cs.b),
            );
        }
        case 8u: {
            return vec3<f32>(
                hard_light_channel(cb.r, cs.r),
                hard_light_channel(cb.g, cs.g),
                hard_light_channel(cb.b, cs.b),
            );
        }
        case 9u: {
            return vec3<f32>(
                soft_light_channel(cb.r, cs.r),
                soft_light_channel(cb.g, cs.g),
                soft_light_channel(cb.b, cs.b),
            );
        }
        case 10u: {
            return abs(cb - cs);
        }
        case 11u: {
            return cb + cs - 2.0 * cb * cs;
        }
        case 12u: {
            return set_lum(set_sat(cs, sat(cb)), lum(cb));
        }
        case 13u: {
            return set_lum(set_sat(cb, sat(cs)), lum(cb));
        }
        case 14u: {
            return set_lum(cs, lum(cb));
        }
        case 15u: {
            return set_lum(cb, lum(cs));
        }
        case 16u: {
            return min(cb + cs, vec3<f32>(1.0));
        }
        default: {
            return cs;
        }
    }
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let backdrop_sample = textureSample(backdrop, samp, in.uv);
    let ca = clamp(backdrop_sample.a, 0.0, 1.0);
    var cb = vec3<f32>(0.0);
    if (ca > 0.0001) {
        cb = backdrop_sample.rgb / ca;
    }
    let local_uv = (in.uv - uniforms.rect.xy) / max(uniforms.rect.zw, vec2<f32>(0.0001));
    var src = vec4<f32>(0.0);
    if (all(local_uv >= vec2<f32>(0.0)) && all(local_uv <= vec2<f32>(1.0))) {
        src = textureSample(source_tex, samp, local_uv);
    }
    let alpha_s = clamp(src.a * uniforms.opacity, 0.0, 1.0);
    var cs = vec3<f32>(0.0);
    if (src.a > 0.0001) {
        cs = src.rgb / src.a;
    }
    let b = blend(cb, cs, uniforms.mode);
    let co = (1.0 - ca) * alpha_s * cs
        + (1.0 - alpha_s) * ca * cb
        + alpha_s * ca * b;
    let alpha_out = alpha_s + ca * (1.0 - alpha_s);
    return vec4<f32>(clamp(co, vec3<f32>(0.0), vec3<f32>(1.0)), clamp(alpha_out, 0.0, 1.0));
}
