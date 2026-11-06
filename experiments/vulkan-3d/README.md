# Vulkan 3D experiment

Standalone Vulkan compute renderer. It is deliberately **not linked into the
engine** yet; it proves the handoff shape:

```text
engine compiles scene / writes input
        ↓
Vulkan 3D renderer (this crate)
        ↓
RGBA texture
        ↓
engine composites / encodes
```

## Result

```text
GPU:           NVIDIA GeForce RTX 4060 Laptop GPU
VK_KHR_ray_query:          true
VK_KHR_ray_tracing_pipeline: true
scene:          engine Scene3d source (plane + 2 boxes)
resolution:     960×540
compute: ~21 ms preview / ~190 ms hero；end-to-end preview ~99 ms / hero ~250 ms（含 CPU bilateral denoise）
total process (device init + render): ~370 ms
binary:         6.8 MB (includes naga WGSL→SPIR-V compiler)
```

The 3.3 ms is not comparable to the engine's 1080p frame: this experiment is a
small hardcoded scene and does not include 2D compositing, denoise, temporal, or
scene upload.

## Build / run

```bash
cargo run --release -- --scene scene.json --out out.png --width 960 --height 540
```

`--scene` accepts the engine `Scene3d` JSON. This is the handoff contract:
engine scene JSON → Vulkan RGBA → engine output.

```bash
cd experiments/vulkan-3d
cargo run --release
# writes vulkan-3d.png
```

## Current boundary

```text
Vulkan device + compute pipeline       PASS
VK_KHR_ray_query reported              PASS
RGBA readback + PNG                    PASS
BLAS / TLAS                            NOT BUILT
ray-query shader                       NOT BUILT
engine texture handoff                 NOT WIRED
```

Hardware ray query needs a GLSL/DXC shader and acceleration structures. The
current experiment uses a normal compute ray tracer as the first step.

## Integration shape

The intended plugin is 3D-only:

```text
Document / scene compiler
  → CompiledScene input
  → Vulkan plugin
  → RGBA output texture
  → engine compositor / encoder
```

The engine keeps ownership of camera planning, scene IR, 2D composition,
temporal history, masks/effects, and output.


## Alpha composite

`background: "#00000000"` makes the Vulkan output transparent. Alpha is the
primary-hit coverage of the stratified samples, so 3D objects can be composited
over 2D cards/text without a black rectangle. Contact shadows are generated from object footprints on the ground; box tops
are excluded. Shadows on very dark floors are still low-contrast because the
floor albedo is low, not because the shadow term is missing.

## C ABI / raw RGBA

```text
ude_vulkan_3d.dll          2.5 MB
ude_vk_create               persistent context (lazy)
ude_vk_render_scene        Scene3d JSON → raw RGBA
ude_vk_destroy              release context
ude_vk_free_image          release frame
```

Header: `include/ude_vulkan_3d.h`

`ude_vk_create` is called lazily on the first project request. The context is
kept for the session; preview snapshot ~70–100 ms；hero snapshot ~250 ms (engine compute
~7 ms plus raw RGBA readback).


## Engine snapshot layer

`scene3d_vulkan_add` renders through the same lazy backend and inserts the
result as a static ImageLayer in the current Document. It is a snapshot, not a
native per-frame 3D layer.


## Quality presets

`scene.render.quality` drives the Vulkan path tracer:

```text
draft    4×4     2 bounces
preview  8×8     4 bounces
hero    16×16    6 bounces
final   24×24    8 bounces
```

A larger preset means more compute, which is acceptable for offline stills.

## Complex scene test

`complex-scene.json` contains 7 objects (plane, boxes, spheres) with different
colors/reflectivities. `complex-hero.png` is the hero-quality render.

This tests geometry variety and material parameters, not a node material graph:
UDE Scene3d currently exposes per-object color / reflectivity / emissive only.
Node materials are not implemented.
