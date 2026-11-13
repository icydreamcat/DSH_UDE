# FrameRecorder 迁移进度

> v0.8.438：渲染已改为按 layer 顺序单 encoder 录制；group/precomp 是独立嵌套帧。

> 分支：`refactor/frame-recorder`  
> 基线 tag：`v0.8.432`  
> 当前快照：2026-11-14

## 已完成

共享 content encoder 已接入：

```text
solid / ellipse
path
particle
image
video
text
```

实现方式：

```text
record_*_layer(..., encoder, keep)
keep = FrameKeep { textures, buffers, bind_groups }
旧  *_layer() wrapper 保留给 render_layer / 单层调用
```

约束：

```text
GPU-only 帧仍 submit_count = 1
CPU effect / mask 前显式 finish + flush
texture upload 仍走既有 upload_rgba 命令
```

## 验证

```text
cargo test --offline --workspace exit 0
18 个 GPU 测试通过
gpu-effects-demo submit_count = 1
```

## 未完成

### 1. group / precomp

content pass 已迁入共享 content encoder：`record_group_layer` / `record_precomp_layer` 的清屏 + quad 不再自建 encoder。

但子 composition 仍通过 `self.render(&child)` 做**嵌套整帧 render**，里面会：

```text
自己 build plan
自己 clear / 分配
自己 readback
返回 RGBA
```

所以 group/precomp 的**子帧**仍不是共享 encoder。需要：

```text
recursive FrameRecorder
或 group/precomp 改成真正的 pass 组合
```

在此之前，group/precomp 会保留独立帧边界，不能宣称 frame-level one encoder。

### 2. scene3d_layer

`scene3d_layer` 内部有多条路径：

```text
scene3d_gpu_layer     自己的 encoder / msaa / readback
scene3d_gpu_ray_layer 自己的 encoder / history
CPU fallback          自己 upload
```

要合并必须先让 ScenePort / scene3d 执行接入 FrameRecorder，而不是返回一张已完成纹理。

### 3. CPU barrier

CPU effect / mask 仍是显式断点：

```text
finish content/effect
→ flush_pending
→ readback
→ CPU
→ upload
→ new encoder
```

这是正确性要求，不是回退。

### 4. texture upload

`upload_rgba` 仍是独立的 copy/upload 命令缓冲。  
content encoder 只负责绘制，不含上传。

## 根本约束：类别批处理无法表达嵌套依赖

当前编码顺序是：

```text
content encoder
→ effect encoder
→ blend encoder
→ filter/readback
```

但 group/precomp 的子 composition 是：

```text
child content
→ child effect
→ child blend
→ parent content（group draw 采样 child 最终纹理）
→ parent effect
→ parent blend
```

也就是说，**child blend 必须先于 parent content**。  
按类别批处理时，所有 content 先于所有 blend，无法表达这个拓扑顺序。

所以：

```text
不是 FrameRecorder 少传一个 encoder
而是需要 pass dependency scheduler
```

## 已解决：类别批处理

v0.8.438 已改为：

```text
clear
→ for each layer: content → effect → mask → blend
→ filters
→ readback
```

全部录进**同一个 frame encoder**，不再分 content/effect/blend 三段 encoder。

group/precomp 的 `self.render(&child)` 仍是一个独立嵌套帧；它内部同样是一个 encoder，但不是父帧 encoder。

## 历史 Blocked（round 3）

同一条件已连续三个 goal round：

```text
group/precomp 子组合必须先 child blend、再 parent content
当前 FrameGraph 只按类别顺序执行
没有 pass dependency scheduler
```

证据：

```text
ude-gpu/src/lib.rs:2267   self.render(&child)
ude-gpu/src/frame_graph.rs 只有 forward dependency 校验，没有调度
```

要继续，只能二选一：

```text
A. 新增 pass dependency scheduler / recursive FrameRecorder（改渲染架构）
B. 明确冻结 group/precomp 为 nested frame 例外
```

在 A/B 未确定前，继续迁 encoder 不会推进目标。

## 结论

```text
2D content pass 已共享 encoder
group/precomp 的 content pass 已共享
frame-level single encoder 尚未完成
剩余问题不是资源生命周期，而是 pass 依赖顺序
```
