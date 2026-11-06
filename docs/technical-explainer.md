# UDE 技术解释：从文档到帧，再到视频

> 读者：**人**。想理解 UDE 技术方案的人、接手维护的工程师、以及需要判断“这个能力该不该由 UDE 做”的设计/产品。
>
> 这不是 agent 的操作手册，也不是状态源。AI 恢复上下文应先读 [current-state.md](current-state.md)（一页）和 [architecture.md](architecture.md)（决策/边界/清单）；工具参数看 [mcp-tools.md](mcp-tools.md)；字段看 [document.schema.md](document.schema.md)。本文用来理解 **why / trade-off / 整体心智模型**，不用于判断“现在实现到哪一步”。
>
> 本文讲**原理和实现逻辑**，不贴源码。具体字段、工具参数、限制以
> [document.schema.md](document.schema.md)、[mcp-tools.md](mcp-tools.md)、
> [render-graph.md](render-graph.md)、[render-pipeline.md](render-pipeline.md)、[formats.md](formats.md) 为准。
>
> 快照：2026-11-06。本文会区分 **已实现**、**当前实现方式的限制**、**目标方案**，不把计划写成现状。

---

## 0. 一句话

UDE 是一个**确定性的设计文档引擎**：

```text
设计意图
  → 结构化 Document
  → 按帧求值
  → GPU 合成
  → 编码成图片 / PSD / 视频
```

它不是“输入一句话，输出一张图”的生成模型。
它把设计拆成**可检查、可修改、可复现**的对象：画布、图层、文字、图片、蒙版、效果、关键帧、时间轴。

---

## 1. 为什么需要这样一个引擎

### 1.1 生成模型解决“像”，不解决“成立”

扩散模型擅长从噪声里生成一张看起来合理的图。
但设计工作还需要回答：

- 这个信息为什么在这个位置？
- 这个颜色和那个颜色为什么属于同一套系统？
- 改一个字，版面会不会崩？
- 三个月后还能不能改？
- 同一套风格能不能稳定复制到 20 张图、30 个镜头？

这些问题不是“像素生成”能回答的，它们需要**结构**。

### 1.2 UDE 的定位

UDE 的核心不是“画”，而是：

```text
把设计意图变成一棵可求值的场景树
```

引擎只认识：

```text
Document / Layer / Keyframe / Effect / Mask / Asset / Frame
```

它不认识“海报”“品牌”“风格”“好看”。
这些属于 Skill 层和人的判断，不属于渲染器。

### 1.3 为什么不用“一个巨大的 JSON + 一堆脚本”

可以，但会变成：

- 改一个字段要重写整份文档；
- 错误到渲染时才发现；
- 没有事务、没有增量、没有预检；
- Agent 在“细胞级”操作，效率低且容易崩。

所以 UDE 的方向是：

```text
底层：确定性的 primitive
上层：design verbs（设计动词）
再上层：skill（设计语法/判断）
```

本文后面会分别解释这三层。

---

## 2. 系统分层

```text
┌──────────────────────────────────────────────┐
│ 人 / Agent                                   │
│ brief、判断、审片、签字                       │
└───────────────────┬──────────────────────────┘
                    │ design verbs / MCP
┌───────────────────▼──────────────────────────┐
│ MCP / CLI / DSH panel adapters               │
│ 只做 JSON/命令翻译，不渲染                     │
└───────────────────┬──────────────────────────┘
                    │ EngineService
┌───────────────────▼──────────────────────────┐
│ EngineService 中台                            │
│ batch / transaction / effect templates       │
│ concept hook / render request / jobs         │
└───────────────────┬──────────────────────────┘
                    │ plan / compile
┌───────────────────▼──────────────────────────┐
│ Skill 层                                     │
│ profile / style / technique / logic          │
│ 选择、约束、镜头语法、验收规则                │
└───────────────────┬──────────────────────────┘
                    │ plan / compile
┌───────────────────▼──────────────────────────┐
│ UDE Engine                                   │
│ Document + Timeline + GPU + Encoders + Jobs  │
└───────────────────┬──────────────────────────┘
                    │ frames / files
┌───────────────────▼──────────────────────────┐
│ 输出                                         │
│ PNG / JPEG / WebP / PSD / MP4 / WebM / GIF   │
└──────────────────────────────────────────────┘
```

关键边界：

