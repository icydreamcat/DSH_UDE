# 3D renderer actual flow

Snapshot: `v0.8.43`. Isolated renderer + native `LayerKind::Scene3d`.

## 1. MCP boundary

```text
scene3d_preview(scene, width, height, path)
  → parse Scene3d JSON
  → validate mode and size
  → cap pathtrace at 1920×1080
  → render_with_stats()
  → PNG encode
  → write workspace path
  → return text + image + stats
```

## 1a. Native 3D layer

```text
scene3d_layer_add(x, y, w, h, scene)
  → LayerKind::Scene3d { scene }
  → document.evaluate(frame) sets layer.evaluated_frame
  → GpuRenderer::scene3d_layer()
  → ude_scene3d::render_with_stats_at(scene, frame)
  → upload RGBA → texture pass → blend
```

`camera.keyframes` are linear-interpolated by `Scene3d::at_frame`. No image
sequence is written.

When `render.mode == "raster"` the native layer uses the GPU path:

```text
scene_mesh(scene) → Scene3dVertex buffer
→ wgpu triangle pass + depth buffer
→ RGBA scene texture
→ texture composite into layer
```

`raytrace`/`pathtrace` with `scope=full` and at most 64 objects now use a
fullscreen WGSL ray shader: 2×2 supersampling, directional shadow, two
reflection bounces, and 1-bounce diffuse GI for pathtrace. A 3×3 denoise pass
runs for pathtrace. `scope=selected` and scenes with more than 64 objects still
use the CPU reference renderer.

## 1b. Static Document snapshot

```text
scene3d_add(x, y, w, h, scene)
  → render one still
  → PNG under workspace cache/
  → ImageLayer(src, fit=stretch)
  → normal 2D compositor
```

This is the static snapshot path. For animation, `scene3d_layer_add` creates a
native `LayerKind::Scene3d`; the GPU renderer calls the scene renderer at
`layer.evaluated_frame` and composites the result as a normal layer.

## 1c. Scene Compiler (CPU planning)

```text
compile(scene, width, height, frame)
→ camera-evaluated Scene3d
→ flattened mesh vertices
→ 16×16 tile plan with per-tile GI sample budget
```

The tile plan marks geometry tiles and doubles the sample budget on tiles that
contain projected triangle vertices (edges). The GPU reads the plan and spends
GI samples where the image needs them. The compiler is shared by the native
layer path; CPU reference rendering still uses the same typed scene.

## 2. Renderer selection

```text
render_with_stats(scene)
  mode = raster | raytrace | pathtrace (gi alias)
tile plan → per-tile GI budget
  triangles = sum(mesh(object))
  start timer
  dispatch
  return RenderStats {
    mode, width, height, triangles,
    primary_rays, samples, bounces, elapsed_ms
  }
```

## 2b. GPU raster path

```text
wgpu pipeline: position / normal / color
camera view-projection uniform
directional Lambert fragment
Depth32Float test
```

This is only the native layer's `raster` mode. The CPU raster remains the
reference and the fallback for offscreen tests.

## 3. Raster path

```text
build RasterContext once
  camera position / right / up / forward
  fov, aspect, near, far
  light direction, light colour, ambient, intensity

for each object
  build box/plane triangles
  for each triangle
    project 3 vertices
    screen-space bbox
    barycentric coverage
    z-buffer test
    flat normal × Lambert
    write RGBA

2× supersampling
→ box downsample
→ RGBA
```

The camera and light are now prepared once per frame, not once per triangle.

## 3b. GPU raytrace path

```text
fullscreen triangle
→ per-pixel camera ray
→ plane / box / sphere intersections
  ≤8 objects: linear storage loop
  >8 objects: object BVH traversal
→ soft shadow rays (light.radius / shadow_samples)
→ two reflection bounces
→ scene texture + world position → denoise → temporal → composite
```

No hardware ray query, no recursion. BVH exists only above 8 objects; small
scenes use the branch-free linear shader because BVH overhead dominates there. Pathtrace uses finite GI samples.
Temporal reprojection uses the world-position target and previous view-projection,
with a neighborhood-clamped history blend and a history-world position check.
Fast disocclusions are rejected when the reprojected world position differs by
more than 0.08 world units. This is still not a velocity-buffer TAA. The shader uses 2×2
supersampling, but it is still not visually identical to the CPU reference:

```text
CPU: 2x SSAA, sRGB-space Lambert, 2 reflection bounces
GPU: 2x2 SSAA, linear-space Lambert, 1 reflection bounce
```

That color-space and bounce mismatch is the main quality gap, not "GPU is
lower resolution".

