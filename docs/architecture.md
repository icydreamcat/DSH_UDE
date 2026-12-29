# UDE 当前架构

> 快照：2026-11-14，开发构建 `0.8.462`（dev checkpoint，未发布）。  
> 本文只回答“现在是什么”。不写版本历史、不写任务状态、不写已经废弃的方案。  
> 历史见 [architecture-history.md](architecture-history.md)；当前状态见 [current-state.md](current-state.md)；
> 工作项见 [master-backlog.md](master-backlog.md)；冻结边界见 [frozen-project.md](frozen-project.md)。

## 1. 一句话

```text
用户/Agent
  → MCP / CLI / Settings 面板
  → EngineService（Session + Document + revision）
  → CPU RenderPlanner / FrameGraph
  → FrameExecutor（命令队列）
  → GPU passes → readback
  → UDE_WORKSPACE
```

核心约束：

```text
Agent 规划，Engine 执行
CPU 规划，GPU 执行
工具不直接构造 renderer
CPU 参考路径只作为显式回退/对账
```

## 2. 分层

```text
接口层
  MCP stdio tools（2026-07-28 modern + 2025 legacy fallback）
  ude CLI
  DSH Settings → UDE 面板
  agent preset / skills

服务层
  EngineService       Session、Document、revision、工具边界
  RenderService       RenderRequest → RenderOutput
  SceneService        3D 场景入口
  VulkanBridge        lazy Vulkan 3D 后端
  RecorderService     录制
  ProjectService      .udep
  JobQueue            任务

规划层（CPU）
  Document schema
  RenderPlanner → RenderPlan
  FrameGraph → FramePass + PassBackend
  ScenePort（3D 后端接口）

执行层（GPU/CPU）
  FrameExecutor       命令队列、提交计数
  GpuRenderer         2D/3D/composite/filter/effect passes
  GPU filters         8 类
  GPU effects         6 类
  CPU oracle          filter/effect 回退

资产/输出层
  UDE_WORKSPACE
  projects / cache / renders / recordings
```

## 3. crate 边界

| crate | 角色 | 不该做什么 |
|---|---|---|
| `ude-core` | Document / layer / filter / effect schema；`RenderPlanner` | 不构造 GPU，不读 workspace |
| `ude-gpu` | wgpu renderer、FrameGraph、FrameExecutor、GPU passes | 不读项目文件，不做 agent 编排 |
| `ude-service` | 引擎执行层：Session、EngineService（会话/持久化，无 session_mut）、RenderService/recorder/FFmpeg/离线帧循环/Vulkan/作业查询
（Vulkan、录制器、RenderService 生命周期与 GPU 渲染调用在 ude-service）；`perception` 仅作为独立 Git submodule `deps/jiangtun` 的薄桥接并承载 UDE 文档确定性 QA；无 adapter 回调 | 不依赖 mcp；不暴露 renderer 给 adapter |
| `ude-mcp` | MCP 协议、tools schema/翻译；lib.rs 是索引层，catalog/resources/design support/plan/trace/geometry 按 `[block: ...]` 分组；工具只接收 EngineService，无裸 Session/Deref/内部 glob/session() | 不定义 EngineService；不得回调引擎执行 |
| `ude-cli` | 命令行入口；直接调用 service 的 render/session API | 不复制 service 逻辑 |
| `ude-project` | `.udep` 项目读写 | 不拥有渲染器 |
| `ude-encode` | 图片/视频编码 | 不规划场景 |
| `ude-scene3d` | CPU 3D、材质、ScenePort | 不直接写 Document |
| `ude-matte` | wand / sample / alpha / edge 基座 | 不做矢量生产编排 |
| `ude-pipeline` | 技术验证 | 不被生产 adapter 调用 |
| `ude-vectorize` | 技术验证 | 不被生产 adapter 调用 |

## 4. 请求与数据流

> 代码卫生：各 crate 的 unused import/变量、ude-mcp dead helper、跨 crate dead code 已清理；ude-gpu 单附件 RenderPass 统一走 `color_attachment`；`cargo check --workspace` 警告为 0。

### 4.1 编辑

```text
MCP tool
  → dispatch_tool(EngineService)
  → EngineService 内部 Session
  → ude_service::command::apply_command
  → EngineCommand（UpdateLayer / effect・filter patch 已 typed）
  → Document transaction
  → revision + dirty state

EngineService 当前只承担会话/持久化；不再回调 MCP。
```