- **Engine 不做审美判断**，不读 skill。
- **Skill 不进 Engine**，它编译成 plan / 参数 / 检查。
- **Agent 是决策者**，不是渲染器。
- **人保留最终判断**，尤其是“要不要这个方向”。

### 2.1 中台就是 AI 的客户端

MCP 工具不是引擎本身。工具是 adapter，真正稳定的是 `EngineService`：

```text
AI / DSH panel / CLI
  → EngineService
      一次事务
      批量调度
      效果模板复用
      concept 输入
      render request
  → Document / Scene / Material / Jobs
```

这样 AI 不需要“每一步都调一个工具、渲一次图”。它提交一个批次，中台在内部
执行并只在事务结束时渲染一次。

效果复用也是中台资源，不是每层重做：

```text
effect_copy       从一层复制到多层
effect_template   save / apply：文档级命名效果栈
```

设计概念接口：

```text
design_apply({ concept, shots })
```

引擎先把它保存为输入，后续设计层再把 concept 编译成 plan；不是把“先想什么”
埋在 prompt 里。

---

## 3. 核心数据模型

### 3.1 Document

一份 Document 是**一个 composition**：

```text
Document
  schemaVersion
  meta
  composition
    canvas { width, height, background }
    duration { frames, fps }
    layers[]
    filters[]
    audio_tracks[]
  assets[]
  extensions
```

当前工程文件把这个 Document 存成 JSON。第一版 `.udep` 已实现 header + TOC + shot sections + CBOR，支持随机访问和事务写入；FlatBuffers 是下一阶段目标；`.udep` 只存索引，不内嵌素材，素材在 project root 的 `assets/`；JSON 只保留为 import/export/debug。详见 [project-format.md](project-format.md)。

为什么是单 composition？

- v1 先保证“一个画布 + 一条时间线”可靠；
- 多 composition / 多文档是后续扩展；
- 单 composition 足够做海报、关键视觉、短视频。

### 3.2 Layer

Layer 是“一个可独立绘制、变换、合成的东西”：

```text
Layer
  id / name
  kind: rect | ellipse | text | image | video | particle | group | precomp
  x / y / w / h
  opacity / blend
  transform { scale, rotation, anchor }
  timing { start, end }
  content
  mask
  effects[]
  keyframes
```

几个设计原则：

- **坐标是像素**，左上原点，y 向下；不用“≤1 是比例、>1 是像素”的隐式规则。
- **几何和内容分离**：`w/h` 是布局盒，`transform` 是围绕锚点的变换。
- **时间窗口和关键帧分离**：`timing` 决定图层在不在，keyframe 决定属性怎么变。
- **group/precomp 是递归结构**：group 先渲染成一张纹理，再作为一层参与合成。

### 3.3 Keyframe

```text
Keyframe { frame, value, easing }
Easing = linear | hold | easeIn | easeOut | easeInOut | bezier
```

求值：

```text
value(frame) =
  没有 keyframe → 静态值
  只有一个 keyframe → 该值
  两个 keyframe 之间 → v0 + (v1-v0) * eased(t)
```

关键点：

- 存储用**整数帧 + 有理 fps**，不用浮点秒。
- keyframe 是**绝对帧号**，不是“相对图层起点”。
- keyframe 必须在 duration 内；越界直接拒绝，不留到渲染时爆。

### 3.4 Asset

Asset 是外部文件在工作区内的相对路径 + 元数据：

```text
Asset { id, kind, relativePath, hash?, width?, height? }
```

原则：

- 文档不存绝对路径；
- 路径必须相对 workspace；
- 资产可以被多个图层引用，但**必须显式标记复用**；
- 渲染前应校验存在性/尺寸/比例（当前部分实现）。

---

## 4. 一次静态渲染的完整链路

以“渲染一帧 PNG”为例：

```text
1. 取 Document 快照
2. validate：画布、图层、mask、effect、keyframe、路径
3. 计算输出尺寸 = canvas × scale
4. GPU 分配累积纹理 A/B
5. A = canvas.background
6. 按 z-order 遍历可见图层：
     a. 生成 layer texture：
        - rect/ellipse：几何
        - image：解码 → fit/crop → 上传
        - text：shaping → 字形栅格 → 上传
        - group/precomp：递归渲染成纹理
     b. 应用 layer effects / mask
     c. 用 blend mode 合成到累积纹理
     d. A/B swap
7. 应用 composition filters（如有）
8. 线性颜色 → sRGB 8-bit
9. readback
10. 编码 PNG/JPEG/WebP
```

