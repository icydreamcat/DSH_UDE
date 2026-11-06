struct Uniforms {
    viewport: vec2<f32>,
    _pad0: vec2<f32>,
    rect: vec4<f32>,
    time: vec4<f32>,
    xform: vec4<f32>,
    anchor: vec4<f32>,
}

@group(0) @binding(0) var<uniform> u: Uniforms;

struct VertexIn {
    @location(0) center: vec2<f32>,
    @location(1) velocity: vec2<f32>,
    @location(2) size: f32,
    @location(3) corner: vec2<f32>,
    @location(4) color: vec4<f32>,
    @location(5) phase: f32,
    @location(6) jitter: f32,
}

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
}

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    let time = u.time.x;
    let wrap = u.time.y;
    let speed = 1.0 + in.jitter * sin(in.phase + time * 0.7);
    var p = in.center + in.velocity * time * speed;
    if (wrap > 0.5) {
        p = fract(p);
    }
    let ax = u.rect.x + u.anchor.x * u.rect.z;
    let ay = u.rect.y + u.anchor.y * u.rect.w;
    let local_x = (u.rect.x + p.x * u.rect.z + in.corner.x * in.size * 0.5) - ax;
    let local_y = (u.rect.y + p.y * u.rect.w + in.corner.y * in.size * 0.5) - ay;
    let sx = local_x * u.xform.x;
    let sy = local_y * u.xform.y;
    let angle = u.xform.z;
    let cos_a = cos(angle);
    let sin_a = sin(angle);
    let px = ax + sx * cos_a - sy * sin_a;
    let py = ay + sx * sin_a + sy * cos_a;
    var out: VertexOut;
    out.position = vec4<f32>(
        px / u.viewport.x * 2.0 - 1.0,
        1.0 - py / u.viewport.y * 2.0,
        0.0,
        1.0,
    );
    out.uv = in.corner;
    out.color = in.color;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let d = length(in.uv);
    let a = smoothstep(1.0, 0.62, d) * in.color.a;
    return vec4<f32>(in.color.rgb, a);
}
