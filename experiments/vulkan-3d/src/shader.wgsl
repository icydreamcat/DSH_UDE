@group(0) @binding(0) var output: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(1) var<storage, read> albedo_atlas: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> data_atlas: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read> extra_atlas: array<vec4<f32>>;

const ATLAS_SIZE: f32 = __ATLAS_SIZE__;
const ATLAS_SIZE_U: u32 = __ATLAS_SIZE_U__;
const ATLAS_MAX_INDEX: i32 = __ATLAS_MAX_INDEX__;

struct Hit {
    found: bool,
    t: f32,
    point: vec3<f32>,
    normal: vec3<f32>,
    color: vec3<f32>,
    reflectivity: f32,
    emissive: f32,
    id: u32,
    uv: vec2<f32>,
    atlas: vec4<f32>,
    metalness: f32,
    specular: f32,
    transmission: f32,
    ior: f32,
    alpha: f32,
};

fn miss() -> Hit {
    return Hit(false, 0.0, vec3<f32>(0.0), vec3<f32>(0.0), vec3<f32>(0.0), 0.0, 0.0, 0xffffffffu, vec2<f32>(0.0), vec4<f32>(0.0), 0.0, 0.5, 0.0, 1.5, 1.0);
}

fn hit_plane(origin: vec3<f32>, direction: vec3<f32>, color: vec3<f32>, reflectivity: f32, half_size: vec2<f32>, id: u32, atlas: vec4<f32>, metalness: f32) -> Hit {
    if (abs(direction.y) < 0.00001) { return miss(); }
    let t = -origin.y / direction.y;
    if (t <= 0.001) { return miss(); }
    let p = origin + direction * t;
    if (abs(p.x) > half_size.x || abs(p.z) > half_size.y) { return miss(); }
    var normal = vec3<f32>(0.0, 1.0, 0.0);
    if (direction.y > 0.0) { normal = -normal; }
    return Hit(true, t, p, normal, color, reflectivity, 0.0, id, vec2<f32>(p.x / (half_size.x * 2.0) + 0.5, p.z / (half_size.y * 2.0) + 0.5), atlas, metalness, 0.5, 0.0, 1.5, 1.0);
}

fn rotate_y(v: vec3<f32>, degrees: f32) -> vec3<f32> {
    let r = radians(degrees);
    let c = cos(r); let s = sin(r);
    return vec3<f32>(v.x * c + v.z * s, v.y, -v.x * s + v.z * c);
}

fn inv_rotate_y(v: vec3<f32>, degrees: f32) -> vec3<f32> {
    return rotate_y(v, -degrees);
}

fn hit_box(origin: vec3<f32>, direction: vec3<f32>, center: vec3<f32>, half: vec3<f32>, rotation: f32, color: vec3<f32>, reflectivity: f32, id: u32, atlas: vec4<f32>, metalness: f32) -> Hit {
    let o = inv_rotate_y(origin - center, rotation);
    let local_direction = inv_rotate_y(direction, rotation);
    var tmin = -1e30;
    var tmax = 1e30;
    var axis = 0u;
    for (var i = 0u; i < 3u; i = i + 1u) {
        let oi = o[i];
        let di = local_direction[i];
        let hi = half[i];
        if (abs(di) < 0.00001) {
            if (oi < -hi || oi > hi) { return miss(); }
        } else {
            var t1 = (-hi - oi) / di;
            var t2 = (hi - oi) / di;
            if (t1 > t2) { let tmp = t1; t1 = t2; t2 = tmp; }
            if (t1 > tmin) { tmin = t1; axis = i; }
            tmax = min(tmax, t2);
            if (tmin > tmax) { return miss(); }
        }
    }
    let t = max(tmin, 0.001);
    var normal = vec3<f32>(0.0);
    if (axis == 0u) { normal = vec3<f32>(select(-1.0, 1.0, o.x > 0.0), 0.0, 0.0); }
    else if (axis == 1u) { normal = vec3<f32>(0.0, select(-1.0, 1.0, o.y > 0.0), 0.0); }
    else { normal = vec3<f32>(0.0, 0.0, select(-1.0, 1.0, o.z > 0.0)); }
    normal = rotate_y(normal, rotation);
    if (dot(normal, direction) > 0.0) { normal = -normal; }
    let local_p = o + local_direction * t;
    var uv = vec2<f32>(local_p.x / (half.x * 2.0) + 0.5, local_p.y / (half.y * 2.0) + 0.5);
    if (axis == 0u) { uv = vec2<f32>(local_p.z / (half.z * 2.0) + 0.5, local_p.y / (half.y * 2.0) + 0.5); }
    else if (axis == 1u) { uv = vec2<f32>(local_p.x / (half.x * 2.0) + 0.5, local_p.z / (half.z * 2.0) + 0.5); }
    return Hit(true, t, origin + direction * t, normal, color, reflectivity, 0.0, id, uv, atlas, metalness, 0.5, 0.0, 1.5, 1.0);
}