### 4.1 为什么用 A/B 累积纹理

合成是逐层累积的：

```text
A = 背景
A = composite(A, layer1)
A = composite(A, layer2)
...
```

用两张纹理 ping-pong，可以避免“读和写同一张纹理”的未定义行为，也方便每层独立采样。

### 4.2 颜色空间

- 输入 hex 是 sRGB；
- 合成在线性空间做；
- 输出回 sRGB；
- 层内 alpha 是预乘的，混合前要还原；
- 最终输出 alpha = 255（画布有背景）。

这套规则的意义是：混合结果符合 W3C/Photoshop 的常见预期，而不是“看起来差不多”。

### 4.3 确定性

同一 GPU/驱动、同一文档、同一帧：

```text
输出应稳定
```

跨 GPU 不承诺 bit-exact，但应在容差内一致。
噪声/纹理用坐标哈希，不用墙钟随机数。

---

## 5. 一次视频渲染的完整链路

视频不是“逐帧手动调用工具”，而是一个 **package job**：

```text
video_export
  → 读取 duration/fps
  → for frame in 0..frames:
        Document@frame = evaluate(doc, frame)
        render frame → PNG（或缓存命中）
  → ffmpeg 读帧序列 + 音频
  → 编码 MP4/WebM/GIF
  → 写文件 + report
```

### 5.1 为什么逐帧 PNG

当前实现是：

```text
GPU 渲染 → readback → PNG 落盘 → ffmpeg 读图序列 → 编码
```

优点：

- 简单、可恢复；
- 帧缓存天然可用；
- 失败可以定位到具体帧。

缺点：

- PNG 中间文件大；
- 每帧 readback + 编码有开销；
- 无法直接走 GPU 编码/零拷贝。

**目标**不是永远用 PNG，而是：

```text
GPU static batch 产出可复用的基础纹理
→ 视频帧只做变换/合成
→ 减少 readback/upload
```

### 5.2 帧缓存

缓存 key 通常由：

```text
文档内容 hash + scale + 帧号
```

决定。相同内容可以复用，续渲也依赖它。

当前注意点：

- 缓存目录必须按 job 隔离，否则旧帧会串进新任务；
- cache=false 时应清理/忽略旧帧；
- 同一帧的音频/字幕变化也要进入 key，不能只看画面。

### 5.3 并行 worker

多个 worker 各自创建独立的 GPU renderer，不共享 wgpu 对象：

```text
worker 1 → GpuRenderer A → frame 0, 4, 8...
worker 2 → GpuRenderer B → frame 1, 5, 9...
```

原因：

- wgpu Device/Queue 不是随便跨线程共享的；
- 独立 renderer 更安全；
- 代价是显存/初始化开销。

### 5.4 音频

当前是**静态混音**：

```text
每条 audio_track: src + offset + volume
ffmpeg amix / volume
```

没有：

- envelope 求值；
- ducking；
- 波形编辑；
- DSP。

所以视频里的旁白/SFX 需要预混，或者用多轨静态音量近似。

### 5.5 ffmpeg 边界

视频编码走 ffmpeg sidecar，不自己写 codec。

实际踩过的坑：

- stderr 管道写满 → 子进程阻塞；
- 子进程继承 MCP stdin → 读管道卡死；
- `-shortest` 让视频被最短音轨截断；
- 默认 CRF 让画面偏软。

正确做法：

```text
stdin = null
stderr 持续 drain
-loglevel error -nostats
显式 CRF / preset
不要盲目 -shortest，或先补静音床
```

---

## 6. GPU 渲染原理

### 6.1 离屏渲染

UDE 是 headless 的：

```text
没有窗口 / surface
→ 申请 adapter/device
→ 渲染到离屏纹理
→ readback
```

这让它能跑在服务器、MCP、批处理里，不依赖桌面窗口。

### 6.2 图层即纹理

最直接的理解：

```text
每个图层 = 一张透明画布
把内容画上去
再按 blend mode 合到累积画布
```

这也是为什么：

- 图层多/画布大时显存压力大；
- 每层全画布纹理很浪费；
- 需要纹理池/预算；
- group/precomp 会产生额外纹理。

### 6.3 当前实现 vs 目标

当前：

