# Material System（2D + 3D，统一材质）

> 状态：**P0 已实现 + P1 CPU 预览已实现**。MaterialSpec（2D fill/opacity + 3D color/metalness/emissive/opacity）；MaterialGraph CPU evaluator + `material_preview` 已跑通；新增 BumpHeight / BSDF 节点；2D `material_layer_add` bake 已接；3D Object CPU 绑定已接（256² bake + bilinear）；Vulkan 不采样 graph，但 `scene3d_vulkan_*` 会自动 fallback 到 CPU 并报告 `cpu-material-graph`。
> 目标：2D 图层和 3D 表面消费同一套 Material IR，而不是各写一套材质参数。

## 1. 为什么是跨 2D/3D 的

现在的材质分散在：

```text
2D: layer.fill / effects / filters
3D: Object.color / reflectivity / emissive
```

这会导致同一个设计语言在 2D 和 3D 上表现不一致。  
Material System 的目标是让一个材质既能贴到 2D 图层，也能贴到 3D 表面。

## 2. 非目标

不是：

```text
composition node graph（合成节点图）
把整个 Document 变成节点系统
```

是：

```text
surface material graph（表面材质图）
只描述表面外观
```

## 3. IR

```text
MaterialGraph
  nodes: [MaterialNode]
  outputs: { baseColor, roughness, metalness, normal, emissive, alpha }

MaterialNode
  id
  kind
  inputs: { name -> node_id | constant }
  params: {}
```

节点类型第一批：

```text
Color
Texture
UV
Gradient
Noise
Checker
Mix
Multiply
Fresnel
PBR
Emission
Alpha
```

## 4. 消费端

2D：

```text
Layer fill / stroke / effect 引用 Material
→ CPU reference
→ WGSL canvas shader
```

3D：

```text
Object.material 引用 Material
→ CPU ray/path reference
→ WGSL / Vulkan shader
```

## 5. 编译路径

```text
MaterialGraph
  → validate
  → constant fold
  → CPU reference evaluator
  → WGSL function
  → optional Vulkan compute path
```

## 6. 分期

```text
P0  MaterialSpec + flat params（baseColor/roughness/metalness/emissive）
P1  MaterialGraph + CPU evaluator + material_preview（已实现，待 2D/3D 生产绑定）
P2  WGSL codegen，2D/3D 共用
P3  Vulkan codegen
P4  node editor / preset library
```

## 7.1 Material parameter contract

Formal library nodes must expose these parameters, not just a color:

| Parameter | Purpose | Notes |
|---|---|---|
| `base_color` | base reflectance | metal F0 / dielectric albedo |
| `roughness` | microfacet roughness | GGX distribution |
| `metalness` | metal fraction | 0 dielectric, 1 metal |
| `specular` | dielectric reflectance / F0 control | non-metal reflection strength |
| `ior` | index of refraction | glass / water / plastic |
| `transmission` | transmission fraction | glass / transparent |
| `normal` | normal | geometry / texture / bump |
| `emissive` | emission | screen / neon |
| `alpha` | opacity | 2D/3D composite |

`MaterialSpec` already carries these fields. Vulkan currently consumes
`base_color / roughness / metalness / emissive`; `specular / ior / transmission`
are not yet in the shader. They must be wired before the formal library.

## 7. 当前实现状态

```text
MaterialSpec           P0 已实现
MaterialGraph          P1 IR + CPU evaluator + material_preview
BumpHeight             P1 已实现（height texture → normal）
BSDF nodes             P1 已实现 Diffuse/Metal/Dielectric/Emissive 扁平表面
2D material binding    P0：base_color → fill，opacity
3D material binding    P0：base_color/metalness→reflectivity/emissive/opacity
2D production binding  P1：material_layer_add bake
3D production binding  P1 CPU：Object.material_graph → bake 256² → CPU ray shading
Vulkan graph sampling   P1 已实现：quality-dependent atlas（preview 256² / hero 512²）→ storage buffer → shader bilinear 采样 albedo/normal/roughness/metalness；atlas 缓存（Arc）+ 并行 CPU denoise
GPU graph binding      未实现
节点编辑器              未实现
```