规则：

- 主代理是唯一 writer/accepter。
- 子代理只能写 project artifacts，不能改 live document。
- `design_manifest accept` 绑定版本/hash；未接受不进入执行。
- 工具数量与分类见 [tool-inventory.md](tool-inventory.md)。

会话侧状态规则：

```text
JobQueue 预算只统计 queued/running；终态历史超过 budget*4 时按 job 序号淘汰最旧项
undo/redo 保持 revision 严格单调递增，并清空 frames 与 frame_order
帧缓存按 frame_order 确定性 FIFO 淘汰；重复插入移到队尾
is_edit_tool 覆盖 text_on_path / scene3d_*add / material_layer_add
tool_in_toolset：engine_batch/engine_apply → design+session；material_preview/material_layer_add/material_compare → scene3d；material_layer_add → design；trace_soft_edges → design
```

### 4.2 渲染

```text
RenderService.render_document
  → 计算 width/height/scale
  → RenderPlanner::plan(document)        CPU，唯一规划源
  → FrameGraph::from_plan(...)           pass + backend
  → FrameExecutor::begin
  → clear / 分配 transient
  → layer passes
  → effect passes
  → filter passes
       Gpu  → GPU pass
       Cpu  → readback → CPU → stage_rgba → copy（显式 barrier）
  → final readback
  → FrameExecutor::end
```

当前语义：

```text
GPU-only 帧：一次 queue submit
含 CPU pass：每次 CPU pass 是一次显式 barrier，如实增加 submit
2D 执行顺序由 FrameGraph 唯一驱动：
  Layer/Scene3d → LayerEffect → Mask → Blend → CanvasFilter → Readback
渲染循环不再有 ordered_layers 旁路
```

`FrameExecutor` 拥有 pending 队列和 submit 计数；  
设备 `queue.submit` 仍由持有 device/queue 的 renderer 执行。  
主帧 `begin` 由 RAII `ExecutorGuard` 保护，错误/取消等早退路径也会 `end`，不会污染下一帧。

纹理预算：

```text
默认 4096MB（设计机优先性能）
面板 Performance → GPU 内存预算
UDE_GPU_TEXTURE_BUDGET_MB 可覆盖
超预算自动分块 submit，限制峰值
staging buffer 帧末回收池化
全画布 transient 纹理帧末回收，1GB 池上限；下一帧复用
无 effect/mask 的 rect/ellipse/path/image/video/text/particle 使用 layer-local target：
  按层 AABB 建局部纹理，blend 用 rect 映射
  local_doc 使用未缩放文档尺寸；目标纹理按 scale 缩放
  scale != 1.0（含 Review 0.5×）不改变局部坐标语义
  3D scene3d 记录接收 base_dir，材质烘焙不再读进程 cwd
  帧末资源在 device.poll 成功后再回收；分块 flush 后也先 poll 再复用 staging
```

运行时配置：

```text
RuntimeConfig { cpu_cores, gpu_mode, gpu_memory_mb }
Session 从 workspace ude-settings.json 解析并保存；不再写进程环境变量
RenderService::with_config / GpuRenderer::with_config 接收显式配置
  gpu_mode: 未设置时回退 UDE_GPU_MODE
  gpu_memory_mb: 未设置时回退 UDE_GPU_TEXTURE_BUDGET_MB，默认 4096
ensure_renderer 使用 session.runtime_config()
```

色彩与 Alpha：

```text
2D 工作格式 WORKING_FORMAT = Rgba8Unorm
  目标 / MSAA / 图层 / 上传纹理 / 2D pipeline target 统一使用
  2D 色值使用 sRGB 编码；不再走 Rgba8UnormSrgb 隐式转换
blend.wgsl
  backdrop/src 先反预乘为 sRGB straight
  Adobe/W3C 公式在 sRGB 上计算
  输出 W3C premultiplied + alpha_out
公开 readback
  render_inner / render_layer 反预乘为 straight alpha
3D
  光照保持 linear；scene3d / ray shader 输出边界显式 linear_to_srgb
```

Skill v2 与 Studio（S2-A）：

```text
layer 扩展为 logic/profile/style/technique/specialty（specialty 为平级独立包）
manifest 可选 schema_version/code/code_label/name_zh/stage/block_types/enhances/
  soft_tensions/alternatives/profile_hub/style_contract/technique_spec/specialty_contract
skill_search 返回 code/codeLabel/nameZh/schemaVersion 等兼容字段
Skill Review Studio 支持 code 排序、五段完整性、5 层筛选、Markdown 反馈导出
Rust 索引继续 load 任意 knowledge 相对 path（含 specialties/）
```