```text
静态合成：GPU（wgpu 原生）
effects/filters：CPU 参考路径，逐层 readback → 处理 → upload
CPU ray/path reference：Rayon 按行并行（640² 16spp 45s→7.8s / 8 threads）
batch：一次事务，mutation 后只允许一次收尾 render
视频：逐帧 PNG + ffmpeg
```

目标：

```text
CPU 只做统一规划：校验、effect/filter graph、atlas、culling/tiling、pass 排序
多核并行准备，确定性 merge
一个 2D+3D RenderGraph → 一次 GPU submit / readback
effects/filters 在 GPU pass 完成
Vulkan 是可选项 backend，不是独立工具路径
CPU 只保留参考/对账
```

注意：GPU 不是“CPU 单核的替代品”。GPU shader 本来就在 GPU 上并行；需要优化的是
CPU 参考路径和 CPU effects，以及避免每个工具各自初始化/读回。

这就是“GPU static batch”的意义：不是把平面设计外包，而是把 UDE 内部静态阶段也放到它该在的硬件上。

### 6.4 为什么不能所有东西都 GPU 化

有些事 CPU 更合适：

- 文字 shaping/layout；
- 字体 fallback；
- 路径 tessellation 的参数准备；
- 图片解码；
- 复杂的、一次性的设计计算。

原则不是“全部 GPU”，而是：

```text
批量、重复、每帧都要做的 → GPU
一次性、控制流、文本布局 → CPU
```

---

### 6.5 CPU 规划、GPU 执行

统一渲染不是“把所有东西塞进一个巨大 shader”，而是两层职责：

```text
CPU RenderPlanner
  validate
  build effect/filter graph
  prepare material atlas / textures
  cull / tile / order passes
  parallel prep + deterministic merge

GPU RenderGraph
  2D layers / effects / filters / masks
  3D raster / ray / path
  one submit, one readback
```

规则：

```text
工具只发 intent/mutation，不直接渲染
一个事务 → 一个 RenderGraph → 一次 GPU 提交
CPU 多核用于规划和可并行准备，不用于每帧重新上传
```

当前是过渡态：batch 已能收尾单次渲染，EngineService 已有事务；但 2D/3D 尚未合成
一个 RenderGraph，部分工具仍直接渲染。

---

## 7. 效果、蒙版、混合的数学

### 7.1 Alpha 合成

预乘 alpha 的 over：

```text
C = Cs * As + Cb * Ab * (1 - As)
A = As + Ab * (1 - As)
```

非预乘则先乘 alpha。
UDE 内部要明确用的是哪一种，不能一半预乘一半非预乘。

### 7.2 Mask

Mask 是一个 0..1 的乘数：

```text
after = before * mask
```

带 scope 的效果是：

```text
after = before + (effected - before) * scope
```

这解释了为什么：

- mask feather 不够会出硬边；
- scope 能做局部调色/局部发光；
- 效果不应该默认全图，否则没有层级。

### 7.3 阴影 / 外发光

正确的 layer effect 逻辑：

```text
取图层 alpha 轮廓
→ spread（扩张/收缩）
→ blur（高斯/盒式近似）
→ 偏移（shadow）
→ 与源图层按 blend 合成
```

常见错误：

- 直接把 `outerGlow` 参数套在文字上，没有正确的 blur 半径/预乘，得到硬边色块；
- 每张卡都发光，导致没有焦点；
- 在暗背景上用黑色 drop shadow，等于没做。

原则：

```text
光效是层级，不是滤镜
只有当前焦点该发光
背景光只负责空间，不抢主体
```

### 7.4 混合模式

17 种 blend mode 的公式在 shader 里实现，统一在 composite pass 处理。

关键点：

- 混合在线性空间；
- opacity 乘 source alpha；
- 结果要 clamp，不能溢出；
- 不同模式的交换律/结合律不同，顺序不能随便换。

---

## 8. 时间轴与运动

### 8.1 声明式时间轴

时间轴不是“逐帧记录”，而是：

```text
layer.timing + property keyframes + effect/filter keyframes
```

渲染时：

```text
Document@frame = evaluate(doc, frame)
```

同一个 Document 可以在不同帧求值，得到不同画面。

### 8.2 静态/动态同源

```text
静态：Document@frame0 → renderer → PNG
动态：evaluate(frame) → renderer → frame cache → ffmpeg
```

好处：

- 不为视频维护第二套场景模型；
- 静态设计可以直接变成视频的一帧；
- 视频里的某一帧也可以单独导出检查。

