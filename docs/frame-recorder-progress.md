# FrameRecorder 迁移进度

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

## 结论

```text
2D content pass 大部分已共享 encoder
frame-level single encoder 尚未完成
group/precomp/scene3d 是剩余架构卡点
```
