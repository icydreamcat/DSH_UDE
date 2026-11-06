# Render graph（M2）

> 状态：M2 实现；rect/ellipse/image/text + 17 blend modes。
> 代码：`engine/crates/ude-gpu/src/lib.rs`、`blend.wgsl`、`texture.wgsl`、`text.rs`。

## 管线

```text
Document
  → validate
  → 输出尺寸 (canvas × scale)
  → 分配 A/B 两张 Rgba8UnormSrgb 累积纹理
  → A = canvas.background
  → for each visible layer:
       layer texture = transparent + content
         rect/ellipse: solid vertices
         image: decode → fit → upload → textured quad
         text: cosmic-text → RGBA → upload → textured quad
       composite(A + layer → B) with blend.wgsl
       A/B swap
  → copy final A to readback
  → encode PNG/JPEG/WebP
```

## 坐标

- 文档坐标：左上原点，y 向下，像素。
- NDC：`x = x / width * 2 - 1`；`y = 1 - y / height * 2`。
- `scale` 同时改变输出纹理尺寸、image/text 的栅格尺寸；NDC 仍按 canvas 计算。

## 颜色与 alpha

- 输入 hex 是 sRGB；solid shader 转线性后写入 `Rgba8UnormSrgb`。
- 每层内容绘制在透明纹理上，alpha blend 后 RGB 是**预乘**的。
- `blend.wgsl` 先 `rgb / max(a, 1e-4)` 还原，再做 W3C blend。
- 累积纹理始终不透明（先铺 canvas 背景），最后输出 alpha=255。

## Blend

- `blend.wgsl` 用 `mode` uniform 实现 16 模式：
  normal / multiply / screen / overlay / darken / lighten /
  color-dodge / color-burn / hard-light / soft-light / difference / exclusion /
  hue / saturation / color / luminosity。
- `opacity` 乘到 source alpha。
- 合成在**线性空间**；最终 sRGB 编码。

## 限制

- 输出 1–8192；scale (0, 4]；图层 ≤500。
- 每层一张全画布纹理；没有纹理池/worker 线程（M2 性能足够，M2.5 再池化）。
- 无 group/mask/effects。
- 文字首次渲染会加载系统字体（~100ms），后续同进程复用 `FontSystem`。

## 测试

- `cargo test -p ude-gpu --test render -- --ignored`：
  rect/ellipse + multiply、image、text、17 blend modes。
- `node tools/dev/mcp-smoke.mjs`：MCP 端到端，PNG/JPEG/WebP。
