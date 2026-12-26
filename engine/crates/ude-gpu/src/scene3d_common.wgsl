struct RayUniform {
    camera_position: vec4<f32>,
    camera_right: vec4<f32>,
    camera_up: vec4<f32>,
    camera_forward: vec4<f32>,
    params: vec4<f32>,       // width, height, tan_half, aspect
    background: vec4<f32>,
    light: vec4<f32>,        // direction to light xyz, intensity
    light_color: vec4<f32>,  // rgb, ambient
    light_params: vec4<f32>, // radius, samples
    tile: vec4<u32>,         // tile size, tiles x, tiles y
    counts: vec4<u32>,       // object count
    env_sky: vec4<f32>,      // rgb, intensity
    env_horizon: vec4<f32>,
    env_ground: vec4<f32>,
};

struct SceneObject {
    kind: vec4<u32>,         // 0 plane, 1 box, 2 sphere
    position: vec4<f32>,
    rotation: vec4<f32>,     // degrees xyz
    size: vec4<f32>,
    color: vec4<f32>,        // rgb, reflectivity
    material: vec4<f32>,     // emissive
    atlas: vec4<f32>,        // xy offset, zw scale; w=0 disabled
};

struct BvhNode {
    bounds_min: vec4<f32>,
    bounds_max: vec4<f32>,
    data: vec4<u32>,
};

@group(0) @binding(0) var<uniform> uniforms: RayUniform;
@group(0) @binding(1) var<storage, read> objects: array<SceneObject>;
@group(0) @binding(2) var<storage, read> bvh: array<BvhNode>;
@group(0) @binding(3) var<storage, read> tile_samples: array<u32>;
@group(0) @binding(4) var<storage, read> material_albedo: array<vec4<f32>>;
@group(0) @binding(5) var<storage, read> material_data: array<vec4<f32>>;
@group(0) @binding(6) var<storage, read> material_extra: array<vec4<f32>>;

struct Hit {
    found: bool,
    t: f32,
    point: vec3<f32>,
    normal: vec3<f32>,
    color: vec3<f32>,
    reflectivity: f32,
    emissive: f32,
    uv: vec2<f32>,
    atlas: vec4<f32>,
    roughness: f32,
    metalness: f32,
    specular: f32,
    ior: f32,
    transmission: f32,
};

fn rotate3(v: vec3<f32>, degrees: vec3<f32>) -> vec3<f32> {
    let r = radians(degrees);
    let cx = cos(r.x); let sx = sin(r.x);
    let cy = cos(r.y); let sy = sin(r.y);
    let cz = cos(r.z); let sz = sin(r.z);
    var p = vec3<f32>(v.x, v.y * cx - v.z * sx, v.y * sx + v.z * cx);
    p = vec3<f32>(p.x * cy + p.z * sy, p.y, -p.x * sy + p.z * cy);
    p = vec3<f32>(p.x * cz - p.y * sz, p.x * sz + p.y * cz, p.z);
    return p;
}

fn inv_rotate3(v: vec3<f32>, degrees: vec3<f32>) -> vec3<f32> {
    var p = rotate3(v, vec3<f32>(0.0, 0.0, -degrees.z));
    p = rotate3(p, vec3<f32>(0.0, -degrees.y, 0.0));
    p = rotate3(p, vec3<f32>(-degrees.x, 0.0, 0.0));
    return p;
}

fn miss() -> Hit {
    return Hit(false, 0.0, vec3<f32>(0.0), vec3<f32>(0.0), vec3<f32>(0.0), 0.0, 1.0, vec2<f32>(0.0), vec4<f32>(0.0), 0.5, 0.0, 0.5, 1.5, 0.0);
}

