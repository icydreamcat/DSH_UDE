//! Minimal P1 material graph: typed nodes, CPU evaluation, and a material ball preview.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use image::RgbaImage;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MaterialGraph {
    #[serde(default)]
    pub nodes: Vec<MaterialNode>,
    #[serde(default)]
    pub output: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaterialNode {
    pub id: u32,
    #[serde(flatten)]
    pub kind: MaterialNodeKind,
    #[serde(default)]
    pub inputs: BTreeMap<String, u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MaterialNodeKind {
    Color {
        color: String,
    },
    Scalar {
        value: f32,
    },
    Uv,
    Texture {
        src: String,
        #[serde(default = "default_scale")]
        scale: [f32; 2],
    },
    Mix,
    Multiply,
    NormalMap {
        #[serde(default = "default_normal_strength")]
        strength: f32,
    },
    BumpHeight {
        #[serde(default = "default_normal_strength")]
        strength: f32,
    },
    Bsdf {
        #[serde(default = "default_bsdf_model")]
        model: String,
        #[serde(default = "default_base_color")]
        base_color: String,
        #[serde(default = "default_roughness")]
        roughness: f32,
        #[serde(default = "default_specular")]
        specular: f32,
        #[serde(default = "default_ior")]
        ior: f32,
        #[serde(default)]
        transmission: f32,
        #[serde(default)]
        emissive: f32,
    },
    Output,
}

fn default_scale() -> [f32; 2] {
    [1.0, 1.0]
}
fn default_normal_strength() -> f32 {
    1.0
}
fn default_bsdf_model() -> String {
    "diffuse".to_string()
}
fn default_base_color() -> String {
    "#CCCCCC".to_string()
}
fn default_roughness() -> f32 {
    0.5
}
fn default_specular() -> f32 {
    0.5
}
fn default_ior() -> f32 {
    1.5
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct MaterialSample {
    pub base_color: [f32; 4],
    pub roughness: f32,
    pub metalness: f32,
    pub specular: f32,
    pub ior: f32,
    pub transmission: f32,
    pub emissive: f32,
    pub alpha: f32,
    pub normal: [f32; 3],
}

impl Default for MaterialSample {
    fn default() -> Self {
        Self {
            base_color: [0.8, 0.8, 0.8, 1.0],
            roughness: 0.5,
            metalness: 0.0,
            specular: 0.5,
            ior: 1.5,
            transmission: 0.0,
            emissive: 0.0,
            alpha: 1.0,
            normal: [0.0, 0.0, 1.0],
        }
    }
}

impl MaterialGraph {
    pub fn validate(&self) -> Result<(), String> {
        if self.nodes.is_empty() {
            return Err("material graph has no nodes".to_string());
        }
        let ids: std::collections::HashSet<u32> = self.nodes.iter().map(|node| node.id).collect();
        if !ids.contains(&self.output) {
            return Err(format!("output node {} does not exist", self.output));
        }
        for node in &self.nodes {
            for (name, id) in &node.inputs {
                if !ids.contains(id) {
                    return Err(format!(
                        "node {} input {name} references missing node {id}",
                        node.id
                    ));
                }
            }
        }
        Ok(())
    }

    pub fn evaluate(&self, uv: [f32; 2], base_dir: &Path) -> Result<MaterialSample, String> {
        self.validate()?;
        let mut evaluator = Evaluator {
            graph: self,
            base_dir,
            cache: HashMap::new(),
            textures: HashMap::new(),
        };
        evaluator.sample(uv)
    }
}

#[derive(Clone)]
enum Value {
    Color([f32; 4]),
    Scalar(f32),
    Normal([f32; 3]),
    Surface(MaterialSample),
}

impl Value {
    fn color(&self) -> [f32; 4] {
        match self {
            Self::Color(value) => *value,
            Self::Scalar(value) => [*value; 4],
            Self::Normal(value) => [
                value[0] * 0.5 + 0.5,
                value[1] * 0.5 + 0.5,
                value[2] * 0.5 + 0.5,
                1.0,
            ],
            Self::Surface(sample) => sample.base_color,
        }
    }

    fn scalar(&self) -> f32 {
        match self {
            Self::Scalar(value) => *value,
            Self::Color(value) => value[0],
            Self::Normal(value) => value[2],
            Self::Surface(sample) => sample.roughness,
        }
    }

    fn normal(&self) -> [f32; 3] {
        match self {
            Self::Normal(value) => *value,
            Self::Surface(sample) => sample.normal,
            _ => [0.0, 0.0, 1.0],
        }
    }
}

struct Evaluator<'a> {
    graph: &'a MaterialGraph,
    base_dir: &'a Path,
    cache: HashMap<u32, Value>,
    textures: HashMap<String, RgbaImage>,
}

impl Evaluator<'_> {
    fn sample(&mut self, uv: [f32; 2]) -> Result<MaterialSample, String> {
        self.cache.clear();
        self.output(uv)
    }

    fn output(&mut self, uv: [f32; 2]) -> Result<MaterialSample, String> {
        let node = self
            .graph
            .nodes
            .iter()
            .find(|node| node.id == self.graph.output)
            .ok_or_else(|| format!("missing output node {}", self.graph.output))?
            .clone();
        if !matches!(node.kind, MaterialNodeKind::Output) {
            return Err("graph output id must point to an output node".to_string());
        }
        if let Some(Value::Surface(sample)) = self.input(&node.inputs, "surface", uv, 0)? {
            return Ok(sample);
        }
        let base = self
            .input(&node.inputs, "base_color", uv, 0)?
            .map(|value| value.color())
            .unwrap_or([0.8, 0.8, 0.8, 1.0]);
        let roughness = self
            .input(&node.inputs, "roughness", uv, 0)?
            .map(|value| value.scalar())
            .unwrap_or(0.5)
            .clamp(0.0, 1.0);
        let metalness = self
            .input(&node.inputs, "metalness", uv, 0)?
            .map(|value| value.scalar())
            .unwrap_or(0.0)
            .clamp(0.0, 1.0);
        let specular = self
            .input(&node.inputs, "specular", uv, 0)?
            .map(|value| value.scalar())
            .unwrap_or(0.5)
            .clamp(0.0, 1.0);
        let ior = self
            .input(&node.inputs, "ior", uv, 0)?
            .map(|value| value.scalar())
            .unwrap_or(1.5)
            .max(1.0);
        let transmission = self
            .input(&node.inputs, "transmission", uv, 0)?
            .map(|value| value.scalar())
            .unwrap_or(0.0)
            .clamp(0.0, 1.0);
        let emissive = self
            .input(&node.inputs, "emissive", uv, 0)?
            .map(|value| value.scalar())
            .unwrap_or(0.0)
            .max(0.0);
        let alpha = self
            .input(&node.inputs, "alpha", uv, 0)?
            .map(|value| value.scalar())
            .unwrap_or(1.0)
            .clamp(0.0, 1.0);
        let normal = self
            .input(&node.inputs, "normal", uv, 0)?
            .map(|value| value.normal())
            .unwrap_or([0.0, 0.0, 1.0]);
        let length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2])
            .sqrt()
            .max(1e-6);
        Ok(MaterialSample {
            base_color: base,
            roughness,
            metalness,
            specular,
            ior,
            transmission,
            emissive,
            alpha,
            normal: [normal[0] / length, normal[1] / length, normal[2] / length],
        })
    }

    fn input(
        &mut self,
        inputs: &BTreeMap<String, u32>,
        name: &str,
        uv: [f32; 2],
        depth: u32,
    ) -> Result<Option<Value>, String> {
        match inputs.get(name) {
            Some(id) => Ok(Some(self.evaluate_node(*id, uv, depth + 1)?)),
            None => Ok(None),
        }
    }

    fn evaluate_node(&mut self, id: u32, uv: [f32; 2], depth: u32) -> Result<Value, String> {
        if depth > 64 {
            return Err("material graph recursion is too deep".to_string());
        }
        if let Some(value) = self.cache.get(&id) {
            return Ok(value.clone());
        }
        let node = self
            .graph
            .nodes
            .iter()
            .find(|node| node.id == id)
            .ok_or_else(|| format!("missing node {id}"))?
            .clone();
        let value = match node.kind {
            MaterialNodeKind::Color { color } => Value::Color(hex_color(&color)),
            MaterialNodeKind::Scalar { value } => Value::Scalar(value),
            MaterialNodeKind::Uv => Value::Color([uv[0], uv[1], 0.0, 1.0]),
            MaterialNodeKind::Texture { src, scale } => {
                let pixel = {
                    let texture = self.texture(&src)?;
                    let width = texture.width().max(1) as f32;
                    let height = texture.height().max(1) as f32;
                    let x = ((uv[0] * scale[0]).rem_euclid(1.0) * width) as u32;
                    let y = ((uv[1] * scale[1]).rem_euclid(1.0) * height) as u32;
                    texture
                        .get_pixel(x.min(texture.width() - 1), y.min(texture.height() - 1))
                        .0
                };
                Value::Color([
                    pixel[0] as f32 / 255.0,
                    pixel[1] as f32 / 255.0,
                    pixel[2] as f32 / 255.0,
                    pixel[3] as f32 / 255.0,
                ])
            }
            MaterialNodeKind::Mix => {
                let factor = self
                    .input(&node.inputs, "factor", uv, depth)?
                    .map(|value| value.scalar())
                    .unwrap_or(0.5);
                let a = self
                    .input(&node.inputs, "a", uv, depth)?
                    .map(|value| value.color())
                    .unwrap_or([0.0, 0.0, 0.0, 1.0]);
                let b = self
                    .input(&node.inputs, "b", uv, depth)?
                    .map(|value| value.color())
                    .unwrap_or([1.0, 1.0, 1.0, 1.0]);
                Value::Color([
                    a[0] + (b[0] - a[0]) * factor,
                    a[1] + (b[1] - a[1]) * factor,
                    a[2] + (b[2] - a[2]) * factor,
                    a[3] + (b[3] - a[3]) * factor,
                ])
            }
            MaterialNodeKind::Multiply => {
                let a = self
                    .input(&node.inputs, "a", uv, depth)?
                    .map(|value| value.color())
                    .unwrap_or([1.0; 4]);
                let b = self
                    .input(&node.inputs, "b", uv, depth)?
                    .map(|value| value.color())
                    .unwrap_or([1.0; 4]);
                Value::Color([a[0] * b[0], a[1] * b[1], a[2] * b[2], a[3] * b[3]])
            }
            MaterialNodeKind::NormalMap { strength } => {
                let color = self
                    .input(&node.inputs, "color", uv, depth)?
                    .map(|value| value.color())
                    .unwrap_or([0.5, 0.5, 1.0, 1.0]);
                Value::Normal([
                    (color[0] * 2.0 - 1.0) * strength,
                    (color[1] * 2.0 - 1.0) * strength,
                    color[2].max(0.0),
                ])
            }
            MaterialNodeKind::BumpHeight { strength } => {
                let Some(height_id) = node.inputs.get("height") else {
                    return Ok(Value::Normal([0.0, 0.0, 1.0]));
                };
                let height_node = self
                    .graph
                    .nodes
                    .iter()
                    .find(|node| node.id == *height_id)
                    .ok_or_else(|| format!("missing height node {height_id}"))?
                    .clone();
                let MaterialNodeKind::Texture { src, scale } = height_node.kind else {
                    return Ok(Value::Normal([0.0, 0.0, 1.0]));
                };
                let (width, height) = {
                    let texture = self.texture(&src)?;
                    (texture.width().max(1), texture.height().max(1))
                };
                let sample_height = |evaluator: &mut Self, u: f32, v: f32| -> f32 {
                    let Ok(texture) = evaluator.texture(&src) else {
                        return 0.0;
                    };
                    let x = ((u * scale[0]).rem_euclid(1.0) * width as f32) as u32;
                    let y = ((v * scale[1]).rem_euclid(1.0) * height as f32) as u32;
                    let pixel = texture.get_pixel(x.min(width - 1), y.min(height - 1)).0;
                    (pixel[0] as f32 * 0.2126 + pixel[1] as f32 * 0.7152 + pixel[2] as f32 * 0.0722)
                        / 255.0
                };
                let texel_u = 1.0 / width as f32;
                let texel_v = 1.0 / height as f32;
                let center = sample_height(self, uv[0], uv[1]);
                let dx = sample_height(self, uv[0] + texel_u, uv[1]) - center;
                let dy = sample_height(self, uv[0], uv[1] + texel_v) - center;
                Value::Normal(normalize([-dx * strength * 8.0, -dy * strength * 8.0, 1.0]))
            }
            MaterialNodeKind::Bsdf {
                model,
                base_color,
                roughness,
                specular,
                ior,
                transmission,
                emissive,
            } => {
                let color = hex_color(&base_color);
                let metalness = if model == "metal" { 1.0 } else { 0.0 };
                let emissive = if model == "emissive" {
                    emissive.max(1.0)
                } else {
                    emissive
                };
                Value::Surface(MaterialSample {
                    base_color: color,
                    roughness: roughness.clamp(0.0, 1.0),
                    metalness,
                    specular: specular.clamp(0.0, 1.0),
                    ior: ior.max(1.0),
                    transmission: transmission.clamp(0.0, 1.0),
                    emissive,
                    alpha: color[3],
                    normal: [0.0, 0.0, 1.0],
                })
            }
            MaterialNodeKind::Output => {
                return Err("output node cannot be evaluated as input".to_string());
            }
        };
        self.cache.insert(id, value.clone());
        Ok(value)
    }

    fn texture(&mut self, src: &str) -> Result<&RgbaImage, String> {
        if !self.textures.contains_key(src) {
            let path = Path::new(src);
            let path = if path.is_absolute() {
                path.to_path_buf()
            } else {
                self.base_dir.join(path)
            };
            let image = image::open(&path)
                .map_err(|error| format!("texture {}: {error}", path.display()))?
                .to_rgba8();
            self.textures.insert(src.to_string(), image);
        }
        Ok(self.textures.get(src).expect("inserted"))
    }
}

