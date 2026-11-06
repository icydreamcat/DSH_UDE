# 3D lighting performance and headroom

Snapshot: `v0.7.1`, CPU reference `ude-scene3d` on the local RTX 4060 laptop.

## Measured

Scene: plane + 3 boxes, one emissive, camera A.
Tool timing includes CPU render + PNG encode; 2× supersampling for every mode.

| mode | 640×360 | 1280×720 | 1920×1080 |
|---|---:|---:|---:|
| raster | 6 ms | 24 ms | 51 ms |
| raytrace | 194 ms | 785 ms | 1.80 s |
| pathtrace (8 spp) | 548 ms | 2.35 s | ~5.3 s (estimated) |
| selective raytrace (1 hero object) | — | 51 ms @720p | — |

30 fps budget is 33 ms/frame. 1920×1080 pathtrace is ~160× over budget.


## GPU native Scene3d benchmark (v0.8.3)

Scene: 3 objects (plane + 2 boxes), RTX 4060 Laptop, 4× MSAA raster,
2×2 SSAA rays, soft shadow radius 0.3 / 8 shadow rays, 8 spp pathtrace,
denoise + temporal. `engine` is the renderer report; `wall` includes PNG.

| mode | 960×540 engine | 960 wall | 1920×1080 engine | 1080 wall |
|---|---:|---:|---:|---:|
| raster | 1 ms | 3.2 ms | 3.0 ms | 10.4 ms |
| raytrace | 2 ms | 4.8 ms | 8.5 ms | 15.1 ms |
| pathtrace (quality) | 11 ms | 13.5 ms | 40 ms | 47.2 ms |

Preview pathtrace (4 spp / 4 shadow rays) at 1080p:

```text
engine 24 ms
wall   31 ms
```

30 fps budget: 33 ms; 60 fps budget: 16.6 ms.

```text
raster       comfortably interactive
raytrace     interactive
pathtrace    quality 8spp now ~48fps at 1080p; 30fps has headroom
```

CPU reference at 1080p:

```text
raster     51 ms
raytrace   1.80 s
pathtrace  ~5.3 s (8 spp extrapolated)
```

Approximate speedups on this scene:

```text
raster     ~17x
raytrace   ~200x
pathtrace  ~140x at high quality (not apples-to-apples)
```

Indirect GI now uses 2 shadow rays per bounce instead of 8; primary and reflection
keep all 8. That reduced 1080p pathtrace from 40 ms to 21 ms at 8 spp. Tile plan
(16×16) still gives edge tiles 2× GI samples; CPU planning cost is below the
measurement noise.

Cost drivers:

```text
4 subpixel rays per pixel
× 8 GI samples for quality pathtrace
× 8 shadow rays for primary/reflection
× 2 shadow rays for indirect GI
× linear object loop (no BVH)
+ world-position target + denoise + temporal passes
```

Soft shadows and 8 spp are the dominant cost. 4spp/4-shadow is roughly
24 ms at 1080p on this scene. The number is scene-dependent: more objects make
the linear loop worse. This is not a hardware ray-tracing benchmark.

## Pressure

```text
2D GPU compositor        low/moderate
CPU raster prototype     moderate at 720p, borderline at 1080p
CPU raytrace prototype   still/frame only
CPU pathtrace prototype  hero still only, not motion
```

The current path-traced preview is capped at 1080p in the MCP tool. It is not
allowed to become a silent 4K CPU render. Native `Scene3d` layers in
`render.mode=raster` now use the wgpu triangle pass; raytrace/pathtrace still
use the CPU reference.

## Why there is a lot of headroom

The prototype is deliberately unoptimized:

```text
CPU only
no BVH
2× supersampling
full-resolution ray tracing
no temporal reuse
no denoiser
PNG readback in the tool path
no G-buffer reuse
```

The production route should be different:

```text
GPU compute / raster G-buffer
+ BVH for meshes
+ half-resolution ray-traced shadows/reflections
+ cached irradiance probes for diffuse GI
+ temporal accumulation + denoise
+ direct texture handoff into the 2D compositor
```

## Budget tiers

```text
interactive    raster + shadow maps + SSAO/contact + probes      target <16 ms
preview        raytrace reflections + 1-bounce probes             target <100 ms
hero still     pathtrace high samples + denoise                  seconds are fine
video          never default to pathtrace; use hybrid
```

## 3D integration pressure

If a 3D scene is static, render it once and store it as a **precomp texture**:
cheap for the 2D compositor.

If the camera animates, a CPU readback every frame is the wrong architecture.
The 3D pass must stay on the GPU and hand a texture to the compositor, with a
frame budget and invalidation policy.

## What to optimize first

1. GPU raster 3D → precomp texture; remove CPU frame readback.
2. Shadow maps / ray-traced shadows at half resolution.
3. Irradiance probes for diffuse GI before increasing bounces.
4. Temporal accumulation + denoise.
5. BVH and ray budgets for ray-traced reflections.
6. Path-traced hero stills only after the hybrid path is stable.

## Verdict

```text
Current prototype: performance pressure high for motion, acceptable for stills.
Optimization space: very large; the current CPU reference is not the target architecture.
Product default: hybrid raster + ray-traced accents + probes.
```

See also [lighting-strategy.md](lighting-strategy.md).


## CPU reference parallelism (2026-11-06)

`ude-scene3d` ray/path trace now splits scanlines across Rayon workers. Same scene,
640×640, pathtrace 16 spp, 2 bounces:

| RAYON_NUM_THREADS | CPU time |
|---:|---:|
| 1 | 45.0 s |
| 8 | 7.8 s |

≈5.7× speedup. GPU paths were already GPU-parallel; this only accelerates the CPU
reference/fallback. Effects/filters CPU passes are the next parallelization target.
