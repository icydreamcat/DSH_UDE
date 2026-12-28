# 帧图与图层合成

[RenderPlanner](../engine/crates/ude-core/src/render_plan.rs) 根据文档生成有序的 `RenderPlan`。[FrameGraph::from_plan](../engine/crates/ude-gpu/src/frame_graph.rs) 将计划转换为包含资源标识、图层标识、操作索引和执行后端的 `FramePass` 序列，并在末尾追加 `Readback`。

## 计算顺序

```text
背景
  → 对每个参与合成的图层依次执行
      Layer 或 Scene3d → LayerEffect* → Mask? → Blend
  → CanvasFilter* → Readback
```

`*` 表示零次或多次，`?` 表示可选。图层效果和画布滤镜分别遵循各自的栈顺序。组与预合成先计算内部内容，再参与外层混合。

## 坐标与纹理

文档坐标原点在画布左上角。对于宽度为 $W$、高度为 $H$ 的画布，点 $(x,y)$ 的标准化设备坐标为 $(2x/W-1,1-2y/H)$。缩放改变输出采样尺寸，文档布局框保持原有坐标。

合成阶段交替读写累积纹理。无效果和蒙版的部分图层使用局部纹理，混合时按其矩形范围映射到画布。资源的实际存活时间受嵌套合成、回读及提交边界影响。

## 颜色和覆盖率

- 二维工作纹理使用 `Rgba8Unorm`。RGB 按 sRGB 编码，合成中间结果采用预乘透明度。三维光照在线性空间求值，场景输出进入二维合成前转为 sRGB。
- 混合着色器还原非预乘颜色后计算混合函数，再输出预乘结果。普通模式的公式与数值示例见[技术原理](technical-explainer.md)。
- 图层蒙版将预乘 RGBA 乘以覆盖率。效果或滤镜的 `scope` 根据覆盖率在处理前后的结果之间插值。
- 公开读回的 RGBA 使用非预乘形式。输出透明度取决于背景和图层内容。

## 后端选择与验证

`filter_backend` 和 `effect_backend` 根据操作类型及参数选择执行后端。例如，`GradientOverlay` 仅在普通混合模式且色标不超过 16 个时选择 GPU 路径。设置 `UDE_CPU_FILTER_ORACLE` 可使效果、滤镜和蒙版使用 CPU 参考路径。测试后需移除该环境变量，避免影响后续测量。

`FrameExecutor` 维护待提交的命令缓冲区与提交计数。CPU 操作需要中间读回，纹理预算也可能导致分批提交。验证时应同时记录图像差异、实际尺寸和提交次数。

在 `engine/` 目录运行以下测试。第二项需要可用的图形设备。

```bash
cargo test -p ude-gpu frame_graph -- --test-threads=1
cargo test -p ude-gpu --test render -- --ignored --test-threads=1
```
