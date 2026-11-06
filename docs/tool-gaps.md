# Tool gaps checklist

Snapshot: 2026-11-06, `v0.8.36`, **90 MCP tools / 141 tests**.
This file lists tool-level gaps only. Product backlog: [master-backlog.md](master-backlog.md).

## Active gaps

| priority | gap | current state | needed change |
|---|---|---|---|
| P0 | mask editor / boolean / matte | basic `MaskSpec` backend only | mask tools + UI + alpha/luma/track matte |
| P0 | per-effect scope UI | API scope exists | panel controls + preview |
| P0 | DSH plugin panel | missing | Host+Client bundle; see [dsh-plugin-panel.md](dsh-plugin-panel.md) |
| P0 | plan/free mode | guard only plan; no toggle | mode file/service + guard integration |
| P0 | settings schema | env-only | versioned settings + migration |
| P0 | asset roots | single workspace | multi-root registry + precedence + scan |
| P0 | system font list | summary only | full list tool/resource + UI |
| P0 | recording | missing | capture/encode + panel |
| P0 | material `specular/ior/transmission` | extra atlas + F0/refraction; alpha/absorption missing | finish transmission/alpha |
| P0 | wgpu MaterialGraph sampling | ray path done incl. spec/ior; raster missing | finish raster + transmission |
| P0 | material dual-path compare | missing | CPU/wgpu/Vulkan image diff |
| P0 | HDRI / prefiltered env | procedural only | HDRI loader + prefilter |
| P1 | skill runtime | Python prototype only | `skill.search/read/compile/categories` + selector/compiler |
| P1 | AI image/video providers | missing | CLI/API adapters + jobs + budget |
| P1 | material mipmap/aniso | storage buffer bilinear | texture path / mip chain |
| P1 | GPU denoise | CPU Rayon denoise | compute pass |
| P1 | node editor | missing | material graph panel |
| P1 | native per-frame Vulkan layer | static snapshot/atlas only | per-frame layer + shared texture |
| P2 | adjustment layer | scoped filters only | layer type + mask |
| P2 | audio automation | static volume | envelope/ducking |
| P2 | `.udep` hardening | v0 container | FlatBuffers/journal replay |
| P2 | schemas/CI | not generated | document/report/mcp/project JSON Schema |

## Done / do not re-list

```text
F08 text-on-path + vertical CJK
native Scene3d layer + camera keyframes
scene3d_add static snapshot
Vulkan lazy backend + C ABI + MaterialGraph atlas
MaterialSpec P0
2D/3D CPU MaterialGraph
basic rect/ellipse/path mask backend
OS-only font validation
rich runs / text_split / text_on_path
```

## Rules

```text
primitive: independent, composable
macro: must expand to primitives
feature: only when primitive composition cannot reach the source behavior
```

Do not add a style-specific tool before checking whether the effect is a
composition of existing primitives.

## Related docs

- [master-backlog.md](master-backlog.md)
- [dsh-plugin-panel.md](dsh-plugin-panel.md)
- [material-system.md](material-system.md)
- [architecture.md](architecture.md)