人机轻协同（P2-4）：

```text
render_preview overlay=true：非破坏性 #L1/#L2 包围盒 + 5×7 点阵标签
review_contact_sheet：2–9 张候选图拼版，顶部 #1/#2 编号条
brand_kit：set/get/save/load/list/validate；校验 palette/allowed_colors/fonts
```

外部集成与自检（P2-3）：

```text
ude serve：仅 127.0.0.1，GET /health /manifest，POST /rpc
  按 X-UDE-Session / params._session 隔离 EngineService
  新会话 design_mode=tool、plan_lock=false
ude doctor：workspace/fonts/gpu/ffmpeg/vulkan 五项 JSON 自检，error 时退出码 1
Node SDK 示例 examples/tool-mode-http.mjs（零依赖）
```

内置控制平面（`ude serve`）：

```text
单个 Rust 二进制进程内收口以下路由，不引入额外常驻 daemon 运行时：
  /health          健康检查
  /manifest        能力清单
  /rpc             JSON-RPC 调用入口
  /api/doctor      环境自检 JSON
  /api/settings    设置 SSOT（ude-settings.json schema v2）
  /api/coord/*     多智能体协同协议（handoff / receipt / consult / dispatcher）
  /api/studio/*    Web Studio 数据与控制接口
  /api/events      SSE 事件流
  /studio          内置跨宿主 Web Studio 页面
```

内置跨 Harness 并发调度器与协同状态持久化（设计规格与实现边界分开理解）：

```text
调度器模块 dispatcher.rs（随 ude serve 进程内运行）：
  有界并发池：上限由 settings.concurrency.maxParallelWorkers 控制
  adapter 类型：dsh | codex | agy | agy-conv | claude | host | custom
  可执行文件映射：由 settings.harnessBinaries 提供；缺失时显式报错，不静默回退
持久化状态 coord-state.json：
  跨 ude serve 重启保留协同信箱、任务派发、交接卡与磋商线程状态
MCP 协同工具（7 项）：
  agent_dispatch / agent_dispatch_batch / coord_inbox /
  coord_handoff / coord_receipt / coord_consult / coord_query
```

图层 Fill 与角度（S2-C）：

```text
LayerSpec/Layer.fill_opacity（0..1，默认 1）
  Photoshop Fill% 与 Opacity% 分离；fill_opacity=0 时保持 effect 轮廓
light_offset 8 向：0=光上/影下，45=光右上/影左下，90=光右/影左，
  135=光右下/影左上，180=光下/影上，225=光左下/影右上，
  270=光左/影右，315=光左上/影右下
bevel 亮边在光的对侧；bevel depth_px = depth * size
skill_read file/section：cards/*、examples/* 按需读，files[] 自动发现
recipe.yaml 校验 required keys + blend/effect/filter 类型 + scope
```

MCP 减负（P2-2）：

```text
tools_index：从 schemas::all_tools 自动派生 name/group/brief/mode
tools_schema：按 names 仅返回选中 schema，缺失名进 unknown
UDE_MCP_TOOL_SURFACE=compact：tools/list 只保留 12 个核心入口，tools/call 仍全量路由
doc_get mode=inline|summary|file；file 写 cache/doc-r<revision>.json
render_preview/render_export inline_image=false：content 只保留文本块
```

感知与观察通道（JIANGTUN v1 · 按切面观察协议）：