fn hit_sphere(origin: vec3<f32>, direction: vec3<f32>, center: vec3<f32>, radius: f32, color: vec3<f32>, reflectivity: f32, id: u32, atlas: vec4<f32>, metalness: f32) -> Hit {
    let oc = origin - center;
    let a = dot(direction, direction);
    let b = 2.0 * dot(oc, direction);
    let c = dot(oc, oc) - radius * radius;
    let disc = b * b - 4.0 * a * c;
    if (disc < 0.0) { return miss(); }
    let t = (-b - sqrt(disc)) / (2.0 * a);
    if (t <= 0.001) { return miss(); }
    let p = origin + direction * t;
    let local = p - center;
    let uv = vec2<f32>(atan2(local.z, local.x) / 6.2831853 + 0.5, asin(clamp(local.y / radius, -1.0, 1.0)) / 3.1415926 + 0.5);
    return Hit(true, t, p, normalize(local), color, reflectivity, 0.0, id, uv, atlas, metalness, 0.5, 0.0, 1.5, 1.0);
}

// __HIT_SCENE__

fn hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(12.9898, 78.233))) * 43758.5453);
}

fn shadow_visibility(hit: Hit, sample_index: u32, sample_count: u32) -> f32 {
    let light = normalize(__LIGHT__);
    let helper = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(light.y) < 0.9);
    let tangent = normalize(cross(light, helper));
    let bitangent = normalize(cross(light, tangent));
    var visible = 0.0;
    for (var i = 0u; i < sample_count; i = i + 1u) {
        let angle = 6.2831853 * hash(vec2<f32>(f32(i), f32(sample_index) + hit.point.x * 7.0 + hit.point.z * 11.0));
        let radial = sqrt((f32(i) + 0.5) / f32(sample_count)) * __SHADOW_RADIUS__;
        let offset = tangent * (cos(angle) * radial) + bitangent * (sin(angle) * radial);
        if (!hit_scene_ex(hit.point + hit.normal * 0.002, normalize(light + offset), hit.id).found) {
            visible = visible + 1.0;
        }
    }
    return visible / f32(sample_count);
}

fn cosine_hemisphere(normal: vec3<f32>, u: f32, v: f32) -> vec3<f32> {
    let helper = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(normal.y) < 0.9);
    let tangent = normalize(cross(normal, helper));
    let bitangent = normalize(cross(normal, tangent));
    let phi = 6.2831853 * u;
    let radial = sqrt(v);
    let height = sqrt(1.0 - v);
    return normalize(tangent * (radial * cos(phi)) + bitangent * (radial * sin(phi)) + normal * height);
}

fn ambient_occlusion(hit: Hit, sample_index: u32) -> f32 {
    var occlusion = 0.0;
    for (var i = 0u; i < 8u; i = i + 1u) {
        let u = hash(vec2<f32>(f32(sample_index) + f32(i) * 7.0, hit.point.x * 17.0 + hit.point.z * 23.0));
        let v = hash(vec2<f32>(f32(i) * 3.0, hit.point.y * 19.0 + 5.0));
        let dir = cosine_hemisphere(hit.normal, u, v);
        let bounce = hit_scene(hit.point + hit.normal * 0.002, dir);
        if (bounce.found && bounce.t < 0.6) {
            occlusion = occlusion + 1.0;
        }
    }
    return occlusion / 8.0;
}