fn hex_color(hex: &str) -> [f32; 4] {
    let raw = hex.trim().trim_start_matches('#');
    let channel = |range: std::ops::Range<usize>, fallback: u8| {
        raw.get(range)
            .and_then(|value| u8::from_str_radix(value, 16).ok())
            .unwrap_or(fallback) as f32
            / 255.0
    };
    [
        channel(0..2, 255),
        channel(2..4, 255),
        channel(4..6, 255),
        if raw.len() >= 8 {
            channel(6..8, 255)
        } else {
            1.0
        },
    ]
}

/// Render a simple material ball to RGBA. This is a functional test, not the
/// final 2D/3D renderer: it exercises texture sampling, normal maps, roughness,
/// metalness and output channels through the CPU evaluator.
pub fn render_material_preview(
    graph: &MaterialGraph,
    width: u32,
    height: u32,
    base_dir: &Path,
) -> Result<Vec<u8>, String> {
    graph.validate()?;
    let width = width.max(1);
    let height = height.max(1);
    let light = normalize([-0.4, 0.8, 0.5]);
    let mut evaluator = Evaluator {
        graph,
        base_dir,
        cache: HashMap::new(),
        textures: HashMap::new(),
    };
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    for y in 0..height {
        for x in 0..width {
            let ndc = [
                (x as f32 + 0.5) / width as f32 * 2.0 - 1.0,
                1.0 - (y as f32 + 0.5) / height as f32 * 2.0,
            ];
            let index = ((y * width + x) * 4) as usize;
            let Some((point, normal)) = sphere_hit(ndc) else {
                let shade = ((ndc[1] + 1.0) * 0.5 * 28.0 + 12.0) as u8;
                pixels[index] = shade;
                pixels[index + 1] = shade;
                pixels[index + 2] = shade + 2;
                pixels[index + 3] = 255;
                continue;
            };
            let uv = [
                (point[2].atan2(point[0]) / (std::f32::consts::TAU)) + 0.5,
                point[1].clamp(-1.0, 1.0).asin() / std::f32::consts::PI + 0.5,
            ];
            let Some(mut sample) = evaluator.sample(uv).ok() else {
                pixels[index] = 255;
                pixels[index + 1] = 0;
                pixels[index + 2] = 255;
                pixels[index + 3] = 255;
                continue;
            };
            let tangent = normalize([-point[2], 0.0, point[0]]);
            let bitangent = cross(normal, tangent);
            let mapped = normalize([
                tangent[0] * sample.normal[0]
                    + bitangent[0] * sample.normal[1]
                    + normal[0] * sample.normal[2],
                tangent[1] * sample.normal[0]
                    + bitangent[1] * sample.normal[1]
                    + normal[1] * sample.normal[2],
                tangent[2] * sample.normal[0]
                    + bitangent[2] * sample.normal[1]
                    + normal[2] * sample.normal[2],
            ]);
            let diffuse = mapped[0] * light[0] + mapped[1] * light[1] + mapped[2] * light[2];
            let diffuse = diffuse.max(0.0);
            let view = [0.0, 0.0, 1.0];
            let half = normalize([light[0] + view[0], light[1] + view[1], light[2] + view[2]]);
            let specular_power = 8.0 + (1.0 - sample.roughness) * 120.0;
            let specular = (mapped[0] * half[0] + mapped[1] * half[1] + mapped[2] * half[2])
                .max(0.0)
                .powf(specular_power)
                * (1.0 - sample.roughness)
                * (0.25 + sample.metalness);
            let base = [
                sample.base_color[0],
                sample.base_color[1],
                sample.base_color[2],
            ];
            let mut color = [
                base[0] * (0.16 + diffuse)
                    + specular * (1.0 - sample.metalness + base[0] * sample.metalness),
                base[1] * (0.16 + diffuse)
                    + specular * (1.0 - sample.metalness + base[1] * sample.metalness),
                base[2] * (0.16 + diffuse)
                    + specular * (1.0 - sample.metalness + base[2] * sample.metalness),
            ];
            color[0] += base[0] * sample.emissive;
            color[1] += base[1] * sample.emissive;
            color[2] += base[2] * sample.emissive;
            sample.alpha = sample.alpha.clamp(0.0, 1.0);
            pixels[index] = (linear_to_srgb(color[0]) * 255.0).clamp(0.0, 255.0) as u8;
            pixels[index + 1] = (linear_to_srgb(color[1]) * 255.0).clamp(0.0, 255.0) as u8;
            pixels[index + 2] = (linear_to_srgb(color[2]) * 255.0).clamp(0.0, 255.0) as u8;
            pixels[index + 3] = (sample.alpha * 255.0) as u8;
        }
    }
    Ok(pixels)
}