```text
ude-service::perception
  PerceptionPort + 惰性会话级后端缓存（Session::perception_backend）
    优先自动发现 jiangtun-onnx-v1（deps/jiangtun 的 optional onnx feature：
      UDE_JIANGTUN_ONNX / <workspace>/models/jiangtun/jiangtun-v1.onnx + ORT_DYLIB_PATH）
    模型或 DLL 缺失/加载失败时优雅回退至 classical-v0（ClassicalPerceptionBackend）
  ObservationStore（L0 静默 / L1 增量 delta / L2 完整快照 / L3 升级视觉回看）
  按 (doc_revision, mountain_hash) 缓存：同修订跨切面（gaze → color → hierarchy/density）零重渲染/零重推理
  aspects 切片：gaze / color / hierarchy / density / qa / motion（默认 ["gaze"]）
  MountainExpectation（预期扫视路径与首注视点/相关性对齐）
  collect_deterministic_qa（统一文档 QA：missing_asset / text_clipped / occluded_layer / tiny_text / low_contrast_text）
ude-mcp 仅做薄适配：
  perception_observe（只读，无内联 base64；L0–L2 默认锁坐标与图像句柄，仅 L3 或 debug=true 释放 frameId 与 ude://frame/{id}[?roi=]）
  ude://perception/aspect/{name}（与简写 ude://perception/gaze|color|hierarchy|density|qa|motion）
  ude://perception/{revision}（latest 或 obs_version/revision 规范快照）
  ude://perception/diff/{from}/{to}（追加式 L1 差异 JSON）
  design_qa / ude://diagnostics/{revision} 直接复用 ude-service 确定性 QA
```

Skill Runtime（P2-1）：

```text
ude-service::skills
  knowledge/index.json 索引加载 + SKILL.md/recipe.yaml 按需读取
  requires 闭包、conflicts/excludes、enhances 预算、block 预算表
  assign_skills / validate_assignment（排除 → 补全 → 让位）
ude-mcp 只做协议适配：skill_search / skill_read / skill_assign / skill_validate
```

契约与机械测试见 [color-pipeline-contract.md](color-pipeline-contract.md) §7。

Mask / Scope（P1-2）：

```text
Rect/Ellipse：mask.wgsl 解析 SDF，零 CPU 像素遍历、零 stage_rgba 上传
Path：保留 GPU 蒙版纹理上传 + mask.wgsl 采样
mask_only: src * coverage；scope_mix: mix(before, after, coverage)
```

引擎边界（P1-3B）：

```text
EngineService 不暴露 doc_mut / require_doc_mut / set_doc
所有文档写操作走 EngineCommand（ReplaceDocument / SetExtension / RemoveExtension 等）
ude-mcp/src 全目录不得出现裸文档写口；check-architecture.ps1 强制检查
trace / lineart / pool / color_seed / region_fill / soft_edges
  已迁入 ude-service::trace_algo；ude-mcp 仅保留协议与 artifact 适配
```

渲染/导出边界（P1-3A）：

```text
EngineService::render_document / render_layer / render_with_cancel / renderer_ready
  MCP 渲染调用统一收口到 EngineService，不再散落 render_runtime::
持久化异步导出 Worker
  单线程、懒启动、复用同一 RenderService；render_with_cancel 真正响应 cancelled
ude-mcp 已移除未使用的 libloading 依赖
```

性能底座：

```text
静态图片 LRU/FIFO 缓存（64 张，按路径/大小/mtime/target/fit）
Path CPU 顶点缓存（128 项，按文档/图层/transform/path hash）
R5 BenchmarkReport: frames/mean/p95/peak_texture_bytes/submit_count
异步图片导出仍每次新建 RenderService（持久化 Worker 未落地）
```


```text
FrameGraph::Mask 默认 PassBackend::Gpu；仅 UDE_CPU_FILTER_ORACLE 时回退 Cpu
带 scope 的 GPU effect/filter 默认仍规划 Gpu，不因 scope 强制 CPU
GPU mask pass（mask.wgsl）
  mask_only: src * coverage（premultiplied）
  scope_mix: mix(before, after, coverage)
  Rect/Ellipse/Path coverage 与 scale 对齐，feather/invert/opacity 走同一 oracle
带 mask/scope 的 GPU 帧保持单 CommandEncoder，report.submit_count == 1
```

### 4.3 Review / Final

```text
RenderStage::Review   scale ≤ 0.5，看结构/构图/遮挡
RenderStage::Final    同一条路径，全分辨率
```

Review 不是交付物；Final 必须经过审阅门。  
PSD 导出与 MaterialService::compare_cpu_wgpu 使用 Final/全分辨率，不再误用 Review 0.5×。  
ScenePort 的 base_dir 由 RenderService 注入，缺省回退当前目录；3D 材质烘焙与场景渲染共享同一工作区。

## 5. 2D 执行