fn hit_object(index: u32, origin: vec3<f32>, direction: vec3<f32>) -> Hit {
    let object = objects[index];
    let center = object.position.xyz;
    let local_o = inv_rotate3(origin - center, object.rotation.xyz);
    let local_d = inv_rotate3(direction, object.rotation.xyz);
    let sizes = max(abs(object.size.xyz), vec3<f32>(0.001));
    let kind = object.kind.x;
    if (kind == 0u) {
        if (abs(local_d.y) < 0.00001) { return miss(); }
        let t = -local_o.y / local_d.y;
        if (t <= 0.001) { return miss(); }
        let p = local_o + local_d * t;
        if (abs(p.x) > sizes.x * 0.5 || abs(p.z) > sizes.z * 0.5) { return miss(); }
        var normal = normalize(rotate3(vec3<f32>(0.0, 1.0, 0.0), object.rotation.xyz));
        if (dot(normal, direction) > 0.0) { normal = -normal; }
        return Hit(true, t, origin + direction * t, normal, object.color.rgb, object.color.a, object.material.x, vec2<f32>(p.x / sizes.x + 0.5, p.z / sizes.z + 0.5), object.atlas, object.material.y, object.material.z, object.material.w, max(object.rotation.w, 1.0), clamp(object.position.w, 0.0, 1.0));
    }
    if (kind == 2u) {
        let radius = min(sizes.x, min(sizes.y, sizes.z)) * 0.5;
        let a = dot(local_d, local_d);
        let b = 2.0 * dot(local_o, local_d);
        let c = dot(local_o, local_o) - radius * radius;
        let disc = b * b - 4.0 * a * c;
        if (disc < 0.0) { return miss(); }
        let t = (-b - sqrt(disc)) / (2.0 * a);
        if (t <= 0.001) { return miss(); }
        let local_p = local_o + local_d * t;
        var normal = normalize(rotate3(normalize(local_p), object.rotation.xyz));
        if (dot(normal, direction) > 0.0) { normal = -normal; }
        let sphere_uv = vec2<f32>(atan2(local_p.z, local_p.x) / 6.2831853 + 0.5, asin(clamp(local_p.y / radius, -1.0, 1.0)) / 3.1415926 + 0.5);
        return Hit(true, t, origin + direction * t, normal, object.color.rgb, object.color.a, object.material.x, sphere_uv, object.atlas, object.material.y, object.material.z, object.material.w, max(object.rotation.w, 1.0), clamp(object.position.w, 0.0, 1.0));
    }

    var tmin = -1e30;
    var tmax = 1e30;
    var axis = 0u;
    for (var i = 0u; i < 3u; i = i + 1u) {
        let o = local_o[i];
        let d = local_d[i];
        let half_size = sizes[i] * 0.5;
        if (abs(d) < 0.00001) {
            if (o < -half_size || o > half_size) { return miss(); }
            continue;
        }
        var t1 = (-half_size - o) / d;
        var t2 = (half_size - o) / d;
        if (t1 > t2) { let tmp = t1; t1 = t2; t2 = tmp; }
        if (t1 > tmin) { tmin = t1; axis = i; }
        tmax = min(tmax, t2);
    }
    if (tmax < max(tmin, 0.001)) { return miss(); }
    let t = max(tmin, 0.001);
    var local_normal = vec3<f32>(0.0, 0.0, 0.0);
    if (axis == 0u) { local_normal = vec3<f32>(select(-1.0, 1.0, local_o.x > 0.0), 0.0, 0.0); }
    else if (axis == 1u) { local_normal = vec3<f32>(0.0, select(-1.0, 1.0, local_o.y > 0.0), 0.0); }
    else { local_normal = vec3<f32>(0.0, 0.0, select(-1.0, 1.0, local_o.z > 0.0)); }
    var normal = normalize(rotate3(local_normal, object.rotation.xyz));
    if (dot(normal, direction) > 0.0) { normal = -normal; }
    let local_p = local_o + local_d * t;
    var box_uv = vec2<f32>(local_p.x / sizes.x + 0.5, local_p.y / sizes.y + 0.5);
    if (axis == 0u) { box_uv = vec2<f32>(local_p.z / sizes.z + 0.5, local_p.y / sizes.y + 0.5); }
    else if (axis == 1u) { box_uv = vec2<f32>(local_p.x / sizes.x + 0.5, local_p.z / sizes.z + 0.5); }
    return Hit(true, t, origin + direction * t, normal, object.color.rgb, object.color.a, object.material.x, box_uv, object.atlas, object.material.y, object.material.z, object.material.w, max(object.rotation.w, 1.0), clamp(object.position.w, 0.0, 1.0));
}

