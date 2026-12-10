struct SceneUniform {
    view_proj: mat4x4<f32>,
    light: vec4<f32>,
    light_color: vec4<f32>,
};

@group(0) @binding(0) var<uniform> scene: SceneUniform;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
};

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) color: vec3<f32>,
};


@vertex
fn vs_main(input: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.position = scene.view_proj * vec4<f32>(input.position, 1.0);
    out.normal = normalize(input.normal);
    out.color = input.color;
    return out;
}

@fragment
fn fs_main(input: VertexOut) -> @location(0) vec4<f32> {
    let light_dir = normalize(scene.light.xyz);
    let intensity = scene.light.w;
    let diffuse = max(dot(input.normal, light_dir), 0.0) * intensity;
    let ambient = scene.light_color.a;
    let rgb = clamp(
        input.color * (ambient + diffuse),
        vec3<f32>(0.0),
        vec3<f32>(1.0),
    );
    return vec4<f32>(linear_to_srgb(aces(rgb)), 1.0);
}