```text
layer pass
  → solid / image / video / text / path / particle / group / precomp / scene3d
  → layer effects
  → mask
  → blend

所有位图来源
  → AssetSource（image/video）
  → stage_rgba：staging buffer + encoder.copy_buffer_to_texture
  → staging buffer 进 FrameKeep
  → 帧末回收进 staging pool（≤8MB、≤32 个）
  → 下一帧复用，不再有 queue.write_texture 上传路径

覆盖：image / video / text / scene3d CPU /
      CPU effect / CPU mask / CPU canvas filter

path fill 将外轮廓与 holes 合并为同一组 contours 一次 tessellate：
  evenodd 任意绕序可挖空
  nonzero 依赖反向绕序洞口

单层 render_layer 与主帧共用同一套 record_*：
  local encoder + FrameKeep
  → record_*
  → 逐条 effect（单条走 GPU 快速路径；每步显式 flush）
  → mask
  → readback/crop
  旧 *_layer wrapper 已移除
```

GPU filter（8）：

```text
Blur / Posterize / Levels / HueSaturation /
Vignette / Duotone / Curves / Glass
```

GPU effect（7）：

```text
ColorOverlay / Stroke / DropShadow /
OuterGlow / InnerShadow / InnerGlow /
GradientOverlay（Normal，≤16 stops）
```

其余 filter/effect 走 CPU oracle。  
CPU 不等于“临时补丁”：它是冻结的对账路径，但必须在 plan 里显式标成 `PassBackend::Cpu`。

## 6. 3D 执行

当前有三条执行路径：

```text
CPU raster/ray     ude-scene3d
wgpu scene3d layer record_scene3d_gpu_* 
Vulkan             ude-service::VulkanBridge
```

已统一的接口：

```text
ScenePort { backend(), render_scene(SceneRequest) }
  CpuScenePort
  RenderService（wgpu，synthetic scene3d layer）
  VulkanBridge
```

渲染执行已统一到帧 encoder：

```text
scene3d CPU fallback  record_scene3d_layer
scene3d GPU raster    record_scene3d_gpu_layer
scene3d GPU ray       record_scene3d_gpu_ray_layer
                      ray / denoise / temporal / composite 同一 encoder
```

这三条路径都不再自己 `submit`；纹理、bind group、buffer 进入 `FrameKeep`，`scene3d_history` 仍持有跨帧 history 纹理。

仍未统一：

```text
scene3d_preview 已走 CpuScenePort（CPU backend）
GPU/Vulkan 工具入口还没切到 RenderService / VulkanBridge
```

3D 仍是多后端；ScenePort 已覆盖 CPU/wgpu/Vulkan 三个实现，预览工具入口统一到 CPU port，GPU 入口仍待切。

## 7. Agent 编排

### 7.1 三种模式

| mode | 结构 | planLock 默认 |
|---|---|---|
| `simple` | DSH 零驻留入口（`ude-pm`）：按需通过 `POST /control-plane/ensure` 拉起 `ude serve`，调度 Water-Life 角色 | on |
| `pro` | UDE Studio 集中启动与回复：裸 `ude.exe` / `ude studio` 自动打开 `/studio` | on |
| `free` | 单模型会话，按 region 装配工具/skill | on |

旧值兼容：`rules` 归一化为 `simple`，`tool` 归一化为 `pro`。

`tool` 语义：

```text
调用方显式传 tool + args
不产生隐式 agent 决策
EngineService 仍是文档/事务/权限边界
planLock=false；面板中 planLock 自动置灰
capability manifest：ude://tool-manifest / ude tool-manifest
外部集成 smoke：tools/dev/tool-mode-smoke.mjs
HTTP-JSON-RPC / Node SDK 示例已落地（R11-4）
```

`planLock` 是独立开关，不是 mode 的别名：

```text
on   → 统一 artifact、manifest、batch、accept、handoff
off  → 直接逐个调用工具，不做 manifest 交接
```

### 7.2 rules 角色

```text
PM
  ProjectBrief / RoutePlan / SkillAssignment
  接受 manifest

Design Lead
  GlobalArchitecture / BlockBrief[]
  只写设计 artifact

Block Designer
  一个 BlockBrief → BlockDesign / BlockSummary
  不碰 live document

Executor
  ExecutionRecipe
  approved recipe 运行期间才写 live document
```

### 7.3 写权限

```text
主代理（PM）  唯一 writer / accepter
子代理        live document 只读；project artifacts 可写；不能 accept
Executor      只在执行 approved recipe 时写 live document
```

`UDE_AGENT_ROLE=subagent` 时，`doc_create` / layer/edit/undo/load 被拒绝。

## 8. Skill 系统

### 8.1 Skill 是合同，不是文章