fn atlas_index(x: i32, y: i32) -> u32 {
    let cx = clamp(x, 0, ATLAS_MAX_INDEX);
    let cy = clamp(y, 0, ATLAS_MAX_INDEX);
    return u32(cy) * ATLAS_SIZE_U + u32(cx);
}

fn sample_albedo(uv: vec2<f32>) -> vec4<f32> {
    let p = uv * ATLAS_SIZE - vec2<f32>(0.5);
    let base = vec2<i32>(floor(p));
    let f = fract(p);
    let a = albedo_atlas[atlas_index(base.x, base.y)];
    let b = albedo_atlas[atlas_index(base.x + 1, base.y)];
    let c = albedo_atlas[atlas_index(base.x, base.y + 1)];
    let d = albedo_atlas[atlas_index(base.x + 1, base.y + 1)];
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

fn sample_data(uv: vec2<f32>) -> vec4<f32> {
    let p = uv * ATLAS_SIZE - vec2<f32>(0.5);
    let base = vec2<i32>(floor(p));
    let f = fract(p);
    let a = data_atlas[atlas_index(base.x, base.y)];
    let b = data_atlas[atlas_index(base.x + 1, base.y)];
    let c = data_atlas[atlas_index(base.x, base.y + 1)];
    let d = data_atlas[atlas_index(base.x + 1, base.y + 1)];
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

fn sample_extra(uv: vec2<f32>) -> vec4<f32> {
    let p = uv * ATLAS_SIZE - vec2<f32>(0.5);
    let base = vec2<i32>(floor(p));
    let f = fract(p);
    let a = extra_atlas[atlas_index(base.x, base.y)];
    let b = extra_atlas[atlas_index(base.x + 1, base.y)];
    let c = extra_atlas[atlas_index(base.x, base.y + 1)];
    let d = extra_atlas[atlas_index(base.x + 1, base.y + 1)];
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

const ENV_SKY: vec3<f32> = __ENV_SKY__;
const ENV_HORIZON: vec3<f32> = __ENV_HORIZON__;
const ENV_GROUND: vec3<f32> = __ENV_GROUND__;
const ENV_INTENSITY: f32 = __ENV_INTENSITY__;

fn environment_single(direction: vec3<f32>) -> vec3<f32> {
    let up = clamp(direction.y * 0.5 + 0.5, 0.0, 1.0);
    var color: vec3<f32>;
    if (up >= 0.5) {
        color = mix(ENV_HORIZON, ENV_SKY, (up - 0.5) * 2.0);
    } else {
        color = mix(ENV_GROUND, ENV_HORIZON, up * 2.0);
    }
    let key = normalize(vec3<f32>(-0.45, 0.85, 0.35));
    let softbox = pow(max(dot(direction, key), 0.0), 48.0) * 8.0;
    let fill = pow(max(dot(direction, normalize(vec3<f32>(0.6, 0.2, -0.7))), 0.0), 24.0) * 1.5;
    color = (color + vec3<f32>(1.0, 0.96, 0.88) * softbox + vec3<f32>(0.55, 0.7, 1.0) * fill) * ENV_INTENSITY;
    return color;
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

fn trace(origin: vec3<f32>, direction: vec3<f32>, sample_index: u32) -> vec3<f32> {
    let light = normalize(__LIGHT__);
    var surface_roughness = 0.4;
    var radiance = vec3<f32>(0.0);
    var throughput = vec3<f32>(1.0);
    var ray_origin = origin;
    var ray_dir = direction;
    for (var bounce = 0u; bounce < __BOUNCES__; bounce = bounce + 1u) {
        var hit = hit_scene(ray_origin, ray_dir);
        if (!hit.found) {
            if (bounce == 0u) {
                radiance = radiance + throughput * __BACKGROUND__;
            } else {
                radiance = radiance + throughput * environment(ray_dir, surface_roughness);
            }
            break;
        }
    if (hit.atlas.w > 0.0) {
        let uv = hit.atlas.xy + hit.uv * hit.atlas.zw;
        let albedo = sample_albedo(uv);
        let data = sample_data(uv);
        hit.color = albedo.rgb;
        hit.reflectivity = data.z;
        hit.emissive = albedo.a;
        surface_roughness = data.w;
        let material_extra = sample_extra(uv);
        hit.specular = material_extra.x;
        hit.transmission = material_extra.y;
        hit.ior = max(material_extra.z * 4.0, 1.0);
        hit.alpha = material_extra.w;
        let nx = data.x * 2.0 - 1.0;
        let ny = data.y * 2.0 - 1.0;
        let nz2 = max(0.0, 1.0 - nx * nx - ny * ny);
        let helper = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(hit.normal.y) < 0.9);
        let tangent = normalize(cross(hit.normal, helper));
        let bitangent = normalize(cross(hit.normal, tangent));
        let mapped = normalize(tangent * nx + bitangent * ny + hit.normal * sqrt(nz2));
        hit.normal = mapped;
    }

        let shadow_samples = select(2u, __SHADOW_SAMPLES__, bounce == 0u);
        let visible = shadow_visibility(hit, sample_index + bounce * 17u, shadow_samples);
        let direct = max(dot(hit.normal, light), 0.0) * visible * __LIGHT_INTENSITY__;
        radiance = radiance + throughput * hit.color * direct * (1.0 - hit.reflectivity * 0.9);
        {
            let view_dir = -ray_dir;
            let half_dir = normalize(light + view_dir);
            let ndotl = max(dot(hit.normal, light), 0.0);
            let ndotv = max(dot(hit.normal, view_dir), 0.001);
            let ndoth = max(dot(hit.normal, half_dir), 0.0);
            let vdoth = max(dot(view_dir, half_dir), 0.0);
            let alpha = max(surface_roughness * surface_roughness, 0.002);
            let alpha2 = alpha * alpha;
            let denom = ndoth * ndoth * (alpha2 - 1.0) + 1.0;
            let distribution = alpha2 / (3.1415926 * denom * denom);
            let k = (surface_roughness + 1.0) * (surface_roughness + 1.0) / 8.0;
            let geometry = (ndotl / (ndotl * (1.0 - k) + k)) * (ndotv / (ndotv * (1.0 - k) + k));
            let ior_f0 = pow((hit.ior - 1.0) / (hit.ior + 1.0), 2.0) * hit.specular * 2.0;
            let f0 = mix(vec3<f32>(ior_f0), hit.color, hit.reflectivity);
            let fresnel = f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - vdoth, 5.0);
            let specular = fresnel * distribution * geometry / max(4.0 * ndotl * ndotv, 0.001);
            radiance = radiance + throughput * specular * ndotl * visible * __LIGHT_INTENSITY__;
        }
        if (bounce == 0u) {
            let ao = ambient_occlusion(hit, sample_index);
            radiance = radiance + throughput * hit.color * __AMBIENT__ * (1.0 - ao * 0.75) * (1.0 - hit.reflectivity * 0.8);
            radiance = radiance * (1.0 - ao * 0.55) * mix(0.38, 1.0, visible);
            if (hit.normal.y > 0.5 && abs(hit.point.y) < 0.05) {
                let contact = contact_shadow(hit.point);
                radiance = radiance * (1.0 - contact * 0.5);
            }
        }
        if (bounce == 0u) {
            let reflected = normalize(ray_dir - 2.0 * dot(ray_dir, hit.normal) * hit.normal);
            let env = environment(reflected, surface_roughness);
            let ndotv = max(dot(hit.normal, -ray_dir), 0.001);
            let ior_f0 = pow((hit.ior - 1.0) / (hit.ior + 1.0), 2.0) * hit.specular * 2.0;
            let f0 = mix(vec3<f32>(ior_f0), hit.color, hit.reflectivity);
            let fresnel = f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - ndotv, 5.0);
            radiance = radiance + throughput * fresnel * env * (1.0 - surface_roughness * 0.55);
        }
        let r = hash(vec2<f32>(f32(sample_index) + f32(bounce) * 19.0, hit.point.x * 7.0 + hit.point.z * 11.0));
        var next_dir: vec3<f32>;
        if (hit.transmission > 0.01 && r < hit.transmission) {
            let eta = 1.0 / max(hit.ior, 1.01);
            var refracted = refract(ray_dir, hit.normal, eta);
            if (dot(refracted, refracted) < 0.001) {
                refracted = normalize(ray_dir - 2.0 * dot(ray_dir, hit.normal) * hit.normal);
            }
            next_dir = refracted;
            throughput = throughput * hit.color;
        } else if (r < hit.reflectivity) {
            var reflected = normalize(ray_dir - 2.0 * dot(ray_dir, hit.normal) * hit.normal);
            if (surface_roughness > 0.01) {
                let helper = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(hit.normal.y) < 0.9);
                let tangent = normalize(cross(hit.normal, helper));
                let bitangent = normalize(cross(hit.normal, tangent));
                let jitter = surface_roughness * 0.35;
                let jx = hash(vec2<f32>(f32(sample_index) + f32(bounce) * 31.0, hit.point.x + 4.0)) - 0.5;
                let jy = hash(vec2<f32>(f32(sample_index) + f32(bounce) * 37.0, hit.point.z + 9.0)) - 0.5;
                reflected = normalize(reflected + tangent * (jx * jitter) + bitangent * (jy * jitter));
            }
            next_dir = reflected;
            throughput = throughput * mix(vec3<f32>(1.0), hit.color, hit.reflectivity);
        } else {
            let u = hash(vec2<f32>(f32(sample_index) + f32(bounce) * 5.0, hit.point.z * 13.0 + 3.0));
            next_dir = cosine_hemisphere(hit.normal, r, u);
            throughput = throughput * hit.color;
        }
        if (bounce >= 2u) {
            let probability = clamp(max(throughput.x, max(throughput.y, throughput.z)), 0.05, 0.95);
            if (hash(vec2<f32>(f32(sample_index) + 41.0, hit.point.y + f32(bounce))) > probability) {
                break;
            }
            throughput = throughput / probability;
        }
        ray_origin = hit.point + hit.normal * 0.002;
        ray_dir = next_dir;
    }
    return min(radiance, vec3<f32>(8.0));
}