### 8.3 运动设计的上限

当前 primitive 主要支持：

```text
x / y / w / h / opacity / rotation / scale
effect/filter 数值参数
```

缺少：

- 形状 morph / path 插值；
- 文字逐字/逐行的运动原语（text_split 只给布局，不给运动语法）；
- 真正的转场原语；
- 2D camera 之外的 3D 相机；`ude-scene3d` 是独立实验层；
- 粒子/流体（只有单层 particle field）。

这不是“美术问题”，是**运动词汇不足**。
没有这些，只能做“卡片位移 + 缩放 + 字幕”，天然接近 PPT。

---

## 9. 文字与字体

### 9.1 管线

```text
字符串
→ shaping（字形选择、连字、字距）
→ layout（换行、对齐、行高）
→ 字形栅格
→ 纹理上传
→ GPU quad
```

UDE 用系统字体，不内置一套字体库。

### 9.2 关键限制

- 字体缺失要有 fallback；
- 缺字/溢出要进 report；
- 中文/英文混排、标点、行高都要测；
- 当前是单 style，text runs（混合字体/颜色）还未做。

### 9.3 为什么文字容易“看起来不对”

- 字体 fallback 改变了字形；
- 行高/字距不是设计值；
- 文本框溢出但没报；
- 文字栅格尺寸和最终输出尺寸不一致；
- 在暗背景/亮背景上对比度不够。

所以文字必须走：

```text
实际字体 → 实际排版 → 实际输出尺寸检查
```

不能只看“预览里差不多”。

---

## 10. 图像与视频素材

### 10.1 图片

```text
解码 → 颜色空间 → fit/crop → 上传纹理 → 合成
```

`fit` 三种：

- cover：填满，裁切；
- contain：完整显示，留边；
- stretch：拉伸（慎用）。

清晰度的关键不是“原图很大”，而是：

```text
最终显示尺寸 × 输出 scale
```

一张 960×540 的截图放到 1920×1080 全屏，必然软。
正确做法是：按最终尺寸准备素材，或者接受它是小图。

### 10.2 视频素材

视频层不是“把整段视频读进内存”，而是：

```text
按目标帧号 → ffmpeg 解出源帧 → 缓存 → 上传
```

这适合“拿视频当素材层”，不适合做 NLE 精剪。

### 10.3 资产绑定

一个 asset 可以被多个图层使用，但必须是**显式**的：

```text
同一 src 被多个槽位使用
→ 默认拒绝
→ 写 reuse: true 才允许
```

这不是限制创作，是防止“四格用了同一张图”这种数据错误被当成设计。

---

## 11. 编码与格式

### 11.1 图片

- PNG：无损，适合设计稿/透明；
- JPEG：有损，适合预览/照片；
- WebP：有损/无损，适合网页。

### 11.2 PSD

PSD 是“交付分层”，不是“完整可重建工程”：

```text
可见顶层图层 → 每层一层
效果/文字 → 烘焙/栅格化
group/precomp → 拍平
```

所以 PSD 有限制报告，不能承诺“和 UDE 文档完全等价”。

### 11.3 视频

```text
MP4: H.264 + AAC
WebM: VP9 + Opus
GIF: palettegen/paletteuse
```

MP4 默认：

```text
yuv420p
faststart
CRF 18（当前提高清晰度）
```

为什么不自己写 codec：

- 编码器成熟度、许可、硬件适配都不是 v1 的核心；
- ffmpeg 是 sidecar，引擎只负责帧和参数。

---

## 12. MCP 协议层

### 12.1 传输

```text
stdio
newline-delimited JSON-RPC 2.0
stdout 只放协议消息
stderr 放诊断
```

当前是 legacy 握手（2025-06-18）；modern 2026-07-28 后置。

### 12.2 工具 / 资源 / Job

```text
tools/list
tools/call
resources/read
jobs: async + status + cancel + resume
```

工具分几类：

- doc：create/get/save/load/recover；
- layer/effect/filter/mask/transform/timing/keyframe；
- audio；
- render/export/video/proxy；
- design verbs：plan/apply/qa/summary。

### 12.3 单文档 + Session

一个进程一个文档。
Session 持有：

```text
doc + revision + undo/redo + autosave + jobs
```

每次 mutation：

```text
snapshot before
→ apply
→ commit (undo push + revision++)
→ autosave
```

失败不提交。

### 12.4 为什么这层会“崩”和“慢”