可执行 skill 的包内容：

```text
manifest.yaml      选择器 + 证据入口
SKILL.md           给 agent 的判断、边界、步骤
recipe.yaml        给编译器/引擎的 tool + params
references.json    URL / 作者 / license / 测量 / confidence
tests/brief.json   中性 brief + 预期
CHANGELOG.md
```

没有 `recipe.yaml` 的 technique 只能算 reference，不能算可执行 skill。

### 8.2 四层

```text
logic       逻辑/流程守则
profile     画像
style       风格（技法路由，不是外观模板）
technique   技法
  └── category 细分（挂在 layer 下，不是全局标签）
```

`manifest.layer` 决定 category 范围；物理路径：

```text
knowledge/skills/logic|profiles|styles|techniques/<id>/
```

### 8.3 生命周期

```text
draft → agent-reviewed → human-approved → published → deprecated
```

Factory 的人工审核状态：

```text
pending | approved | rejected | hold | published
```

发布门：

```text
publish 需要 --approved-by + --confirm
validation error 拒绝发布
publisher 必须与审核人一致
系统级流程守则（logic/process）可由 owner 授权 system-policy 发布
agent 不能在没有人工名字时单独 publish
```

### 8.4 Factory

入口：

```text
python tools/factory/ude_skill.py   distill | collect | screen | validate | run | publish | consolidate | studio
```

流程：

```text
来源/设计/trace
→ draft（output/research/<slug>/draft）
→ AI/heuristic screen
→ human Review Studio
→ approve
→ publish 到 knowledge/skills/<layer>/<id>/
→ update knowledge/index.json
```

Studio 负责搜索、分类、AI summary、claims/risks、批准/搁置/拒绝、发布路径和分类维护。

### 8.5 当前真实状态

```text
repo 发布索引 knowledge/index.json
  8 个 logic 包
  1 published（logic/plan-before-mutate）
  7 draft

Factory staging output/research
  192 个 draft 包
  121 technique / 28 profile / 23 style / 20 logic
  177 pending / 14 approved / 1 缺 review.json
  未发布，不在 repo 索引
```

运行时：

```text
没有 MCP skill.search/read/compile/categories
没有 Rust selector/resolver/compiler
agent 目前直接读取 SKILL.md
Python 侧只有 style-router 原型
```

### 8.6 Skill 不能执行硬门

```text
skill 只提供判断、步骤、边界
硬门只在 tools/engine
未批准 skill 不可被 agent 自动执行
官方 curator 与用户本地 skill 责任分离
```

## 9. Hard workflows

### 9.1 rules 状态机

```text
project_init
  → brief_ready
  → skills_assigned
  → global_arch_ready
  → regions_ready
  → manifest_merged
  → manifest_accepted
  → executing
  → review
  → final
```

硬规则：

```text
planLock=on 时，未到 manifest_accepted 不得修改 live document
global_arch_ready 需要 GlobalArchitecture
regions_ready 需要每个 region 的 RegionDesign
manifest_merged 需要合法树 + deterministic hash
manifest_accepted 绑定版本/hash；后续修改重新打开
RegionRevision 只替换指定子树，其他 region 保留 hash
```

### 9.2 Artifact

```text
ProjectBrief
RoutePlan
SkillAssignment[]
GlobalArchitecture
BlockBrief[]
BlockDesign[]
BlockSummary[]
DesignReview
DesignManifest
ExecutionRecipe
```

### 9.3 Manifest

```text
DesignNode {
  id, parent, kind, bounds, tokens, assets, children[], qa
}
```

校验：

```text
unique id
no orphan
parent/child containment（或显式 overflow）
z-order 来自树顺序
token 继承合法
每个 region 恰好一个 owner
merge 确定性 hash
accept 写入 document.extensions["ude.design_manifest"]
```

### 9.4 Executor 与 recipe

```text
execution_recipe compile  design → steps[]
execution_recipe load/run 项目 recipe，原子执行
recipe gate               只有运行 approved recipe 时 executor 可写
manifest→document binding accepted hash/revision
mutation gate             planLock 阻止 layer/edit/undo/load 直到 accept
```

### 9.5 已实现的硬门工具

```text
design_mode
design_manifest status/get/set_global/set_region/merge/revise_region/accept/load
design_block
execution_recipe compile/load/run
skill_approval
ude://session
```

### 9.6 Pending

