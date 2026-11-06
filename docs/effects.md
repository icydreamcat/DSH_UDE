# Effects / filters（M2.5）

这份文档记录旧引擎 `DSH_GraphicDesign_Tools` 的效果/滤镜清单，以及 UDE 当前的实现状态。
旧引擎是 CPU Canvas 管线，UDE 是 GPU 管线 + CPU 效果参考路径；两边参数尽量同名同义。

## 旧引擎有什么

### 图层效果（10）

来源：`dsh-design-agent-test/src/effects.mjs` 的 `LAYER_EFFECTS`。

| 名称 | 关键参数 | 作用 |
|---|---|---|
| `dropShadow` | `color opacity angle distance spread size blend` | 轮廓偏移 + 模糊，置于图层后 |
| `outerGlow` | `color opacity spread size blend` | 轮廓外发光，默认 screen |
| `innerShadow` | `color opacity angle distance choke size blend` | 轮廓内投影 |
| `innerGlow` | `color opacity choke size blend` | 轮廓内发光 |
| `stroke` | `color opacity size position blend` | outside / inside / center 描边 |
| `colorOverlay` | `color opacity blend` | 平色覆盖轮廓 |
| `gradientOverlay` | `gradient opacity blend scale reverse` | 渐变覆盖轮廓 |
| `patternOverlay` | `pattern size ink ground opacity blend scale` | 图案覆盖轮廓 |
| `bevel` | `style depth size soften angle altitude highlight/opacity shadow/opacity blend` | 用距离场梯度做 Lambert 浮雕 |
| `satin` | `color opacity angle distance size invert blend` | 双向偏移剪影做缎面 |

所有效果都支持 `scope`（mask/ramp/形状）把作用范围限制在局部；旧引擎在效果后统一
`after = before + (effected - before) * scope`。

### 滤镜（模糊族）

来源：`src/filters.mjs` 的 `SAT_FILTERS`。

| 名称 | 参数 | 说明 |
|---|---|---|
| `gaussian`（别名 `blur`） | `radius` | 三次 box 逼近高斯，SAT 常数时间 |
| `box` | `radius` | 方框模糊 |
| `motion` | `radius angle` | 方向性运动模糊 |
| `lens` | `radius` | 九宫格圆盘，近似光圈 |
| `radial` | `amount taps` | 径向/缩放模糊 |

### 调色 / 质感 preset（7）

来源：`src/presets.mjs` 的 `LIBRARY` / `DEFAULTS`。

| 名称 | 参数 | 说明 |
|---|---|---|
| `unsharp` | `radius amount threshold` | USM 锐化 |
| `surfaceBlur` | `radius maxDelta softness` | 保边表面模糊 |
| `highPass` | `radius` | 高反差保留 |
| `posterize` | `levels` | 色阶量化 |
| `levels` | `blackPoint whitePoint midtone` | 黑/白/中间调 |
| `duotonePress` | `shadows midtones highlights strength` | 双色/三色印刷 |
| `filmGrain` | `intensity amount seed` | 中间调胶片颗粒 |

### 通用 palette 算子

`src/palette.mjs` 提供可组合图：

- pointwise：`lightness` `exposure` `contrast` `hueRotate` `chroma` `invert`
  `threshold` `posterize` `curve` `gradientMap` `duotone`
- spatial：`sample` / `blur` / `rank`，kernel 形状 `box` `gaussian` `disc` `line` `ring` `cross` `custom`
- mix：`blend` `similarityMask` `luminanceMask`
- source：`solid` `noise`

旧引擎的 `render.mjs` 还直接支持 tone 类型：`grain` `halftone` `duotone` `toneWipe`
`curves` `hueSaturation` `desaturate`，以及 `effects[].graph` 自定义算子链。

## UDE 当前实现（M2.5）

已经做进 `ude-core` + `ude-gpu`：

| 名称 | 状态 | 说明 |
|---|---|---|
| `dropShadow` | ✅ | 轮廓 → spread → blur → offset → 图层后合成 |
| `outerGlow` | ✅ | 轮廓 → spread → blur → screen |
| `innerShadow` | ✅ | 反轮廓 → offset → choke → blur → 剪影内 |
| `innerGlow` | ✅ | 反轮廓 → choke → blur → 剪影内 |
| `colorOverlay` | ✅ | 轮廓平色 |
| `stroke` | ✅ | outside / inside / center |
| `gradientOverlay` | ✅ | 线性渐变 + 剪影遮罩 |
| `patternOverlay` | ✅ | grid/dots/hatch/crosshatch/checker/lines |
| `bevel` | ✅ | innerBevel/outerBevel/emboss/pillow/stroke；距离场 + Lambert |
| `satin` | ✅ | 双向偏移剪影 + blur + 剪影内 |

### Canvas filters 已实现

| 名称 | 参数 | 说明 |
|---|---|---|
| `blur` | `radius` | 三次 box 近似高斯 |
| `posterize` | `levels` | 通道量化 |
| `duotone` | `shadows midtones highlights strength` | 三停靠点双色印刷 |
| `levels` | `black white gamma` | 黑/白/中间调 |
| `hueSaturation` | `hue saturation lightness` | HSL 调整 |
| `filmGrain` | `intensity amount seed` | 中间调噪点 |
| `sharpen` | `radius amount` | unsharp mask |
| `motionBlur` | `radius angle` | 方向性模糊 |
| `unsharp` | `radius amount threshold` | USM 锐化 |
| `highPass` | `radius` | 高反差保留（灰度） |
| `curves` | `points` | 点对点曲线 |
| `vignette` | `amount radius` | 径向暗角 |
| `glass` | `blur tint fill reflection` | GPU WGSL：高斯 backdrop blur + tint + 边缘反射；rect scope，支持 `corner_radius` 圆角 |

实现方式：

```text
GPU layer texture
  → 有 effects 时 readback 一次
  → CPU 效果（sRGB，Adobe 风格公式）
  → upload 回 GPU
  → blend.wgsl 与累积层合成
```

- 公开工具：`effect_add`（layer）与 `filter_add`（canvas post-composite）。
- 参数：`layer_id` + `type` + 平铺参数；`scope`（rect/ellipse MaskSpec）可选。
- 效果按 `effects[]` 顺序应用；每个 effect 可用 scope 做局部 `after = before + (effected-before)*mask`。
- Canvas filter 按 `filters[]` 顺序在合成后应用；每个 filter 也可带 scope。
- 限制：尚未实现 `surfaceBlur`、`lensBlur`、`radialBlur`、`halftone`、`toneWipe`、
  `desaturate` 独立滤镜、palette 自定义算子链。

## 下一批优先级

1. **surfaceBlur / lensBlur / radialBlur**：保边/光圈/径向模糊。
2. **halftone / toneWipe / desaturate**：旧 tone 套件。
3. **palette 算子链**：pointwise + spatial + mix 的可组合图。
4. **GPU 化**：当前 effects/filters 是 CPU 参考路径，逐层 readback 一次；后续移到 GPU pass。
5. **transform / group**：见 [gap-audit.md](gap-audit.md)。
6. **PS/AE 高价值底层**：见 [adobe-feature-audit.md](adobe-feature-audit.md)。

## 参考

- `dsh-design-agent-test/src/effects.mjs`
- `dsh-design-agent-test/src/filters.mjs`
- `dsh-design-agent-test/src/presets.mjs`
- `dsh-design-agent-test/src/palette.mjs`
- `dsh-design-agent-test/skills/filters-and-palette/SKILL.md`