fn ray_box(origin: vec3<f32>, direction: vec3<f32>, bounds_min: vec3<f32>, bounds_max: vec3<f32>) -> bool {
    var tmin = -1e30;
    var tmax = 1e30;
    for (var i = 0u; i < 3u; i = i + 1u) {
        let o = origin[i];
        let d = direction[i];
        let lo = bounds_min[i];
        let hi = bounds_max[i];
        if (abs(d) < 0.00001) {
            if (o < lo || o > hi) { return false; }
        } else {
            var t1 = (lo - o) / d;
            var t2 = (hi - o) / d;
            if (t1 > t2) { let tmp = t1; t1 = t2; t2 = tmp; }
            tmin = max(tmin, t1);
            tmax = min(tmax, t2);
            if (tmin > tmax) { return false; }
        }
    }
    return tmax >= 0.0;
}

fn hash12(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(12.9898, 78.233))) * 43758.5453);
}

fn atlas_index(x: i32, y: i32) -> u32 {
    let size = i32(uniforms.counts.y);
    let cx = clamp(x, 0, size - 1);
    let cy = clamp(y, 0, size - 1);
    return u32(cy) * u32(size) + u32(cx);
}

fn sample_albedo(uv: vec2<f32>) -> vec4<f32> {
    let size = f32(uniforms.counts.y);
    let p = uv * size - vec2<f32>(0.5);
    let base = vec2<i32>(floor(p));
    let f = fract(p);
    let a = material_albedo[atlas_index(base.x, base.y)];
    let b = material_albedo[atlas_index(base.x + 1, base.y)];
    let c = material_albedo[atlas_index(base.x, base.y + 1)];
    let d = material_albedo[atlas_index(base.x + 1, base.y + 1)];
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

fn sample_data(uv: vec2<f32>) -> vec4<f32> {
    let size = f32(uniforms.counts.y);
    let p = uv * size - vec2<f32>(0.5);
    let base = vec2<i32>(floor(p));
    let f = fract(p);
    let a = material_data[atlas_index(base.x, base.y)];
    let b = material_data[atlas_index(base.x + 1, base.y)];
    let c = material_data[atlas_index(base.x, base.y + 1)];
    let d = material_data[atlas_index(base.x + 1, base.y + 1)];
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

fn sample_extra(uv: vec2<f32>) -> vec4<f32> {
    let size = f32(uniforms.counts.y);
    let p = uv * size - vec2<f32>(0.5);
    let base = vec2<i32>(floor(p));
    let f = fract(p);
    let a = material_extra[atlas_index(base.x, base.y)];
    let b = material_extra[atlas_index(base.x + 1, base.y)];
    let c = material_extra[atlas_index(base.x, base.y + 1)];
    let d = material_extra[atlas_index(base.x + 1, base.y + 1)];
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}


fn environment_single(direction: vec3<f32>) -> vec3<f32> {
    let up = clamp(direction.y * 0.5 + 0.5, 0.0, 1.0);
    var color: vec3<f32>;
    if (up >= 0.5) {
        color = mix(uniforms.env_horizon.rgb, uniforms.env_sky.rgb, (up - 0.5) * 2.0);
    } else {
        color = mix(uniforms.env_ground.rgb, uniforms.env_horizon.rgb, up * 2.0);
    }
    return color * uniforms.env_sky.a;
}

fn environment(direction: vec3<f32>, roughness: f32) -> vec3<f32> {
    let r = clamp(roughness, 0.0, 1.0);
    if (r < 0.05) { return environment_single(direction); }
    let helper = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(direction.y) < 0.9);
    let tangent = normalize(cross(direction, helper));
    let bitangent = normalize(cross(direction, tangent));
    let spread = r * 0.45;
    var sum = environment_single(direction);
    sum = sum + environment_single(normalize(direction + tangent * spread));
    sum = sum + environment_single(normalize(direction - tangent * spread));
    sum = sum + environment_single(normalize(direction + bitangent * spread));
    sum = sum + environment_single(normalize(direction - bitangent * spread));
    return sum * 0.2;
}

fn shade_hit(hit: Hit, direction: vec3<f32>, shadow_samples: u32) -> vec3<f32> {
    let light_dir = normalize(uniforms.light.xyz);
    let radius = uniforms.light_params.x;
    let sample_count = max(shadow_samples, 1u);
    let helper = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(light_dir.y) < 0.9);
    let tangent = normalize(cross(light_dir, helper));
    let bitangent = normalize(cross(light_dir, tangent));
    var visible = 0.0;
    for (var i = 0u; i < sample_count; i = i + 1u) {
        let angle = hash12(vec2<f32>(f32(i), hit.point.x + hit.point.z)) * 6.2831853;
        let radial = sqrt((f32(i) + 0.5) / f32(sample_count));
        let offset = tangent * (cos(angle) * radial * radius)
            + bitangent * (sin(angle) * radial * radius);
        if (!hit_scene(hit.point + hit.normal * 0.002, normalize(light_dir + offset)).found) {
            visible = visible + 1.0;
        }
    }
    let ndotl = max(dot(hit.normal, light_dir), 0.0);
    let ndotv = max(dot(hit.normal, -direction), 0.001);
    let direct = ndotl * uniforms.light.w * (visible / f32(sample_count));
    let diffuse = hit.color * (uniforms.light_color.a + direct) * (1.0 - hit.metalness * 0.92);

    // One direct GGX lobe keeps wgpu's metal response in the same parameter
    // space as Vulkan's MaterialGraph path.
    let half_dir = normalize(light_dir + (-direction));
    let ndoth = max(dot(hit.normal, half_dir), 0.0);
    let vdoth = max(dot(-direction, half_dir), 0.0);
    let alpha = max(hit.roughness * hit.roughness, 0.002);
    let alpha2 = alpha * alpha;
    let denom = ndoth * ndoth * (alpha2 - 1.0) + 1.0;
    let distribution = alpha2 / (3.1415926 * denom * denom);
    let k = (hit.roughness + 1.0) * (hit.roughness + 1.0) / 8.0;
    let geometry = (ndotl / (ndotl * (1.0 - k) + k)) * (ndotv / (ndotv * (1.0 - k) + k));
    let ior_f0 = pow((hit.ior - 1.0) / (hit.ior + 1.0), 2.0) * hit.specular * 2.0;
    let f0 = mix(vec3<f32>(ior_f0), hit.color, hit.metalness);
    let fresnel = f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - vdoth, 5.0);
    let specular = fresnel * distribution * geometry / max(4.0 * ndotl * ndotv, 0.001);
    let color = diffuse + specular * ndotl * uniforms.light.w * (visible / f32(sample_count))
        + hit.color * hit.emissive;
    return clamp(color, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn reflected_color(hit: Hit, direction: vec3<f32>, shadow_samples: u32) -> vec3<f32> {
    var color = shade_hit(hit, direction, shadow_samples);
    var current = hit;
    var ray_dir = direction;
    for (var bounce = 0u; bounce < 2u; bounce = bounce + 1u) {
        var refl_weight = clamp(current.reflectivity, 0.0, 1.0);
        if (refl_weight <= 0.001 && current.roughness < 0.38) {
            let ndotv = max(dot(current.normal, -ray_dir), 0.0);
            let f0 = clamp(pow((current.ior - 1.0) / (current.ior + 1.0), 2.0) * current.specular * 2.0, 0.02, 0.16);
            refl_weight = clamp(f0 + (1.0 - f0) * pow(1.0 - ndotv, 5.0), 0.0, 0.75) * (1.0 - current.roughness * 2.4);
        }
        if (refl_weight <= 0.001) { break; }
        let reflected = normalize(ray_dir - 2.0 * dot(ray_dir, current.normal) * current.normal);
        let origin = current.point + current.normal * 0.002;
        let next = hit_scene(origin, reflected);
        let tint = mix(vec3<f32>(1.0), current.color, current.reflectivity);
        if (!next.found) {
            let env = environment(reflected, current.roughness) * tint;
            color = mix(color, env, refl_weight);
            break;
        }
        let next_color = shade_hit(next, reflected, min(shadow_samples, 2u));
        color = mix(color, next_color * tint, refl_weight);
        current = next;
        ray_dir = reflected;
    }
    return color;
}

fn trace_hit(surface_hit: Hit, direction: vec3<f32>, sample_index: u32, allow_gi: bool, sample_budget: u32) -> vec3<f32> {
    var hit = surface_hit;
    if (hit.atlas.w > 0.0) {
        let uv = hit.atlas.xy + hit.uv * hit.atlas.zw;
        let albedo = sample_albedo(uv);
        let data = sample_data(uv);
        let extra = sample_extra(uv);
        hit.color = albedo.rgb;
        hit.emissive = max(hit.emissive, albedo.a);
        hit.roughness = clamp(data.w, 0.03, 1.0);
        hit.metalness = clamp(data.z, 0.0, 1.0);
        hit.reflectivity = hit.metalness;
        hit.specular = clamp(extra.x, 0.0, 1.0);
        hit.transmission = clamp(extra.y, 0.0, 1.0);
        hit.ior = max(extra.z * 4.0, 1.0);
        let nx = data.x * 2.0 - 1.0;
        let ny = data.y * 2.0 - 1.0;
        let nz = sqrt(max(0.0, 1.0 - nx * nx - ny * ny));
        let helper = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(hit.normal.y) < 0.9);
        let tangent = normalize(cross(hit.normal, helper));
        let bitangent = normalize(cross(hit.normal, tangent));
        hit.normal = normalize(tangent * nx + bitangent * ny + hit.normal * nz);
    }
    if (!hit.found) { return uniforms.background.rgb; }
    let primary_shadow = max(u32(uniforms.light_params.y), 1u);
    var color = reflected_color(hit, direction, primary_shadow);

    if (hit.transmission > 0.01) {
        let ndotv = max(dot(hit.normal, -direction), 0.0);
        let f0 = clamp(pow((hit.ior - 1.0) / (hit.ior + 1.0), 2.0), 0.02, 0.16);
        let fresnel = clamp(f0 + (1.0 - f0) * pow(1.0 - ndotv, 5.0), 0.0, 0.92);
        var refracted = refract(direction, hit.normal, 1.0 / max(hit.ior, 1.0));
        if (dot(refracted, refracted) < 0.0001) { refracted = direction; }
        else { refracted = normalize(refracted); }
        let t_hit = hit_scene(hit.point - hit.normal * 0.004, refracted);
        var through = environment(refracted, hit.roughness);
        if (t_hit.found) {
            through = shade_hit(t_hit, refracted, min(primary_shadow, 2u));
        }
        let glass_tint = mix(vec3<f32>(1.0), hit.color, 0.35);
        color = mix(color, through * glass_tint, hit.transmission * (1.0 - fresnel));
    }

    if (allow_gi) {
        let sample_count = max(sample_budget, 1u);
        let helper = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(hit.normal.y) < 0.9);
        let tangent = normalize(cross(hit.normal, helper));
        let bitangent = normalize(cross(hit.normal, tangent));
        var indirect = vec3<f32>(0.0);
        for (var i = 0u; i < sample_count; i = i + 1u) {
            let u = (f32(i) + hash12(vec2<f32>(f32(sample_index), f32(i)))) / f32(sample_count);
            let phi = (f32(i) + hash12(vec2<f32>(f32(i), f32(sample_index)))) * 2.399963;
            let radial = sqrt(u);
            let height = sqrt(max(1.0 - u, 0.0));
            let dir = normalize(
                tangent * (radial * cos(phi))
                    + bitangent * (radial * sin(phi))
                    + hit.normal * height
            );
            let bounce = hit_scene(hit.point + hit.normal * 0.002, dir);
            if (bounce.found) {
                indirect = indirect + shade_hit(bounce, dir, min(primary_shadow, 2u));
            }
        }
        color = color + hit.color * (indirect / f32(sample_count)) * 0.65;
    }

    return clamp(color, vec3<f32>(0.0), vec3<f32>(1.0));
}


