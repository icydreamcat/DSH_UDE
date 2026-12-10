# UDE 色彩与 Alpha 契约（已实施）

> status: IMPLEMENTED / P0（2026-12-10）  
> 目标：让 2D 合成、效果、滤镜、预览、PNG/PSD 导出使用同一套色彩与 Alpha 语义，行为可对齐 Photoshop/Adobe，而不是“每个 shader 各自正确”。  
> 本文已按 §2–§4 落地；实现与实测见 §7。

## 0. 一句话

**2D 工作空间固定为 sRGB gamma 编码、straight alpha；合成中间纹理使用 premultiplied alpha；3D 光照保留 linear，只在进入 2D 合成分界处转 sRGB。所有格式、常量、混合、导出由同一契约约束。**

## 1. 当前语义不一致（源码事实）

```text
2D render target / MSAA / 图层纹理：
  Rgba8UnormSrgb（硬件自动 linear↔sRGB）

hex / 渐变 / 纯色常量：
  parse_hex 返回 normalized sRGB 数值，直接进 shader

CPU effects / filters：
  在 sRGB 字节上直接计算（parse_hex 后 alpha-over 也在 sRGB）

images：
  Rgba8UnormSrgb 采样，硬件解码为 linear

3D scene3d：
  Rgba32Float / linear light

blend.wgsl：
  在 Rgba8UnormSrgb 目标上做 blend；cb/cs 是硬件解码后的 linear
  但 Adobe/Photoshop 的 blend 公式定义在 gamma-encoded sRGB 上

export：
  PNG/PSD 从 8-bit target readback，没有显式色彩标签/转换策略
```

后果：

```text
1. 纯色路径 `hex_to_linear_rgba` + sRGB target 基本正确；
   但 effect uniform 多用 raw `parse_hex`，是否 linear→sRGB 取决于各 shader
2. blend.wgsl 在 linear 空间做 Adobe blend，而 Photoshop/CSS 定义在 sRGB
3. CPU effects 在 sRGB 字节上算，GPU effects 有的显式 linear→sRGB，有的没有
4. 半透明组/预合成没有统一的预乘/反预乘边界，边缘可能发黑/发亮
5. 3D 结果进入 2D 合成时依赖 target 格式隐式转换，没有显式边界
6. PSD composite 走 Review 0.5× 回退，与 PNG/最终合成不一致
```

## 2. 目标契约

### 2.1 工作空间

```text
2D 工作空间：sRGB IEC61966-2.1，gamma-encoded
文档颜色：sRGB，8-bit/float 输入均按 sRGB 解释
blend modes：按 Adobe/Photoshop 定义，在 gamma-encoded sRGB 上计算
filters/effects：同一 sRGB 工作空间
```

不选 linear 作为 2D 工作空间，因为：

```text
Photoshop / CSS / 多数设计工具的 blend 公式是 gamma 空间定义
linear 混合会改变 multiply/screen/overlay/soft-light 的视觉结果
设计工具要的是“和 Adobe 一致”，不是物理光照正确
```

linear 只用于：

```text
3D 光照 / PBR / 光追 / 材质求值
```

### 2.2 纹理格式

```text
2D 图层 / 合成 / MSAA / 效果中间纹理：
  Rgba8Unorm（保存 sRGB 编码值，禁止硬件 sRGB 自动转换）

3D linear 中间纹理：
  Rgba32Float / 专用 linear target

3D → 2D 分界：
  在 3D 最终 shader 里显式 linear_to_srgb，写入 Rgba8Unorm
```

`Rgba8UnormSrgb` 不再用于 2D 工作纹理；只有明确需要硬件解码的外部资源才可使用，且必须在边界立即转换。

### 2.3 Alpha

```text
文档 / 公开 API / 图层存储：straight alpha
合成中间纹理：premultiplied alpha
```

规则：

```text
进入合成：straight → premultiply
blend 计算：先 unpremultiply 取 straight cb/cs，再按 Adobe 公式
输出：blend 后 premultiply 写回
滤镜/缩放/模糊：在 premultiplied 上做，避免透明边缘发黑
导出 PNG/PSD：premultiplied → straight，alpha 不丢
```

禁止：

```text
同一个 pass 里混用 straight 和 premultiplied
对 backdrop 直接使用 src.rgb/src.a 而不检查 backdrop 的 alpha 约定
硬件 ALPHA_BLENDING 与 shader 内 blend 同时生效
```

### 2.4 颜色常量

