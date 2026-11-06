# Material dual-path parity

> 状态：**不满足**。材质最近主要推进了 CPU + Vulkan；engine 的 wgpu native
> 路径仍只消费扁平颜色/反射，MaterialGraph 没有进 wgpu。

## 两条路径

```text
engine native: wgpu   （Document / native Scene3d layer / video）
offline:       Vulkan （静态 snapshot / hero 3D）
oracle:        CPU    （参考求值 / image diff）
```

材质功能必须同时在两边落地，不能 Vulkan-only。

## 当前矩阵

| 能力 | CPU reference | wgpu native | Vulkan |
|---|---|---|---|
| MaterialSpec base color | yes | yes (flat) | yes |
| roughness | yes | flat only | yes |
| metalness | yes | flat only | yes |
| specular / ior / transmission | yes (sample) | no | partial (F0/refraction) |
| MaterialGraph albedo texture | yes | **yes (ray only)** | yes |
| normal map | yes | **yes (ray only)** | yes |
| extra channels | yes | **yes (ray, spec/ior)** | yes |
| 2D material | bake | fill only | n/a |
| HDRI env | no | no | procedural only |
| dual image diff | n/a | **`material_compare`** | **`material_compare`** |

## 规则

```text
1. 共享 Bake 在 ude-scene3d，不在 Vulkan 实验里单独实现
2. wgpu 与 Vulkan 消费同一份 atlas/data 布局
3. 每个材质功能必须给出 CPU / wgpu / Vulkan 三张图
4. 允许质量差异，不允许参数语义差异
5. 没有 wgpu 路径的功能只能是 experiment，不能标 DONE
```

## 共享布局

```text
albedo: RGBA  base_color.rgb + emissive
data:   RGBA  normal.xy + metalness + roughness
extra:  RGBA  specular + transmission + ior + alpha
tile:   256 (preview) / 512 (hero)
```

## 下一步

| id | item | path |
|---|---|---|
| MP1 | `MaterialAtlasBake` 移入 `ude-scene3d` | DONE |
| MP2 | wgpu 3D ray shader 接 atlas + UV | DONE（ray） |
| MP3 | wgpu raster 3D 接 atlas | NEXT |
| MP4 | MaterialSpec extra uniform → wgpu | engine |
| MP5 | Vulkan 改用同一 Bake | DONE |
| MP6 | `material_compare` 工具：同场景 CPU/wgpu/Vulkan | DONE（basic） |
| MP7 | image diff / SSIM / 差异报告 | PARTIAL：MAE/RMSE/PSNR；SSIM 未做 |
| MP8 | 2D live material（非 bake） | engine |

**Freeze rule:** until MP1–MP7, no new Vulkan-only material features.

## 验收

- 同一 `Scene3d` + 同一 `MaterialGraph` 在 wgpu 与 Vulkan 都出现纹理/法线/粗糙度。
- `material_compare` 输出三张图和差异统计。
- 参数语义一致；差异只允许采样/降噪/tonemap 级别。

## 已知差异

`material_compare` 的 CPU/wgpu/Vulkan framing 已核对一致；剩余差异主要是
wgpu 的简化 shading/反射与 Vulkan path trace/tonemap，不是相机偏移。
wgpu 已采样 extra 的 specular/ior；transmission 仍未使用。