```text
state transition timestamps/history
panel 控制运行中 mode/planLock
panel skill 审批 UI（v0.1 只有配置页，没有审批台）
Rust skill runtime
```

## 10. 文档与事实源


| 文档 | 唯一职责 |
|---|---|
| `architecture.md` | 当前架构；只描述现在 |
| `architecture-history.md` | 历史架构/旧决策/版本日志 |
| `current-state.md` | 当前能力与安装状态 |
| `master-backlog.md` | 工作项状态 |
| `render-pipeline.md` | CPU planner / GPU executor 的目标与差距 |
| `frozen-project.md` | 冻结项与变更规则 |
| `decisions/` | ADR |
| `tool-inventory.md` | 工具数量/分类 |
| `dsh-plugin-panel.md` | 面板规格 |
| `hard-workflows.md` | 硬流程 |

规则：

```text
一个事实一个家
当前 active 清单只进本文 §12
current-state 只做运行摘要，master-backlog 只做索引/R11
历史只进 architecture-history
决策只进 decisions/
冻结变更必须写 Freeze-Impact
```

## 11. 当前边界（不要误读）

```text
已成立：
  CPU RenderPlan 先于 GPU 资源
  FrameGraph 带 backend
  FrameExecutor 拥有 pending 队列
  CPU filter 是显式 pass
  GPU-only 帧一次 submit

未完成/active 不再在这里重复；唯一清单是 §12。
未完成项不得写成 DONE；见 [frozen-project.md](frozen-project.md) 的“未冻结”。

## 12. 当前 active 清单（唯一同步源）

> 状态：2026-11-14，开发构建 `0.8.462`（未发布）。  
> 只有本表维护 active 状态；`current-state` 写运行摘要，`master-backlog` 只做索引。  
> DONE 必须有工具/测试/产物证据；PARTIAL 不写成 DONE。

### 12.1 构建状态

```text
BLD-1  主机已修复稳定；full workspace test 与 opt3 release build 均通过
       CI 已覆盖 repo hygiene、architecture guard、cargo check/test、Python factory、Node guard
`cargo check --workspace --all-targets` warning 为 0
       ude-mcp 的 opt2/codegen-units=1 临时补丁已撤销
       仍属开发构建，未发布；构建成功 ≠ 发布
```

### 12.2 Active 缺口

| id | 缺口 | 状态 | 证据/边界 |
|---|---|---|---|
| E-01 | layer-local 仅覆盖无 effect/mask 的简单层 | PARTIAL | effect/mask/group/precomp/scene3d 仍整画布；执行顺序已由 FrameGraph 统一 |
| E-02 | scene3d GPU/Vulkan 工具入口未统一 | DONE | `scene3d_preview` 支持 `backend=cpu/wgpu/vulkan`；三者真实 MCP 调用通过；旧 `scene3d_vulkan_*` 保留兼容 |
| E-03 | Material raster/transmission 未接 | PARTIAL | wgpu ray 已采样 MaterialGraph；raster 未接，transmission 未使用 |
| E-04 | Material 生产层 / 编辑器 | PARTIAL | MaterialGraph CPU + material_preview/compare 已有；无 node editor、正式库、HDRI/prefiltered env、alpha/玻璃吸收、mipmap/anisotropy、GPU codegen |
| E-05 | Mask 生产层 | OPEN | 无 mask editor、add/subtract/intersect、track matte、adjustment layer、mask tracking、matte export |
| E-06 | AI image/video provider | OPEN | 无 provider 配置、任务、导入、预算/凭证 |
| E-07 | Recording UI / loopback | PARTIAL | FFmpeg/recorder 后端与面板开始/停止已有；独立进程/系统 loopback/完整 UI 未做 |
| E-08 | Engine residual | OPEN | GPU denoise、native per-frame Vulkan、audio automation、`.udep` hardening；基础 CI 已落地 |
| E-09 | Native data / extension API | PARTIAL | `AssetSource` 覆盖 image/video；`FrameExtension` post-frame 已执行；text/scene3d 仍直读，per-layer/graph insertion 未做。见 [render-extension.md](render-extension.md) |
| V-01 | 矢量函数化原型 | PARTIAL | `ude-vectorize/src/geometric.rs` 已有自研 contour/arc/cubic fit；技术验证，未接冻结生产路径，论文化/泛化未做 |
| D-02 | Live studio / 画布时间线 UI | DEFERRED | 后端 timeline/keyframe/audio/jobs 已有；无 canvas/timeline 面板；产品曾定 Settings-only |
| D-03 | Panel live 切换 rules/free | PARTIAL | EngineService `design_mode` 可运行态切换；面板只有默认配置，无 live 控件 |
| S-01 | Skill runtime | PARTIAL | `skill_search/read/assign/validate` + Rust 索引/路由/PM 校验已落地；192 drafts 未批量审批，真实 published 索引仍仅 1 项 |
| S-02 | Skill draft triage | OPEN | Factory staging 192 drafts 未 triage；1 published + 7 draft |
| D-01 | Panel skill approval UI | OPEN | 当前 Settings 面板只有配置；无 skill 审批界面 |
| G-01 | 文档去重 | PARTIAL | 历史 gap 文档多份重复；以 §12 为准 |
| E-10 | 代码结构 / 模块拆分 | DONE | 文件结构、Session 字段封装、命令/渲染/导出/录制/作业执行已入 service；MCP 工具只接收 EngineService，无裸 Session、无 Deref。见 [engine-service.md](engine-service.md) |

统计：

```text
14 active + 1 deferred
  OPEN       6
  PARTIAL    8
  DEFERRED   1（D-02，不计入 active）
  BLOCKED    0