## 4. Raytrace path

```text
build camera basis once
per 2× supersampled pixel
  generate primary ray
  nearest hit:
    plane / OBB box / sphere
  shadow ray to directional light
  direct Lambert + ambient
  optional one mirror reflection
  background on miss
→ downsample
```

## 4b. Selective ray tracing

```text
render_raster() base
camera frame + selected object screen bounds
for pixels inside selected bounds
  primary ray
  nearest hit
  if hit.object_index is selected
    trace_ray() → replace only that pixel
  else
    keep raster pixel
```

This is the video policy: only hero objects pay ray cost. A local expanded-bbox
receiver pass now adds the selected object's shadow and reflection onto nearby
raster surfaces; it is not a full-frame receiver pass.

## 4b. Temporal pass (moving camera)

```text
current color + current world position
+ history color + previous view-projection
→ reprojected UV
→ neighborhood-clamped history blend
```

History is reprojected through the previous view-projection and clamped to the
current neighborhood. This is not a velocity-buffer TAA implementation; severe
disocclusions can still leak without history-world validation.

## 5. Pathtrace path

```text
same primary ray + shadow
at hit:
  cosine-weighted hemisphere samples
  1 diffuse bounce (configurable 0–3)
  emissive colour contributes to indirect light
  optional mirror reflection
→ average → downsample
```

This is one-bounce path tracing, not full Lumen.

## 6. Where the current time goes

Benchmark (CPU, 4 objects, 2× supersampling, includes PNG):

```text
1920×1080 raster      51 ms
1920×1080 raytrace    1.80 s
1280×720 pathtrace    2.35 s (8 spp)
```

Dominant costs:

```text
pathtrace   primary rays × hemisphere samples × recursion
raytrace    primary rays × object tests + shadow rays
raster      full-screen 2× supersampling + per-pixel triangle tests
all         CPU + PNG encode + tool overhead
```

## 6b. Quality policy

```text
still / hero   full pathtrace, quality=hero (32 spp, 2 bounces)
preview        GPU raytrace / pathtrace (4 spp)
hero still     CPU pathtrace / high samples
video          raster base + selected_objects only
video global   requires explicit allow_global_pathtrace
```

Policy skill: `raytrace-policy` (L20).

## 7. Highest-value optimizations

1. **Prepare mesh/object data once per scene**, not per render/triangle.
2. **BVH / AABB broadphase** for ray tracing; current `scene_hit` loops every object.
3. **GPU raster + GPU ray queries**; remove CPU frame readback.
4. **Half-resolution ray-traced shadows/reflections**, composite at full res.
5. **Irradiance probes** for diffuse GI instead of per-pixel hemisphere paths.
6. **Temporal accumulation + denoise** before increasing samples/bounces.
7. **Precomp texture handoff** for static 3D scenes; no render per video frame.
8. **Adaptive sampling**: more samples on edges/rough surfaces, fewer on flat areas.
9. **SIMD / rayon** for CPU reference only; not the production path.
10. **Cache mesh generation**; `mesh(object)` currently allocates triangles repeatedly.

## 8. Target architecture

```text
2D GPU compositor
  ↑ texture
3D GPU pass
  raster G-buffer
  shadow / reflection rays (half res)
  probe GI
  temporal denoise
  output precomp texture
```

The CPU reference stays as a correctness oracle and test target.

## 8b. Native 3D precomp

```text
scene3d_layer_add
→ group_add([layer])
→ precomp_add(group)
→ nested precomp composition contains LayerKind::Scene3d
```

The nested renderer handles `Scene3d` through the same GPU path. This was
verified with a rendered precomp image, not only schema validation.

## 8c. Backend interface

```text
trait RayBackend {
  name / available / render(CompiledScene)
}
VulkanRayQueryBackend  → available=false
```

The trait is intentionally only an interface. `capabilities.scene3d.backends`
reports software=true, vulkanRayQuery=false with the wgpu 30 reason.
A standalone lab at `experiments/vulkan-3d` runs a 960×540 Vulkan compute
renderer (8×8 stratified, 4-bounce path tracing, NEE, bilateral denoise, ACES). Its C ABI is now used by the
`scene3d_vulkan_preview` tool through a lazy session-scoped bridge: the DLL is
not loaded at startup, and the Vulkan context persists for the project session.

## 9. Document integration boundary

```text
static scene       scene3d_add → image layer snapshot
animated scene     not implemented; needs native 3D/precomp layer
video              scene3d_preview with selected scope; never full pathtrace by default
```

`scene3d_add` is intentionally one-shot. It avoids a CPU readback every frame
and gives the compositor a normal image layer.
