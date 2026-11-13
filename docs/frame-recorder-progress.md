# FrameRecorder 迁移进度

> 本文件是 FrameRecorder 迁移过程日志，不是当前架构。
> 当前实现以 [architecture.md](architecture.md) 为准；旧数字（3.2GB/512MB/旧 submit 次数）只代表当时状态。
> 版本迭代全量记录见 [architecture-history.md](architecture-history.md)。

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

### 1. scene3d（已接入）

三条路径都已复用 frame encoder 与 FrameKeep：

```text
CPU fallback   record_scene3d_layer
GPU raster     record_scene3d_gpu_layer
GPU ray        record_scene3d_gpu_ray_layer
               ray / denoise / temporal / composite 同一 encoder
```

回归测试：

```text
raster     submit_count = 1
pathtrace  连续两帧 submit_count = 1（history 正常）
```

位图上传已统一：

```text
image / video / text / scene3d CPU
CPU effect / CPU mask / CPU canvas filter
  → stage_rgba
  → staging buffer + encoder.copy_buffer_to_texture
  → buffer 进 FrameKeep

upload_rgba 已删除，无 queue.write_texture 路径。
```

原始剩余说明：

2D layer 内容已全部递归录制。scene3d CPU fallback 已接入；GPU raster/ray 与 upload 仍独立。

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

位图上传已统一到 `stage_rgba`；staging buffer 池化。全画布 transient 纹理帧末回收进 1GB 纹理池；无 effect/mask 的 rect/ellipse/path 走 layer-local target。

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

group 已改为 `render_texture(&child)`：子帧只录命令、不 readback，父帧采样其纹理，submit=1。

precomp 也改为 `render_texture(&child)`；Cover 通过 UV 裁切实现，不再 readback/upload。

2D 目标清单已闭环：solid/path/image/text/particle/group/precomp。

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

## 复杂 fixture 验证

`ude-gpu/examples/complex_frame.rs`：

```text
640x360
24 shapes
path / particle / image / text
nested group + precomp
GPU effects + CPU filters + scoped filter
masks
```

结果：

```text
两次渲染逐字节一致
alpha 覆盖 230400 / 230400
submit = 19（CPU barrier 显式）
耗时 225ms（RTX 4060）
```

自动回归：

```text
complex_frame_is_deterministic_with_barriers PASS
```

## CPU oracle 对照（2026-11-14）

同一 complex fixture 跑了三条路径：

```text
当前 GPU
CPU filter/effect oracle（UDE_CPU_FILTER_ORACLE=1）
迁移前基线 v0.8.432
```

结果：

```text
current vs CPU oracle: MAE 0.22, PSNR 49.89dB
current vs baseline:    MAE 46.17, PSNR 8.58dB
alpha: current 100%, CPU 100%, baseline 57.7%
```

基线 `group_preserves_backdrop_alpha` FAILED；当前 PASS。  
image-only 文档：当前与基线 PNG 完全相同。

结论：发白/透明的是迁移前基线，不是当前迁移。当前 GPU 与 CPU oracle 一致。

诊断开关：

```text
UDE_CPU_FILTER_ORACLE=1   # 强制 filter/effect 走 CPU
UDE_COMPLEX_NO_FILTERS=1  # complex fixture 清空 canvas filters
```

## 干净版 fixture

`ude-gpu/examples/clean_frame.rs`：规整 2×3 卡片、标题、image、group/precomp，无随机旋转。

```text
当前 GPU 与 CPU oracle 视觉一致
submit = 3（GPU 后处理）/ 21（CPU oracle）
```

复杂 fixture 的“失真”来自 fixture 自身的随机旋转/重叠和 text 换行，不是迁移回归。

## 清晰度对照

`clean_frame.rs` 增加：

```text
UDE_CLEAN_4K=1      scale 4.0 → 1920x1080
UDE_CLEAN_PLAIN=1   跳过 Posterize / FilmGrain / Blur / Vignette
```

4K plain：

```text
submit = 1
文字/圆角/卡片边缘清晰
无色块噪点
```

之前的低清晰度/噪点来自 fixture：480×270 + Posterize 12 + FilmGrain 0.08，不是 FrameRecorder。

## 共享 MSAA（A4 300DPI）

A4 300DPI 海报首次渲染 OOM。原因不是 FrameRecorder 逻辑，而是 40+ solid/path 每层各留一张 MSAA 纹理到整帧提交。