fn linear_to_srgb(color: vec3<f32>) -> vec3<f32> {
    let low = color * 12.92;
    let high = 1.055 * pow(max(color, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(high, low, color <= vec3<f32>(0.0031308));
}

fn aces(color: vec3<f32>) -> vec3<f32> {
    let a = 2.51; let b = 0.03; let c = 2.43; let d = 0.59; let e = 0.14;
    return clamp((color * (a * color + b)) / (color * (c * color + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let dims = textureDimensions(output);
    if (gid.x >= dims.x || gid.y >= dims.y) { return; }
    let resolution = vec2<f32>(f32(dims.x), f32(dims.y));
    let origin = __CAMERA_ORIGIN__;
    let look_at = __CAMERA_LOOK__;
    let forward = normalize(look_at - origin);
    let right = normalize(cross(forward, vec3<f32>(0.0, 1.0, 0.0)));
    let up = normalize(cross(right, forward));
    let tan_half = __TAN_HALF__;
    let aspect = resolution.x / resolution.y;
    var sum = vec3<f32>(0.0);
    var coverage = 0.0;
    for (var sy = 0u; sy < __SAMPLE_GRID__; sy = sy + 1u) {
        for (var sx = 0u; sx < __SAMPLE_GRID__; sx = sx + 1u) {
            let offset = vec2<f32>(f32(sx), f32(sy)) / f32(__SAMPLE_GRID__) - vec2<f32>(0.5 - 0.5 / f32(__SAMPLE_GRID__));
            let ndc = vec2<f32>(
                ((f32(gid.x) + offset.x) / resolution.x) * 2.0 - 1.0,
                1.0 - ((f32(gid.y) + offset.y) / resolution.y) * 2.0,
            );
            let direction = normalize(forward + right * ndc.x * aspect * tan_half + up * ndc.y * tan_half);
            let primary = hit_scene(origin, direction);
            coverage = coverage + select(0.0, 1.0, primary.found);
            sum = sum + trace(origin, direction, sx + sy * __SAMPLE_GRID__);
        }
    }
    let alpha = select(1.0, coverage / f32(__SAMPLE_GRID__ * __SAMPLE_GRID__), __BACKGROUND_ALPHA__ < 0.999);
    textureStore(output, vec2<i32>(gid.xy), vec4<f32>(linear_to_srgb(aces(sum / f32(__SAMPLE_GRID__ * __SAMPLE_GRID__))), alpha));
}