- `doc_get` 返回整份文档，输出可能很大；
- `doc_load` 又把整份灌回去；
- 一个镜头几十次 primitive 调用；
- MCP 进程重启，内存文档丢失；
- 大 payload/资源限制会拖垮客户端。

这不是单纯的“电脑性能”，是**交互层设计**问题。
设计动词层就是为了减少这种往返。

---

## 13. Design verbs：从“细胞”到“专业动作”

### 13.1 问题

Primitive 工具是：

```text
layer_add
keyframe_set
effect_add
doc_load
```

Agent 要自己把“一个镜头”翻译成几十个字段。
这像让人“移动每个细胞”来走路。

### 13.2 四层

```text
intent（人话）
→ skill plan（选风格/体裁/手法）
→ design verbs（专业动作）
→ primitives（引擎内部）
```

### 13.3 第一版实现

当前有 4 个：

```text
design_plan     校验/编译 shot plan，不写文档
design_apply    原子替换文档，返回 revision + summary
design_qa       validate / asset 共享 / 越界预检
design_summary  compact summary，替代 doc_get
```

`design_plan` 的输入是：

```text
canvas + shots + elements
```

支持：

```text
rect / ellipse / text / image / video / particle
shot.background
element.keyframes
element timing
asset reuse 显式标记
```

规则：

- 同 src 多槽位，必须 `reuse: true`；
- 失败不改文档；
- 返回 compact summary，不返回整份 JSON；
- 错误在提交阶段出现，不留到渲染。

### 13.4 还不是完整答案

第一版仍然有 `elements`，所以它还是“批量的 primitive”。
真正的下一步是：

```text
shot.compose
type.system
color.system
layout.grid
motion.shot
transition.add
subtitle.build
qa.preflight
```

这些动词应该：

- 接受专业参数；
- 返回可编辑 plan/diff；
- 内部编译成 primitive；
- 能被 skill 选择/参数化；
- 不迫使 agent 手写每个图层。

---

## 14. Skill 体系

### 14.1 Skill 不是文章

一个 skill 至少是：

```text
manifest + prose + recipe + evidence + tests
```

- manifest：机器可读的触发条件/分类/依赖；
- prose：判断和解释；
- recipe：可执行步骤（工具 + 参数）；
- evidence：来源；
- tests：验收。

### 14.2 四层

```text
logic       原理/解释/常驻守则
profile     体裁/媒介/时间约束
style       视觉语言
technique   操作手法
```

`style` 不是模板，不是“复制这张图”；它是可复用的视觉语法。
`technique` 才是“怎么做”的操作步骤。

### 14.3 Selector / Compiler

目标：

```text
brief
→ 选 profile/style/technique/logic
→ 预算/冲突检查
→ compile 成 plan
→ 交给 design verbs / engine
```

当前：

- schema/validator 有；
- Factory/Studio 有；
- **runtime 没有**：没有 `skill.search/read/compile/categories`，没有 selector/compiler。

所以现在的 skill 主要是“知识资产”，还不是“可执行设计程序”。

---

## 15. Skill Factory：知识怎么生产

```text
collect → screen → analyze → synthesize → validate → review → publish
```

- Python 做研究/抓取/分析；
- Rust 做 runtime/compiler；
- 共享 JSON Schema；
- 人工签字，不自动发布；
- 素材只存 URL/元数据/测量/短引用，不存版权图。

当前 192 个 draft 包（178 pending + 14 approved），1 published。
Factory 能生产 draft，但 runtime 没接上，所以 selector 还选不到它们。

---

## 16. Agent preset / plan guard

UDE preset 的核心不是“多几个工具”，而是**流程约束**：

```text
plan before mutate
```

- 没有 locked plan，不允许 mutate；
- 有 batch/render 预算；
- guard 是 preset-scoped，不装 Host 层；
- 目的是防止 agent 直接乱改，而不是限制设计。

这是“设计流程”的一部分，不是渲染器的一部分。

---

## 17. 并发、内存、性能

### 17.1 成本中心

视频生产的成本通常不在“GPU 画一个矩形”，而在：

```text
每帧 readback
PNG 编码
磁盘 I/O
ffmpeg 编码
CPU effects/filters
大图上传/下载
```

### 17.2 优化方向

```text
GPU static batch
纹理池/atlas
减少每层 readback
帧缓存隔离
CRF/编码参数
并行 worker（注意显存）
```