修复：全帧共享一张 MSAA，solid/path pass 复用。

结果：

```text
2480x3508 A4 300DPI
submit = 7
耗时 ~20s
不再 OOM
```

示例：`ude-gpu/examples/a4_poster.rs`

## 像素干净修复（v0.8.447）

发现两个真实问题：

```text
1. Stroke effect 是硬 alpha 方形膨胀，UI 描边会毛边/缝隙
2. precomp 子组合固定 scale=1.0 渲染，再被父帧放大 → 4K 锯齿
```

处理：

```text
卡片描边改为单条圆角 Path：fill + stroke，一次 MSAA
precomp 子组合改为父 scale 渲染
```

验证：

```text
1920x1080 clean crop：白边连续、无锯齿缝隙
A4 300DPI：2480x3508，submit=7，约 17s
```

## 内存基线（v0.8.448）

A4 300DPI 渲染报告新增：

```text
texture_count = 118
texture_bytes = 3,215,117,920（累计分配，不是峰值）
submit = 7
elapsed = ~17s
```

主要来源：

```text
每层全画布 layer texture（2480×3508×4 ≈ 35MB）
effect/blur 中间纹理
shared MSAA
```

下一步优化顺序：

```text
1. 纹理预算：超预算分块提交，限制峰值
2. layer target 本地尺寸 / 纹理池复用
3. effect 中间纹理生命周期
```

## 纹理预算 / 分块提交（v0.8.449）

A4 300DPI 默认预算 1GB：

```text
peak_texture_bytes ≈ 1.11GB（之前累计 3.2GB）
submit = 9
elapsed ≈ 18s
```

512MB 预算：

```text
peak ≈ 562MB
submit = 12
elapsed ≈ 18s
```

预算只限制**单段峰值**；累计分配仍是 3.2GB。下一阶段才是 layer-local target / 纹理池复用。

## 当前卡点：OuterGlow 硬边

已确认：

```text
Stroke effect → 用 Path fill+stroke 替代，UI 边框干净
precomp scale=1.0 → 改父 scale，底排卡片干净
ellipse 固定 64 段 → 按输出尺寸自适应分段
```

未解决：

```text
OuterGlow 的 GPU/CPU 结果都有硬 alpha 边
CPU apply_one 单测有渐变，但 render 路径没有
```

这不是 blur shader 本身：canvas Blur 测试有正确渐变。  
下一步只查 effect 合成链路，不再改 encoder。

## OuterGlow 硬边修复（v0.8.451）

根因不是 blur，是 alpha 约定不一致：

```text
MSAA layer 输出：premultiplied
blend shader：src.rgb / src.a
CPU/GPU effect 输出：straight alpha
→ glow 低 alpha 的 RGB 被放大 255 倍 → 硬白边
```

修复：

```text
shadow_over 输出 premultiplied
CPU effect 输出 premultiplied
inner halo 强制全分辨率，避免小画布降采样失真
```

A4 300DPI 结果：

```text
submit = 3
elapsed ≈ 0.36s
peak_texture_bytes ≈ 1.11GB
glow 平滑，无硬边
```

## 纹理预算默认值（v0.8.452）

A4 300DPI 实测：

```text
256MB  peak 315MB  submit 11  377ms
512MB  peak 595MB  submit 6   342ms
1024MB peak 1.12GB submit 3   363ms
```

默认改为 512MB：峰值约 595MB，给视频/音频留余量；累计仍 3.0GB，下一步才是纹理池/layer-local target。

## 激进内存默认（v0.8.454）

32GB 设计机允许 UDE 用更多内存换单帧提交：

```text
A4 300DPI
默认预算 4096MB
peak ≈ 3.0GB
submit = 1
elapsed ≈ 368ms
```

对比：

```text
2048MB → peak 2.16GB / submit 2 / 356ms
4096MB → peak 3.00GB / submit 1 / 368ms
```

原则：设计机优先性能；`UDE_GPU_TEXTURE_BUDGET_MB` 可调低给其他应用让路。

## 结论（2D 目标完成）

```text
solid / path / image / video / text / particle / group / precomp
全部递归录制进每帧一个 encoder
group/precomp 不再 readback + upload
GPU-only submit = 1（含 group/precomp 测试）
CPU effect/mask 仍是显式 barrier
```

剩余不属于本轮 2D 目标：

```text
scene3d_layer 内部 encoder
upload_rgba 的独立 copy/upload
```