`Scene3d` 目前只有：

```text
color / reflectivity / emissive
```

复杂场景测试使用的是参数化材质，不是节点材质。


## 8. 基准材质（BSDF）与基准法线

节点材质不需要为每个设计品类造一个硬编码材质。先做 **4 个 BSDF + 4 个 normal 源**，其余靠节点组合。

### 8.1 基准 BSDF

| BSDF | 用途 | 关键参数 |
|---|---|---|
| `Diffuse` | 纸张、布料、哑光塑料、2D 平面 | base_color, roughness, normal |
| `Metal` | 金/银/铜、金属箔、金属 UI | base_color, roughness, metalness=1, normal |
| `Dielectric` | 玻璃、亚克力、水、清漆 | base_color, roughness, IOR, transmission, normal |
| `Emissive` | 屏幕、霓虹、发光油墨 | color, strength |

不做独立的 `Paper` / `Fabric` / `Plastic` 材质；它们是 `Diffuse`/`Dielectric` 加 roughness、noise、normal 的组合。

### 8.2 基准法线源

| Normal 源 | 用途 | 说明 |
|---|---|---|
| `GeometryNormal` | 3D 默认 | 从几何求交得到 |
| `TangentNormalMap` | 贴图法线 | 需要 UV + tangent frame |
| `BumpHeight` | 纸张纹理、压印、布纹 | height → normal，不依赖 tangent map |
| `FlatNormal` | 2D 默认 / 无光照 | `(0,0,1)` 或屏幕空间常量 |

再加一个 `NormalBlend`，用于叠加两层法线。

### 8.3 最小节点集（P1）

```text
Output: BaseColor / Metallic / Roughness / Normal / Emissive / Alpha
Input:  Color / Scalar / UV / Texture / Noise / Gradient / Fresnel
Combine: Mix / Multiply / NormalBlend
BSDF:   Diffuse / Metal / Dielectric / Emissive
Normal: GeometryNormal / TangentNormalMap / BumpHeight / FlatNormal
```

先这 16 个左右，不直接做 Blender Shader Editor 规模。

### 8.4 2D / 3D 共用

```text
MaterialGraph
  → CPU evaluator（2D 合成 / 参考渲染）
  → WGSL codegen（2D canvas / 3D surface）
  → Vulkan codegen（3D）
```

2D 的 normal 用于 bevel/emboss/relief 等效果；3D 的 normal 用于光照。  
同一个 `BumpHeight` / `TangentNormalMap` 节点两边共用，不各写一套。

## 9. 当前未完成（active）

| id | item | state |
|---|---|---|
| M-A1 | `specular/ior/transmission` 进 Vulkan shader | PARTIAL：extra atlas + F0 + single-sided refraction; alpha/吸收未完成 |
| M-A2 | HDRI / prefiltered environment | procedural studio only |
| M-A3 | GGX environment prefilter / importance sampling | direct GGX only |
| M-A4 | transmission / refraction / alpha | PARTIAL：单面 refraction；alpha/吸收/双面玻璃未完成 |
| M-A5 | mipmap / anisotropy | storage-buffer bilinear only |
| M-A6 | texture color management | sRGB/linear unsettled |
| M-A7 | MaterialGraph cycle/constant fold/GPU codegen | CPU only |
| M-A8 | 2D live material（非 bake） | missing |
| M-A9 | node editor / DSH material panel | missing |
| M-A10 | formal material presets/library | missing; 13 old sets are fixtures |
| M-A11 | material golden/SSIM QA | missing |

**Gate before formal library:** M-A1..M-A6, M-A10, M-A11.

Full backlog: [master-backlog.md](master-backlog.md) §A.
