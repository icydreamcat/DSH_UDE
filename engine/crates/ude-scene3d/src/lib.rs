//! Isolated minimal 3D scene layer.
//!
//! This is deliberately not wired into `Document` yet. It validates camera,
//! projection, depth test and Lambert lighting on a tiny box/plane scene.
//! Once the application layer is proven, it can become a precomp/3D layer.

use std::time::Instant;

pub mod material_graph;
pub mod port;
pub use port::*;

pub use material_graph::{
    AtlasObject, BakedMaterial, MaterialAtlasBake, MaterialGraph, MaterialNode, MaterialNodeKind,
    MaterialSample, atlas_tile_for_quality, bake_scene_atlas,
};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scene3d {
    pub camera: Camera,
    #[serde(default)]
    pub light: Light,
    pub objects: Vec<Object>,
    #[serde(default = "default_background")]
    pub background: String,
    #[serde(default)]
    pub render: RenderSettings,
    #[serde(default)]
    pub environment: Environment,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Environment {
    /// Multiplier for the procedural studio environment / IBL contribution.
    #[serde(default = "default_env_intensity")]
    pub intensity: f32,
    /// Rotate the environment around Y, in degrees.
    #[serde(default)]
    pub rotation: f32,
    #[serde(default = "default_env_sky")]
    pub sky: String,
    #[serde(default = "default_env_horizon")]
    pub horizon: String,
    #[serde(default = "default_env_ground")]
    pub ground: String,
    /// Reserved for a future equirectangular HDRI; procedural when empty.
    #[serde(default)]
    pub hdri: Option<String>,
}

fn default_env_intensity() -> f32 {
    1.0
}
fn default_env_sky() -> String {
    "#8FA6C4".to_string()
}
fn default_env_horizon() -> String {
    "#D8D2C8".to_string()
}
fn default_env_ground() -> String {
    "#3A3A3A".to_string()
}

impl Default for Environment {
    fn default() -> Self {
        Self {
            intensity: default_env_intensity(),
            rotation: 0.0,
            sky: default_env_sky(),
            horizon: default_env_horizon(),
            ground: default_env_ground(),
            hdri: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderSettings {
    /// "raster" (default), "raytrace", or "pathtrace"/"gi" (one-bounce path tracing).
    #[serde(default = "default_render_mode")]
    pub mode: String,
    /// Hemisphere samples for `gi`.
    #[serde(default = "default_samples")]
    pub samples: u32,
    /// Maximum indirect bounces; 1 for a one-bounce GI prototype.
    #[serde(default = "default_bounces")]
    pub bounces: u32,
    /// "full" or "selected": only selected objects are ray traced.
    #[serde(default = "default_scope")]
    pub scope: String,
    /// Object indices for `scope: selected`.
    #[serde(default)]
    pub selected_objects: Vec<usize>,
    /// "still" or "video"; video defaults to selective/cheap ray tracing.
    #[serde(default = "default_context")]
    pub context: String,
    /// "draft" | "preview" | "hero" | "custom".
    #[serde(default = "default_quality")]
    pub quality: String,
    /// Explicit user opt-in for ray tracing the whole frame in a video.
    #[serde(default)]
    pub allow_global_pathtrace: bool,
}

impl Scene3d {
    /// Linear camera keyframe interpolation. Empty keyframes returns a clone.
    pub fn at_frame(&self, frame: u32) -> Self {
        let mut scene = self.clone();
        if self.camera.keyframes.is_empty() {
            return scene;
        }
        let mut keys = self.camera.keyframes.clone();
        keys.sort_by_key(|key| key.frame);
        let selected = if frame <= keys[0].frame {
            keys[0].clone()
        } else if frame >= keys[keys.len() - 1].frame {
            keys[keys.len() - 1].clone()
        } else {
            let mut pair = (keys[0].clone(), keys[0].clone());
            for index in 0..keys.len() - 1 {
                if frame >= keys[index].frame && frame <= keys[index + 1].frame {
                    pair = (keys[index].clone(), keys[index + 1].clone());
                    break;
                }
            }
            let span = (pair.1.frame - pair.0.frame).max(1) as f32;
            let t = ((frame - pair.0.frame) as f32 / span).clamp(0.0, 1.0);
            let mix = |a: [f32; 3], b: [f32; 3]| {
                [
                    a[0] + (b[0] - a[0]) * t,
                    a[1] + (b[1] - a[1]) * t,
                    a[2] + (b[2] - a[2]) * t,
                ]
            };
            CameraKeyframe {
                frame,
                position: mix(pair.0.position, pair.1.position),
                target: mix(pair.0.target, pair.1.target),
            }
        };
        scene.camera.position = selected.position;
        scene.camera.target = selected.target;
        scene
    }
}

impl RenderSettings {
    pub fn effective_samples(&self) -> u32 {
        match self.quality.as_str() {
            "draft" => 2,
            "preview" => 8,
            "hero" => 32,
            _ => self.samples.max(1),
        }
    }

    pub fn effective_bounces(&self) -> u32 {
        let base = match self.quality.as_str() {
            "draft" => 0,
            "preview" => 1,
            "hero" => 2,
            _ => self.bounces,
        };
        if self.context == "video" {
            base.min(1)
        } else {
            base
        }
    }
}

impl Default for RenderSettings {
    fn default() -> Self {
        Self {
            mode: default_render_mode(),
            samples: default_samples(),
            bounces: default_bounces(),
            scope: default_scope(),
            selected_objects: Vec::new(),
            context: default_context(),
            quality: default_quality(),
            allow_global_pathtrace: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Camera {
    pub position: [f32; 3],
    pub target: [f32; 3],
    #[serde(default = "default_up")]
    pub up: [f32; 3],
    #[serde(default = "default_fov")]
    pub fov: f32,
    #[serde(default = "default_near")]
    pub near: f32,
    #[serde(default = "default_far")]
    pub far: f32,
    /// Optional camera animation; evaluated by `Scene3d::at_frame`.
    #[serde(default)]
    pub keyframes: Vec<CameraKeyframe>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CameraKeyframe {
    pub frame: u32,
    pub position: [f32; 3],
    pub target: [f32; 3],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Light {
    #[serde(default = "default_light_direction")]
    pub direction: [f32; 3],
    #[serde(default = "default_light_color")]
    pub color: String,
    #[serde(default = "default_intensity")]
    pub intensity: f32,
    #[serde(default = "default_ambient")]
    pub ambient: f32,
    /// Soft-shadow light radius in world units.
    #[serde(default)]
    pub radius: f32,
    /// Shadow rays per shading point; 1 = hard shadow.
    #[serde(default = "default_shadow_samples")]
    pub shadow_samples: u32,
}

impl Default for Light {
    fn default() -> Self {
        Self {
            direction: default_light_direction(),
            color: default_light_color(),
            intensity: default_intensity(),
            ambient: default_ambient(),
            radius: 0.12,
            shadow_samples: 4,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MaterialSpec {
    #[serde(default)]
    pub base_color: Option<String>,
    #[serde(default = "default_roughness")]
    pub roughness: f32,
    #[serde(default)]
    pub metalness: f32,
    #[serde(default = "default_specular")]
    pub specular: f32,
    #[serde(default = "default_ior")]
    pub ior: f32,
    #[serde(default)]
    pub transmission: f32,
    #[serde(default)]
    pub emissive: f32,
    #[serde(default = "default_opacity")]
    pub opacity: f32,
}

fn default_specular() -> f32 {
    0.5
}
fn default_ior() -> f32 {
    1.5
}

fn default_roughness() -> f32 {
    0.5
}
fn default_opacity() -> f32 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Object {
    #[serde(default = "default_shape")]
    pub shape: String,
    #[serde(default)]
    pub position: [f32; 3],
    #[serde(default)]
    pub rotation: [f32; 3],
    #[serde(default = "default_size")]
    pub size: [f32; 3],
    #[serde(default = "default_object_color")]
    pub color: String,
    /// 0..1 mirror mix used by raytrace/gi modes.
    #[serde(default)]
    pub reflectivity: f32,
    /// Emissive gain; a GI bounce can carry this color into other surfaces.
    #[serde(default)]
    pub emissive: f32,
    /// Flat P0 material; overrides color/emissive when present.
    #[serde(default)]
    pub material: Option<MaterialSpec>,
    /// P1 node material; CPU reference renderer bakes it into a material texture.
    #[serde(default)]
    pub material_graph: Option<MaterialGraph>,
}

impl Object {
    pub fn effective_color(&self) -> &str {
        self.material
            .as_ref()
            .and_then(|material| material.base_color.as_deref())
            .unwrap_or(&self.color)
    }

    pub fn effective_emissive(&self) -> f32 {
        self.material
            .as_ref()
            .map(|material| material.emissive)
            .unwrap_or(self.emissive)
    }

    pub fn effective_reflectivity(&self) -> f32 {
        self.material
            .as_ref()
            .map(|material| material.metalness.clamp(0.0, 1.0))
            .unwrap_or(self.reflectivity)
            .clamp(0.0, 1.0)
    }

    pub fn effective_opacity(&self) -> f32 {
        self.material
            .as_ref()
            .map(|material| material.opacity.clamp(0.0, 1.0))
            .unwrap_or(1.0)
    }
}

#[derive(Debug, Clone, Copy)]
struct Vec3 {
    x: f32,
    y: f32,
    z: f32,
}

impl Vec3 {
    fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }
    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }
    fn mul(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }
    fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }
    fn cross(self, other: Self) -> Self {
        Self::new(
            self.y * other.z - self.z * other.y,
            self.z * other.x - self.x * other.z,
            self.x * other.y - self.y * other.x,
        )
    }
    fn length(self) -> f32 {
        self.dot(self).sqrt()
    }
    fn normalize(self) -> Self {
        let l = self.length().max(0.00001);
        self.mul(1.0 / l)
    }
}

#[derive(Clone, Copy)]
struct Vertex {
    world: Vec3,
    color: [f32; 3],
}
struct Triangle {
    a: Vertex,
    b: Vertex,
    c: Vertex,
    normal: Vec3,
}

fn hex_rgb(value: &str) -> [f32; 3] {
    let v = value.trim().trim_start_matches('#');
    let parse = |range: std::ops::Range<usize>| {
        u8::from_str_radix(&v[range], 16).unwrap_or(255) as f32 / 255.0
    };
    if v.len() >= 6 {
        [parse(0..2), parse(2..4), parse(4..6)]
    } else {
        [1.0, 1.0, 1.0]
    }
}

fn rotate(v: Vec3, degrees: [f32; 3]) -> Vec3 {
    let (sx, cx) = degrees[0].to_radians().sin_cos();
    let (sy, cy) = degrees[1].to_radians().sin_cos();
    let (sz, cz) = degrees[2].to_radians().sin_cos();
    let around_x = Vec3::new(v.x, v.y * cx - v.z * sx, v.y * sx + v.z * cx);
    let around_y = Vec3::new(
        around_x.x * cy + around_x.z * sy,
        around_x.y,
        -around_x.x * sy + around_x.z * cy,
    );
    Vec3::new(
        around_y.x * cz - around_y.y * sz,
        around_y.x * sz + around_y.y * cz,
        around_y.z,
    )
}

fn add_triangle(out: &mut Vec<Triangle>, a: Vec3, b: Vec3, c: Vec3, normal: Vec3, color: [f32; 3]) {
    out.push(Triangle {
        a: Vertex { world: a, color },
        b: Vertex { world: b, color },
        c: Vertex { world: c, color },
        normal,
    });
}

#[derive(Debug, Clone, Copy)]
pub struct MeshVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 3],
}

/// Flattened triangle-list vertices for the GPU raster path.
pub fn scene_mesh(scene: &Scene3d) -> Vec<MeshVertex> {
    let mut out = Vec::new();
    for object in &scene.objects {
        for triangle in mesh(object) {
            let normal = [triangle.normal.x, triangle.normal.y, triangle.normal.z];
            for vertex in [triangle.a, triangle.b, triangle.c] {
                out.push(MeshVertex {
                    position: [vertex.world.x, vertex.world.y, vertex.world.z],
                    normal,
                    color: vertex.color,
                });
            }
        }
    }
    out
}

fn triangle_count(object: &Object) -> usize {
    if object.shape == "plane" { 2 } else { 12 }
}

fn mesh(object: &Object) -> Vec<Triangle> {
    let color = hex_rgb(object.effective_color());
    let center = Vec3::new(object.position[0], object.position[1], object.position[2]);
    let size = Vec3::new(
        object.size[0].abs().max(0.001),
        object.size[1].abs().max(0.001),
        object.size[2].abs().max(0.001),
    );
    let mut triangles = Vec::new();
    if object.shape == "plane" {
        let h = size.x * 0.5;
        let d = size.z * 0.5;
        let p = |x: f32, z: f32| center.add(rotate(Vec3::new(x, 0.0, z), object.rotation));
        let n = rotate(Vec3::new(0.0, 1.0, 0.0), object.rotation);
        add_triangle(&mut triangles, p(-h, -d), p(h, -d), p(h, d), n, color);
        add_triangle(&mut triangles, p(-h, -d), p(h, d), p(-h, d), n, color);
    } else {
        let hx = size.x * 0.5;
        let hy = size.y * 0.5;
        let hz = size.z * 0.5;
        let p = |x: f32, y: f32, z: f32| center.add(rotate(Vec3::new(x, y, z), object.rotation));
        let n = |x: f32, y: f32, z: f32| rotate(Vec3::new(x, y, z), object.rotation);
        let front = [
            p(-hx, -hy, hz),
            p(hx, -hy, hz),
            p(hx, hy, hz),
            p(-hx, hy, hz),
        ];
        let back = [
            p(hx, -hy, -hz),
            p(-hx, -hy, -hz),
            p(-hx, hy, -hz),
            p(hx, hy, -hz),
        ];
        add_triangle(
            &mut triangles,
            front[0],
            front[1],
            front[2],
            n(0.0, 0.0, 1.0),
            color,
        );
        add_triangle(
            &mut triangles,
            front[0],
            front[2],
            front[3],
            n(0.0, 0.0, 1.0),
            color,
        );
        add_triangle(
            &mut triangles,
            back[0],
            back[1],
            back[2],
            n(0.0, 0.0, -1.0),
            color,
        );
        add_triangle(
            &mut triangles,
            back[0],
            back[2],
            back[3],
            n(0.0, 0.0, -1.0),
            color,
        );
        add_triangle(
            &mut triangles,
            p(hx, -hy, hz),
            p(hx, -hy, -hz),
            p(hx, hy, -hz),
            n(1.0, 0.0, 0.0),
            color,
        );
        add_triangle(
            &mut triangles,
            p(hx, -hy, hz),
            p(hx, hy, -hz),
            p(hx, hy, hz),
            n(1.0, 0.0, 0.0),
            color,
        );
        add_triangle(
            &mut triangles,
            p(-hx, -hy, -hz),
            p(-hx, -hy, hz),
            p(-hx, hy, hz),
            n(-1.0, 0.0, 0.0),
            color,
        );
        add_triangle(
            &mut triangles,
            p(-hx, -hy, -hz),
            p(-hx, hy, hz),
            p(-hx, hy, -hz),
            n(-1.0, 0.0, 0.0),
            color,
        );
        add_triangle(
            &mut triangles,
            p(-hx, hy, hz),
            p(hx, hy, hz),
            p(hx, hy, -hz),
            n(0.0, 1.0, 0.0),
            color,
        );
        add_triangle(
            &mut triangles,
            p(-hx, hy, hz),
            p(hx, hy, -hz),
            p(-hx, hy, -hz),
            n(0.0, 1.0, 0.0),
            color,
        );
        add_triangle(
            &mut triangles,
            p(-hx, -hy, -hz),
            p(hx, -hy, -hz),
            p(hx, -hy, hz),
            n(0.0, -1.0, 0.0),
            color,
        );
        add_triangle(
            &mut triangles,
            p(-hx, -hy, -hz),
            p(hx, -hy, hz),
            p(-hx, -hy, hz),
            n(0.0, -1.0, 0.0),
            color,
        );
    }
    triangles
}

struct RasterContext {
    position: Vec3,
    right: Vec3,
    up: Vec3,
    forward: Vec3,
    f: f32,
    aspect: f32,
    near: f32,
    far: f32,
    width: u32,
    height: u32,
    light: Vec3,
    light_color: [f32; 3],
    ambient: f32,
    intensity: f32,
}

impl RasterContext {
    fn new(scene: &Scene3d, width: u32, height: u32) -> Self {
        let position = Vec3::new(
            scene.camera.position[0],
            scene.camera.position[1],
            scene.camera.position[2],
        );
        let target = Vec3::new(
            scene.camera.target[0],
            scene.camera.target[1],
            scene.camera.target[2],
        );
        let up = Vec3::new(scene.camera.up[0], scene.camera.up[1], scene.camera.up[2]).normalize();
        let forward = target.sub(position).normalize();
        let right = forward.cross(up).normalize();
        let true_up = right.cross(forward).normalize();
        Self {
            position,
            right,
            up: true_up,
            forward,
            f: 1.0 / (scene.camera.fov.to_radians() * 0.5).tan(),
            aspect: width as f32 / height as f32,
            near: scene.camera.near,
            far: scene.camera.far,
            width,
            height,
            light: Vec3::new(
                scene.light.direction[0],
                scene.light.direction[1],
                scene.light.direction[2],
            )
            .normalize()
            .mul(-1.0),
            light_color: hex_rgb(&scene.light.color),
            ambient: scene.light.ambient,
            intensity: scene.light.intensity,
        }
    }

    fn project(&self, world: Vec3) -> Option<(f32, f32, f32)> {
        let rel = world.sub(self.position);
        let x = rel.dot(self.right);
        let y = rel.dot(self.up);
        let z = rel.dot(self.forward);
        if z <= self.near || z >= self.far {
            return None;
        }
        let ndc_x = (self.f / self.aspect) * x / z;
        let ndc_y = self.f * y / z;
        Some((
            (ndc_x * 0.5 + 0.5) * self.width as f32,
            (1.0 - (ndc_y * 0.5 + 0.5)) * self.height as f32,
            z,
        ))
    }
}

fn render_triangle(
    ctx: &RasterContext,
    triangle: &Triangle,
    width: u32,
    height: u32,
    zbuf: &mut [f32],
    rgba: &mut [u8],
) {
    let (Some(a), Some(b), Some(c)) = (
        ctx.project(triangle.a.world),
        ctx.project(triangle.b.world),
        ctx.project(triangle.c.world),
    ) else {
        return;
    };
    let min_x = a.0.min(b.0).min(c.0).floor().max(0.0) as i32;
    let max_x = a.0.max(b.0).max(c.0).ceil().min(width as f32 - 1.0) as i32;
    let min_y = a.1.min(b.1).min(c.1).floor().max(0.0) as i32;
    let max_y = a.1.max(b.1).max(c.1).ceil().min(height as f32 - 1.0) as i32;
    let area = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    if area.abs() < 0.0001 {
        return;
    }
    let normal = triangle.normal.normalize();
    let diffuse = normal.dot(ctx.light).max(0.0) * ctx.intensity;
    let light_factor = ctx.ambient + diffuse;
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let w0 = ((b.0 - px) * (c.1 - py) - (b.1 - py) * (c.0 - px)) / area;
            let w1 = ((c.0 - px) * (a.1 - py) - (c.1 - py) * (a.0 - px)) / area;
            let w2 = 1.0 - w0 - w1;
            if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                continue;
            }
            let depth = w0 * a.2 + w1 * b.2 + w2 * c.2;
            let index = (y as u32 * width + x as u32) as usize;
            if depth >= zbuf[index] {
                continue;
            }
            zbuf[index] = depth;
            let base = triangle.a.color;
            let color = [
                (base[0] * light_factor + ctx.light_color[0] * diffuse * 0.15).clamp(0.0, 1.0),
                (base[1] * light_factor + ctx.light_color[1] * diffuse * 0.15).clamp(0.0, 1.0),
                (base[2] * light_factor + ctx.light_color[2] * diffuse * 0.15).clamp(0.0, 1.0),
            ];
            let offset = index * 4;
            rgba[offset] = (color[0] * 255.0) as u8;
            rgba[offset + 1] = (color[1] * 255.0) as u8;
            rgba[offset + 2] = (color[2] * 255.0) as u8;
            rgba[offset + 3] = 255;
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RenderStats {
    pub mode: String,
    pub width: u32,
    pub height: u32,
    pub triangles: usize,
    pub primary_rays: u64,
    pub samples: u32,
    pub bounces: u32,
    pub elapsed_ms: u128,
}

/// Render and return the measured pipeline stats.
pub fn render_with_stats_at(
    scene: &Scene3d,
    width: u32,
    height: u32,
    frame: u32,
) -> (Vec<u8>, RenderStats) {
    let compiled = compile(scene, width, height, frame);
    let scene = &compiled.scene;
    let bvh = &compiled.bvh;
    let started = Instant::now();
    let mode = scene.render.mode.clone();
    let triangles: usize = scene.objects.iter().map(triangle_count).sum();
    let selected = scene.render.scope == "selected" && !scene.render.selected_objects.is_empty();
    let base_dir = std::env::current_dir().unwrap_or_default();
    let baked: Vec<Option<BakedMaterial>> = scene
        .objects
        .iter()
        .map(|object| {
            object
                .material_graph
                .as_ref()
                .and_then(|graph| graph.bake(256, 256, &base_dir).ok())
        })
        .collect();
    let rgba = match mode.as_str() {
        "raytrace" if selected => render_selective(scene, bvh, width, height, false, &baked),
        "raytrace" => render_ray(scene, bvh, width, height, false, &baked),
        // `gi` is kept as the earlier prototype name; it is a one-bounce
        // stochastic path tracer, not full Lumen-style GI.
        "pathtrace" | "gi" if selected => render_selective(scene, bvh, width, height, true, &baked),
        "pathtrace" | "gi" => render_ray(scene, bvh, width, height, true, &baked),
        _ => render_raster(scene, width, height),
    };
    let primary_rays = if mode == "pathtrace" || mode == "gi" {
        width as u64 * height as u64 * 4 * scene.render.effective_samples().max(1) as u64
    } else {
        width as u64 * height as u64 * 4
    };
    let stats = RenderStats {
        mode,
        width,
        height,
        triangles,
        primary_rays,
        samples: scene.render.samples,
        bounces: scene.render.bounces,
        elapsed_ms: started.elapsed().as_millis(),
    };
    (rgba, stats)
}

/// Render a scene using the selected reference renderer.
pub fn render(scene: &Scene3d, width: u32, height: u32) -> Vec<u8> {
    render_with_stats(scene, width, height).0
}

/// Render at a specific camera keyframe time.
pub fn render_at(scene: &Scene3d, width: u32, height: u32, frame: u32) -> Vec<u8> {
    render_with_stats_at(scene, width, height, frame).0
}

pub fn render_with_stats(scene: &Scene3d, width: u32, height: u32) -> (Vec<u8>, RenderStats) {
    render_with_stats_at(scene, width, height, 0)
}

/// Raster path: 2x supersampling + z-buffer + planar Lambert.
fn render_raster(scene: &Scene3d, width: u32, height: u32) -> Vec<u8> {
    let ss = 2u32;
    let w = (width * ss).max(1);
    let h = (height * ss).max(1);
    let background = hex_rgb(&scene.background);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for pixel in rgba.chunks_exact_mut(4) {
        pixel[0] = (background[0] * 255.0) as u8;
        pixel[1] = (background[1] * 255.0) as u8;
        pixel[2] = (background[2] * 255.0) as u8;
        pixel[3] = 255;
    }
    let mut zbuf = vec![f32::MAX; (w * h) as usize];
    let ctx = RasterContext::new(scene, w, h);
    for object in &scene.objects {
        for triangle in mesh(object) {
            render_triangle(&ctx, &triangle, w, h, &mut zbuf, &mut rgba);
        }
    }
    let mut out = vec![0u8; (width * height * 4) as usize];
    for y in 0..height {
        for x in 0..width {
            let mut sum = [0u32; 4];
            for sy in 0..ss {
                for sx in 0..ss {
                    let i = (((y * ss + sy) * w + x * ss + sx) * 4) as usize;
                    for c in 0..4 {
                        sum[c] += rgba[i + c] as u32;
                    }
                }
            }
            let o = ((y * width + x) * 4) as usize;
            for c in 0..4 {
                out[o + c] = (sum[c] / (ss * ss)) as u8;
            }
        }
    }
    out
}

#[derive(Clone, Copy)]
struct RayHit {
    t: f32,
    point: Vec3,
    normal: Vec3,
    color: [f32; 3],
    reflectivity: f32,
    emissive: f32,
    object_index: usize,
    uv: [f32; 2],
}

fn inv_rotate(v: Vec3, degrees: [f32; 3]) -> Vec3 {
    rotate(
        rotate(rotate(v, [0.0, 0.0, -degrees[2]]), [0.0, -degrees[1], 0.0]),
        [-degrees[0], 0.0, 0.0],
    )
}

fn hit_object(
    object: &Object,
    origin: Vec3,
    direction: Vec3,
    object_index: usize,
) -> Option<RayHit> {
    let center = Vec3::new(object.position[0], object.position[1], object.position[2]);
    let local_o = inv_rotate(origin.sub(center), object.rotation);
    let local_d = inv_rotate(direction, object.rotation);
    let sizes = [
        object.size[0].abs().max(0.001),
        object.size[1].abs().max(0.001),
        object.size[2].abs().max(0.001),
    ];
    let color = hex_rgb(object.effective_color());
    let reflectivity = object.effective_reflectivity();
    if object.shape == "plane" {
        if local_d.y.abs() < 0.00001 {
            return None;
        }
        let t = -local_o.y / local_d.y;
        if t <= 0.001 {
            return None;
        }
        let p = local_o.add(local_d.mul(t));
        if p.x.abs() > sizes[0] * 0.5 || p.z.abs() > sizes[2] * 0.5 {
            return None;
        }
        let normal = rotate(Vec3::new(0.0, 1.0, 0.0), object.rotation);
        return Some(RayHit {
            t,
            point: origin.add(direction.mul(t)),
            normal: if normal.dot(direction) > 0.0 {
                normal.mul(-1.0)
            } else {
                normal
            },
            color,
            reflectivity,
            emissive: object.effective_emissive().max(0.0),
            object_index,
            uv: [p.x / sizes[0] + 0.5, p.z / sizes[2] + 0.5],
        });
    }
    if object.shape == "sphere" {
        let radius = sizes.iter().copied().fold(f32::MAX, f32::min) * 0.5;
        let a = local_d.dot(local_d);
        let b = 2.0 * local_o.dot(local_d);
        let c = local_o.dot(local_o) - radius * radius;
        let disc = b * b - 4.0 * a * c;
        if disc < 0.0 {
            return None;
        }
        let t = (-b - disc.sqrt()) / (2.0 * a);
        if t <= 0.001 {
            return None;
        }
        let local_p = local_o.add(local_d.mul(t));
        let normal = rotate(local_p.normalize(), object.rotation);
        let uv = [
            local_p.z.atan2(local_p.x) / std::f32::consts::TAU + 0.5,
            (local_p.y / radius).clamp(-1.0, 1.0).asin() / std::f32::consts::PI + 0.5,
        ];
        return Some(RayHit {
            t,
            point: origin.add(direction.mul(t)),
            normal: if normal.dot(direction) > 0.0 {
                normal.mul(-1.0)
            } else {
                normal
            },
            color,
            reflectivity,
            emissive: object.effective_emissive().max(0.0),
            object_index,
            uv,
        });
    }
    // Axis-aligned slab test in object space (OBB).
    let half = Vec3::new(sizes[0] * 0.5, sizes[1] * 0.5, sizes[2] * 0.5);
    let mut tmin = f32::NEG_INFINITY;
    let mut tmax = f32::INFINITY;
    let mut axis = 0usize;
    let origin_values = [local_o.x, local_o.y, local_o.z];
    let direction_values = [local_d.x, local_d.y, local_d.z];
    let half_values = [half.x, half.y, half.z];
    for i in 0..3 {
        if direction_values[i].abs() < 0.00001 {
            if origin_values[i] < -half_values[i] || origin_values[i] > half_values[i] {
                return None;
            }
            continue;
        }
        let mut t1 = (-half_values[i] - origin_values[i]) / direction_values[i];
        let mut t2 = (half_values[i] - origin_values[i]) / direction_values[i];
        if t1 > t2 {
            std::mem::swap(&mut t1, &mut t2);
        }
        if t1 > tmin {
            tmin = t1;
            axis = i;
        }
        tmax = tmax.min(t2);
    }
    if tmax < tmin.max(0.001) {
        return None;
    }
    let t = tmin.max(0.001);
    let local_normal = match axis {
        0 => Vec3::new(if local_o.x > 0.0 { 1.0 } else { -1.0 }, 0.0, 0.0),
        1 => Vec3::new(0.0, if local_o.y > 0.0 { 1.0 } else { -1.0 }, 0.0),
        _ => Vec3::new(0.0, 0.0, if local_o.z > 0.0 { 1.0 } else { -1.0 }),
    };
    let normal = rotate(local_normal, object.rotation);
    let local_p = local_o.add(local_d.mul(t));
    let uv = match axis {
        0 => [local_p.z / sizes[2] + 0.5, local_p.y / sizes[1] + 0.5],
        1 => [local_p.x / sizes[0] + 0.5, local_p.z / sizes[2] + 0.5],
        _ => [local_p.x / sizes[0] + 0.5, local_p.y / sizes[1] + 0.5],
    };
    Some(RayHit {
        t,
        point: origin.add(direction.mul(t)),
        normal: if normal.dot(direction) > 0.0 {
            normal.mul(-1.0)
        } else {
            normal
        },
        color,
        reflectivity,
        emissive: object.effective_emissive().max(0.0),
        object_index,
        uv,
    })
}

fn scene_hit(scene: &Scene3d, bvh: &[BvhNode], origin: Vec3, direction: Vec3) -> Option<RayHit> {
    if bvh.is_empty() {
        let mut best: Option<RayHit> = None;
        for (object_index, object) in scene.objects.iter().enumerate() {
            if let Some(hit) = hit_object(object, origin, direction, object_index) {
                if best.is_none_or(|current| hit.t < current.t) {
                    best = Some(hit);
                }
            }
        }
        return best;
    }
    let mut best: Option<RayHit> = None;
    let mut stack = [0u32; 64];
    stack[0] = 0;
    let mut top = 1usize;
    while top > 0 {
        top -= 1;
        let node = bvh[stack[top] as usize];
        if !ray_box(origin, direction, node.bounds_min, node.bounds_max) {
            continue;
        }
        if node.meta[3] > 0 {
            let object_index = node.meta[2] as usize;
            if let Some(object) = scene.objects.get(object_index) {
                if let Some(hit) = hit_object(object, origin, direction, object_index) {
                    if best.is_none_or(|current| hit.t < current.t) {
                        best = Some(hit);
                    }
                }
            }
        } else if node.meta[0] != u32::MAX && top + 2 <= stack.len() {
            stack[top] = node.meta[0];
            top += 1;
            stack[top] = node.meta[1];
            top += 1;
        }
    }
    best
}

fn ray_box(origin: Vec3, direction: Vec3, bounds_min: [f32; 4], bounds_max: [f32; 4]) -> bool {
    let mut tmin = f32::NEG_INFINITY;
    let mut tmax = f32::INFINITY;
    let o = [origin.x, origin.y, origin.z];
    let d = [direction.x, direction.y, direction.z];
    for i in 0..3 {
        if d[i].abs() < 0.00001 {
            if o[i] < bounds_min[i] || o[i] > bounds_max[i] {
                return false;
            }
            continue;
        }
        let mut t1 = (bounds_min[i] - o[i]) / d[i];
        let mut t2 = (bounds_max[i] - o[i]) / d[i];
        if t1 > t2 {
            std::mem::swap(&mut t1, &mut t2);
        }
        tmin = tmin.max(t1);
        tmax = tmax.min(t2);
        if tmin > tmax {
            return false;
        }
    }
    tmax >= 0.0
}

fn environment_rgb(scene: &Scene3d, direction: Vec3) -> [f32; 3] {
    let up = (direction.y * 0.5 + 0.5).clamp(0.0, 1.0);
    let sky = hex_rgb(&scene.environment.sky);
    let horizon = hex_rgb(&scene.environment.horizon);
    let ground = hex_rgb(&scene.environment.ground);
    let mut color = if up >= 0.5 {
        let t = (up - 0.5) * 2.0;
        [
            horizon[0] + (sky[0] - horizon[0]) * t,
            horizon[1] + (sky[1] - horizon[1]) * t,
            horizon[2] + (sky[2] - horizon[2]) * t,
        ]
    } else {
        let t = up * 2.0;
        [
            ground[0] + (horizon[0] - ground[0]) * t,
            ground[1] + (horizon[1] - ground[1]) * t,
            ground[2] + (horizon[2] - ground[2]) * t,
        ]
    };
    let intensity = scene.environment.intensity.max(0.0);
    color[0] *= intensity;
    color[1] *= intensity;
    color[2] *= intensity;
    color
}

fn trace_ray(
    scene: &Scene3d,
    bvh: &[BvhNode],
    origin: Vec3,
    direction: Vec3,
    depth: u32,
    gi: bool,
    baked: &[Option<BakedMaterial>],
) -> [f32; 3] {
    let background = hex_rgb(&scene.background);
    let Some(mut hit) = scene_hit(scene, bvh, origin, direction) else {
        return if depth == 0 {
            background
        } else {
            environment_rgb(scene, direction)
        };
    };
    if let Some(Some(baked_material)) = baked.get(hit.object_index) {
        let sample = baked_material.sample(hit.uv);
        hit.color = [
            sample.base_color[0],
            sample.base_color[1],
            sample.base_color[2],
        ];
        hit.reflectivity = sample.metalness.clamp(0.0, 1.0);
        hit.emissive = sample.emissive.max(0.0);
        if sample.normal != [0.0, 0.0, 1.0] {
            let helper = if hit.normal.y.abs() < 0.9 {
                Vec3::new(0.0, 1.0, 0.0)
            } else {
                Vec3::new(1.0, 0.0, 0.0)
            };
            let tangent = hit.normal.cross(helper).normalize();
            let bitangent = hit.normal.cross(tangent).normalize();
            hit.normal = tangent
                .mul(sample.normal[0])
                .add(bitangent.mul(sample.normal[1]))
                .add(hit.normal.mul(sample.normal[2]))
                .normalize();
        }
    }
    let light = Vec3::new(
        scene.light.direction[0],
        scene.light.direction[1],
        scene.light.direction[2],
    )
    .normalize()
    .mul(-1.0);
    let light_color = hex_rgb(&scene.light.color);
    let shadow_origin = hit.point.add(hit.normal.mul(0.002));
    let blocked = scene_hit(scene, bvh, shadow_origin, light).is_some();
    let diffuse = if blocked {
        0.0
    } else {
        hit.normal.dot(light).max(0.0) * scene.light.intensity
    };
    let mut color = [
        (hit.color[0] * (scene.light.ambient + diffuse) + light_color[0] * diffuse * 0.18)
            .clamp(0.0, 1.0),
        (hit.color[1] * (scene.light.ambient + diffuse) + light_color[1] * diffuse * 0.18)
            .clamp(0.0, 1.0),
        (hit.color[2] * (scene.light.ambient + diffuse) + light_color[2] * diffuse * 0.18)
            .clamp(0.0, 1.0),
    ];
    for c in 0..3 {
        color[c] = (color[c] + hit.color[c] * hit.emissive).clamp(0.0, 1.0);
    }
    // Metal reflection: tint the environment by the base color, and remove the
    // diffuse lobe by metalness. This is the minimum needed for a valid CPU
    // reference; a full GGX prefilter comes later.
    if hit.reflectivity > 0.001 {
        let reflected = direction
            .sub(hit.normal.mul(2.0 * direction.dot(hit.normal)))
            .normalize();
        let env = environment_rgb(scene, reflected);
        for c in 0..3 {
            let metal_env = env[c] * hit.color[c];
            color[c] = color[c] * (1.0 - hit.reflectivity) + metal_env * hit.reflectivity;
        }
    }
    let max_bounces = scene.render.effective_bounces().clamp(0, 3);
    if gi && depth < max_bounces {
        let samples = scene.render.effective_samples().clamp(1, 64);
        let helper = if hit.normal.y.abs() < 0.9 {
            Vec3::new(0.0, 1.0, 0.0)
        } else {
            Vec3::new(1.0, 0.0, 0.0)
        };
        let tangent = hit.normal.cross(helper).normalize();
        let bitangent = hit.normal.cross(tangent).normalize();
        let mut indirect = [0.0f32; 3];
        for sample in 0..samples {
            let u = (sample as f32 + 0.5) / samples as f32;
            let phi = sample as f32 * 2.399963 + 0.31;
            let radial = u.sqrt();
            let height = (1.0 - u).sqrt();
            let dir = tangent
                .mul(radial * phi.cos())
                .add(bitangent.mul(radial * phi.sin()))
                .add(hit.normal.mul(height))
                .normalize();
            let incoming = trace_ray(scene, bvh, shadow_origin, dir, depth + 1, true, baked);
            indirect[0] += incoming[0];
            indirect[1] += incoming[1];
            indirect[2] += incoming[2];
        }
        let scale = 0.65 / samples as f32;
        for c in 0..3 {
            color[c] = (color[c] + hit.color[c] * indirect[c] * scale).clamp(0.0, 1.0);
        }
    }
    if hit.reflectivity > 0.001 && depth < 2 {
        let reflected = direction
            .sub(hit.normal.mul(2.0 * direction.dot(hit.normal)))
            .normalize();
        let bounce = trace_ray(scene, bvh, shadow_origin, reflected, depth + 1, gi, baked);
        for c in 0..3 {
            color[c] = color[c] * (1.0 - hit.reflectivity) + bounce[c] * hit.reflectivity;
        }
    }
    color
}

struct CameraFrame {
    position: Vec3,
    forward: Vec3,
    right: Vec3,
    up: Vec3,
    tan_half: f32,
    aspect: f32,
}

impl CameraFrame {
    fn new(scene: &Scene3d, width: u32, height: u32) -> Self {
        let position = Vec3::new(
            scene.camera.position[0],
            scene.camera.position[1],
            scene.camera.position[2],
        );
        let target = Vec3::new(
            scene.camera.target[0],
            scene.camera.target[1],
            scene.camera.target[2],
        );
        let up = Vec3::new(scene.camera.up[0], scene.camera.up[1], scene.camera.up[2]).normalize();
        let forward = target.sub(position).normalize();
        let right = forward.cross(up).normalize();
        let up = right.cross(forward).normalize();
        Self {
            position,
            forward,
            right,
            up,
            tan_half: (scene.camera.fov.to_radians() * 0.5).tan(),
            aspect: width as f32 / height as f32,
        }
    }

    fn ray(&self, px: f32, py: f32, width: u32, height: u32) -> Vec3 {
        let ndc_x = (px / width as f32) * 2.0 - 1.0;
        let ndc_y = 1.0 - (py / height as f32) * 2.0;
        self.forward
            .add(self.right.mul(ndc_x * self.aspect * self.tan_half))
            .add(self.up.mul(ndc_y * self.tan_half))
            .normalize()
    }
}

fn render_selective(
    scene: &Scene3d,
    bvh: &[BvhNode],
    width: u32,
    height: u32,
    gi: bool,
    baked: &[Option<BakedMaterial>],
) -> Vec<u8> {
    let mut rgba = render_raster(scene, width, height);
    let selected: std::collections::HashSet<usize> =
        scene.render.selected_objects.iter().copied().collect();
    if selected.is_empty() {
        return rgba;
    }
    let frame = CameraFrame::new(scene, width, height);
    let projector = RasterContext::new(scene, width, height);
    let mut min_x = width as f32;
    let mut min_y = height as f32;
    let mut max_x = 0.0f32;
    let mut max_y = 0.0f32;
    for (index, object) in scene.objects.iter().enumerate() {
        if !selected.contains(&index) {
            continue;
        }
        for triangle in mesh(object) {
            for vertex in [triangle.a.world, triangle.b.world, triangle.c.world] {
                if let Some((x, y, _)) = projector.project(vertex) {
                    min_x = min_x.min(x);
                    min_y = min_y.min(y);
                    max_x = max_x.max(x);
                    max_y = max_y.max(y);
                }
            }
        }
    }
    let min_x = min_x.floor().max(0.0) as i32;
    let min_y = min_y.floor().max(0.0) as i32;
    let max_x = max_x.ceil().min(width as f32 - 1.0) as i32;
    let max_y = max_y.ceil().min(height as f32 - 1.0) as i32;
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let direction = frame.ray(x as f32 + 0.5, y as f32 + 0.5, width, height);
            if let Some(hit) = scene_hit(scene, bvh, frame.position, direction) {
                if selected.contains(&hit.object_index) {
                    let color = trace_ray(scene, bvh, frame.position, direction, 0, gi, baked);
                    let offset = ((y as u32 * width + x as u32) * 4) as usize;
                    rgba[offset] = (color[0].clamp(0.0, 1.0) * 255.0) as u8;
                    rgba[offset + 1] = (color[1].clamp(0.0, 1.0) * 255.0) as u8;
                    rgba[offset + 2] = (color[2].clamp(0.0, 1.0) * 255.0) as u8;
                    rgba[offset + 3] = 255;
                }
            }
        }
    }
    // Receiver pass: the selected hero object casts a shadow and a reflection
    // back into the raster base around its screen bounds. This is intentionally
    // local; it does not ray trace the whole frame.
    let expand_x = (width / 3) as i32;
    let expand_y = (height / 3) as i32;
    let rx0 = (min_x - expand_x).max(0);
    let ry0 = (min_y - expand_y).max(0);
    let rx1 = (max_x + expand_x).min(width as i32 - 1);
    let ry1 = (max_y + expand_y).min(height as i32 - 1);
    let light = Vec3::new(
        scene.light.direction[0],
        scene.light.direction[1],
        scene.light.direction[2],
    )
    .normalize()
    .mul(-1.0);
    for y in ry0..=ry1 {
        for x in rx0..=rx1 {
            let direction = frame.ray(x as f32 + 0.5, y as f32 + 0.5, width, height);
            let Some(hit) = scene_hit(scene, bvh, frame.position, direction) else {
                continue;
            };
            if selected.contains(&hit.object_index) {
                continue;
            }
            let offset = ((y as u32 * width + x as u32) * 4) as usize;
            let mut color = [
                rgba[offset] as f32 / 255.0,
                rgba[offset + 1] as f32 / 255.0,
                rgba[offset + 2] as f32 / 255.0,
            ];
            let shadow_origin = hit.point.add(hit.normal.mul(0.002));
            if scene_hit(scene, bvh, shadow_origin, light)
                .is_some_and(|occluder| selected.contains(&occluder.object_index))
            {
                color = color.map(|channel| channel * 0.52);
            }
            let receiver = &scene.objects[hit.object_index];
            if receiver.reflectivity > 0.01 {
                let reflected = direction
                    .sub(hit.normal.mul(2.0 * direction.dot(hit.normal)))
                    .normalize();
                if let Some(bounce) = scene_hit(scene, bvh, shadow_origin, reflected) {
                    if selected.contains(&bounce.object_index) {
                        let reflected_color =
                            trace_ray(scene, bvh, shadow_origin, reflected, 1, gi, baked);
                        for c in 0..3 {
                            color[c] = color[c] * (1.0 - receiver.reflectivity)
                                + reflected_color[c] * receiver.reflectivity;
                        }
                    }
                }
            }
            rgba[offset] = (color[0].clamp(0.0, 1.0) * 255.0) as u8;
            rgba[offset + 1] = (color[1].clamp(0.0, 1.0) * 255.0) as u8;
            rgba[offset + 2] = (color[2].clamp(0.0, 1.0) * 255.0) as u8;
        }
    }
    rgba
}

fn aces_tonemap(value: f32) -> f32 {
    let x = value.max(0.0);
    (x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)
}

fn render_ray(
    scene: &Scene3d,
    bvh: &[BvhNode],
    width: u32,
    height: u32,
    gi: bool,
    baked: &[Option<BakedMaterial>],
) -> Vec<u8> {
    let ss = 2u32;
    let w = width * ss;
    let h = height * ss;
    let camera_position = Vec3::new(
        scene.camera.position[0],
        scene.camera.position[1],
        scene.camera.position[2],
    );
    let target = Vec3::new(
        scene.camera.target[0],
        scene.camera.target[1],
        scene.camera.target[2],
    );
    let up = Vec3::new(scene.camera.up[0], scene.camera.up[1], scene.camera.up[2]).normalize();
    let forward = target.sub(camera_position).normalize();
    let right = forward.cross(up).normalize();
    let true_up = right.cross(forward).normalize();
    let aspect = width as f32 / height as f32;
    let tan_half = (scene.camera.fov.to_radians() * 0.5).tan();
    use rayon::prelude::*;
    let mut out = vec![0u8; (width * height * 4) as usize];
    out.par_chunks_mut((width * 4) as usize)
        .enumerate()
        .for_each(|(y, row)| {
            for x in 0..width {
                let mut sum = [0.0f32; 3];
                for sy in 0..ss {
                    for sx in 0..ss {
                        let px = (x * ss + sx) as f32 + 0.5;
                        let py = (y as u32 * ss + sy) as f32 + 0.5;
                        let ndc_x = (px / w as f32) * 2.0 - 1.0;
                        let ndc_y = 1.0 - (py / h as f32) * 2.0;
                        let dir = forward
                            .add(right.mul(ndc_x * aspect * tan_half))
                            .add(true_up.mul(ndc_y * tan_half))
                            .normalize();
                        let color = trace_ray(scene, bvh, camera_position, dir, 0, gi, baked);
                        for c in 0..3 {
                            sum[c] += color[c];
                        }
                    }
                }
                let o = (x * 4) as usize;
                for c in 0..3 {
                    row[o + c] =
                        (aces_tonemap(sum[c] / (ss * ss) as f32).clamp(0.0, 1.0) * 255.0) as u8;
                }
                row[o + 3] = 255;
            }
        });
    out
}

fn default_background() -> String {
    "#0B0D12".into()
}
fn default_up() -> [f32; 3] {
    [0.0, 1.0, 0.0]
}
fn default_fov() -> f32 {
    45.0
}
fn default_near() -> f32 {
    0.1
}
fn default_far() -> f32 {
    100.0
}
fn default_light_direction() -> [f32; 3] {
    [-0.4, -1.0, -0.3]
}
fn default_light_color() -> String {
    "#FFFFFF".into()
}
fn default_intensity() -> f32 {
    1.0
}
fn default_ambient() -> f32 {
    0.22
}
fn default_shadow_samples() -> u32 {
    4
}
fn default_shape() -> String {
    "box".into()
}
fn default_size() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}
fn default_object_color() -> String {
    "#C83232".into()
}
fn default_render_mode() -> String {
    "raster".into()
}
fn default_scope() -> String {
    "full".into()
}
fn default_context() -> String {
    "still".into()
}
fn default_quality() -> String {
    "custom".into()
}
fn default_samples() -> u32 {
    8
}
fn default_bounces() -> u32 {
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene() -> Scene3d {
        Scene3d {
            camera: Camera {
                position: [3.0, 2.0, 4.0],
                target: [0.0, 0.5, 0.0],
                up: default_up(),
                fov: 45.0,
                near: 0.1,
                far: 100.0,
                keyframes: Vec::new(),
            },
            light: Light::default(),
            objects: vec![
                Object {
                    shape: "plane".into(),
                    position: [0.0, 0.0, 0.0],
                    rotation: [0.0, 0.0, 0.0],
                    size: [4.0, 0.0, 4.0],
                    color: "#2E5A50".into(),
                    reflectivity: 0.15,
                    emissive: 0.0,
                    material: None,
                    material_graph: None,
                },
                Object {
                    shape: "box".into(),
                    position: [0.0, 0.7, 0.0],
                    rotation: [0.0, 30.0, 0.0],
                    size: [1.2, 1.2, 1.2],
                    color: "#D4AF37".into(),
                    reflectivity: 0.05,
                    emissive: 0.0,
                    material: None,
                    material_graph: None,
                },
            ],
            background: "#0B0D12".into(),
            render: RenderSettings::default(),
            environment: Environment::default(),
        }
    }

    #[test]
    fn cpu_scene_port_matches_render_at() {
        let scene = scene();
        let request = SceneRequest { scene: &scene, width: 96, height: 64, frame: 0 };
        let port = CpuScenePort;
        let out = port.render_scene(&request).expect("cpu port");
        assert_eq!(out, render_at(&scene, 96, 64, 0));
    }

    #[test]
    fn renders_object_above_background() {
        let rgba = render(&scene(), 200, 120);
        let center = (60 * 200 + 100) * 4;
        assert_ne!(&rgba[center..center + 3], &[11, 13, 18]);
    }

    #[test]
    fn selective_raytrace_only_changes_selected_object() {
        let mut selective = scene();
        selective.render.mode = "raytrace".into();
        selective.render.scope = "selected".into();
        selective.render.selected_objects = vec![1];
        let selected_pixels = render(&selective, 160, 100);
        let mut raster = scene();
        raster.render.mode = "raster".into();
        let raster_pixels = render(&raster, 160, 100);
        assert_ne!(
            selected_pixels, raster_pixels,
            "selected hero object must differ from raster"
        );
        let corner = (5 * 160 + 5) * 4;
        assert_eq!(
            &selected_pixels[corner..corner + 3],
            &raster_pixels[corner..corner + 3]
        );
    }

    #[test]
    fn compile_marks_geometry_and_edge_tiles() {
        let scene = scene();
        let compiled = compile(&scene, 320, 180, 0);
        assert!(!compiled.mesh.is_empty());
        assert_eq!(compiled.tiles.tiles_x, 20);
        assert_eq!(compiled.tiles.tiles_y, 12);
        assert_eq!(compiled.tiles.sample_at(0, 0), 1);
        assert!(compiled.tiles.sample_at(160, 90) > 1);
        assert!(compiled.tiles.samples.iter().any(|value| *value > 8));
    }

    #[test]
    fn camera_keyframes_interpolate() {
        let mut scene = scene();
        scene.camera.keyframes = vec![
            CameraKeyframe {
                frame: 0,
                position: [0.0, 1.0, 3.0],
                target: [0.0, 0.0, 0.0],
            },
            CameraKeyframe {
                frame: 10,
                position: [2.0, 1.0, 3.0],
                target: [0.0, 0.0, 0.0],
            },
        ];
        let middle = scene.at_frame(5);
        assert!((middle.camera.position[0] - 1.0).abs() < 0.001);
        assert!((middle.camera.position[1] - 1.0).abs() < 0.001);
    }

    #[test]
    fn quality_presets_bound_samples_and_bounces() {
        let mut settings = RenderSettings::default();
        settings.quality = "hero".into();
        assert_eq!(settings.effective_samples(), 32);
        assert_eq!(settings.effective_bounces(), 2);
        settings.context = "video".into();
        assert_eq!(settings.effective_bounces(), 1);
    }

    #[test]
    fn raytrace_and_gi_modes_render() {
        let mut ray = scene();
        ray.render.mode = "raytrace".into();
        let ray_pixels = render(&ray, 160, 100);
        let center = (55 * 160 + 80) * 4;
        assert_ne!(&ray_pixels[center..center + 3], &[11, 13, 18]);

        let mut gi = scene();
        gi.render.mode = "gi".into();
        gi.render.samples = 8;
        gi.render.bounces = 1;
        let gi_pixels = render(&gi, 160, 100);
        assert_ne!(
            ray_pixels, gi_pixels,
            "one-bounce GI must differ from direct ray tracing"
        );
    }

    #[test]
    fn changes_with_camera() {
        let a = render(&scene(), 100, 80);
        let mut other = scene();
        other.camera.position = [-3.0, 2.0, 4.0];
        let b = render(&other, 100, 80);
        assert_ne!(a, b);
    }
}

#[derive(Debug, Clone)]
pub struct TilePlan {
    pub tile_size: u32,
    pub tiles_x: u32,
    pub tiles_y: u32,
    /// Per-tile GI/path sample budget. 1 is the minimum.
    pub samples: Vec<u32>,
}

impl TilePlan {
    pub fn sample_at(&self, x: u32, y: u32) -> u32 {
        let tx = (x / self.tile_size).min(self.tiles_x.saturating_sub(1));
        let ty = (y / self.tile_size).min(self.tiles_y.saturating_sub(1));
        self.samples
            .get((ty * self.tiles_x + tx) as usize)
            .copied()
            .unwrap_or(1)
    }
}

#[derive(Debug, Clone)]
pub struct CompiledScene {
    pub scene: Scene3d,
    pub mesh: Vec<MeshVertex>,
    pub bvh: Vec<BvhNode>,
    pub tiles: TilePlan,
}

/// CPU planning: evaluate the camera, flatten geometry, and assign per-tile
/// sample budgets. The GPU executes the actual rays from this plan.
pub fn compile(scene: &Scene3d, width: u32, height: u32, frame: u32) -> CompiledScene {
    let scene = scene.at_frame(frame);
    let mesh = scene_mesh(&scene);
    let tile_size = 16u32;
    let tiles_x = width.div_ceil(tile_size).max(1);
    let tiles_y = height.div_ceil(tile_size).max(1);
    let base = scene.render.effective_samples().clamp(1, 16);
    let mut samples = vec![1u32; (tiles_x * tiles_y) as usize];
    let mut edge = vec![false; samples.len()];
    let position = Vec3::new(
        scene.camera.position[0],
        scene.camera.position[1],
        scene.camera.position[2],
    );
    let target = Vec3::new(
        scene.camera.target[0],
        scene.camera.target[1],
        scene.camera.target[2],
    );
    let up = Vec3::new(scene.camera.up[0], scene.camera.up[1], scene.camera.up[2]).normalize();
    let forward = target.sub(position).normalize();
    let right = forward.cross(up).normalize();
    let true_up = right.cross(forward).normalize();
    let f = 1.0 / (scene.camera.fov.to_radians() * 0.5).tan();
    let aspect = width as f32 / height.max(1) as f32;
    let project = |world: Vec3| -> Option<(f32, f32)> {
        let rel = world.sub(position);
        let z = rel.dot(forward);
        if z <= scene.camera.near || z >= scene.camera.far {
            return None;
        }
        let x = rel.dot(right);
        let y = rel.dot(true_up);
        Some((
            ((f / aspect) * x / z * 0.5 + 0.5) * width as f32,
            (1.0 - (f * y / z * 0.5 + 0.5)) * height as f32,
        ))
    };
    for triangle in mesh.chunks_exact(3) {
        let points = [
            project(triangle[0].world()),
            project(triangle[1].world()),
            project(triangle[2].world()),
        ];
        let (Some(a), Some(b), Some(c)) = (points[0], points[1], points[2]) else {
            continue;
        };
        let min_x = a.0.min(b.0).min(c.0);
        let max_x = a.0.max(b.0).max(c.0);
        let min_y = a.1.min(b.1).min(c.1);
        let max_y = a.1.max(b.1).max(c.1);
        let tx0 = (min_x.max(0.0) as u32 / tile_size).min(tiles_x - 1);
        let ty0 = (min_y.max(0.0) as u32 / tile_size).min(tiles_y - 1);
        let tx1 = (max_x.max(0.0) as u32 / tile_size).min(tiles_x - 1);
        let ty1 = (max_y.max(0.0) as u32 / tile_size).min(tiles_y - 1);
        for ty in ty0..=ty1 {
            for tx in tx0..=tx1 {
                samples[(ty * tiles_x + tx) as usize] = base;
            }
        }
        for (x, y) in [(a.0, a.1), (b.0, b.1), (c.0, c.1)] {
            if x < 0.0 || y < 0.0 || x >= width as f32 || y >= height as f32 {
                continue;
            }
            let tx = (x as u32 / tile_size).min(tiles_x - 1);
            let ty = (y as u32 / tile_size).min(tiles_y - 1);
            let index = (ty * tiles_x + tx) as usize;
            samples[index] = samples[index].max(base);
            edge[index] = true;
        }
    }
    for (index, is_edge) in edge.iter().enumerate() {
        if *is_edge {
            samples[index] = (samples[index] * 2).clamp(1, 16);
        }
    }
    let bvh = build_scene_bvh(&scene);
    CompiledScene {
        scene,
        mesh,
        bvh,
        tiles: TilePlan {
            tile_size,
            tiles_x,
            tiles_y,
            samples,
        },
    }
}

impl MeshVertex {
    fn world(&self) -> Vec3 {
        Vec3::new(self.position[0], self.position[1], self.position[2])
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct BvhNode {
    pub bounds_min: [f32; 4],
    pub bounds_max: [f32; 4],
    pub meta: [u32; 4],
}

#[derive(Clone, Copy)]
struct BvhItem {
    object_index: u32,
    min: Vec3,
    max: Vec3,
    center: Vec3,
}

fn object_bounds(object: &Object) -> (Vec3, Vec3) {
    let center = Vec3::new(object.position[0], object.position[1], object.position[2]);
    if object.shape == "sphere" {
        let radius = object.size.iter().copied().fold(f32::MAX, f32::min).abs() * 0.5;
        return (
            Vec3::new(center.x - radius, center.y - radius, center.z - radius),
            Vec3::new(center.x + radius, center.y + radius, center.z + radius),
        );
    }
    let half = Vec3::new(
        object.size[0].abs() * 0.5,
        object.size[1].abs() * 0.5,
        object.size[2].abs() * 0.5,
    );
    let mut min = Vec3::new(f32::MAX, f32::MAX, f32::MAX);
    let mut max = Vec3::new(f32::MIN, f32::MIN, f32::MIN);
    for x in [-half.x, half.x] {
        for y in [-half.y, half.y] {
            for z in [-half.z, half.z] {
                let p = rotate(Vec3::new(x, y, z), object.rotation);
                let p = Vec3::new(p.x + center.x, p.y + center.y, p.z + center.z);
                min = Vec3::new(min.x.min(p.x), min.y.min(p.y), min.z.min(p.z));
                max = Vec3::new(max.x.max(p.x), max.y.max(p.y), max.z.max(p.z));
            }
        }
    }
    (min, max)
}

fn build_bvh(nodes: &mut Vec<BvhNode>, items: &mut [BvhItem]) -> u32 {
    if items.is_empty() {
        let index = nodes.len() as u32;
        nodes.push(BvhNode {
            bounds_min: [0.0; 4],
            bounds_max: [0.0; 4],
            meta: [u32::MAX, u32::MAX, 0, 0],
        });
        return index;
    }
    let mut min = Vec3::new(f32::MAX, f32::MAX, f32::MAX);
    let mut max = Vec3::new(f32::MIN, f32::MIN, f32::MIN);
    for item in items.iter() {
        min = Vec3::new(
            min.x.min(item.min.x),
            min.y.min(item.min.y),
            min.z.min(item.min.z),
        );
        max = Vec3::new(
            max.x.max(item.max.x),
            max.y.max(item.max.y),
            max.z.max(item.max.z),
        );
    }
    if items.len() == 1 {
        let index = nodes.len() as u32;
        nodes.push(BvhNode {
            bounds_min: [min.x, min.y, min.z, 0.0],
            bounds_max: [max.x, max.y, max.z, 0.0],
            meta: [u32::MAX, u32::MAX, items[0].object_index, 1],
        });
        return index;
    }
    let extent = Vec3::new(max.x - min.x, max.y - min.y, max.z - min.z);
    let axis = if extent.x >= extent.y && extent.x >= extent.z {
        0
    } else if extent.y >= extent.z {
        1
    } else {
        2
    };
    items.sort_by(|a, b| {
        let av = if axis == 0 {
            a.center.x
        } else if axis == 1 {
            a.center.y
        } else {
            a.center.z
        };
        let bv = if axis == 0 {
            b.center.x
        } else if axis == 1 {
            b.center.y
        } else {
            b.center.z
        };
        av.partial_cmp(&bv).unwrap_or(std::cmp::Ordering::Equal)
    });
    let middle = items.len() / 2;
    let index = nodes.len() as u32;
    nodes.push(BvhNode {
        bounds_min: [min.x, min.y, min.z, 0.0],
        bounds_max: [max.x, max.y, max.z, 0.0],
        meta: [0; 4],
    });
    let left = build_bvh(nodes, &mut items[..middle]);
    let right = build_bvh(nodes, &mut items[middle..]);
    nodes[index as usize].meta = [left, right, 0, 0];
    index
}

fn build_scene_bvh(scene: &Scene3d) -> Vec<BvhNode> {
    let mut items: Vec<BvhItem> = scene
        .objects
        .iter()
        .enumerate()
        .map(|(index, object)| {
            let (min, max) = object_bounds(object);
            BvhItem {
                object_index: index as u32,
                min,
                max,
                center: Vec3::new(
                    (min.x + max.x) * 0.5,
                    (min.y + max.y) * 0.5,
                    (min.z + max.z) * 0.5,
                ),
            }
        })
        .collect();
    let mut nodes = Vec::new();
    build_bvh(&mut nodes, &mut items);
    nodes
}

/// Reserved interface for a hardware ray-query backend (Vulkan RT / DXR).
///
/// The current wgpu 30 renderer has no ray-query API. This trait keeps the
/// compiled scene backend-agnostic so a future backend can consume it without
/// changing Document or the scene compiler.
pub trait RayBackend {
    fn name(&self) -> &'static str;
    fn available(&self) -> bool;
    fn render(&self, compiled: &CompiledScene, width: u32, height: u32) -> Result<Vec<u8>, String>;
}

/// Placeholder for `VK_KHR_ray_query` / hardware RT. Deliberately unavailable.
pub struct VulkanRayQueryBackend;

impl RayBackend for VulkanRayQueryBackend {
    fn name(&self) -> &'static str {
        "vulkan-ray-query"
    }

    fn available(&self) -> bool {
        false
    }

    fn render(
        &self,
        _compiled: &CompiledScene,
        _width: u32,
        _height: u32,
    ) -> Result<Vec<u8>, String> {
        Err("vulkan ray-query backend is reserved; wgpu 30 has no ray-query API".to_string())
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct BackendStatus {
    pub software: bool,
    pub vulkan_ray_query: bool,
    pub reason: &'static str,
}

pub fn backend_status() -> BackendStatus {
    BackendStatus {
        software: true,
        vulkan_ray_query: VulkanRayQueryBackend.available(),
        reason: "vulkan RT is an interface only; current runtime is wgpu 30 without ray-query",
    }
}

#[cfg(test)]
mod material_tests {
    use super::*;

    #[test]
    fn material_overrides_flat_object_fields() {
        let object = Object {
            shape: "box".into(),
            position: [0.0, 0.0, 0.0],
            rotation: [0.0, 0.0, 0.0],
            size: [1.0, 1.0, 1.0],
            color: "#000000".into(),
            reflectivity: 0.1,
            emissive: 0.0,
            material: Some(MaterialSpec {
                base_color: Some("#FF0000".into()),
                roughness: 0.3,
                metalness: 0.8,
                specular: 0.6,
                ior: 1.6,
                transmission: 0.0,
                emissive: 0.2,
                opacity: 0.75,
            }),
            material_graph: None,
        };
        assert_eq!(object.effective_color(), "#FF0000");
        assert!((object.effective_reflectivity() - 0.8).abs() < f32::EPSILON);
        assert!((object.effective_emissive() - 0.2).abs() < f32::EPSILON);
        assert!((object.effective_opacity() - 0.75).abs() < f32::EPSILON);
    }
}
