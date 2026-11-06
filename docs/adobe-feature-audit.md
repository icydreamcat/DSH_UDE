> **Historical** — Historical audit. Active backlog: [master-backlog.md](master-backlog.md).

# PS / AE feature audit for UDE

> 目的：从 Photoshop / After Effects 的“正常功能”里挑出**对 AI 设计引擎有高杠杆、且底层可实现**的部分，
> 不是复刻整套软件。  
> 输入：旧引擎 `dsh-design-agent-test` 的效果/滤镜清单；Adobe 官方 what's new 与核心功能面。
> 参考：[Photoshop what's new](https://helpx.adobe.com/photoshop/desktop/whats-new/whats-new-in-adobe-photoshop-on-desktop.html)、
> [After Effects what's new](https://helpx.adobe.com/after-effects/desktop/what-s-new/whats-new.html)。

## 判断标准

一个功能值得进 UDE，需要满足至少两条：

1. **乘数效应**：一个原语能让大量设计任务变好（mask、path、keyframe）。
2. **AI 可调用**：参数可结构化、可验证、可报告，不要求人手绘。
3. **底层可复用**：不是一次性特效，而是渲染/文档模型的一部分。
4. **成本可控**：不引入 UI、不引入巨大第三方引擎、不要求实时 4K。

## Photoshop：高价值 / 底层功能

| 功能 | 为什么值钱 | UDE 现状 | 优先级 | 实现口径 |
|---|---|---|---|---|
| **图层蒙版 / 矢量蒙版 + feather** | 所有局部效果的基础；没有 mask，效果只能全图 | 无 | **P0** | `MaskSpec`（rect/ellipse/path + feather/invert）挂 Layer；渲染时乘 alpha |
| **调整图层 + 剪贴蒙版** | 非破坏调色；一个曲线层管多图层 | `filters` 是 canvas 级烘焙 | **P0** | `AdjustmentLayer` 作为图层类型；`clipping` 引用下方层 |
| **效果作用范围 scope** | 旧引擎核心；解决“全强度毁图、低强度看不见” | 无 | **P0** | effect/filter 统一 `scope`，`after = before + (effected-before)*mask` |
| **智能对象 / 链接素材** | 非破坏缩放/替换；AI 反复改素材 | image 层是一次解码 | P1 | `AssetRef` + transform；渲染时按目标尺寸采样 |
| **路径 / 形状引擎** | 矢量形状、描边、布尔、文字路径 | path fill/holes/even-odd、stroke、text-on-path 已做；布尔未做 | P1 | shape boolean；不做完整钢笔 UI |
| **高级文字** | 段落/字符样式、OpenType、可变字体、text on path | 基础 text | P1 | 在 cosmic-text 上加 style runs、variable axes、path layout |
| **3D LUT / 色彩管理** | 风格一致性；印刷/屏幕输出 | 无 | P1 | `.cube` LUT + ICC 输入/输出；先做 LUT，ICC 后置 |
| **智能滤镜** | 滤镜可回改、可蒙版 | filters 烘焙 | P1 | 同 adjustment stack，filter 作为可编辑节点 |
| **图层样式** | 立体感/材质感 | 10 个已做 | ✅ | 已覆盖 drop/inner shadow/glow、stroke、overlay、bevel、satin |
| **Content-aware / Generative Fill** | 补图/扩图 | 无 | P2 | 只做**外部模型接口**，不在引擎内训练/托管 |
| **Liquify / warp / puppet** | 人像/形状微调 | 无 | P2 | 网格变形；AI 调用成本高，后置 |
| **Actions / batch** | 批处理 | agent 可编排 | — | 不做 UI；由 agent 循环工具调用 |

## After Effects：高价值 / 底层功能

| 功能 | 为什么值钱 | UDE 现状 | 优先级 | 实现口径 |
|---|---|---|---|---|
| **Composition / 时间 / 关键帧 / easing** | 动态设计的地基 | 无 | **P0（M4）** | `Composition` + `Keyframe<T>` + cubic-bezier；先做属性动画 |
| **预合成 / 嵌套 comp** | 复用、分层、局部时间 | 无 | P1 | `Precomp` 引用 + 独立时间轴；先做静态嵌套 |
| **Track matte / alpha matte** | 文字/图像互相裁切 | 无 | P1 | 用上方层的 alpha/luma 作为下方层 mask |
| **文字动画器** | 逐字/逐词 kinetic type | 无 | P1 | range selector + per-character transform；高设计价值 |
| **形状层 + trim path + repeater** | 动态图形主力 | 无 | P1 | path + stroke dash + repeat transform |
| **运动模糊 / shutter / 帧混合** | 运动真实感 | 无 | P1（M4） | 子帧采样 + 方向模糊；和 motionBlur filter 共用 |
| **表达式** | 程序化动画/绑定 | 无 | P2 | 沙箱 JS + 受限 API；安全成本高，先做参数绑定 |
| **3D 相机 / 灯光 / null** | 空间感/视差 | 独立 scene3d raster/raytrace 原型；Document 无 3D layer | P2 | 相机矩阵 + 2.5D 图层；Document 不做完整 3D 渲染 |
| **跟踪 / 稳定 / 平面跟踪** | 实拍合成 | 无 | P2 | 外部 CV/模型；引擎只消费 track data |
| **渲染队列 / proxy / 预渲染** | 长任务/续渲 | 同步渲染 | P1（M4） | job queue + 分段缓存；MCP 已预留 jobs 概念 |
| **音频频谱 / 节拍** | 音乐可视化 | GDT 有分析 | P1（M4） | 只消费 BPM/onset 数据，不做音频编辑 |

## 建议的 UDE 开发顺序

### 阶段 1：Mask / scope（最优先）

这是性价比最高的一块。它同时解决：

- 局部调色/局部效果；
- 旧引擎的 `scope`；
- 调整图层/智能滤镜的蒙版；
- track matte 的雏形。

建议模型：

```text
MaskSpec = rect | ellipse | path
         + feather + invert + opacity
Layer.mask: Option<MaskSpec>
Effect.scope: Option<MaskSpec | RampSpec>
```

渲染顺序：

```text
layer content → layer effects → layer mask → composite
adjustment pass → adjustment mask → composite
```

### 阶段 2：Adjustment stack + clipping

把当前 `document.filters` 升级为可编辑的调整图层：

```text
AdjustmentLayer {
  kind: levels | curves | hueSaturation | duotone | LUT | ...
  scope: mask
  clipping: Option<layer_id>
}
```

这样“曲线只作用于人物”“双色只作用于插图”不需要烘焙。

### 阶段 3：Path / 高级文字

- 三次 Bézier path + flatten + stroke；
- text on path；
- style runs / variable font。

### 阶段 4：时间 / 关键帧（M4）

- composition + fps + duration；
- keyframe + easing + graph editor 数据；
- precomp / track matte；
- motion blur / shutter。

### 阶段 5：表达力扩展

- 3D LUT + 色彩管理；
- text animator；
- shape trim/repeater；
- 3D camera/null（2.5D）。

### 明确不做

- 完整画笔/绘图引擎；
- 完整 3D 渲染/跟踪；
- 视频剪辑 UI；
- 插件 ABI；
- 在引擎内托管生成式模型。

## 对当前 M2.5 的直接结论

1. 效果/滤镜“数量”已经接近旧引擎的常用面；下一个瓶颈不是再加 20 个特效，而是 **mask/scope**。
2. 当前 effects/filters 是 CPU 参考路径；在加 mask 之前先把 **scope 作为统一合成规则** 设计好，
   避免每个效果各自实现一套蒙版。
3. `document.filters` 应逐步演进为 `AdjustmentLayer`；保留现有 canvas filter 作为兼容快捷方式。
4. 动态（M4）先做 keyframe + easing + precomp，不要先做表达式；表达式是后置的“乘数”，不是地基。
