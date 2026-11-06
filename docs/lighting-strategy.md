# Lighting strategy: ray tracing, path tracing, and UDE's hybrid

Snapshot: `v0.8.47`, `ude-scene3d` prototype.

## Definitions

```text
ray tracing
  A visibility query: camera/light/shadow/reflection rays intersect geometry.
  It is machinery. It does not decide how many bounces or how light integrates.

path tracing
  A Monte Carlo estimator built on ray tracing. It samples many complete
  light paths (camera → surface → ... → light) and averages them.
```

The difference is **not** "ray tracing vs a different renderer". Path tracing
uses ray tracing. The real differences are:

| dimension | ray tracing (direct/hybrid) | path tracing |
|---|---|---|
| rays per pixel | one or a few, targeted | many random paths |
| lighting | direct + explicit effects | full light transport |
| diffuse bounce | usually none | stochastic multi-bounce |
| noise | low / deterministic | high; needs samples + denoise |
| cost | bounded | scales with samples × bounces |
| control | art-directable | physically converging |

## Current prototypes

```text
raster       direct Lambert, z-buffer
raytrace     primary + shadow + one mirror reflection
pathtrace    shadow + one diffuse hemisphere bounce (alias: gi)
```

`pathtrace` is **not** full path tracing: it is one bounce with finite
hemisphere samples. It is also **not Lumen**.

## UDE target: optimized hybrid lighting

We should not build full Lumen or a production path tracer as the default.
The target is an art-directable hybrid:

```text
1. raster G-buffer
   position / normal / albedo / roughness / depth
2. direct lights
   directional + point/area, shadow rays only where needed
3. ray-traced specular
   reflection / refraction for hero surfaces
4. diffuse GI probes
   cached irradiance, 1–2 bounces, update on invalidation
5. screen-space contact
   AO / contact shadow for local grounding
6. temporal accumulation + denoise
   reuse across frames; clamp on disocclusion
7. path-traced hero still
   optional high-sample still for key art
```

This is "our optimized lighting", not a Lumen clone:

```text
no surface cache graph
no screen-trace/radiance-cache hybrid
no UE distance fields
```

## Data contracts

```text
Scene3d.render.mode    raster | raytrace | pathtrace (gi alias)
render.samples         hemisphere samples for pathtrace
render.bounces         indirect bounces, capped at 3 in the prototype
Object.reflectivity    0..1 mirror mix
Object.emissive        color carried by GI bounces
```

## Output policies

```text
still / hero   quality=hero, full scope, pathtrace 32 spp / 2 bounces
preview        raytrace, selected or full
video          raster base + selected_objects only
video global   explicit allow_global_pathtrace required
```

Skill: `output/research/raytrace-policy` (L20).

## Budget rules

```text
interactive: raster + shadows + probes
preview:     raytrace reflections + 1-bounce probes
hero still:  pathtrace high samples + denoise
```

Do not expose `pathtrace` as the default design renderer. It must be an
explicit quality mode with a budget.

## Next implementation steps

1. Move `ude-scene3d` into a **precomp/3D layer** without making every design
   layer 3D.
2. Add GPU ray-tracing/GI path; keep the CPU reference for tests.
3. Add irradiance probes and temporal accumulation before increasing bounces.
4. Add denoise and sample budgeting.
5. Only then consider a Lumen-like surface-cache system.