+ BLD-1 构建已恢复稳定（历史不稳定记录见 build-stability）
```

### 12.3 R11 规划

五项均为 `PLANNED`，不混入 active 统计；详见 [roadmap-r11.md](roadmap-r11.md)。

```text
R11-1 矢量函数化（论文驱动）
R11-2 内置机械合成 + 外置语音模型
R11-3 图形学管线 / 风格化着色论文与 benchmark
R11-4 工具模式（DONE：mode + manifest/CLI + loopback HTTP JSON-RPC + Node SDK 示例）
R11-5 外部依赖自检 / 一键修复（PARTIAL：ude doctor 五项自检；自动修复未做）
```

其余方向稿在 [docs/方向研究/](方向研究/)，共 18 篇，均为 `PLANNED / DRAFT`；不自动进入本 active 表，立项需单独需求单。方向稿之间的边界和冲突见 [code-quality-audit.md](方向研究/code-quality-audit.md) 与 [repo-cleanup-direction.md](方向研究/repo-cleanup-direction.md)。

## 12.4 边界口径

```text
voice 模型权重内置              OUT_OF_SCOPE（R11-2 外部 provider）
引入开源 vector fit 实现        OUT_OF_SCOPE（V-01 自研验证；R11-1 论文独立实现）
one command encoder 全量收口    FROZEN（当前帧按 layer 单 encoder；跨组递归边界保留）
live studio UI                  DEFERRED（D-02）
node editor / 正式材质库        PARTIAL（E-04）
```

## 12.1 严格输入与 Water-Life 校验

```text
ude-scene3d: Scene3d / Environment / RenderSettings / Camera / CameraKeyframe /
  Light / MaterialSpec / Object 启用 serde(deny_unknown_fields)
  — camera.fov_deg、camera.pos/eye、object.center、rotation_deg、material.metallic 不再静默回退
ude-core MaskSpec: deny_unknown_fields；Rect.corner_radius 仍是文档化字段，
  Ellipse/Path 不接受 corner_radius；filter_add 的未知 scope 字段直接报错
image_add: 解析工作区相对路径后要求本地文件已存在；缺失在工具调用时报出，
  不再延迟到 render_export 的 os error 2
tools/factory/waterlife_check.py: validate-brief 结构/波次/锚点/层隔离检查，
  plate-summary 输出 BT.709 3x3、非背景框、12x8 quiet zones，并可选 Notan/massing sidecar
```

## 13. 修改规则

架构正文只在发生以下变化时改：

```text
分层/组件边界变化
数据流变化
crate 职责变化
执行模型变化
```

例外：§12 是 active 清单的唯一同步源，状态变化直接改 §12，不等架构变化。

其他内容按归属放置：

```text
版本日志        → architecture-history.md
当前 active 状态 → 本文 §12（唯一）
运行摘要        → current-state.md
R11 规划        → roadmap-r11.md
单次实验结果    → experiments-archive.md
冻结项变更理由  → Freeze-Impact + ADR
```

目标不是“文档更多”，而是：

```text
任何时候打开 architecture.md
看到的都是当前系统
不用先读 2000 行历史才能判断现在
```