fn sphere_hit(ndc: [f32; 2]) -> Option<([f32; 3], [f32; 3])> {
    let origin = [0.0, 0.0, 3.2];
    let direction = normalize([ndc[0], ndc[1], -1.7]);
    let b = 2.0 * (origin[0] * direction[0] + origin[1] * direction[1] + origin[2] * direction[2]);
    let c = origin[0] * origin[0] + origin[1] * origin[1] + origin[2] * origin[2] - 1.0;
    let discriminant = b * b - 4.0 * c;
    if discriminant < 0.0 {
        return None;
    }
    let t = (-b - discriminant.sqrt()) / 2.0;
    if t <= 0.0 {
        return None;
    }
    let point = [
        origin[0] + direction[0] * t,
        origin[1] + direction[1] * t,
        origin[2] + direction[2] * t,
    ];
    Some((point, normalize(point)))
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalize(value: [f32; 3]) -> [f32; 3] {
    let length = (value[0] * value[0] + value[1] * value[1] + value[2] * value[2])
        .sqrt()
        .max(1e-6);
    [value[0] / length, value[1] / length, value[2] / length]
}

fn linear_to_srgb(value: f32) -> f32 {
    let value = value.clamp(0.0, 1.0);
    if value <= 0.0031308 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_constant_graph() {
        let graph = MaterialGraph {
            nodes: vec![
                MaterialNode {
                    id: 0,
                    kind: MaterialNodeKind::Color {
                        color: "#FF0000".into(),
                    },
                    inputs: BTreeMap::new(),
                },
                MaterialNode {
                    id: 1,
                    kind: MaterialNodeKind::Scalar { value: 0.25 },
                    inputs: BTreeMap::new(),
                },
                MaterialNode {
                    id: 2,
                    kind: MaterialNodeKind::Output,
                    inputs: BTreeMap::from([("base_color".into(), 0), ("roughness".into(), 1)]),
                },
            ],
            output: 2,
        };
        let sample = graph.evaluate([0.5, 0.5], Path::new(".")).expect("sample");
        assert!((sample.base_color[0] - 1.0).abs() < 1e-5);
        assert!((sample.roughness - 0.25).abs() < 1e-5);
    }
}

/// Evaluate a graph over a flat UV plane. Useful for 2D material layers.
pub fn render_material_swatch(
    graph: &MaterialGraph,
    width: u32,
    height: u32,
    base_dir: &Path,
) -> Result<Vec<u8>, String> {
    graph.validate()?;
    let width = width.max(1);
    let height = height.max(1);
    let mut evaluator = Evaluator {
        graph,
        base_dir,
        cache: HashMap::new(),
        textures: HashMap::new(),
    };
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    for y in 0..height {
        for x in 0..width {
            let uv = [
                (x as f32 + 0.5) / width as f32,
                (y as f32 + 0.5) / height as f32,
            ];
            let sample = evaluator.sample(uv)?;
            let index = ((y * width + x) * 4) as usize;
            pixels[index] = (sample.base_color[0].clamp(0.0, 1.0) * 255.0) as u8;
            pixels[index + 1] = (sample.base_color[1].clamp(0.0, 1.0) * 255.0) as u8;
            pixels[index + 2] = (sample.base_color[2].clamp(0.0, 1.0) * 255.0) as u8;
            pixels[index + 3] = (sample.alpha * 255.0) as u8;
        }
    }
    Ok(pixels)
}

/// A baked material texture for the CPU reference renderer.
#[derive(Clone)]
pub struct BakedMaterial {
    width: u32,
    height: u32,
    samples: Vec<MaterialSample>,
}

impl MaterialGraph {
    pub fn bake(&self, width: u32, height: u32, base_dir: &Path) -> Result<BakedMaterial, String> {
        self.validate()?;
        let width = width.max(1);
        let height = height.max(1);
        let mut evaluator = Evaluator {
            graph: self,
            base_dir,
            cache: HashMap::new(),
            textures: HashMap::new(),
        };
        let mut samples = Vec::with_capacity((width * height) as usize);
        for y in 0..height {
            for x in 0..width {
                let uv = [
                    (x as f32 + 0.5) / width as f32,
                    (y as f32 + 0.5) / height as f32,
                ];
                samples.push(evaluator.sample(uv)?);
            }
        }
        Ok(BakedMaterial {
            width,
            height,
            samples,
        })
    }
}

impl BakedMaterial {
    pub fn sample(&self, uv: [f32; 2]) -> MaterialSample {
        let x = uv[0].rem_euclid(1.0) * self.width as f32 - 0.5;
        let y = uv[1].rem_euclid(1.0) * self.height as f32 - 0.5;
        let x0 = x.floor() as i32;
        let y0 = y.floor() as i32;
        let fx = x - x0 as f32;
        let fy = y - y0 as f32;
        let at = |ix: i32, iy: i32| {
            let ix = ix.rem_euclid(self.width as i32) as u32;
            let iy = iy.rem_euclid(self.height as i32) as u32;
            self.samples[(iy * self.width + ix) as usize]
        };
        let a = at(x0, y0);
        let b = at(x0 + 1, y0);
        let c = at(x0, y0 + 1);
        let d = at(x0 + 1, y0 + 1);
        let mut out = MaterialSample::default();
        for channel in 0..4 {
            out.base_color[channel] =
                (a.base_color[channel] * (1.0 - fx) + b.base_color[channel] * fx) * (1.0 - fy)
                    + (c.base_color[channel] * (1.0 - fx) + d.base_color[channel] * fx) * fy;
        }
        for channel in 0..3 {
            out.normal[channel] = (a.normal[channel] * (1.0 - fx) + b.normal[channel] * fx)
                * (1.0 - fy)
                + (c.normal[channel] * (1.0 - fx) + d.normal[channel] * fx) * fy;
        }
        out.roughness = (a.roughness * (1.0 - fx) + b.roughness * fx) * (1.0 - fy)
            + (c.roughness * (1.0 - fx) + d.roughness * fx) * fy;
        out.metalness = (a.metalness * (1.0 - fx) + b.metalness * fx) * (1.0 - fy)
            + (c.metalness * (1.0 - fx) + d.metalness * fx) * fy;
        out.emissive = (a.emissive * (1.0 - fx) + b.emissive * fx) * (1.0 - fy)
            + (c.emissive * (1.0 - fx) + d.emissive * fx) * fy;
        out.alpha = (a.alpha * (1.0 - fx) + b.alpha * fx) * (1.0 - fy)
            + (c.alpha * (1.0 - fx) + d.alpha * fx) * fy;
        out
    }
}

/// Shared atlas layout consumed by both wgpu and Vulkan.
#[derive(Debug, Clone)]
pub struct AtlasObject {
    pub rect: [f32; 4],
    pub metalness: f32,
    pub emissive: f32,
}

#[derive(Debug, Clone)]
pub struct MaterialAtlasBake {
    pub size: u32,
    pub tile: u32,
    pub albedo: Vec<f32>,
    pub data: Vec<f32>,
    pub extra: Vec<f32>,
    pub objects: Vec<Option<AtlasObject>>,
    pub hash: u64,
}

pub fn atlas_tile_for_quality(quality: &str) -> u32 {
    match quality {
        "hero" | "final" => 512,
        _ => 256,
    }
}

fn fnv1a_byte(hash: u64, byte: u8) -> u64 {
    (hash ^ u64::from(byte)).wrapping_mul(1099511628211)
}

fn fnv1a_bytes(mut hash: u64, bytes: &[u8]) -> u64 {
    for &byte in bytes {
        hash = fnv1a_byte(hash, byte);
    }
    hash
}

/// Compute a deterministic cache key for a scene's baked MaterialGraph atlas.
///
/// Returns `None` when no object in `scene` defines a `material_graph`.
/// Includes each texture file's resolved path, byte length, and modification
/// timestamp so overwriting an image on disk invalidates the cached atlas.
pub fn scene_atlas_cache_key(
    scene: &crate::Scene3d,
    tile: u32,
    base_dir: &Path,
) -> Option<u64> {
    if !scene.objects.iter().any(|object| object.material_graph.is_some()) {
        return None;
    }
    let tile = tile.max(64).min(512);
    let mut hash = 1469598103934665603u64;
    hash = fnv1a_bytes(hash, &tile.to_le_bytes());
    hash = fnv1a_bytes(hash, &(scene.objects.len() as u64).to_le_bytes());
    let mut slot = 0u32;
    for (index, object) in scene.objects.iter().enumerate() {
        let Some(graph) = object.material_graph.as_ref() else {
            continue;
        };
        if slot >= 16 {
            break;
        }
        hash = fnv1a_bytes(hash, &(index as u64).to_le_bytes());
        hash = fnv1a_bytes(hash, format!("{graph:?}").as_bytes());
        for node in &graph.nodes {
            if let MaterialNodeKind::Texture { src, .. } = &node.kind {
                let raw = Path::new(src);
                let resolved = if raw.is_absolute() {
                    raw.to_path_buf()
                } else {
                    base_dir.join(raw)
                };
                hash = fnv1a_bytes(hash, resolved.to_string_lossy().as_bytes());
                if let Ok(meta) = std::fs::metadata(&resolved) {
                    hash = fnv1a_bytes(hash, &meta.len().to_le_bytes());
                    if let Ok(modified) = meta.modified()
                        && let Ok(dur) = modified.duration_since(std::time::UNIX_EPOCH)
                    {
                        hash = fnv1a_bytes(hash, &dur.as_nanos().to_le_bytes());
                    }
                }
            }
        }
        slot += 1;
    }
    Some(hash)
}

/// Bake all MaterialGraph objects in a scene into one 4x4 atlas.
///
/// Layout (same for wgpu and Vulkan):
///   albedo: rgb = base color, a = emissive
///   data:   xy = normal.xy, z = metalness, w = roughness
///   extra:  x = specular, y = transmission, z = ior / 4, w = alpha
pub fn bake_scene_atlas(
    scene: &crate::Scene3d,
    tile: u32,
    base_dir: &Path,
) -> Result<MaterialAtlasBake, String> {
    let tile = tile.max(64).min(512);
    if !scene.objects.iter().any(|object| object.material_graph.is_some()) {
        return Ok(MaterialAtlasBake {
            size: 0,
            tile,
            albedo: Vec::new(),
            data: Vec::new(),
            extra: Vec::new(),
            objects: vec![None; scene.objects.len()],
            hash: 0,
        });
    }
    let size = tile * 4;
    let mut albedo = vec![0.0f32; (size * size * 4) as usize];
    let mut data = vec![0.0f32; (size * size * 4) as usize];
    let mut extra = vec![0.0f32; (size * size * 4) as usize];
    let mut objects = vec![None; scene.objects.len()];
    let mut slot = 0u32;
    for (index, object) in scene.objects.iter().enumerate() {
        let Some(graph) = object.material_graph.as_ref() else {
            continue;
        };
        if slot >= 16 {
            break;
        }
        let baked = graph.bake(tile, tile, base_dir)?;
        let tx = slot % 4;
        let ty = slot / 4;
        let mut metal_sum = 0.0f32;
        let mut emissive_sum = 0.0f32;
        for y in 0..tile {
            for x in 0..tile {
                let sample = baked.samples[(y * tile + x) as usize];
                metal_sum += sample.metalness;
                emissive_sum += sample.emissive;
                let offset = (((ty * tile + y) * size + tx * tile + x) * 4) as usize;
                albedo[offset] = sample.base_color[0];
                albedo[offset + 1] = sample.base_color[1];
                albedo[offset + 2] = sample.base_color[2];
                albedo[offset + 3] = sample.emissive;
                data[offset] = sample.normal[0] * 0.5 + 0.5;
                data[offset + 1] = sample.normal[1] * 0.5 + 0.5;
                data[offset + 2] = sample.metalness;
                data[offset + 3] = sample.roughness;
                extra[offset] = sample.specular;
                extra[offset + 1] = sample.transmission;
                extra[offset + 2] = sample.ior / 4.0;
                extra[offset + 3] = sample.alpha;
            }
        }
        let count = (tile * tile) as f32;
        objects[index] = Some(AtlasObject {
            rect: [
                (tx * tile) as f32 / size as f32,
                (ty * tile) as f32 / size as f32,
                tile as f32 / size as f32,
                tile as f32 / size as f32,
            ],
            metalness: (metal_sum / count).clamp(0.0, 1.0),
            emissive: (emissive_sum / count).max(0.0),
        });
        slot += 1;
    }
    let hash = scene_atlas_cache_key(scene, tile, base_dir).unwrap_or(0);
    Ok(MaterialAtlasBake {
        size,
        tile,
        albedo,
        data,
        extra,
        objects,
        hash,
    })
}

#[cfg(test)]
mod atlas_cache_tests {
    use super::*;
    use crate::{Camera, Environment, Light, Object, RenderSettings, Scene3d};

    fn base_scene(objects: Vec<Object>) -> Scene3d {
        Scene3d {
            camera: Camera {
                position: [0.0, 1.0, 4.0],
                target: [0.0, 0.5, 0.0],
                up: [0.0, 1.0, 0.0],
                fov: 45.0,
                near: 0.1,
                far: 100.0,
                keyframes: Vec::new(),
            },
            light: Light::default(),
            objects,
            background: "#0B0D12".to_string(),
            render: RenderSettings::default(),
            environment: Environment::default(),
        }
    }

    fn box_obj(material_graph: Option<MaterialGraph>) -> Object {
        Object {
            shape: "box".to_string(),
            position: [0.0, 0.5, 0.0],
            rotation: [0.0, 0.0, 0.0],
            size: [1.0, 1.0, 1.0],
            color: "#CCCCCC".to_string(),
            reflectivity: 0.0,
            emissive: 0.0,
            material: None,
            material_graph,
        }
    }

    #[test]
    fn empty_material_graph_atlas_skips_allocation_and_key() {
        let scene = base_scene(vec![box_obj(None)]);
        assert_eq!(scene_atlas_cache_key(&scene, 256, Path::new(".")), None);
        let baked = bake_scene_atlas(&scene, 256, Path::new(".")).expect("bake");
        assert_eq!(baked.size, 0);
        assert!(baked.albedo.is_empty());
        assert!(baked.data.is_empty());
        assert!(baked.extra.is_empty());
        assert_eq!(baked.objects.len(), 1);
    }

    #[test]
    fn cache_key_ignores_camera_and_tracks_texture_changes() {
        let tmp = std::env::temp_dir().join(format!("ude-atlas-key-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        let tex_path = tmp.join("tex.png");
        let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 0, 0, 255]));
        img.save(&tex_path).expect("save tex");

        let graph = MaterialGraph {
            output: 2,
            nodes: vec![
                MaterialNode {
                    id: 1,
                    kind: MaterialNodeKind::Texture {
                        src: tex_path.to_string_lossy().to_string(),
                        scale: [1.0, 1.0],
                    },
                    inputs: BTreeMap::new(),
                },
                MaterialNode {
                    id: 2,
                    kind: MaterialNodeKind::Output,
                    inputs: BTreeMap::from([("base_color".to_string(), 1)]),
                },
            ],
        };
        let mut s1 = base_scene(vec![box_obj(Some(graph.clone()))]);
        let k1 = scene_atlas_cache_key(&s1, 256, &tmp).expect("key1");
        s1.camera.position = [3.0, 2.0, 1.0];
        s1.light.intensity = 2.0;
        let k2 = scene_atlas_cache_key(&s1, 256, &tmp).expect("key2");
        assert_eq!(k1, k2, "camera/light changes must not invalidate atlas key");

        let k_hero = scene_atlas_cache_key(&s1, 512, &tmp).expect("key hero");
        assert_ne!(k1, k_hero, "tile size change must invalidate atlas key");

        let mut g2 = graph;
        g2.nodes.push(MaterialNode {
            id: 3,
            kind: MaterialNodeKind::Scalar { value: 0.2 },
            inputs: BTreeMap::new(),
        });
        let s3 = base_scene(vec![box_obj(Some(g2))]);
        let k3 = scene_atlas_cache_key(&s3, 256, &tmp).expect("key3");
        assert_ne!(k1, k3, "material graph change must invalidate atlas key");

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
