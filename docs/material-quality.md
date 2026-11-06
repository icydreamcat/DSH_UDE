# Material quality gate

> Status: **FAIL**. The current CPU / wgpu / Vulkan material renders are not at a
> shippable standard. MAE/PSNR against the CPU image is not an acceptance test yet,
> because the CPU renderer itself is incomplete for metal/IBL.

## Benchmark

Single material, neutral studio, 640×640:

```text
plane  #6B7078  roughness 0.7
sphere material_graph: blue metal texture, metalness 1.0, roughness 0.22
key light #FFF4E6 intensity 2.4, radius 0.35
background #20242A
```

## Observed failures

| backend | failure |
|---|---|
| CPU | metal sphere mostly white, floor clipped; no metal BRDF/IBL |
| Vulkan | texture washed out; reflections weak; no HDRI |
| wgpu | lower half of sphere was blown white; fixed by tinting reflected geometry; shadow still noisy |

## Root causes

```text
1. shared procedural environment now exists in `Scene3d.environment`; real HDRI/prefilter still missing
2. CPU reference has no metal/GGX/IBL path; it is not a valid oracle
3. lighting/exposure is not normalized across backends
4. wgpu shading is a simplified analytic model, not the Vulkan path tracer
5. atlas/material sampling is not yet proven per-pixel at all UVs
6. no common color management (linear/sRGB/ACES)
```

## Acceptance before formal library

```text
- same HDRI in CPU, wgpu and Vulkan
- same linear workflow + ACES/exposure
- metal sphere: no white split, visible environment detail
- non-metal sphere: correct diffuse/specular balance
- glass: transmission/alpha, not white block
- noise/depth: visual review at 1:1, not only MAE
- three-image board + diff for every material bench
```

## Order

```text
Q1  shared environment contract (done) + real HDRI/prefilter (next)
Q2  CPU reference PBR (GGX/Fresnel/metal) or replace oracle with Vulkan
Q3  wgpu energy-conserving shading + environment
Q4  color management + exposure
Q5  transmission/alpha
Q6  visual golden/SSIM
```

No new material presets are accepted until Q1–Q5 pass.


## 2026-11-06 update

- `Scene3d.environment` added (sky/horizon/ground/intensity/rotation); CPU, wgpu and Vulkan all consume it.
- wgpu metal reflections now tint the reflected geometry by base color; the white lower half is gone.
- wgpu hero atlas split into three buffers, removing the 192 MB binding crash.
- CPU metal is still approximate, so it is not the quality oracle yet.

- Roughness-aware environment blur added to wgpu/Vulkan; this is still procedural, not prefiltered HDRI.

- CPU output now uses ACES; metal reference is less clipped, but still not a valid PBR oracle.
