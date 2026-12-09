//! Mesh compilation, tile planning, and BVH.

use crate::*;
use crate::cpu::{Vec3, rotate};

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

pub(crate) fn build_scene_bvh(scene: &Scene3d) -> Vec<BvhNode> {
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
#[allow(dead_code)] // reserved backend API; no ray-query implementation yet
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