```text
parse_hex("#RRGGBB") → [0..1] sRGB 编码值
```

在 2D 工作空间内不再做 linear 转换；只有进入 3D 光照/linear 计算时才 `srgb_to_linear`。

### 2.5 导出

```text
预览 PNG：sRGB，直接写 8-bit
PSD：composite 与图层来自同一最终合成；不因 scale 回退 CPU
颜色标签：PNG sRGB chunk / PSD 色彩配置写明 sRGB
不做隐式 ICC 转换；v1 固定 sRGB
```

## 3. 需要统一的代码点

```text
1. color_target() / attachment_texture() / msaa_texture()
   → 统一 WORKING_FORMAT = Rgba8Unorm
2. content.rs 的 image/text/solid/path 纹理创建
   → 全部 WORKING_FORMAT
3. blend.wgsl
   → Adobe blend 在 sRGB-encoded straight 值上计算
   → premultiply/unpremultiply 统一
4. effects_impl.rs / filters.rs
   → 统一 premultiplied 中间纹理与 sRGB 结果
5. scene3d 输出
   → 显式 linear_to_srgb，进入 Rgba8Unorm 合成
6. PSD composite
   → 用 Final stage（scale=1.0）或最终帧，不强制 Review 0.5
7. CPU effects
   → 与 GPU 同一 sRGB 公式；仅作为 fallback
```

## 4. 机械验收

### 4.1 色彩

```text
#808080 纯色填充 → 8-bit 128
#808080 multiply #808080 → 64（sRGB 语义）
#FFFFFF 50% alpha over #000000 → 128
同一 #808080 经纯色 / colorOverlay / filter 三条路径 → 每通道差 ≤1/255
```

### 4.2 Alpha

```text
半透明白色圆 over 棋盘格 → 边缘无黑边/白边
带 alpha 的 group/precomp → 下层可见，alpha 不被强制 1.0
blur 一个透明边缘图层 → 边缘保持预乘，不发黑
```

### 4.3 GPU/CPU 一致

```text
normal/multiply/screen/overlay/soft-light
GPU 与 CPU 同输入，每通道差 ≤1/255
```

### 4.4 导出

```text
PNG 与 PSD composite 同尺寸、同像素（容差 ≤1）
PSD 含 filter/blend 时不再回退朴素 alpha-over
mat_compare 尺寸/PSNR 断言
```

### 4.5 回归

```text
scale=0.5 简单图层不放大裁切
path holes 中心透明
job 连续 32 次导出不 budget 死锁
```

## 5. 迁移顺序

```text
阶段 0：本契约 + 色彩测试夹具（golden PNG）
阶段 1：2D 格式统一到 Rgba8Unorm
阶段 2：blend.wgsl 的 sRGB + premultiplied 修正
阶段 3：effects/filters/scene3d 边界对齐
阶段 4：PSD/PNG 导出统一
阶段 5：色彩管理（ICC / 广色域）另立项
```

每一项都必须先有失败测试，再改实现；禁止同时改格式、alpha 和导出。

## 6. 已确认

2026-12-10 Gemini-Neon 回签：

1. 接受 2D 固定 sRGB，不做 linear 2D 工作空间。
2. 中间纹理统一 premultiplied，公开 API 与最终 readback 保持 straight。
3. 3D 输出统一在 shader 边界显式 `linear_to_srgb`，不依赖 `Rgba8UnormSrgb`。
4. PNG 与 PSD composite 逐像素一致（容差 ≤ 1/255）。

## 7. 实现与实测（2026-12-10）

```text
WORKING_FORMAT = Rgba8Unorm
2D 目标/MSAA/图层/上传纹理/pipeline target 全部使用 WORKING_FORMAT
blend.wgsl 使用 W3C/Adobe sRGB premultiplied 公式
render_inner / render_layer readback 反预乘为 straight
2D 色值使用 hex_to_srgb_rgba；3D shader 边界 linear_to_srgb
```

机械测试：

```text
renders_srgb_contract_values
  #808080 → 128
  #FFFFFF 50% over #000000 → 128
  identity Levels → 128
  colorOverlay #808080 → 128
  #808080 multiply #808080 → 64

blend_modes_match_srgb_reference
  normal/multiply/screen/overlay/soft-light 与 CPU 参考每通道 ≤1/255

semi_transparent_group_keeps_backdrop_visible
  半透明 group 下层背景可见，边缘无黑边

psd_export_reads_back_with_layers
  PSD composite 与 PNG/render composite 逐像素 ≤1
```
