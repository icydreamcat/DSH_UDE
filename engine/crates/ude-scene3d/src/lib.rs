//! Isolated minimal 3D scene layer.
//!
//! This is deliberately not wired into `Document` yet. It validates camera,
//! projection, depth test and Lambert lighting on a tiny box/plane scene.
//! Once the application layer is proven, it can become a precomp/3D layer.

use std::time::Instant;

pub mod material_graph;
pub mod port;
mod cpu;
mod graph;
pub use port::*;
pub use cpu::{MeshVertex, RenderStats, render, render_at, render_with_stats, render_with_stats_at, scene_mesh};
pub use graph::{BvhNode, CompiledScene, TilePlan, compile};
pub use graph::backend_status;
pub use graph::BackendStatus;

pub use material_graph::{
    AtlasObject, BakedMaterial, MaterialAtlasBake, MaterialGraph, MaterialNode, MaterialNodeKind,
    MaterialSample, atlas_tile_for_quality, bake_scene_atlas, scene_atlas_cache_key,
};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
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
#[serde(deny_unknown_fields)]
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
#[serde(deny_unknown_fields)]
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
#[serde(deny_unknown_fields)]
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
#[serde(deny_unknown_fields)]
pub struct CameraKeyframe {
    pub frame: u32,
    pub position: [f32; 3],
    pub target: [f32; 3],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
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
#[serde(deny_unknown_fields)]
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
#[serde(deny_unknown_fields)]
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

#[cfg(test)]
mod material_tests {
    use super::{MaterialSpec, Object};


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

#[cfg(test)]
mod strict_input_tests;