### 17.3 实测边界

简单 1080P 场景 150 帧约 1–2 秒是观察值，不是 SLA。
复杂图层/CPU effects/大量图片会显著变慢。
**不要用“GPU 很快”代替实际测量。**

---

## 18. 不变量与失败模式

### 18.1 必须成立的不变量

```text
layer id 唯一
timing 在 duration 内
keyframe frame 在 duration 内
w/h > 0
asset src 相对 workspace
同一 asset 复用必须显式
effect/filter id 稳定
合成 alpha/颜色空间一致
```

### 18.2 典型失败

| 失败 | 根因 | 正确做法 |
|---|---|---|
| 视频卡在 85% | ffmpeg stderr 管道满 / stdin 继承 | drain stderr、stdin null |
| 30 秒变 1.4 秒 | `-shortest` + 短音轨 | 静音床/显式时长 |
| 四格同一张图 | asset 槽位复用 | 唯一绑定/预检 |
| 文字发光硬边 | outerGlow 没正确 blur | 图层级 blur/离屏预渲染 |
| 画面软 | 素材尺寸小于显示尺寸 / 低码率 | 按最终尺寸准备、CRF |
| 文档越改越乱 | 没有 design verbs/事务 | plan + batch + diff |

---

## 19. 非目标

UDE 不做：

- 云/协作/多用户；
- 引擎内 AI 推理/生成；
- 完整 AE/PS 兼容；
- Document 级 3D/角色/跟踪/roto；`ude-scene3d` 是独立实验层；
- 音频编辑/DSP；
- 实时预览播放器；
- 完整 NLE 时间线。

这些不是“以后一定做”，而是**当前边界**。
边界清楚，系统才不会变成四不像。

---

## 20. 术语表

| 术语 | 含义 |
|---|---|
| Document | 一个画布 + 时间轴 + 图层树 |
| Composition | 一次合成；v1 单 composition |
| Layer | 可独立绘制/变换/合成的对象 |
| Primitive | 引擎内部最小操作：layer/keyframe/effect/render |
| Design verb | 面向设计动作的高层工具：plan/compose/type.system |
| Skill | manifest + prose + recipe + evidence + tests |
| Plan | 从 brief/skill 编译出的有序设计计划 |
| Frame evaluation | 按帧求值文档，得到该帧的 Document |
| Readback | GPU 纹理回读到 CPU |
| Static batch | 在 GPU 上批量合成基础素材，供视频复用 |
| EngineService | AI/CLI/panel 的稳定入口；事务、batch、效果模板、render request |
| RenderPlanner | CPU 侧并行准备，产出确定性 RenderGraph |
| RenderGraph | 2D+3D 合成 pass 图，一次 GPU submit/readback |

---

## 21. 这份文档和架构文档的分工

| 文档 | 读者 | 回答什么问题 | 是否是状态源 |
|---|---|---|---|
| `technical-explainer.md` | 人 | 为什么这样设计？原理是什么？trade-off 是什么？ | 否 |
| `architecture.md` | agent / 维护者 | 边界、决策、当前状态、checklist、风险 | 是 |
| `current-state.md` | agent | 现在做到哪、下一步做什么 | 是 |
| `mcp-tools.md` | agent / 调用方 | 工具参数、返回、错误 | 是 |
| `document.schema.md` | agent / 实现者 | 字段、结构、约束 | 是 |
| `project-format.md` | 实现者 | `.udep` 容器、TOC、随机访问、事务/恢复 | 是 |

一句话：

```text
技术文档建立心智模型
架构文档约束执行
```

AI 不应该用这篇叙事文档替代 `current-state` / `architecture` / `mcp-tools` 的事实判断。

## 22. 推荐阅读顺序

```text
1. 本文（原理）
2. architecture.md（决策/边界/清单）
3. document.schema.md（数据模型）
4. project-format.md（工程容器，planned）
5. render-graph.md（逐层合成）
6. mcp-tools.md（工具面）
7. formats.md（编码）
8. skill-schema.md（skill 合同）
9. roadmap.md / gap-audit.md（当前状态）
```

---

## 23. 最后一句

UDE 的技术核心不是“GPU 渲染”本身，而是：

```text
把设计变成一个可求值、可验证、可复现的文档
```

GPU 让它快，MCP 让它可被 agent 调用，Skill 让它有设计语法，Design verbs 让它像人一样工作。

四者缺一不可。
