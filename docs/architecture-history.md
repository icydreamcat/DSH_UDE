# UDE 架构历史（非当前架构）

> **这是历史记录，不是当前架构。**
> 当前架构见 [architecture.md](architecture.md)。
> 本文保留旧版本、旧决策、旧清单与变更日志，用于追溯“为什么曾经这样做”。
> 不要从本文推导当前实现；当前状态见 [current-state.md](current-state.md)。

---

## 2026-12-27 · 接入 jiangtun 可选 ONNX Runtime 后端 (jiangtun-onnx-v1)

- `ude-service` 启用 `jiangtun` 的可选 `onnx` feature（零新增 crates.io 依赖，复用 `libloading` 动态加载 ONNX Runtime C API v17）。
- `Session` 增加惰性 `perception_backend` 字段，每会话至多自动发现/加载一次 `OnnxPerceptionBackend::discover(workspace)`，缺失模型或 DLL 时优雅回退至 `ClassicalPerceptionBackend`。
- `EngineService::observe_perception` 与 `observe_aspects` 改为复用会话级后端（公共签名不变）；同步 `docs/architecture.md` 与 `docs/jiangtun-protocol.md`。

## 2026-12-26 · 拆分独立江豚仓库并以 Git submodule 集成 (deps/jiangtun)

- 将 `JIANGTUN v1` 核心感知协议、`ObservationStore`、`classical-v0` 后端、合成评测适配器（`adapters/ude_synth.py`）与 PyTorch/ONNX 课程训练器拆分至独立 `jiangtun` Git 仓库，并以 Git submodule 挂载于 `deps/jiangtun`。
- `ude-service` 通过路径依赖 `jiangtun = { path = "../../../deps/jiangtun" }` 接入，`src/perception.rs` 瘦身为薄桥接层（`observe_document` + 错误映射 + UDE 文档级 `collect_deterministic_qa`）。
- 清理已迁移的 5 个 Python 文件（`tools/research/jiangtun_train.py`、`requirements-jiangtun.txt`、`jiangtun_synth.py` 及对应测试）。

## 2026-12-26 · JIANGTUN v1 按切面观察协议与批发合成基准

- 在 `ude-service::perception` 升级 `JIANGTUN v1` 按切面观察协议：支持 `gaze / color / hierarchy / density / qa / motion` 六切面与 `L/C/K/M` 驱动，`ObservationStore` 按 `(doc_revision, mountain_hash)` 缓存以支持同修订跨切面零重渲染/零重推理。
- 在 `ude-mcp` 升级薄适配层：`perception_observe` 接收 `aspects` 与 `debug` 参数，并在 L0–L2 硬锁 `frameId`、`observe` 与坐标字段（仅 `L3` 或 `debug=true` 解锁）。
- 新增资源模板 `ude://perception/aspect/{name}`（并兼容简写 `ude://perception/gaze|color|hierarchy|density|qa|motion`）；资源计数：`16 → 17`（工具计数保持 `125`）。
- 同步 `current-state.md` 测试计数：`ude-service 29`（`170 targeted`）、`factory tests: 56 (1 skipped)`。

## 2026-12-26 · Stage 0 归档卫生 + Stage 1 山脉与江豚 v0

- 在 `ude-service::perception` 落地确定性视觉感知与观察状态机（`PerceptionPort`、`ClassicalPerceptionBackend`、`ObservationStore` L0–L3、`MountainExpectation` 对齐与统一 `collect_deterministic_qa`）。
- 在 `ude-mcp` 增加薄适配工具 `perception_observe`（只读、无内联 base64、L3 附带 `ude://frame/{id}` 与 `?roi=`）及资源 `ude://perception/{revision}`、`ude://perception/diff/{from}/{to}`。
- `design_support::collect_doc_qa` 改为直接委托 `ude_service::perception::collect_deterministic_qa`，消除重复 QA 逻辑。
- 工具计数：`124 → 125`（`design 90 → 91`、`session 38 → 39`、`compact CORE` 保持 `12`）；资源计数：`14 → 16`。

## 2026-11-14 · 当前架构与历史拆分

- `docs/architecture.md` 改为只描述当前架构；旧 2365 行基线移入本文件。
- `RenderGraph` 包装型删除；渲染统一为 `RenderPlan → FrameGraph`。
- `FrameGraph` 增加 `PassBackend::{Gpu,Cpu}`，CPU filter 改为显式 pass。
- `FrameExecutor` 接管 pending 队列与 submit 计数。
- `ScenePort` 覆盖 CPU / wgpu (`RenderService`) / Vulkan。
- 文档事实纠偏：112 tools / design 74；repo 8 skills（1 published + 7 draft）；Factory staging 192 drafts。
- v0.8.428：`GradientOverlay` 接入 GPU（Normal，≤16 stops）。
- v0.8.429：GPU filter 链改为单 encoder；CPU barrier 仍显式分裂；layer/effect encoder 未合并。
- v0.8.430：最终 readback copy 并入同一 filter encoder；GPU-only 仍 submit=1。
- v0.8.431：所有 layer blend pass 并入同一 encoder；layer/effect encoder 仍独立。
- v0.8.432：GPU effect pass 并入同一 encoder；CPU effect/mask 仍显式 flush；layer 内容未合并。
- v0.8.433：solid/path 之外的 content encoder 开始；rect/ellipse 进 content encoder；其他 layer 仍独立。
- v0.8.434：solid/path/particle/image/video/text 共享 content encoder；group/precomp/scene3d 仍是嵌套帧卡点。
- v0.8.435：group/precomp 的 content pass 纳入共享 encoder；子 composition 仍是嵌套帧。
- v0.8.436：确认嵌套依赖需要 pass dependency scheduler；类别批处理不能直接做到单 encoder。
- v0.8.437：FrameRecorder 内容迁移在 group/precomp 依赖处 blocked；等待 scheduler 或 nested-frame 例外决策。
- v0.8.438：改为按 layer 顺序单 frame encoder；类别批处理取消；group/precomp 仍为嵌套帧。
- v0.8.439：group 改为 render_texture 递归录制，无 readback。
- v0.8.440：precomp 也递归录制，Cover 用 UV 裁切；2D content 目标闭环。
- v0.8.441：2D FrameRecorder 目标完成；剩余 scene3d/upload 不计入本轮。
- v0.8.442：复杂 fixture 验证确定性/alpha/CPU barrier；新增自动回归。
- v0.8.443：CPU oracle 对照；确认基线 alpha bug，当前 GPU 与 CPU 一致。
- v0.8.444：干净 fixture 对照；当前 GPU 与 CPU oracle 视觉一致。
- v0.8.445：4K plain 对照；确认噪点来自 fixture 的 Posterize/FilmGrain。
- v0.8.446：全帧共享 MSAA；A4 300DPI 不再 OOM；新增 A4 海报 fixture。
- v0.8.447：precomp 改父 scale，修复 4K 锯齿；卡片改用 Path fill+stroke。
- v0.8.448：RenderReport 增加纹理数量/累计字节；A4 基线 118 张 / 3.2GB。
- v0.8.449：纹理预算默认 1GB；A4 峰值 1.11GB；分块提交。
- v0.8.450：precomp 父 scale/Path 边框/自适应 ellipse；OuterGlow 硬边待修。
- v0.8.451：OuterGlow premultiplied alpha 修复；inner 全分辨率；A4 0.36s。
- v0.8.452：纹理预算默认 512MB；A4 峰值 595MB / 6 submit / 342ms。
- v0.8.453：预算默认值调整（开发中间态）。
- v0.8.454：激进默认 4GB；A4 峰值 3.0GB / submit 1 / 368ms。
- v0.8.455：面板 Performance 增加 GPU 内存预算；Host 写入快照供 Engine 消费。
- v0.8.456：scene3d CPU fallback 接入共享 frame encoder/FrameKeep。
- v0.8.457：scene3d GPU raster/ray 接入共享 encoder；raster/pathtrace submit=1。
- v0.8.458：image/video/text/scene3d CPU 上传改为 stage_rgba + encoder copy；staging 进 FrameKeep。
- v0.8.459：render_layer 统一到 record_* 单 encoder；移除无调用 *_layer wrapper；架构文档同步 record_scene3d_gpu_* 名称。
- v0.8.460：CPU effect/mask/filter 上传改 stage_rgba；删除 upload_rgba，全部位图走 encoder copy。
- v0.8.461：staging buffer 池化；帧末回收，≤8MB/≤32 个复用。
- v0.8.462：MCP 2026-07-28 modern 协议（server/discover、resultType、cache 字段）；DSH rc.3 auto 不再回退 legacy；引擎版本 0.8.462。
- v0.8.462 收口：0.8 线开发检查点；git push 只是开发同步，不是发布。以后不再逐提交 bump/打 release tag。见 `docs/versioning.md`。
- 开发线 0.8.462+：R11-4 工具模式最小切片落地；`design_mode` 接受 `tool`，强制 `planLock=false`，面板增加选项，真实 MCP 直调验证通过。
- 开发线 0.8.462+：scene3d_preview 入口统一到 ScenePort（CpuScenePort），工具响应带 backend=cpu；GPU/Vulkan 入口仍待切。
- 开发线 0.8.462+：全画布 transient 纹理池（1GB 上限）接入；A4 同进程第二帧 78ms/73 textures，峰值 1.92GB。
- 开发线 0.8.462+：rect/ellipse/path 无 effect/mask 时使用 layer-local target；A4 峰值 1.93GB，第二帧 855MB/57ms。
- 开发线 0.8.462+：layer-local 扩到 image/video/text/particle；A4 峰值 1.00GB，第二帧 452MB/49ms。
- 开发线 0.8.462+：active 清单迁入 architecture.md §12；master-backlog 改为索引；旧 102-ID backlog 归档。
- 开发线 0.8.462+：release 构建 `ude-mcp` 仅使用 `codegen-units=1` 规避 rustc 1.99 并行 codegen 崩溃；opt-level 仍为 3，运行时无降级（A4 280ms/57ms 不变）。
- 开发线 0.8.462+：FrameGraph 成为唯一执行器；RenderPlan 显式规划 Mask/Blend，删除 ordered_layers 与后置 filter 阶段；A4 305ms/55ms。
- 开发线 0.8.462+：新增 `AssetSource`（image/video 原生数据桥）与 `FrameExtension`（readback 前扩展点，有实际执行测试）；text/scene3d 仍内部直读。
- 开发线 0.8.462+：GPU 测试并行前台会卡死；`.cargo/config.toml` 默认 `RUST_TEST_THREADS=1`，前台 42 passed/13s。
- 开发线 0.8.462+：ude-mcp 工具域全部迁出 lib.rs（schema/server/engine_service + 15 个 tools 域）；ude-gpu 拆 device/frame/content/effects/filters；测试 50 + 42 通过。
- 开发线 0.8.462+：`scene3d_preview` 统一支持 `cpu/wgpu/vulkan` 三后端；E-02 关闭；active 16（OPEN 6 / PARTIAL 9 / DEFERRED 1）。
- 开发线 0.8.462+：全 crate 测试逐项校验；修复 ude-service planner 旧断言；确认只有 ude-mcp/ude-gpu 完成迁移，ude-project/core/scene3d 待拆。
- 开发线 0.8.462+：ude-project 拆 file/assets；ude-core/document 拆 eval/校验与测试；测试 27/31 通过；全架构迁移仍有 scene3d 与 Session/service。
- 开发线 0.8.462+：ude-scene3d 拆 cpu/graph，lib 1,993 → 583；全 crate 测试再次全绿。
- 开发线 0.8.462+：ude-core/document 拆 types/ops/eval/tests（lib 26 行）；ude-mcp 拆 session；全 crate 测试再次全绿。
- 开发线 0.8.462+：Session/JobQueue 下沉 ude-service；ude-mcp 只保留工具/协议/EngineService 分发。
- 开发线 0.8.462+：EngineService/CommandHandler 下沉 ude-service；mcp 注册 McpCommandHandler；51+2 测试通过。
- 开发线 0.8.462+：引入 `EngineCommand::AddLayer` / `Session::apply_command`；7 个 layer_add 工具改用 service 命令；ude-service 3 测试通过。
- 开发线 0.8.462+：Layer 结构命令扩到 delete/reorder/duplicate；ude-service 4 测试、ude-mcp 51 测试通过。
- 开发线 0.8.462+：Layer 生命周期命令扩到 transform/mask/group/precomp；service 与 mcp 测试通过。
- 开发线 0.8.462+：Effect/Filter add/remove/reorder 与 Undo/Redo 命令化；service 4、mcp 51 测试通过。
- 开发线 0.8.462+：Audio 增删改与 set/clear 命令化；service 4、mcp 51 测试通过。
- 开发线 0.8.462+：Doc create/save/load/recover 与 effect/filter update 命令化；service 4、mcp 51 测试通过。
- 开发线 0.8.462+：layer_update 整体下沉 ude-service 命令；service 4、mcp 51 测试通过。
- 开发线 0.8.462+：Timeline/Keyframe/Timing 命令化；工具层直接写降到 19 处。
- 开发线 0.8.462+：scene3d add 命令化；工具层直接写降到 15 处。
- 开发线 0.8.462+：text split/reflow 命令化；工具层直接写降到 13 处。
- 开发线 0.8.462+：text_on_path 批量放置命令化；工具层直接写降到 12 处。
- 开发线 0.8.462+：trace/engine/project 剩余写入口命令化；工具层 `require_doc_mut`/`session.doc =` 归零；E-10 DONE，active 15。（后纠偏：执行权仍在 MCP，E-10 实为 PARTIAL，见文末。）
- 开发线 0.8.462+：新增 command-boundary MCP smoke（18 checks）与直接写门禁测试。
- 开发线 0.8.462+：新增 `tools/dev/check-architecture.ps1` 结构门禁（直接写/文件行数/依赖方向/门面重复）。
- 开发线 0.8.462+：misc/timeline/effect/doc 去掉 `use crate::*`，改显式 import；mcp 52 测试通过。
- 开发线 0.8.462+：command_handler/schemas/engine 去掉 glob import；剩余 7 个工具模块待清。
- 开发线 0.8.462+：layer/text 去掉 glob import；剩余 5 个模块。
- 开发线 0.8.462+：design/render/scene3d/trace/server 去掉 glob import；mcp 内部 `use crate::*` 归零。
- 开发线 0.8.462+：字体能力经 ude-service 暴露，ude-mcp 移除 ude-gpu 依赖；门禁覆盖。
- 开发线 0.8.462+：字体目录后端/CLI/MCP 入口落地（分页样张、inventory）；CJK 覆盖检测与标注导入待做。tools 112 → 114。
- 开发线 0.8.462+：字体样张增加 CJK/Latin 覆盖检测，缺失时显示 not covered；文字样本改为“通用设计”。
- 开发线 0.8.462+：font_catalog_import 落地，校验 usage/confidence/family 并写 catalog-v1；tools 114 → 115。
- 开发线 0.8.462+：新增独立 `font-review` preset 与 packet/import 闭环；真实子代理标注 8 条，导入 accepted 8。
- 开发线 0.8.462+：ude-settings 增加「主动配置字体」按钮与构建状态桥；字体 catalog 可从面板一键生成。
- 开发线 0.8.462+：新增 font_catalog_lookup（整表/标签/usage/serif/CJK 筛选），tools 115 → 116；面板只保留构建。
- 开发线 0.8.462+：字体面板接入 Host `ctx.llm` 独立握手，构建后自动逐页标注/导入，写 `catalog_ready`；不创建会话。
- 开发线 0.8.462+：字体标注加 5 次退避/120s 超时/逐页缓存续跑；面板显示网络不稳定与重试；lookup 拒绝未 catalog_ready。
- 开发线 0.8.462+：主机修复稳定；撤销 ude-mcp opt2/codegen-units=1，恢复 opt3；full workspace test 与 release build 通过。

当前架构见 [architecture.md](architecture.md)。

---

# UDE · 通用设计引擎 — 架构与清单（v0.8.236）

> **硬规则（每次实验前先读）**
>
> 禁止写死 `N` / `tolerance` / `min_area` / `max_delta` / `sigma`
> 作为模型参数。所有尺度、阈值、控制点数必须由局部证据动态推导：
> 两侧 coverage 误差、局部噪声/方差、边界支持度、区域尺度。
>
> 采样已干净时，两个色域的 interface 由双侧约束求唯一解；
> 不允许用全局常数或手调预算替代它。
>
> 实验纪律：冻结基线，只改一个动态机制；禁止单图/单指标结论。


> **文档目的**：这是整个项目的架构基线 + 施工清单 + 技术风险登记册。
> **读者**：agent / 维护者优先。AI 恢复上下文先读 [current-state.md](current-state.md)，再读本文 §0/§3/§10/§15；[technical-explainer.md](technical-explainer.md) 是给人理解 why/trade-off 的叙事文档，不作为状态源。
> **使用方式**：先读 §0（文档清点与维护）；上下文溢出后按 §0.5 恢复。
> **当前状态（2026-11-12）**：全栈主链可用：Document / GPU / encode / `.udep` / MCP / CLI / 2D / 3D / 视频 / PSD。矢量子系统已升级到 schema v4 `VectorSubpath`，导出严格三层（background/subject/lines，无 children）；`.udep` 约 1.1MB，PSD 三层已验证。矢量仍处质量打磨期：色块边缘、复杂头发线密度、SVG importer 未完成。文档状态见 [doc-inventory.md](doc-inventory.md)。
> **最后更新**：2026-11-12
> **版本**：v0.8.247（complex blue-image A/B）
> **维护规则**：见 §0.3；改任何架构前，先在 §12.2 决策日志加一行。

---

## 0. 文档清点与维护（先读这一节）

### 0.1 这份文档是什么

这是**唯一**的架构基线、施工清单、风险登记册和上下文恢复入口。
它不替代子文档（schema/tools/render/formats/skill/factory/project-format），但所有**决策、范围、状态、风险**以本文档为准；子文档只展开细节，不另立决策。

**谁在读它**：

- 人：评审架构、看进度、做决策。
- Agent：上下文溢出后恢复、领取任务、更新状态。
- 未来的维护者：知道每一节该放什么、不该放什么。

### 0.2 文档清点（Section Map）

| 节 | 标题 | 唯一归属（放什么） | 什么时候改 | 不要放什么 |
|---|---|---|---|---|
| §0 | 文档清点与维护 | 本文档的地图、规则、状态图例、恢复协议、变更记录 | 结构变化 / 维护规则变化 | 架构细节、任务清单 |
| §1 | 锁定决策 | D1–D14、已锁边界 | 只在明确改决策时追加 | 未定想法、临时方案 |
| §2 | 范围 | v1 做 / 延迟但留接口 / 明确不做 / 瘦身规则 | 范围变化 | 具体实现细节 |
| §3 | 总体架构 | 三层分离、进程/线程、组件清单、数据流 | 架构边界变化 | 单模块细节 |
| §4 | Engine 详细设计 | Document、Command、GPU、Timeline、Encoders、Report、MCP、持久化、安全 | 引擎实现/接口变化 | Skill/Factory 内容 |
| §5 | Skill 体系 | 四层、manifest/recipe/evidence/tests、compiler、runtime、选择预算 | Skill 规范变化 | Factory 流水线、引擎实现 |
| §6 | Skill Factory | 流水线、双语言边界、评审、URL-only、安全、去重 | Factory 设计变化 | 引擎细节、具体风格内容 |
| §7 | Discipline / Gates | v1 不做 gates、未来 gate 形态、report 钩子 | gates 启动/规范变化 | Gate 具体阈值（未定） |
| §8 | 延迟功能的接口 | 未来功能 → 现在的缝 → 触发条件 | 新增/移除延迟项 | 实现代码 |
| §9 | 技术难点与风险 | R1–R18、难度、未知、先验证、退路 | 新风险/风险状态变化 | 任务清单 |
| §10 | 施工清单 | 状态板 + A–P workstream + checkbox | 每次工作会话 | 架构理由、风险分析 |
| §11 | 里程碑 | M0–M9 与完成判据 | 里程碑定义变化 | 日期承诺 |
| §12 | 默认假设与决策日志 | A1–A18、决策历史 | 每次决策/假设变化 | 正文论证 |
| §13 | 术语表 | 术语定义 | 新术语 | 架构描述 |
| §14 | 参考与依赖 | 外部参考、候选 crates、原则 | 依赖/参考变化 | 业务代码 |
| §15 | 现在下一步 | 最短路径、前置依赖、不要做什么 | 下一步变化 | 详细设计 |
| §16 | 仓库与工作区布局 | 仓库名/四区/外置工作区/输出边界 | 布局变化 | 目录细节（见 project-layout.md） |

**一句话记法**：决策看 §1，范围看 §2，架构看 §3，引擎看 §4，skill 看 §5，factory 看 §6，风险看 §9，进度看 §10，假设看 §12；**全局差距看 [gap-audit.md](gap-audit.md)**。

### 0.3 维护规则（防止改乱）

1. **一个事实一个家。** 同一件事只写在 §0.2 指定的那一节；其他地方用链接/引用，不复制。复制就会分叉。
2. **先写 §12.2，再改正文。** 任何决策或默认假设的变化，先追加一行决策日志（日期、决策、原因、影响），再改 §1/§2/§4/§9/§10。不要直接改“锁定决策”而不留痕。
3. **不重编号。** 需要细分时加子节（§4.10、§4.11），不要把 §5 改成 §6。全文有很多 `§x` 交叉引用，重编号必断。若必须大改结构，升 major 版本并一次性更新所有引用。
4. **锁定决策只追加，不删除。** 被取代的决策标 `[SUPERSEDED by Dxx]`，保留原文和原因。
5. **Checklist 只改 checkbox / 状态板。** 不重写任务文字；范围变化就新增一条，并把旧条标 `[-]` 延迟。这样历史可追。
6. **风险只追加 / 标 resolved。** 新风险用 Rxx；解决的标 `[resolved: 日期/方式]`，不删除；删除会丢掉“为什么曾经难”。
7. **版本与日期。** 结构/章节变化升 minor；纯状态/checkbox 升 patch；重编号/范围重置升 major。每次编辑更新头部日期。
8. **子文档只展开细节。** 某一节超过约 200 行或需要完整 schema 时，拆到子文档（如 `document.schema.md`），本文档保留：链接、决策、验收标准。子文档不得另立决策。
9. **不写猜测。** 未定的写 `[TBD]`，假设的写 `[ASSUMPTION]`；不要用肯定语气写未验证的东西。
10. **冲突优先级。** 若两节冲突：§1 锁定决策 > §2 范围 > §12 默认假设 > 正文。修低优先级那一处，并在 §12.2 记一笔。
11. **每次恢复后核对。** 标题 vs §0.2 地图；§10 状态板 vs checkbox；§1/§2 vs §12.2；发现漂移先修文档，再开工。
12. **文档变更记录。** 每次结构性修改在 §0.8 追加一行；小的 checkbox 更新不用记。

### 0.4 状态图例

| 标记 | 含义 |
|---|---|
| `[ ]` | 未开始 |
| `[~]` | 进行中 |
| `[x]` | 完成 |
| `[!]` | 阻塞 / 有风险 |
| `[-]` | 延迟 / 不在当前范围 |

### 0.5 上下文恢复协议

先读 [current-state.md](current-state.md)：一页说明当前 preset、skill 数量、runtime 缺口和下一步。

要理解整体技术原理（文档、GPU、视频、MCP、design verbs、skill），读 [technical-explainer.md](technical-explainer.md)。

如果你是一个在上下文溢出后接手的 agent，按这个顺序恢复：

1. 读 **§0.2 文档清点** 和 **§0.3 维护规则**，知道东西在哪、怎么改。
2. 读 **§1 锁定决策**，知道哪些不能再改。
3. 读 **§2 范围**，知道 v1 做什么、不做什么、哪些只留接口。
4. 读 **§3.1 三层架构**，知道 Engine / Discipline / Agent 的边界。
5. 读 **§10 状态板**，找到第一个未完成的 P0。
6. 读 **§9 技术难点** 中对应条目，知道为什么难、先验证什么、退路是什么。
7. 只做当前这一项；做完更新 checkbox、状态板、必要时更新 §12.2。
8. 不要因为“看起来可以更好”就重开已锁定决策；要改，先写进 §12.2 并说明代价。

### 0.6 North star（三句话）

> 这是一个给 AI 用的、MCP 原生的独立设计引擎。
> 它只做“工具调整 + 引擎渲染”，设计规范、风格、手法、闸门都在引擎外。
> 它必须瘦、确定、可恢复；不做 AE/PS 的全量复刻。

### 0.7 如果文档已经乱了

不要“在乱的基础上继续补”。按这个顺序修：

1. **停手。** 不要再加内容。
2. **对地图**：把实际 `##` 标题与 §0.2 逐行对照，找出多出来的、缺失的、放错节的。
3. **对决策**：§1/§2 与 §12.2 对照；以 §12.2 的历史为准，恢复被静默改掉的决策。
4. **对状态**：§10 状态板 vs checkbox；以状态板为准，逐项核对。
5. **能回滚就回滚**：Git/备份恢复到最后一个已知良好版本；不要手补。
6. **不能回滚就搬，不删**：把放错的内容移到 §0.2 指定的节，保留原文；在 §0.8 记一笔“修复”。
7. **修完再开工**：文档不一致时写代码，返工成本更高。

### 0.8 文档变更记录

| 日期 | 版本 | 变更 |
|---|---|---|
| 2026-10-19 | v0.1 | 初版：架构、范围、引擎、skill、factory、风险、checklist |
| 2026-10-19 | v0.2 | 把文档清点与维护提到 §0；增加 Section Map、维护规则、状态图例、修复流程、变更记录 |
| 2026-10-19 | v0.3 | 增加 §16 仓库与工作区布局；项目根迁到独立仓库 `<repo>`；远端 `DSH_UDE_Agent` |
| 2026-10-19 | v0.3.1 | License 定为 **MIT OR Apache-2.0**；新增 D17 与 ADR-0002 |
| 2026-10-19 | v0.4 | M1 实现：Rust workspace 5 crate、stdio MCP、wgpu rect→PNG、6 工具、13 tests、smoke |
| 2026-10-19 | v0.4.1 | DSH headless 联调通过：`dsh-mcp-client@0.2.1-rc.2` 实际调用 `mcp__ude__*`；legacy 2025-06-18 |
| 2026-10-19 | v0.4.2 | DSH desktop GUI 联调通过：新会话工具列表出现 `mcp__ude__*`，实际出图并保存 document |
| 2026-10-19 | v0.4.3 | M2 主体：schema v2、rect/ellipse/image/text、16 blend、PNG/JPEG/WebP、cosmic-text |
| 2026-10-19 | v0.4.4 | M2.5：effect_add；dropShadow/outerGlow/colorOverlay/stroke（CPU 参考 + GPU 合成） |
| 2026-10-19 | v0.4.5 | M2.5：innerShadow/innerGlow；filter_add + 8 canvas filters；RenderReport.filter_count |
| 2026-10-19 | v0.4.6 | M2.5：gradientOverlay/patternOverlay/bevel/satin；motionBlur/unsharp/highPass/curves |
| 2026-10-19 | v0.4.7 | 全局差距审计：Document/undo/jobs/mask/Skill/Factory 缺口与顺序 |
| 2026-10-19 | v0.4.8 | M3 PSD：分层导出 + merged + psd crate 3 层读回 + limitations |
| 2026-10-19 | v0.4.9 | M3.5：schema v3（Composition/Meta/Asset/Duration）、layer transform、layer mask、effect/filter scope |
| 2026-10-19 | v0.5.0 | M3.5 完成：命令快照/revision、undo/redo、autosave/recovery、async export jobs |
| 2026-10-19 | v0.6.0 | M3.6：原地参数修改、数值 keyframe、MP4/WebM/GIF 视频流程 |
| 2026-10-19 | v0.6.1 | 视频 package：layer timing、effect/filter 参数 keyframe、frame cache、workers、audio mux |
| 2026-10-20 | v0.6.2 | 多轨音频、独立 proxy、job_resume、视频素材层、group 扁平 |
| 2026-10-20 | v0.6.3 | group 独立 pass、precomp 递归渲染、render-frame worker 硬取消、audio envelope 接口 |
| 2026-10-20 | v0.6.5 | Skill Factory v1.1：URL collect、AI/heuristic screen、Review Studio、自定义分类、review gate |
| 2026-10-20 | v0.6.6 | PDF 抽取、图片 palette 测量、TF-IDF 近似去重 |
| 2026-10-20 | v0.6.7 | 工作区 `repo/` + `output/` 同区分离 |
| 2026-10-20 | v0.6.8 | 工作区定在 `DSH_UDE` 四区；远端改名 |
| 2026-10-20 | v0.6.9 | Skill 分类 v2：四层下细分；style 为艺术运动并带自身 logic；Studio 中文/原文切换、翻译缓存、审批人预设、层级切换 |
| 2026-10-20 | v0.6.10 | 已发布 skill 的入库后合并：相似组 → merge draft → 人审发布 → 旧 skill deprecated |
| 2026-10-20 | v0.6.11 | Agent 守则落盘；plan-before-mutate 直接入库；preset-scoped guard 强制 locked plan 与 render 预算 |
| 2026-10-22 | v0.6.11 状态同步 | `ude` preset 已装；知识库 1 published + 1 approved；Skill runtime 仍是 P0 |
| 2026-10-27 | v0.6.12 | 5 分钟视频复盘：增加 §3.5 生产工具链分层；P0 改为 Skill runtime + 资产绑定 + 视频导出硬化；新增 M8 生产工具链；记录“整图铺底/硬边 glow/资产复用/效果无层级”反模式 |
| 2026-10-27 | v0.6.13 | UDE static stage 明确 GPU-first：静态合成已在 GPU；下一阶段把 effects/filters、批量基础素材和纹理池移到 GPU；CPU 只做参考/对账。视频批量生产优先用 GPU static batch |
| 2026-10-27 | v0.6.14 | 增加 §3.7 设计动词层：primitive 是引擎内部实现，agent 走 design verbs；四层 intent→skill plan→design verbs→primitives；要求事务性、可验证、可预览、可降级 |
| 2026-10-27 | v0.6.15 | 增加 §3.8 `.udep` 工程容器：header+TOC+shot sections+FlatBuffers+journal；JSON 降为 import/export/debug；新增 project-format.md 与 M9 |
| 2026-10-27 | v0.6.16 | `.udep` 第一版实现：header/TOC/CRC、CBOR section、shot 随机读取、外部 assets 扫描、`project_*` MCP 工具；FlatBuffers/journal/commit 仍待 |
| 2026-10-27 | v0.6.17 | `.udep` 增量闭环：shot patch、asset relink/auto relink、journal、commit/compact、preview、JSON export/import；FlatBuffers/replay/自动恢复仍待 |
| 2026-10-27 | v0.6.18 | `.udep` 格式契约：encoding=1 CBOR / encoding=2 FlatBuffers 预留、schema_version 检查、`.bak` 自动恢复、PREVIEW metadata section；journal replay/undo 仍待 |
| 2026-10-27 | v0.6.19 | `.udep` 扩展解码：typed structs 的 `extensions` 保留未知字段；shot payload 通用 Value；compact 保留未知 section；旧 reader 对新 schema/encoding 明确拒绝 |
| 2026-10-27 | v0.6.20 | 旧 reader 遇到新 format/schema/encoding 输出“Update UDE / file not modified”的 actionable error；不兼容时禁止 `.bak` 回退，避免降级覆盖 |
| 2026-10-27 | v0.6.21 | `.udep` 工程闭环：SHA-256 资产校验/升级、journal one-step undo、shot add/remove/reorder/meta patch、project_checkout、header CRC 覆盖 encoding/toc_crc |
| 2026-10-27 | v0.6.22 | `.udep` 双向桥：`project_save` 保存当前 Document 的精确 snapshot + plan preview；`project_checkout` 优先恢复 snapshot，保留效果/组等 plan 表达能力之外的内容 |
| 2026-10-27 | v0.6.23 | `.udep` 兼容性测试：固定 fixtures（minimal/assets/journal/legacy/v0/future/corrupt）、truncation/bitflip 矩阵、v0→v1 schema migration 骨架 |
| 2026-11-03 | v0.6.24 | Skill 库全量修订：现代主义改为多谱系定义（包豪斯/构成主义/风格派/新文字排印/国际主义/全球现代主义）；移除独立 Swiss 分类；清理旧引擎/单项目数值锚点；同步 plan guard 与分类表 |
| 2026-11-03 | v0.6.25 | Style 明确为技法指示层：`style_contract` 的 start_from/principles/routes/ranges/gates；现代主义改为 need-first + technique routing，不再是可以直接套用的外观描述 |
| 2026-11-03 | v0.6.26 | 现代主义增加 operation cards 与可运行 recipe（4 steps：design_plan → design_apply → render_preview → design_qa）；style 仍需人审，不把 reference recipe 当固定模板 |
| 2026-11-03 | v0.6.27 | Style 是库：library.yaml、requiredSections/entries、库级整理与矛盾检查；Studio 增加风格库面板；现代主义提供第一个 library.yaml |
| 2026-11-05 | v0.6.28 | Particle batch：`LayerKind::Particle` + `particle_add` + `particle.wgsl`；一个 layer 一个 draw，50k 测试；`particle-field` skill；B2 迁移 |
| 2026-11-05 | v0.6.29 | Text split：`text_split` 拆 glyph/line，不新增 layer kind；`text-split` skill + MCP test |
| 2026-11-05 | v0.6.30 | Path layer：`LayerKind::Path` + `path_add` + `path_progress`；`path-stroke` skill；C2 迁移 |
| 2026-11-05 | v0.6.31 | Path mask：`MaskSpec::Path` polygon + feather；`path-mask` skill；GPU/core tests |
| 2026-11-05 | v0.6.32 | Particle/path 关键参数可通过 `layer_update` 的 `particle`/`path` patch 调整；增加 MCP test |
| 2026-11-05 | v0.6.33 | Particle 支持 layer transform；path mask 支持 keyframe 插值；path 支持 cubic/width_profile/dash；`text_reflow` |
| 2026-11-05 | v0.6.34 | 架构文档新增 §4.10：已落地原语、MCP 可直接调整的关键参数、未做边界、测试证据 |
| 2026-11-05 | v0.6.35 | 11 条核心 partial technique 补 recipe/tool flow：grid/alignment/balance/composition/axis/depth/proportion/rhythm/type/colour/whitespace |
| 2026-11-05 | v0.6.36 | 剩余 partial 清零：119 technique = 40 native + 77 approximated + 2 blocked；117/117 recipe 跑过 UDE |
| 2026-11-05 | v0.6.37 | L 第三批 12 条 technique；131 technique = 47 native + 82 approximated + 2 blocked；129/129 recipe 跑过 UDE |
| 2026-11-05 | v0.6.38 | L 系列收尾 23 条；L 59/59 完成；154 technique = 56 native + 96 approximated + 2 blocked；152/152 recipe 跑过 UDE |
| 2026-11-05 | v0.6.39 | 14/14 base style 有 style_contract；确认 L/M/A–G 是 technique/source，不是顶层 style；新增 canonical map 与去重政策 |
| 2026-11-05 | v0.6.40 | one-line-drawing canonical pilot（2 variants + aliases）；base style admission 规则与候选表 |
| 2026-11-05 | v0.6.41 | canonical 迁移 5 个家族：one-line-drawing / particle-field / stop-motion / print-plate / paper-cut；source id 全部保留为 alias |
| 2026-11-05 | v0.6.42 | canonical 迁移收尾：type-in-motion / explainer / news-evidence；8 家族 36 variants，source id 36 aliases |
| 2026-11-05 | v0.6.43 | lighting-atmosphere（D1–D4）/ data-diagram（F1–F3/L36/L40/L41）迁移；10 家族 46 variants |
| 2026-11-05 | v0.6.44 | 新增 `BlendMode::Add`（17 blend）：GPU shader、CPU effects、PSD `lddg`、GPU test |
| 2026-11-05 | v0.6.45 | 341 源覆盖账本：117 imported / 8 empty / 216 pending；录入完成清单与 canonical/variant 基础设施要求 |
| 2026-11-05 | v0.6.46 | `skill_coverage.py` gate；validator 校验 canonical/variants/aliases；25 Factory tests |
| 2026-11-05 | v0.6.47 | V1/V7/V9/V15 落为 canonical variants；coverage 121 imported / 212 pending |
| 2026-11-05 | v0.6.48 | V2 isometric / V3 flat-vector / V4 line-art / V14 liquid-motion；V5/V6 blocked；coverage 125/8/206 |
| 2026-11-05 | v0.6.49 | source-native 审计：L3/L6/L7/L10/L13/L14/L48/L51/L58/M5 降为 approximated，missing 具体化 |
| 2026-11-05 | v0.6.50 | V10 极光毛玻璃落为 lighting-atmosphere variant；coverage 126/8/205 |
| 2026-11-05 | v0.6.51 | pixel-art 升为第 15 个 base style；V8/V11/V12 进 style-variant registry；V 系列清零 |
| 2026-11-05 | v0.6.52 | X31：13 个 carrier profile + 15 个 style/technique variant + 3 blocked；R7 全部 style variant；X/R pending 清零 |
| 2026-11-05 | v0.6.53 | Z15：新增 ink-wash / folk-print 两个 base style；13 个 style variants；coverage 180/8/148 |
| 2026-11-05 | v0.6.54 | K38/H12/O98 全部 classify：6 个 film base styles；186 style variants；source coverage 328/8/0/5 |
| 2026-11-05 | v0.6.55 | 全量 catalog audit：191 skills / 0 schema errors / 82 warnings；技术路由仅 18 / 121 |
| 2026-11-05 | v0.6.56 | 103 条 route matrix 逐条分类：1 style / 30 profile / 21 style-module / 49 variant / 2 retire；profile routes 落地后 48/121 可达 |
| 2026-11-05 | v0.6.57 | 短编号落库：L/P/S/T + variant code；生成 route-map.json/md，191 skills / 38 route groups |
| 2026-11-05 | v0.6.59 | 重新盘点 80 approximated：F01–F14 引擎/基础设施缺口；ray tracing 与 node material 做范围/GPU tier 研究，不进入实现 |
| 2026-11-05 | v0.6.60 | 80 approximated 全部写 feature_refs/fidelity_refs；62 条 generic missing 清零；F15–F18 与 D01–D03 入清单 |
| 2026-11-05 | v0.6.61 | style-router 解析 M01–M22：权重叠加、image 冲突保留高权重、module technique 进入 StylePlan；新增 module test |
| 2026-11-05 | v0.6.62 | 49 条 variant-only 写 variant_of；补 Look/Operation/Rule 章节；catalog warnings 82→0；route-map 加 source variants |
| 2026-11-05 | v0.6.63 | 5 条随机 style-plan 抽样：S/P/M/T 路径 → UDE route card；记录初始意图与模块权重 |
| 2026-11-05 | v0.6.64 | 5 条 plan proof：每个选中 M 模块实际执行对应 T recipe；记录 tool call trace，不再只画色块 |
| 2026-11-05 | v0.6.65 | 5 条 composed samples：S/P/M/T 路径落成单页合成，不再仅模块面板；工具调用与视觉差异均记录 |
| 2026-11-05 | v0.6.66 | 新增 `CanvasFilter::Glass`（strength/scale/tint/highlight + scope）；M6/Apple 改用 scoped glass filter；13 canvas filters |
| 2026-11-05 | v0.6.67 | 新增 M23 material.graph 并路由到 13 个 style；源码 demo 树不在 workspace，source-code 对照暂缓 |
| 2026-11-05 | v0.6.68 | 定位 Downloads 源：341 md / 193 still / 28 inline code / 313 spec；确认 L/M/K/H/O 批次来自 index 与 excerpts，不是源码 |
| 2026-11-05 | v0.6.69 | 源缓存到 output/cache/code-animation-341-source；341/341 source→skill→tool matrix，0 unmapped；87 条 gap |
| 2026-11-05 | v0.6.70 | 341 matrix 细化为 55 compose / 66 media / 186 variant / 5 hard technique gaps；新增 composition-standards + compose routes |
| 2026-11-05 | v0.6.71 | source matrix 增加 confirmed feature_refs：F02×4 / F10×5 / F11×4；F10/F11 归入全量对照，不另开清单 |
| 2026-11-05 | v0.6.72 | Glass v2：backdrop blur / dispersion / fill；V10 对照预览（PASS/PARTIAL/MISSING 标注） |
| 2026-11-05 | v0.6.73 | Glass 改为 WGSL 后合成 pass（rect scope）；CPU fallback；新增 GPU glass test，110 tests |
| 2026-11-05 | v0.6.74 | 简化 glass：Gaussian blur + tint + reflection；移除 refraction/dispersion 参数，保持 4 个可调参数 |
| 2026-11-05 | v0.6.75 | 79 工具全量清单与能力图；capabilities 补 particle/path 层、path mask、glass filter；新增 test，111 tests |
| 2026-11-05 | v0.6.76 | MCP toolsets：all/design/session/project/audio/output，UDE_TOOLSET 过滤 tools/list；112 tests |
| 2026-11-05 | v0.6.77 | `layer_add`/`layer_update` 增加 `corner_radius`；GPU rounded-rect fan；MCP/GPU tests；114 tests |
| 2026-11-05 | v0.6.78 | `MaskSpec::Rect` 增加 `corner_radius`；glass WGSL 使用 SDF rounded scope；CPU mask plane 同步 |
| 2026-11-05 | v0.6.79 | `path_add` 支持 closed fill；ear clipping；fill 与 stroke 同层；117 tests |
| 2026-11-05 | v0.6.80 | solid/path 层切 4× MSAA：圆角、椭圆、矢量描边/填充边缘抗锯齿 |
| 2026-11-05 | v0.6.81 | `Transform` 增加 skew_x/y、perspective_x/y；rect/text/image 透视网格；119 tests |
| 2026-11-05 | v0.6.82 | path `holes` + `fill_rule` evenodd/nonzero；trapezoid fill；自交与洞；121 tests |
| 2026-11-05 | v0.6.83 | `text_on_path` macro；空格 advance；字体改为仅 OS 字体库，未知显式 family 拒绝；124 tests |
| 2026-11-05 | v0.6.84 | text_on_path 使用 cosmic-text 逐字宽度；blend alpha 修复 group 遮底层；125 tests |
| 2026-11-05 | v0.6.85 | TextSpec 增加 byte-range runs；font/size/weight/color/italic；AttrsList 单层渲染；126 tests |
| 2026-11-05 | v0.6.86 | base TextSpec italic；text_split 继承 run 样式；text_on_path 逐字继承；design_plan runs；127 tests |
| 2026-11-05 | v0.6.87 | TextSpec vertical：逐字 stack + 右到左列；per-run style；128 tests |
| 2026-11-05 | v0.6.88 | 新 crate `ude-scene3d`：camera/projection/depth/Lambert 最小场景；`scene3d_preview` 独立 toolset；131 tests |
| 2026-11-05 | v0.6.89 | scene3d render.mode：raytrace（shadow+reflection）与 gi（one-bounce diffuse，emissive bleed）；132 tests |
| 2026-11-05 | v0.6.90 | 明确 ray tracing vs path tracing；`pathtrace` alias；新增 lighting-strategy（hybrid，不做 Lumen 等价） |
| 2026-11-05 | v0.6.91 | scene3d 性能基准（1080p raster 51ms / raytrace 1.8s / pathtrace ~5.3s）；pathtrace 预览封顶 1080p；新增 lighting-performance |
| 2026-11-05 | v0.6.92 | scene3d `RenderStats` + `render_with_stats`；RasterContext 预计算 camera/light；triangle count 不再重复 mesh；新增 3d-renderer-flow |
| 2026-11-05 | v0.6.93 | scene3d 质量/上下文策略：still hero、video selective、global opt-in；新增 `raytrace-policy` L20 skill；135 tests |
| 2026-11-05 | v0.6.94 | 主文档同步：3D scene3d/lighting、81 tools/toolsets、content surface（path/transform/text）、L20 skill、135 tests |
| 2026-11-05 | v0.6.95 | selective raytrace 增加局部 receiver pass：selected object 的阴影/反射投到附近 raster 面；720p 51ms vs full 214ms |
| 2026-11-05 | v0.6.96 | 新增 `scene3d_add`：静态 3D 渲染插入 Document image layer；87 tools / 141 tests；静态 precomp 演示 |
| 2026-11-05 | v0.6.58 | 22 个 style module（M01–M22）与 23 条 style module routes；route-map 支持模块边 |

---

## 1. 锁定决策（Locked Decisions）

| ID | 决策 | 理由 | 后果 |
|---|---|---|---|
| D1 | **Rust** 实现引擎 | 性能、GPU、原生/WASM、长期可控 | 开发慢于 TS；需要 Rust 经验 |
| D2 | **MCP 原生**，v1 用 stdio，单引擎进程单文档 | AI 不拼命令行；状态常驻；先简后难 | 多文档/多客户端后置 |
| D3 | **GPU-first**，wgpu 光栅/合成 | 这个体量必须 GPU；CPU 只做几何/字形准备与测试对账 | 需要 GPU；显存/驱动差异要处理 |
| D4 | **PSD 导出 = 每个可见顶层图层一层**；复杂蒙版/滤镜/效果拍平；文字栅格化 | 视觉分层可编辑，不做完整 PS 兼容 | PSD 不是完整可重建；限制要写进报告 |
| D5 | **视频编码走 ffmpeg sidecar** | 不自研 codec；引擎内部调用，AI 不碰 | 依赖 ffmpeg；许可/路径要处理 |
| D6 | **v1 不做 gates**，只输出 `render.report` | gates 是机械层，随时可加；先做引擎 | 无阻塞/评分；报告 schema 是未来钩子 |
| D7 | **现在不做的功能留接口，不实现** | 未来要扩展，但不想现在臃肿 | 只留边界 trait/capability，不写空壳 |
| D8 | **Skill 不是文章**：manifest + prose + recipe + evidence + tests | agent 读判断、编译器读执行、人读证据 | 没有 recipe 的 technique 只能算 reference |
| D9 | **Skill 四层**：logic / profile / style / technique | 每层小、按需组合；避免一个大知识库 | 选择/编译/预算必须做 |
| D10 | **Factory 混合语言**：Python 做研究/分析，Rust 做 runtime/compiler | Python 生态适合网页/图像/LLM；Rust 与引擎同语言 | 共享 JSON Schema；两边都要维护 |
| D11 | **评审 = agent 初审 + 人工签字**；不自动发布 | 防低质/抄袭/幻觉污染库 | 人工是瓶颈；需要评审清单 |
| D12 | **素材只存 URL + 元数据 + 测量 + 短引用**，不存版权图片 | 设计范式/体裁太多，存图版权风险大 | URL 会失效；需要 provenance/失效标记 |
| D13 | **首批目标暂不定** | 先把架构/schema 理清 | Checklist 留占位，不选具体风格 |
| D14 | **引擎不认识 skill/设计规范** | 保持通用、瘦、可替换 | Skill 层必须在引擎外编译成命令 |
| D15 | **单仓库 `DSH_UDE` + 四区布局 + 工作区内 repo/output 分离** | 项目本体与产出分离，但都在同一工作区；repo 不放产物，output 不放源码 | 输出写 `<workspace>/output`；详见 `docs/project-layout.md` |
| D16 | **命名：UDE / Universal Design Engine / 通用设计引擎** | 统一品牌/包名/工具名 | CLI `ude`；crate 前缀 `ude-`；MCP serverName `ude` |
| D17 | **License：MIT OR Apache-2.0 双许可** | Rust 生态惯例；保留商业使用/二次开发空间 | `LICENSE-MIT` + `LICENSE-APACHE`；贡献默认双许可；见 ADR-0002 |

### 1.1 已明确但需要记住的边界

- 引擎**不做** UI（v1）。
- 引擎**不做** AI 推理；生成素材交给外部。
- 引擎**不做** PDF/SVG/印刷/CMYK（v1）；只留 Encoder 缝。
- **Document 不做** 3D/角色/跟踪/roto；`ude-scene3d` 是独立实验层。
- 引擎**不做**视频工程文件。
- 引擎**不做**完整 PSD 兼容/PSD 导入（v1）。
- 引擎**不做**插件 ABI/脚本/表达式。
- 引擎**不做**画笔引擎（只做形状/路径/文字/图像/效果）。
- 引擎**不做**多文档/多客户端（v1）。
- 引擎**不做** cloud/协作。

---

## 2. 范围（Scope）

### 2.1 v1 做（In Scope）

| 域 | 内容 |
|---|---|
| Document | project / composition / layer / group / precomp / mask / effect / keyframe / asset |
| Static | 单帧 composition；画布、背景、图层、文字、形状、图像、效果 |
| Motion | 多帧 composition；关键帧、缓动、标记；静态是 1 帧特例 |
| GPU | wgpu 合成、混合、蒙版、效果、缩放、输出 |
| Text | shaping、排版、CJK、字体回退、溢出检测、字形 atlas |
| Vector | path、shape、fill、stroke、gradient |
| Image | PNG/JPEG/WebP 解码、上传、fit/crop |
| Effects | 精选 15–20 个（见 §4.3.5）；GPU 实现 |
| Encoders | PNG/JPEG/WebP/PSD；MP4/WebM/GIF |
| MCP | stdio；tools/resources/jobs；单文档 |
| Report | 几何/溢出/字体回退/警告/耗时 |
| Skill Runtime | search/read/compile（架构；实现按 checklist） |
| Skill Factory | 研究流水线 + agent/人工评审（架构；实现按 checklist） |

### 2.2 现在不做，但留接口（Deferred with Interfaces）

| 功能 | 留什么缝 | 现在不实现 |
|---|---|---|
| PDF/SVG/印刷/CMYK | `Encoder` trait + `ColorSpace` 字段 + capabilities | 无 encoder |
| Document 3D/角色/跟踪/roto | `ude-scene3d` 独立实验层；Document 2D layer | 无 Document 3D layer / GPU 3D |
| 插件/脚本/表达式 | `Tool`/`Effect` registry（编译期） | 无动态加载 |
| UI | MCP/HTTP transport + command registry | 无 UI |
| 视频工程 | `ProjectEncoder` trait | 无格式 |
| Gates | `render.report` schema + 可选 `Gate` registry | 无阻塞/评分 |
| 多文档 | Session 边界 + 可选 `docId` | 单文档 |
| 多客户端 | `Transport` trait | stdio only |
| CPU fallback | `Renderer` trait | GPU only |
| PSD 导入/组/文字/调整层 | PSD writer 的扩展点 | 无 |
| 音频分析（GDT） | `composition.audio` + `markers` | 只 mux，不分析 |
| 竖排/路径文字 | 已实现：vertical CJK + text_on_path | — |
| 画笔 | `Tool` 扩展点 | 无 |

#### 2.2.1 3D 实验层（静态 snapshot 可入 Document）

- crate：`engine/crates/ude-scene3d`
- toolset：`scene3d` 只暴露 `scene3d_preview`；`scene3d_add` 在 design toolset
- 模式：`raster` / `raytrace` / `pathtrace`（`gi` alias）
- 已有：perspective camera、z-buffer、plane/box/sphere、directional Lambert、shadow、mirror reflection、one-bounce diffuse GI、emissive bleed
- 策略：`context=still|video`、`quality=draft|preview|hero`、`scope=full|selected`、`selected_objects`、`allow_global_pathtrace`
- 静态进入 Document：`scene3d_add` 生成 image layer snapshot
- Native layer：`scene3d_layer_add` → `LayerKind::Scene3d`（typed `ude_scene3d::Scene3d`，不再存 JSON）；`camera.keyframes` 按 `evaluated_frame` 插值
- Scene Compiler：`compile(scene,w,h,frame)` 产出 camera-evaluated scene、mesh、per-tile sample plan；CPU reference 与 GPU 都消费同一 compiled scene/BVH；BVH/linear ray shader 共享 `scene3d_common.wgsl`；raster/ray 共享 `scene3d_tonemap.wgsl`
- Native precomp：3D layer 放入 group → `precomp_add`，嵌套合成已验证
- GPU raster：`render.mode=raster` 时 wgpu 三角形 pass + depth buffer
- GPU ray shader：`render.mode=raytrace|pathtrace` 且 `scope=full`、objects≤64 时全屏 WGSL：2×2 SSAA、ACES tonemap、2 reflection bounces、1-bounce GI、3×3 denoise、temporal reprojection + history-world disocclusion；soft shadows；BVH（>8 objects）；selected 仍 CPU
- 未合并：没有 native 3D precomp 嵌套；没有 GPU ray query / BVH / denoise / temporal / irradiance probes
- 文档：[3d-renderer-flow.md](3d-renderer-flow.md) · [lighting-strategy.md](lighting-strategy.md) · [lighting-performance.md](lighting-performance.md)
- 策略 skill：`raytrace-policy`（L20）
- 预留 backend：`ude_scene3d::RayBackend` / `VulkanRayQueryBackend`（不可用，capabilities 暴露）
- Vulkan 实验：`experiments/vulkan-3d` 独立 compute renderer；RTX 4060 ray_query=true；960×540 4×4 SSAA；scene 来自 engine Scene3d；与 engine raytrace 并排对照
- Vulkan 后端：`scene3d_vulkan_preview` 懒加载 DLL；项目内持久 context；C ABI raw RGBA；frame/pipeline/shader cache；首帧 ~324ms（建 device），后续 ~15ms（compute ~7ms）
- 静态接入：`scene3d_vulkan_add` 把 Vulkan RGBA 写成 PNG 并作为 ImageLayer 插入 Document；仍是 snapshot，不是 native 3D layer。
- 功能队列：[feature-inventory.md](feature-inventory.md)（F01–F18 / G01–G05 / D01–D03）

#### 2.2.2 Vulkan 3D backend（lazy, project-scoped）

- 入口：`scene3d_vulkan_preview`（预览）+ `scene3d_vulkan_add`（静态 image layer），toolset `scene3d`；两者支持 `frame`。
- 运镜：`frame` 先走 `Scene3d::at_frame`，C ABI 清空 keyframes，避免 `compile(..., 0)` 把相机 snap 回第 0 帧。
- 加载：`Session.vulkan: Option<VulkanBridge>`；第一次调用才 `LoadLibrary`，启动不加载。
- 生命周期：一个项目 session 一个 Vulkan context；session drop 时 `ude_vk_destroy` + unload。
- 输入：engine `Scene3d` JSON；输出：raw RGBA（C ABI `UdeVkImage`），PNG 只用于预览返回。
- C ABI：`ude_vk_create` / `ude_vk_render_scene` / `ude_vk_free_image` / `ude_vk_destroy`。
- 缓存：scene JSON hash → compiled WGSL words；shader/pipeline cache；frame image/buffer/descriptor/command cache。
- 渲染：4-bounce path tracing + NEE；8×8 stratified samples；8 primary / 2 secondary shadow rays；CPU edge-aware bilateral denoise（4 passes）。
- 尺寸变化会重建 frame；scene 变化会重建 shader/pipeline。
- 质量预设：draft 4×4/2 bounce、preview 8×8/4、hero 16×16/6、final 24×24/8；denoise passes 随质量调整（2–4）。
- 实测：DLL 2.5 MB；960×540 preview snapshot ~99 ms，hero ~300–350 ms（compute ~240 ms + contact/AO）；透明 hero + 2D 合成首帧 ~780 ms。
- 阴影：path tracing NEE + 8-ray AO + 生成式 contact shadow（按 object footprint 衰减）；地板接触阴影已明显，物体顶面不误暗。
- 运镜实测：0/12/24 帧相机位置生效；每帧因 camera 编译进 WGSL 会重建 shader，约 +100 ms，离线可接受。
- 2D 合成实测：`background` 支持 `#RRGGBBAA`；8 位 alpha=0 时 shader 按 primary hit coverage 输出 alpha，透明 3D 可叠在 2D card/text 上；drop shadow + `render_preview` 通过。
- 复杂多物体测试：`complex-scene.json`（7 objects，plane/box/sphere）。材质仍只有 color/reflectivity/emissive；统一 Material System 见 §2.2.3。
- 仍是 compute ray tracer；BLAS/TLAS、`VK_KHR_ray_query` shader、shared texture 未做。

#### 2.2.3 Material System（2D + 3D，设计完成，延后实现）

- 设计文档：[material-system.md](material-system.md)。
- 目标：2D 图层和 3D 表面共享同一套 `MaterialGraph` IR。
- 范围：surface material graph，不是 composition node graph。
- P0：`MaterialSpec` 已实现；2D `base_color→fill/opacity`；3D `base_color/metalness→reflectivity/emissive/opacity`。
- P1：`MaterialGraph` IR + CPU evaluator + `material_preview`；节点含 Color/Scalar/UV/Texture/Mix/Multiply/NormalMap/BumpHeight/BSDF/Output；旧 assets 的 leather albedo/normal + bump 跑通。
- P1 2D：`material_layer_add` 把 graph bake 成 ImageLayer（texture → base color，flat UV）。
- P1 3D CPU：`Object.material_graph` bake 256² + bilinear，CPU ray shading 采样 texture/normal/roughness。
- P1 Vulkan：graph bake 到 1024² atlas（256 tile），storage buffer 上传；shader bilinear 采样 albedo/normal/roughness/metalness；自发光用 tile 平均值。
- 未接：2D/3D 生产消费、GPU codegen、节点编辑器。
- 排期：渲染主链稳定后做 P0（flat MaterialSpec），再做 graph。
- 双路径：见 [material-parity.md](material-parity.md)；wgpu native 目前未采样 MaterialGraph，不能标材质完成。
- 与 M23 `material.graph` style module 区分：M23 是 style 知识模块，不是引擎材质实现。

#### 2.2.4 Mask production layer（后端有，UI/高级能力没有）

- 后端已有：`MaskSpec` rect/ellipse/path、feather/invert/opacity、layer `mask_keys`、effect/filter `scope`。
- 未完成：mask editor UI、add/subtract/intersect、alpha/luma/track matte、adjustment layer、mask tracking、matte export。
- 结论：不能把“`MaskSpec` 存在”当成“蒙版功能做完”。
- 清单：[master-backlog.md](master-backlog.md) §B。

#### 2.2.5 DSH plugin panel

- 目标：DSH Host+Client bundle，提供 planning/free mode、AI 配置、素材路径、字体、录制、settings、skills/material/mask 入口。
- 设计：[dsh-plugin-panel.md](dsh-plugin-panel.md)。
- 边界：engine 仍只暴露 MCP tools，不做 engine 插件 ABI。
- 当前：未实现。

#### 2.2.6 AI providers / settings / assets / fonts / recording

- AI：CLI/API provider abstraction、job queue、预算、凭证、asset provenance；未实现。
- Settings：versioned settings + migration；未实现。
- Asset roots：shared/project/external 多根目录、优先级、missing 报告；未实现。
- Fonts：OS font DB 全量列表/预览；目前只有 capabilities 摘要。
- Recording：canvas/DSH window/screen + MediaRecorder/engine fallback；未实现。
- 统一清单：[master-backlog.md](master-backlog.md) §D–G。

#### 2.2.10 Reference project policy

Research notes: [reference-projects.md](reference-projects.md) §8.

```text
B  engine old debt      active; do first
A  functional contracts HOLD; localize after engine closure
C  product surface      deferred; keep forms, do not build now
```

Reference tables are kept for later localization. No production workflow from
another project is forced into UDE.

#### 2.2.11 Agent observation channel

Action and observation are separate:

```text
Action      MCP tools; compressed, typed, transactional
Observation MCP resources; live, on demand, stable IDs
```

Resources: `ude://session`, `ude://selection`, `ude://frame/{id}`,
`ude://diff/{from}/{to}`, `ude://diagnostics/{revision}`, `ude://operations`.
Tool receipts carry revision/frame IDs, not full documents. Mutation does not
auto-render; the frame cache is keyed by revision + stage + view + ROI + size +
plan hash.

The DSH **Settings** panel is configuration-only; live canvas/viewport, timeline,
Review→Final and recording start/stop are outside it. It remains required.
Panel intake fields are listed in [agent-observation.md](agent-observation.md) §10.1.

See [agent-observation.md](agent-observation.md).

#### 2.2.12 DSH panel and orchestration modes

The panel is a **DSH Settings section**, not a live studio and not an engine plugin
ABI. It stores defaults; live state is read from resources. It has two independent
controls:

```text
designMode: rules | free   orchestration
planLock:   on | off                    write policy
```

- `rules`: local superagent; PM routes, Design Lead writes global/block artifacts,
  Block Designers isolate blocks, Executor compiles an ExecutionRecipe and runs it.
- `free`: one model session owns tool/skill ports and loads them by region on
  demand; it writes the architecture, designs and executes without preloading all
  skills.
- `planLock` defaults on for both modes. It is the **communication protocol**:
  unified typed artifact, batch entry, revision, manifest acceptance and role
  handoff. Turning it off switches to direct sequential tool calls and on-demand
  ports, without manifest handoff.
- Settings cover performance defaults (CPU cores, GPU selection, RT mode/blend
  intensity/SPP; 1080p/4K are canvas presets), recorder defaults (display/window +
  audio, aiAllowed), broad asset roots/types, AI image/video providers, and skill
  governance (official curator vs user-local approval).
- Skill approval is per version+hash, explicit consent, risk notice, revocable;
  unapproved skills cannot be auto-executed. Official curation and user-local skills
  are separate trust domains; the user bears risk for local skills.
- No live canvas/viewport/timeline/Review-Final controls in Settings; those belong
  to other surfaces or later work.

Design: [dsh-plugin-panel.md](dsh-plugin-panel.md),
[design-modes.md](design-modes.md).

### 2.3 明确不做（Non-goals，连接口都不为它造）

- 云/协作/多用户。
- 引擎内 AI 推理/生成。
- 完整 AE 效果库（306 个）。
- 完整 Photoshop 兼容。
- 合成节点图/整页节点系统。材质图见 [material-system.md](material-system.md)，是**延后实现**，不是不做。
- 音频编辑/DSP/多轨。
- 实时预览播放器（v1 只出帧/视频）。
- Document 级 3D/VR/AR；`ude-scene3d` 实验层除外。
- 印刷前端/色彩管理全套。

### 2.4 瘦身规则

每加一个功能，先过三问：

1. 它是否直接服务于“工具调整 + 引擎渲染”？
2. 它是否能在现有 trait/capability 边界内加，而不改核心？
3. 它是否会让 v1 的包体/依赖/概念数量明显膨胀？

三个都是“是”才进 Engine；否则进 Discipline、Agent 或 Factory。

---

## 3. 总体架构

### 3.1 三层分离

```text
┌──────────────────────────────────────────────┐
│ Agent（LLM 客户端）                           │
│  读 skill、做决策、调 MCP 工具                │
└───────────────────┬──────────────────────────┘
                    │ MCP
┌───────────────────▼──────────────────────────┐
│ Discipline（规范层，可独立更新）              │
│  logic / profile / style / technique /        │
│  contract / gates（v1 不做 gates）            │
└───────────────────┬──────────────────────────┘
                    │ 编译成命令/参数/检查
┌───────────────────▼──────────────────────────┐
│ Engine（MCP 服务，确定性）                    │
│  Document + Tools + GPU Renderer + Encoders   │
│  不认识“海报/品牌/风格”，只认识操作和像素     │
└──────────────────────────────────────────────┘
```

**核心约束**：

- Engine 不做审美判断，不读 skill。
- Discipline 不进 Engine；它编译出 `plan`，agent/engine 执行。
- Agent 是决策者；被动模式下用户是决策者。

### 3.2 进程/线程模型

```text
design-engine process
├── tokio runtime / MCP server (stdio)
├── Session actor（单写；document、undo、autosave）
├── Render worker（独占 wgpu Device/Queue）
├── Encoder worker（ffmpeg sidecar、PSD/PNG 写盘）
└── Job manager（进度、取消、队列）
```

- **一个进程一个文档**（v1）。
- Session 串行处理 mutation；渲染用 `Arc<Document>` 快照。
- GPU 只在 render worker 线程使用；不在 tokio 任务里直接持有。
- 预览同步等待；导出异步 job。
- autosave debounce；退出/断连时落盘。

### 3.3 组件清单

| # | 组件 | 职责 | v1 | 未来缝 |
|---|---|---|---|---|
| 1 | MCP Server | stdio、tools/resources/jobs、错误、限流 | ✅ | HTTP transport |
| 2 | Session | 单文档、命令分发、undo、autosave、锁 | ✅ | 多文档 |
| 3 | Document | schema、composition、layer、timeline、asset | ✅ | schema 版本/extensions |
| 3.5 | Project Container `.udep` | header/TOC/shot sections、asset index、随机读取、patch/commit/preview、checkout | `[~]` v0 已实现 | FlatBuffers、journal replay、schema migration |
| 4 | Tool Registry | 类型化命令、校验、事务、preview | ✅ | 新工具 |
| 5 | GPU Renderer | 合成、混合、蒙版、效果、输出 | ✅ | CPU fallback |
| 6 | Text | shaping、layout、CJK、glyph atlas | `[~]` shaping/rich runs/vertical/text-on-path 已做；atlas/缺字报告未做 | 字形 atlas、字体缺失报告 |
| 7 | Vector | path/shape/fill/stroke/gradient | `[~]` path fill/holes、stroke、rounded、skew/perspective、MSAA 已做；布尔/图案未做 | shape boolean |
| 8 | Raster/Image | 解码、上传、采样、fit/crop | ✅ | 更多格式 |
| 9 | Timeline | 时间、关键帧、缓动、标记 | `[~]` markers 未做 | 表达式 |
| 10 | Effects | 精选效果、GPU 实现 | `[~]` 10 个，CPU effects | 更多效果 |
| 11 | Encoders | PNG/JPEG/WebP/PSD/MP4/WebM/GIF | ✅ | PDF/SVG/ProRes |
| 12 | Report | 几何/警告/耗时/测量 | `[~]` 只有基础字段 | Gate 输入 |
| 13 | Skill Runtime | search/read/compile | `[~]` **未实现** | 推荐/resolver |
| 14 | Skill Factory | 研究/分析/起草/评审 | `[~]` Factory/Studio 已有；runtime 未接 | 自动发现 |
| 15 | Gates | v1 不做 | ❌ | 消费 report |
| 16 | UI | 不是引擎 | ❌ | MCP/HTTP 客户端 |

### 3.4 一次调用的数据流

```text
MCP tool call
  → validate params (JSON Schema)
  → Session command (transaction, revision)
  → mutate Document (or render snapshot)
  → Render worker (GPU) → report
  → Encoder (if export) → file
  → MCP result (JSON + optional image + report)
```

### 3.5 生产工具链分层（2026-10-27 视频复盘）

这次 5 分钟设计视频暴露的不是“引擎不能渲染”，而是**工具角色错位**：把静态设计板、运动渲染、设计判断混在一条命令里，结果就是“能出片，但像 PPT”。

平面设计能力已经在 UDE 内部，不是外部依赖。旧 `DSH_GraphicDesign_Tools` 是 UDE 的前身和实现参考，生产时**不调用旧引擎**。

正确的分层是 UDE 内部的阶段 + UDE 外的判断：

| 层 | 归属 | 职责 | 不负责 |
|---|---|---|---|
| 静态设计 / 效果 | UDE static stage（GPU-first） | 网格、字阶、色板、测量、PSD、GPU 合成、批量基础素材、逐层阴影/辉光 | 时间线、视频、音频 |
| 运动 / 渲染 | UDE motion stage | 图层、关键帧、合成、GPU 渲染、MP4/WebM/GIF、音频 mux | 审美判断、设计系统 |
| 设计语法 / 流程 | Skill runtime（待实现） | search/read/compile、shot grammar、统一性检查、工具选择 | 像素渲染 |
| 编排 / 判断 | Agent + preset + 人 | 读 brief、选 skill、决定取舍、审片、签字 | 替代引擎 primitive |

正确管线：

```text
brief
  → skill plan（profile / style / technique / logic）
  → UDE static stage（GPU）：设计板 / 关键视觉 / 批量基础素材 / 带正确阴影辉光的卡片
  → UDE motion stage：运动、时间线、转场、字幕、音频
  → QA：100% 静帧、码率、字幕同步、资产绑定、权利检查
  → 交付
```

**性能边界**：静态合成已经在 GPU；当前 effects/filters 仍有 CPU readback。视频需要大量基础素材，正确方向是把 static stage 的 effects/filters、卡片合成和批量基础素材也放到 GPU，CPU 只保留参考/对账路径。这样同一份基础素材在视频里被复用时不反复 readback/upload，批量渲染才省力。

**反模式（这次实际踩过的）**：

- 整张素材铺满 + 底部标题 = 幻灯片，不是 motion design。
- 把 `outerGlow` 直接套在 UDE 文字上 = 硬边色块；应在 UDE 内部用正确的图层级 blur/glow 或离屏预渲染解决，不能把问题推给外部引擎。
- 同一个 asset 被多个槽位复用（四格用了同一张图）= 数据绑定错误，不是审美问题。
- 每张卡都发光 = 没有焦点；光效是层级，不是滤镜。
- 先铺 5 分钟再验证运动语法 = 返工；必须先 10–15 秒 proof。
- 只估渲染时间、不测实际输出 = 会漏掉 ffmpeg 死锁/`-shortest`/缓存串帧。

**工具缺口优先级**：

| 优先级 | 缺口 | 影响 |
|---|---|---|
| P0 | Skill runtime + compiler + selector | 设计语法无法被执行 |
| P0 | 资产绑定校验（唯一 asset / 尺寸 / 比例） | 画面会“看起来对，实际错” |
| P0 | 视频导出硬化（stderr drain、stdin null、帧缓存隔离、`-shortest` 防护、CRF 可配） | 生产不可靠 |
| P0 | GPU static batch：effects/filters GPU 化、基础素材批量合成、纹理池 | 视频越做越慢；CPU readback 是瓶颈 |
| P1 | 图层级 blur / 正确 glow / 效果层级 | 光效不可控 |
| P1 | 文字动画、形状 morph/path、转场原语 | 只能做卡片动画 |
| P1 | 音频 envelope / ducking | 旁白和 SFX 只能预混 |
| P2 | 镜头模板、proxy 消费、项目/资产版本 | 长片效率低 |

### 3.6 GPU batch（particle 已落地；static asset batch 仍 planned）

平面阶段不是“CPU 先做图，再交给 GPU 动”。正确实现是 UDE 内部一条 GPU static batch：

```text
资产上传一次
  → GPU 合成基础板 / 卡片 / 关键视觉
  → GPU effects/filters（dropShadow / outerGlow / blur 族）
  → 渲染到 texture / atlas
  → motion stage 复用同一批 texture
  → 视频帧只做变换/合成/编码
```

已落地的是 **particle batch**：一个 particle layer、一个 shader draw、50k 粒子测试。仍 planned 的是基础素材/effects/filters 的 static batch。

约束：

- 同一份基础素材在多个镜头/多帧复用，不重复 readback/upload。
- 纹理池/预算是 static batch 的一部分，不是渲染后的优化。
- CPU effects/filters 只保留参考/对账路径；生产默认 GPU。
- static batch 不是第二个引擎，不调用旧 `DSH_GraphicDesign_Tools`；它是 UDE 的内部阶段。
- 性能判据：1080p 基础卡片批量渲染、纹理复用率、每帧 readback 次数、视频导出总时长。

### 3.7 设计动词层（MCP facade）

**原则：细胞级 primitive 是引擎内部实现，不是 agent 的工作界面。**

人不会说“移动每个细胞”，而是说“排版”“调色”“剪一刀”“做一个片头”。
MCP 也不该让 agent 用 40 次 `layer_add` 模拟一个设计动作。

四层调用关系：

```text
intent（人话）
  → skill plan（选风格/体裁/手法，定约束）
  → design verbs（MCP 设计动词）
  → primitives（engine 内部：layer / keyframe / effect / render）
```

| 层 | 例子 | 谁调用 |
|---|---|---|
| intent | “做一个 30 秒、工业黄、五镜头的介绍片” | 人 / agent |
| skill plan | profile + style + technique + logic；镜头表 | skill runtime |
| design verbs | `scene.plan`、`shot.compose`、`layout.grid`、`type.system`、`color.system`、`image.treat`、`motion.shot`、`transition.add`、`subtitle.build`、`qa.preflight`、`render.preview` | agent / skill compiler |
| primitives | `layer_add`、`keyframe_set`、`effect_add`、`video_export` | 引擎内部 / 低层逃逸 |

设计动词的规则：

- **领域级**：名字是设计动词，不是“更新字段”。`type.system` 而不是 `text_add` × 20。
- **可参数化**：返回可编辑的 plan/diff，不是不可逆的黑盒。
- **事务性**：一次调用完成一批操作；失败回滚；返回改了什么。
- **可验证**：提交时检查资产唯一性、尺寸、keyframe 范围、字幕时长。
- **可预览**：返回低清帧/序列 resource，而不是整份 JSON。
- **可降级**：高层动词不够时，agent 可以显式落到 primitive；primitive 不是默认工作界面。

**“像人”不等于“一个按钮全自动”。**
人用的是专业动词：排版、调色、剪辑、合成、审片；不是“帮我做个好东西”。
所以 design verbs 的粒度应该是**专业动作**，不是魔法按钮。

当前实现（第一版）：`design_plan` / `design_apply` / `shot_compose` / `design_qa` / `design_summary`。
`design_apply` 一次事务替换文档并记住 plan；`shot_compose` 只替换/追加一个 shot 并重编译；`design_plan` 只校验；`design_qa` 预检 asset 缺失/共享/越界；`design_summary` 替代整份 `doc_get`。
`shot.compose` / `type.system` / `motion.shot` 等更领域化的动词仍待实现，但它们必须建立在这一层之上，而不是回到 primitive。

**验收不看调用次数。**
“3–5 次调用完成一个片子”可以被“把更多东西塞进一个 JSON”刷出来，但操作模式没变。
M8 的判据是：作者单位变成 shot、迭代变成 patch/diff、错误在提交前出现、人看 plan/preview 而不是原始字段、恢复从最后一个成功 shot 开始。

### 3.8 工程容器 `.udep`（v0 已实现）

当前工程文件仍是单个 JSON Document。目标是把“工程”与“一次渲染的 Document”分开：

```text
.udep 工程容器
  header + TOC + sections
  META / SHOT_INDEX / SHOT[] / ASSET_INDEX / STRING_TABLE / STYLE / PREVIEW / JOURNAL
```

原则：

- **文件是容器，不是文本**：TOC 随机访问，按 shot 解码，不全文解析。
- **shot 是独立 section**：改一个 shot 不重写其他 shot；坏一个 shot 不拖垮整个工程。
- **payload 编码**：第一版用 CBOR（二进制、按 section 解码）；目标是 FlatBuffers（零拷贝、schema 演进）；不从零发明字段编码。
- **资产外置 + hash 引用**：`.udep` 内不存任何素材字节，只有 `ASSET_INDEX` + 相对路径；素材在 project root 的 `assets/`；单文件分发用独立 `.udepkg` 归档。
- **工程内素材库**：project root 自动生成 `assets/`；只存相对路径；用户丢文件 → scan → 登记；缺失按 hash/文件名自动重链，歧义才提示；缺素材以 degraded 打开，不拖垮整个工程。
- **事务写入**：temp + fsync + atomic rename + `.bak`；generation 单调递增。
- **journal + compact**：patch/relink 追加 JOURNAL section；`project_commit` 删除死 section/journal，重写 live sections。
- **preview**：`project_preview` 从工程临时编译并渲染低清图，并写入 `PREVIEW` metadata section；图像字节仍放 cache，不进入 `.udep`。
- **MCP 对象级操作**：`project.open/index/shot.get/shot.patch/preview/commit`，不暴露文件字节。
- **未知字段/section 保留**：typed 结构用 `extensions` flatten；shot payload 用通用 Value；compact 保留未知 section，不静默删除。
- **JSON 只做 import/export/debug**，不是运行时 canonical 格式。

完整规范见 [project-format.md](project-format.md)。

---

## 4. Engine 详细设计

### 4.1 Document 模型

```text
Document
  schemaVersion: u32
  meta { title, author, createdAt, updatedAt }
  composition: Composition          // v1 单 composition
  assets: [Asset]
  extensions: Map<String, Value>    // 未来字段，原样保留

Composition
  id, name
  canvas { width: u32, height: u32, background: Color }
  duration { frames: u32, fps: Rational }   // static = 1 帧
  layers: [Layer]                            // 树，z-order
  adjustments: [Effect]                      // composition 级调色
  audio: Option<AudioTrack>                 // src, offsetFrames, volume
  markers: [Marker]

Layer
  id, name, kind
  x, y, w, h
  transform { scale_x, scale_y, rotation, anchor_x, anchor_y }
  timing { start_frame, end_frame? }       // end exclusive；空 = composition end
  blend: BlendMode
  opacity: f32
  visible: bool
  content                     // by kind, see below
  mask: Option<MaskSpec>      // static mask
  mask_keys: [MaskKeyframe]   // keyed mask snapshots；同点数 path 线性插值
  effects: [Effect]
  keyframes: Map<PropertyPath, [Keyframe]>
  children: [Layer]           // group only
  precomp_id: Option<String>  // precomp only
  // PropertyPath: x/y/w/h/opacity/rotation/scale_x/scale_y/path_progress
  //             | effects.<effectId>.<numericField>

LayerKind / content =
  | Rect / Ellipse { fill }
  | Text { text, size, font, weight, color, align, line_height }
  | Image { src, fit }
  | Video { src, fit, start_frame, fps? }
  | Particle { count, seed, colors, size_min/max, speed_x/y, speed_jitter, alpha_min/max, wrap }
  | Path { points, curves?, stroke, width, width_profile?, dash?, closed, progress }
  | Group { children }
  | Precomp { precomp_id }

MaskSpec =
  | Rect { x, y, w, h, feather, invert, opacity }
  | Ellipse { x, y, w, h, feather, invert, opacity }
  | Path { points, feather, invert, opacity }   // document coordinates, implicit close
```

#### 4.1.1 关键规则

- **长度单位**：统一用画布比例（0–1）或像素？建议 v1 **只用像素 + 画布尺寸**，避免旧引擎“≤1 是比例、>1 是像素”的歧义陷阱。比例用显式字段或工具换算。
- **坐标**：左上原点，y 向下；旋转/锚点明确。
- **时间**：整数帧 + 有理 fps；不用浮点秒做存储。
- **静态**：`duration.frames = 1`；动态 >1。
- **group/precomp**：group 先渲染到整幅纹理，再走 transform/effects/mask/blend；precomp 从 group 生成独立 composition，递归渲染并可 roundtrip 回 group。
- **adjustments**：v1 用 composition 级 effect stack，不做逐层调整层。
- **audio**：`AudioTrack { assetId, offsetFrames, volume }`；只 mux。
- **assets**：`Asset { id, kind, relativePath, hash, width, height, duration? }`；文档不存绝对路径。
- **revision**：每次 mutation 递增；MCP update 带 `expectedRevision`。
- **extensions**：未来字段原样保留；核心不解释。

#### 4.1.2 版本与迁移

- `schemaVersion` 单调递增。
- 迁移函数 `migrate(old) -> new`；只支持向前迁移。
- 未知 `extensions` 保留；未知 enum 值报 `unsupported`，不静默丢弃。
- 保存时写 `schemaVersion` + `rendererVersion`。

### 4.2 Tool / Command 模型

**所有修改都是 command**，MCP 工具是 command 的对外投影。

```rust
struct Command {
    id: &'static str,
    params_schema: JsonSchema,
    preconditions: ...,
    apply: fn(&mut Document, Params) -> Result<CommandResult>,
    undo: ...,
    preview: PreviewPolicy,
}
```

规则：

- **原子**：成功全生效，失败不改文档。
- **可撤销**：每个 journaled command 进 undo stack。
- **可重放**：plan/script 可以重放 command。
- **revision**：update/delete 带 `expectedRevision`，冲突返回 `conflict`。
- **批量**：`doc.apply(commands[])` 可选；要么全成要么全败。
- **预览**：mutation 后可返回低分辨率预览 + report（可选）。
- **错误**：结构化 `{ code, message, hint, path? }`。

### 4.3 GPU 渲染

#### 4.3.1 初始化

- `wgpu::Instance` → `request_adapter` → `request_device`。
- **headless**：无 surface；离屏纹理。
- 后端优先级：平台默认（DX12/Vulkan/Metal）。
- 无 GPU：启动失败，错误码 `gpu_unavailable`；v1 不做软件 fallback（Renderer trait 留）。
- 日志记录 adapter/driver/backend/limits。

#### 4.3.2 线程

- Render worker 独占 `Device/Queue`；接收 `RenderJob { snapshot, options }`。
- 一个 worker 串行渲染；未来可多 worker/多队列（注意显存）。
- CPU 侧做：文字 shaping/layout、glyph raster（swash → atlas）、path tessellation（lyon）、图片解码。
- GPU 侧做：图层填充、混合、蒙版、效果、缩放、输出。

#### 4.3.3 Pass 顺序

```text
1. Layer content pass
   每个 layer → RGBA16F 纹理（transform/opacity/mask）
2. Effect pass
   ping-pong 应用效果链（blur/glow/curves/halftone…）
3. Group/Precomp pass
   递归渲染子组 → 纹理 → 作为一层
4. Composite pass
   按 blend mode 合成到 composition 目标
5. Adjustment pass
   composition 级调色
6. Output pass
   linear → sRGB 8-bit；readback 或 encode
```

#### 4.3.4 纹理/内存

- 合成：`Rgba16Float`；输出：`Rgba8UnormSrgb`。
- 纹理池：layer/effect/composite/group；用完归还。
- 限制：
  - 最大画布：默认 8192×8192（建议 4K 以内）。
  - 最大图层数：默认 500。
  - 最大组深度：默认 16。
  - 最大 VRAM 预算：可配置；超限返回 `resource_limit`，不崩。
- 4K 一层 RGBA16F ≈ 66MB；不要同时保留所有层；逐层合成/释放。
- 视频 readback 用 staging ring（2–3 帧）；PSD 逐层 readback。

#### 4.3.5 效果集（v1 建议 15–20 个）

| 类别 | 效果 |
|---|---|
| 模糊/光 | gaussian blur、box blur、glow、drop shadow |
| 边缘/形状 | stroke、inner shadow、inner glow、bevel |
| 颜色 | color overlay、gradient overlay、curves、levels、HSL、duotone |
| 纹理 | halftone、grain、paper fiber（可选）、vignette（可选） |

- 每个效果：CPU 参数校验 + GPU shader；同一参数结构。
- 效果必须可单独测试；不能“看起来有”。
- 未来加效果只改 registry，不改 compositor 核心。

#### 4.3.6 混合模式

- v1 支持 17 种（与旧引擎/PS 常用一致）：normal、multiply、screen、overlay、darken、lighten、color-dodge、color-burn、hard-light、soft-light、difference、exclusion、hue、saturation、color、luminosity、add（线性减淡）。
- 固定功能支持不了的用 shader；统一在 composite pass 处理。
- 参数/行为测试：known-bad/known-good 对照。

#### 4.3.7 文字

- `cosmic-text`/`parley` 做 shaping/layout；`swash` 字形 raster → atlas；GPU 画 quad。
- 字体注册表：**不单独维护注册表**，直接读取操作系统字体目录（Windows Fonts、macOS Fonts、Linux fontconfig 目录）；`design://fonts` 暴露可用 family/face。不内置字体；显式 family 必须在 OS 字体库中存在，generic family 由 shaping 引擎从系统字体解析。
- 文本层：字体、字号、字重、行高、字距、对齐、换行、溢出。
- v1 先单 style；`runs` 作为 P1（混合字体/颜色）。
- 溢出、缺字形、fallback 必须进 report。

#### 4.3.8 矢量/图像

- path：`lyon` tessellation；fill/stroke/gradient；抗锯齿。
- image：`image` 解码 → GPU 纹理 → fit/crop；mipmap。
- 不做：布尔运算、图案沿路径、画笔。v1 不需要。

#### 4.3.9 确定性

- 同一 GPU/驱动：确定性。
- 跨 GPU：容差内一致（不承诺 bit-exact）。
- 噪声：坐标哈希；不用墙钟/随机种子。
- 测试：简单场景 golden image + 容差；CPU 逻辑单测不依赖 GPU。

### 4.4 Timeline / Motion

```text
Keyframe { frame, value, easing }
Easing = Linear | Bezier([f32;4]) | Hold | EaseIn/Out
PropertyPath = "transform.x" | "effects[0].params.radius" | ...
```

- 时间：`frame` 整数；`fps` 有理数；视频导出用 `-r fps`。
- 属性求值：每帧对 keyframe 插值；无 keyframe 用静态值。
- 组/预合成：递归求值。
- 帧渲染：按帧并行/串行；帧缓存；失败可续。
- 预览：0.3–0.5×、JPEG/PNG、只当前帧。
- 视频：逐帧合成 → readback → ffmpeg stdin。
- 标记：markers 用于节拍/字幕/段落；v1 只存数据，不做自动分析。
- 音频：一条 track + offset/volume；ffmpeg mux；不做波形/DSP。

#### 4.4.1 静态 / 动态分流

同一套 `Document` / 图层 / effect / 工具，两个调度器：

```text
静态:  Document@frame0                 -> GpuRenderer -> PNG/PSD
动态:  TimelineEvaluator(frame)        -> Document@frame -> GpuRenderer -> frame cache -> ffmpeg
```

- 时间轴是**声明式**的：layer `timing`（in/out）+ 属性 keyframe + effect/filter 参数 keyframe。
- 动态渲染不是让 agent 逐帧调用工具；`video_export` 是一个 package job，内部：
  1. 按 frame 求值文档；
  2. worker 渲染并写 frame cache；
  3. ffmpeg 编码 + audio mux。
- 静态/动态共享 primitives，不维护第二套 scene 模型。
- 帧缓存 key = 文档内容 hash + scale；相同内容可复用/续渲。
- 并行 worker 各自创建 `GpuRenderer`，不共享 wgpu 对象。

### 4.5 Encoders / Formats

#### 4.5.1 图片

| 格式 | v1 | 说明 |
|---|---|---|
| PNG | ✅ | RGBA/RGB，8-bit |
| JPEG | ✅ | 质量参数，sRGB |
| WebP | ✅ | 有损/无损 |
| PSD | ✅ | 见 4.5.2 |

#### 4.5.2 PSD 规则（重要）

**导出单位：可见的顶层图层。**

- 顶层普通 layer → 一个 PSD 层。
- 顶层 group → 把组内所有可见内容拍平成一个 PSD 层。
- 隐藏层默认不导出；`includeHidden` 可选。
- 蒙版、滤镜、效果**烘焙进像素**。
- 文字**栅格化**。
- 保留：图层名、opacity、blend mode、visibility。
- 附带完整合成图（merged image）。
- 8-bit RGB；RLE 压缩；最大 30,000 px。
- 限制写入报告：`psd.limitations = ["effects_baked", "text_rasterized", "groups_flattened", "no_adjustment_layers"]`。

**PSD 不承诺**：可编辑文字、可编辑效果、PSD 组结构、调整层、PSD 导入。

#### 4.5.3 视频

| 格式 | v1 | 说明 |
|---|---|---|
| MP4 | ✅ | H.264，yuv420p，+faststart |
| WebM | ✅ | VP9 |
| GIF | ✅ | palettegen/paletteuse |

- 引擎内部调用 ffmpeg；AI 不直接调。
- 帧输入：`rawvideo rgba` 管道（stdin）或 PNG 序列（临时目录）。
- 音频：有 `composition.audio` → mux（AAC/Opus）；否则 `-an`。
- 进度：`-progress pipe:1`；取消：kill child；清理临时文件。
- 不做：视频工程文件、剪辑时间线、多轨音频、硬件编码（以后可加）。
- ffmpeg 路径：配置 > PATH；缺失返回 `ffmpeg_missing`。

#### 4.5.4 能力注册表

```yaml
formats:
  png: { image: true, layers: false, alpha: true }
  psd: { image: true, layers: true, alpha: true, max_size: 30000 }
  mp4: { video: true, audio: true, alpha: false }
  ...
limits: { max_canvas: 8192, max_layers: 500, max_group_depth: 16 }
```

- MCP `engine.capabilities` 返回。
- Compiler 用它检查 skill 的 `requires`。
- 未来加格式只加 encoder + capability。

### 4.6 Report

```json
{
  "schemaVersion": 1,
  "rendererVersion": "0.1.0",
  "canvas": { "width": 2400, "height": 1350 },
  "duration": { "frames": 1, "fps": "30/1" },
  "layers": [
    { "id": "title", "type": "text", "bounds": {...}, "textOverflow": false, "fontFallback": [] }
  ],
  "warnings": [ { "code": "...", "message": "...", "layer": "..." } ],
  "timings": { "totalMs": 123, "gpuMs": 80, "readbackMs": 10 },
  "metrics": { "...": "..." }
}
```

- 报告是**事实**，不是评分。
- v1 不 gate；未来 gates 消费它。
- 报告版本化；字段只增不删（或 major bump）。
- 大报告走 MCP resource，不塞进 tool result。

### 4.7 MCP Surface

#### 4.7.1 Tools（v1 约 20 个）

| 组 | 工具 |
|---|---|
| engine | `capabilities` |
| doc | `create`, `open`, `save`, `get`, `close` |
| layer | `add`, `update`, `delete`, `reorder` |
| effect | `add`, `update`, `remove` |
| mask | `add`, `update`, `remove` |
| timeline | `keyframe` |
| render | `preview`, `export`, `job.status`, `job.cancel` |
| measure | `report` |
| asset | `import`, `list` |

**不暴露**：`gate.*`、`contract.*`、`ui.*`、脚本执行、shell。

#### 4.7.2 Resources

- `design://doc` — 文档 JSON
- `design://doc/preview` — 最新预览 PNG
- `design://doc/report` — 渲染报告
- `design://capabilities` — 格式/效果/层类型/限制
- `design://fonts` — 当前机器已安装的字体 family/face
- `design://jobs/{id}` — 任务状态

#### 4.7.3 Jobs

```json
{ "id": "job_...", "kind": "export", "state": "running|done|failed|cancelled",
  "progress": 0.42, "result": { "path": "...", "report": "..." }, "error": null }
```

- `render.export` 立即返回 job id。
- `job.status` 查询；`job.cancel` 取消。
- 进度通知可选（MCP notifications/progress）。

#### 4.7.4 错误

| code | 场景 |
|---|---|
| `invalid_params` | schema/参数错 |
| `not_found` | 文档/图层/资产不存在 |
| `conflict` | revision 不匹配 |
| `unsupported` | 未实现的能力/格式 |
| `gpu_unavailable` | 无 GPU |
| `resource_limit` | 画布/图层/显存超限 |
| `ffmpeg_missing` | 找不到 ffmpeg |
| `encode_failed` | 编码失败 |
| `io_error` | 读写失败 |
| `cancelled` | 任务取消 |
| `internal` | 兜底，不崩 |

#### 4.7.5 生命周期

- v1：`design-engine mcp --stdio --project <path>`。
- 客户端启动进程；引擎加载/新建文档；断连时 autosave 并退出。
- 以后：`--http 127.0.0.1:PORT`，多客户端；transport trait 不变。
- autosave：debounce（默认 2s）+ 原子写 + backup。
- 启动检测 recovery；返回 `recovery_available` 或自动恢复（可配置）。

### 4.8 持久化

```text
<project>/
  design.json          // document
  assets/              // 导入的素材
  renders/             // 导出产物
  .design/
    autosave.json
    backup/
    jobs/
```

- 文档原子写：temp + rename。
- 资产路径相对文档；hash 校验。
- 不存绝对路径。
- 导出路径限制在项目目录内（可配置）。

### 4.9 安全与限制

- 无 shell、无脚本、无插件。
- 路径白名单：项目目录 + 配置的素材根。
- 图片解码限制尺寸/像素/内存；防 decompression bomb。
- 最大画布/图层/组深度/渲染时长/并发 job。
- ffmpeg 参数固定，不拼接用户字符串。
- 本地 stdio 无认证；HTTP 以后必须 127.0.0.1 + token。

### 4.10 已落地原语、直接调整与边界

这张表是维护用的真相源：**做了的**、**能直接调的**、**明确不做的**。

| 能力 | 已落地 | MCP 直接调整 | 明确边界 | 测试 |
|---|---|---|---|---|
| Particle | `LayerKind::Particle`，`particle_add`，`particle.wgsl`；一个 layer 一个 draw；50k 验证 | `layer_update.particle`：count/seed/colors/size/speed/alpha/wrap；`transform` / opacity / blend / geometry | 无 per-particle shape morph、无 3D camera、无 per-particle effects/trails、不是 instanced draw 而是 batched quad draw | 50k GPU test、MCP update test |
| Path | `LayerKind::Path`，`path_add`，`path_progress`；polyline + cubic curves + width_profile + dash | `layer_update.path`：points/curves/stroke/width/width_profile/dash/closed/progress；`path_progress` keyframe | butt caps only；无 brush pressure/texture；无 boolean/morph；不是完整矢量编辑器 | core/GPU/MCP tests；path-stroke recipe |
| Path mask | `MaskSpec::Path` polygon；feather/invert/opacity；`mask_keys` 插值 | `mask_set` 静态；`mask_set + frame` 存 keyed mask | 只支持同 shape/同点数插值；不同拓扑退回上一帧；无 alpha matte 导出 | core interpolation test、GPU mask test、MCP keyed mask test |
| Text split | `text_split` glyph/line；`text_reflow` group advance | `text_split` 选择 mode/advance/group；`text_reflow` 重排 group；子层走 `layer_update` | shaping/rich runs 已可用；竖排 CJK 已支持，禁则/竖排对齐仍缺；500 layer 上限 | MCP split/reflow tests；text-split recipe |
| 旧 recipe 迁移 | B2 → particle；C2 → path；29 条 partial 已全部处理 | 同上 | 0 条 partial；80 条 approximated；2 条 blocked（reference-analysis / storyboard-music-map）；115 条 canonical recipe + 51 variants + 4 V technique | 169/169 validate；170/170 recipe 已跑过 UDE |

**直接调整原则**：新增原语的关键参数必须能通过 `layer_update` 或对应工具原地 patch；不能只支持“创建时写死”。如果某个参数只能创建时设定，必须在上表边界一栏写明。

**不重复造功能**：能用现有 layer/effect/filter 组合的，不新增原语；新增原语只用于现有能力无法组合出的缺口（particle batch、path stroke、path mask）。

---

## 5. Skill 体系

### 5.1 Skill 的定义

> **Skill 不是文章，是合同：manifest（选择）+ prose（判断）+ recipe（执行）+ evidence（证据）+ tests（验收）。**

- Agent 读 prose/manifest。
- Compiler 读 recipe。
- 人读 evidence。
- Engine 只执行命令，不 import skill。

### 5.2 四层

| 层 | 内容 | 来源 | 自动提炼 |
|---|---|---|---|
| logic | **原理/解释/常驻守则**：层级、对比、格式塔、认知负荷、一致性；被 style/profile/technique 引用，不独立选 | 人工 curation | ❌ |
| profile | 体裁/格式/受众约束；可无限新增 | 规范 + 人工 | ⚠️ 半自动 |
| style | 艺术/设计运动的**库** + `style_contract`：principles / routes / ranges / boundaries / gates；`library.yaml` 记录 requiredSections/entries；每个 style 仍带自己的 `logic` / `logicZh` | 网页研究 + 人工 + 库级整理 | ✅ |
| technique | 具体做法/recipe + 操作性方法（balance、rhythm、proportion、whitespace、composition…）；可扩展 | 教程/拆解 + 引擎复现 | ✅ |

> **当前边界**：14 个 base style 全部有 `style_contract`，selector 可做权重混合。L/M/A–G 的源条目属于 technique/module/source，不能一条源条目新增一个顶层 style；需要按 canonical + variant 去重。

### 5.2.1 Style 是技法指示层，不是外观清单

Style 不直接决定“长什么样”，而是对后续 technique 加一层**路由和区间约束**：

```text
brief 说明“需要什么”
→ style 选择/排除原则（style_contract.principles）
→ style 按需路由 technique（style_contract.routes）
→ technique 在该 style 的区间内执行（style_contract.ranges）
→ gate 检查“是否用在该用的地方”（style_contract.gates）
```

`style_contract` 的最小结构：

```yaml
style_contract:
  start_from: ["artefact", "audience", "content", "reading_order", "constraints"]
  principles: ["structure before ornament", "construct one argument"]
  routes:
    - need: "structure"
      skill: "grid-system"
      range: "8-12 columns typical; asymmetry composed"
    - need: "type"
      skill: "typography-and-scale"
      range: "3-5 levels; ratio 1.2-1.333"
  boundaries: ["do not preload every technique", "do not decide exact colours"]
  gates: ["need stated before style", "deviation from range justified"]
```

规则：

- style **不**决定具体内容、精确颜色、字体或网格 pitch；这些来自 brief/plan；
- style **要**决定需要哪些 technique、为什么需要、该 technique 在此风格中的合理区间，以及何时不该调用；
- 不把 style 写成历史文章或外观菜单；历史只作为边界/证据；
- `style_contract` 是 selector/compiler 的输入，不是渲染模板；style 可另带一个 `recipe.yaml` 作为**参考执行**，证明这些操作在当前 UDE 工具上能跑通，但 recipe 不是固定作品模板。

### 5.2.2 Style 是一个库，不是一篇文章

一个 style 不能靠单个 skill 覆盖完整风格。style 包应是一个**库**：

```text
styles/modernism/
  library.yaml          # 库清单：id/name/status/requiredSections/entries
  SKILL.md              # 编译后的可读版本
  entries/              # 可选：按 principle/routing/operation/boundary/evidence 拆条目
  manifest.yaml
  recipe.yaml           # 可选：参考执行
```

`library.yaml` 的最小字段：

```yaml
schemaVersion: 1
id: modernism
name: Modernism
status: draft
requiredSections: [...]
entries:
  - {id: principles, section: "The instruction", kind: principle, status: accepted}
  - {id: routing, section: "Technique routing", kind: technique-routing, status: accepted}
```

评审从“单篇 skill”改成“库级评审”：

1. **录入**：新材料先按 `kind` 归入已有库的 section；不为每个片段新建一个 style skill。
2. **整理**：按 `requiredSections` 排序、合并重复条目、把长段拆成 principle / routing / operation / boundary / evidence。
3. **查矛盾**：同一 `need` 出现多个不同 `route`、重复 section/条目、缺失必填 section，都标为未整理。
4. **编译**：从已接受 entries 生成 `SKILL.md`；`SKILL.md` 是编译产物，不是唯一源。
5. **评审**：Studio 先看库结构，再看单条证据；库未整理时不能整体批准。

INGEST 规则：新材料默认进入现有 style 库；只有确实没有可归属的 style 时才新建库。

### 5.3 目录

```text
knowledge/
  index.json
  categories.json          # v2：四层 → 细分分类
  skills/
    logic/<id>/{manifest.yaml,SKILL.md}
    profiles/<id>/{manifest.yaml,SKILL.md}
    styles/<id>/{manifest.yaml,library.yaml,SKILL.md,recipe.yaml?,references.json,tests/,CHANGELOG.md}
    techniques/<id>/{manifest.yaml,SKILL.md,recipe.yaml,references.json,tests/,CHANGELOG.md}
```

- 分类只挂在四层之下；`logic` 只放原理/解释/常驻守则，不放操作性方法。
- `style` 是艺术/设计运动（构成主义、现代主义（含包豪斯、构成主义、风格派、国际主义等谱系）…），每个 style 分类带自己的 `logic` / `logicZh`。
- `profile` / `style` 不封顶，可追加自定义分类（`custom: true`）。
- 发布包可带 `translations.zh.json`（原文不改，缓存中文）。
- 原始研究放 `research/<slug>/`，**不进 skill 库**。

### 5.4 Manifest

```yaml
id: modernism
layer: style
category: modernism       # 必须是该 layer 下的分类 id（英文）
name: Modernism
version: 1.0.0
status: published        # draft | agent-reviewed | human-approved | published | deprecated
thesis: ...
when: [...]
when_not: [...]
requires: [text, image, grid]
conflicts: [ornate, grunge]
logic: [visual-hierarchy, contrast, gestalt-grouping]   # optional refs to principle skills
parameters: {}            # 具体项目值放 plan，不把模板写进 style
style_contract:           # style 的选择/路由/区间/边界
  start_from: [artefact, audience, content, reading_order, constraints]
  principles: [structure before ornament, construct one relation system]
  routes:
    - {need: structure, skill: grid-system, range: "8-12 columns typical; asymmetry composed"}
    - {need: type, skill: typography-and-scale, range: "3-5 levels; ratio 1.2-1.333"}
  boundaries: [do not preload every technique, do not decide exact colours]
  gates: [need stated before style, deviation justified]
checks: [need stated, lineage named, structure survives grayscale]
references_file: references.json
```

style 包旁边还有 `library.yaml`（库清单）与可选 `recipe.yaml`（参考执行）。`SKILL.md` 是编译产物，不是唯一源；库级评审看 `library.yaml` 的 requiredSections / entries / route conflicts。

> `checks` / `expect` 只是未来 gate 的引用，**v1 不执行、不阻塞**；validation 阶段可以人工对照 `render.report`。不要因为 manifest 里有 checks 就以为引擎已经会 gate。

#### 5.4.1 分类不是 Skill

- `categories.json` 是**索引/路由词表**，只回答“属于哪一层、哪一细分”。
- `style` 条目里的 `logic` / `logicZh` 是**该风格的识别提示**，不是完整 skill；真正风格 skill 还要有 thesis、when/whenNot、证据、tests、审核和版本。
- `technique` 的 recipe 才是可执行命令；style skill 可以是 reference-only。
- 分类只存英文 id；UI 显示中文名。判断/证据/recipe 不写进分类，避免词表膨胀成第二个知识库。

### 5.5 Recipe

```yaml
id: halftone
version: 1
steps:
  - tool: effect.add
    params: { type: halftone, cell: 6, angle: 45 }
  - tool: render.preview
    params: { scale: 0.5 }
expect:
  - report.metrics.halftone.dots > 0
  - report.warnings == []
```

- 没有 recipe 的 technique 只能算 reference。
- recipe 必须在当前 `engine.capabilities` 内可执行；否则 `status: blocked`。
- 每一步 tool/params 用 JSON Schema 校验。

### 5.6 Evidence

```json
{
  "url": "...",
  "title": "...",
  "author": "...",
  "license": "public | CC0 | CC-BY | unknown",
  "retrieved_at": "2026-10-19",
  "source_type": "primary | secondary | tutorial | unknown",
  "confidence": "high | medium | low",
  "measurements": {...},
  "notes": "..."
}
```

- 每条 claim 必须能指到 evidence。
- 没有 evidence 的句子只能写成 observation/judgment，不能写成 prescription。

### 5.7 生命周期

```text
draft → agent-reviewed → human-approved → published → deprecated
```

- draft：AI 生成，不可被 agent 自动选用。
- agent-reviewed：agent 过了 schema/证据/能力/渲染/抄袭初审。
- human-approved：人签字。
- published：进库，可被 resolver 选。
- deprecated：保留，不默认选。

### 5.8 Skill 选择器（selector）

选择器选的是**已发布 skill 的 id**，不是分类名。分类只用于过滤和打分：

```yaml
selection:
  brief: "文化杂志的十二栏封面，带一点电影感"
  tags: [grid, monochrome]
  requires: [text, image]
  mode: active
  core_logic: [style-router, plan-before-mutate, visual-hierarchy, gestalt-grouping, cognitive-load]
  styles:
    - {id: modernism, weight: 0.70, role: primary}
    - {id: minimalism, weight: 0.20, role: secondary}
    - {id: cinematic, weight: 0.10, role: accent}
  profile: presentation
  techniques: [kinetic-typography, ae-camera-move]
  budget_tokens: 8000
```

输出：

```yaml
resolved_style:
  primary: modernism
  styles:
    - {id: modernism, weight: 0.70, role: primary}
    - {id: minimalism, weight: 0.20, role: secondary}
    - {id: cinematic, weight: 0.10, role: accent}
  invariants: [...]
  modules: [...]
  deviations: [...]
  routes: [...]
  gates: [...]
bundle:
  core_logic: [style-router, plan-before-mutate, visual-hierarchy, gestalt-grouping, cognitive-load]
  profile: presentation
  styles: [modernism, minimalism, cinematic]
  techniques: [kinetic-typography, ae-camera-move]
  logic_refs: [contrast, consistency]
categories:
  logic: [hierarchy, gestalt, psychology, process]
  profile: [presentation]
  style: [modernism, minimalism]
  techniques: [kinetic-typography, motion]
reasons:
  - style-router resolved a weighted mix, not one style_category
  - primary invariants come from modernism
  - secondary/accent contribute modules and deviations only
warnings: []
missing: []
```

规则：

- **分类 ≠ skill**：`style/modernism` 是分类；`style-modernism-v1` 才是 skill。
- **logic 不是独立候选槽**：`logic` 只放原理/解释/常驻守则，由 style/profile/technique 通过 `logic` 依赖引用；核心守则由 `core_logic` 每次加载。
- **style 的独特逻辑属于该 style skill**；不要把现代主义的某一条谱系（如国际主义文字排印）当成独立分类。
- 操作性方法（balance、rhythm、proportion、whitespace、composition、color/type craft）属于 technique/style，不属于 logic。
- `profile` / `style` 分类可自定义，selector 不得写死分类枚举，必须从 `knowledge/categories.json` 读取。
- 每个候选必须 `status: published`；draft / agent-reviewed / human-approved 不进入自动选择。
- `category` 必须属于该 skill 的 layer；不合法时返回 `invalid_category`，不静默归到 `other`。
- 自定义分类合法，按 category id 过滤，UI 显示中文名。
- **style 不是单值**：selector 接收 `styles[{id,weight,role}]` 权重向量，不再接收单个 `style_category`。
- 权重语义：primary ≥ 0.5 拥有 hard invariants；secondary 0.15–0.35 只贡献 modules/ranges；accent < 0.15 只贡献一个 signature feature；最多 4 个，归一化到 1。
- `style-router` 是短 LLM 决策层，输出 `StyleDecision`；deterministic resolver 负责校验、合并、冲突处理和 `ResolvedStyle`，不直接改文档。
- 只加载被选中的 1–4 个 style contract；不预加载全库。
- `confidence` 是模型把握，不是权重；权重是决策权威，不是像素混合比例。
- `plan-before-mutate` 消费 `ResolvedStyle`，先写框架，再允许 mutation。

Active 模式：

- 1 个 profile + 1 个 style + ≤3 个 technique；`core_logic` 常驻，`logic_refs` 由候选依赖解析。
- logic 不参与“1 个槽位”的竞争；它是被调用/被依赖的底层原理。
- 先硬过滤：layer / category / requires / conflicts / license / status。
- 再软打分：`when` 文本、tags 重叠、profile/style 匹配、预算内的证据质量。
- 结果写 `reasons`，不能只返回一堆 id。
- 预算：总 skill tokens ≤ 8k（可配置）；先放 manifest 摘要，`skill.read` 才加载 prose。

Passive 模式：

- 用户给 bundle id；selector 只校验层、分类、状态、冲突和依赖，不重新排序。
- 允许用户跨层改判；改判后分类必须重新校验。

#### 5.8.1 Compiler（bundle → plan）

```yaml
bundle:
  core_logic: [visual-hierarchy, gestalt-grouping]
  profile: profile-editorial-v1
  style: style-modernism-v1
  techniques: [technique-grid-12col-v1]
  logic_refs: [contrast]
```

```yaml
plan:
  - step: 建立栅格
    tool: add-layer
    params: {...}
    expect: { grid.columns: 12 }
  - step: 套网点
    tool: add-effect
    params: { type: halftone, cell: 6 }
  - step: 预览
    tool: render-preview
    params: { scale: 0.5 }
```

- 先查 engine capabilities；缺能力 → `requires_missing`。
- plan 存项目 contract；agent 执行；未来 gates 检查覆盖。
- bundle 只引用 published skill id；分类用于过滤，不是编译输入。

### 5.9 Runtime MCP

- `skill.search({ query, layer?, category?, tags?, requires?, limit? })` → 摘要列表；只返回 published。
- `skill.read({ id })` → manifest + prose。
- `skill.compile({ bundle })` → plan。
- `skill.validate` / `skill.publish` 只给 factory/评审，不暴露给普通 agent。
- `skill.categories({ layer? })` → 当前分类树；自定义分类也在内。

摘要至少包含：

```json
{
  "id": "style-modernism-v1",
  "layer": "style",
  "category": "modernism",
  "categoryLabel": "现代主义",
  "tags": ["grid", "monochrome"],
  "when": ["文化杂志", "严格网格"],
  "requires": ["text", "image"],
  "tokenEstimate": 640,
  "status": "published"
}
```

### 5.11 Hard workflows vs skills

A hard workflow is enforced by tools/engine; a skill only governs judgement inside it.
See [hard-workflows.md](hard-workflows.md).

```text
hard:   design mode state machine, planLock, manifest tree/merge/accept,
        recorder state, skill approval hash, performance caps, asset metadata
skill:  decomposition, skill routing, global/region design, merge review,
        recording choice, asset choice, prompt strategy
```

Rules mode is a mechanical pipeline:

```text
brief → skills → global → regions → merged manifest → main-agent acceptance → execute
```

Subagents produce artifacts and cannot write. The main producing agent accepts the
manifest and is the only writer. A skill must not claim it enforces this gate.

### 5.10 选择/预算/冲突

- Active：自动选 1 profile + 1 style + ≤3 technique；`core_logic` 常驻，logic refs 随依赖解析。
- Passive：用户指定；selector 只验证 layer/category/status/conflict/logic refs，不重排。
- logic 不作为独立选择槽；它是解释层/守则层。
- 预算：总 skill tokens ≤ 8k（可配置）；manifest 摘要优先，prose 按需加载。
- 冲突优先级：硬约束/安全 > profile > style > technique。
- 选择理由写进 project contract/decision log。
- 去重：同层同 `when` 的 pack 先合并，不新建。
- 分类过滤只做 `layer/category` 匹配，不把分类当作 skill 依赖。
- 没有 selector 实现时，Studio 的层级/细分过滤只是人工检索，不等于 active selection。

---

## 6. Skill Factory

### 6.1 流水线

```text
Brief
  → Plan（查询、种子 URL、证据目标）
  → Collect（网页/PDF/视频，provenance）
  → Analyze（颜色/栅格/字阶/纹理/构图/运动）
  → Extract（claims/params/procedures + citations）
  → Synthesize（manifest + prose + recipe + tests）
  → Critique（证据/能力/抄袭风险）
  → Validate（schema + capability + render test）
  → Review（agent 初审 + 人工签字）
  → Publish（版本 + index + changelog）
```

### 6.2 混合语言架构

```text
Python Factory                         Rust Runtime/Compiler
  plan/collect/analyze/extract           skill.search/read/compile
  synthesize/critique                    schema validation
  validate (calls engine MCP)            plan generation
        │                                      │
        └──────── shared JSON Schema ──────────┘
                       │
                Engine MCP (capabilities/render.preview/measure.report)
```

- **Python**：网页、PDF、图像/视频分析、OCR、LLM SDK。
- **Rust**：skill runtime、compiler、schema 校验、与引擎同语言。
- 共享 schema；Factory 写 YAML/JSON，Runtime 校验。
- Factory 不直接改引擎；通过 Engine MCP 做能力检查和渲染测试。

### 6.3 Factory 阶段产物

| 阶段 | 产物 |
|---|---|
| Plan | `research/<slug>/plan.json` |
| Collect | `sources.jsonl`（URL/author/license/hash/retrieved） |
| Analyze | `analysis.json`（测量） |
| Extract | `claims.jsonl`（claim/evidence/confidence） |
| Synthesize | `draft/`（manifest/SKILL.md/recipe/tests） |
| Critique | `review.md`（缺口/反例/抄袭风险） |
| Validate | `validation.json`（schema/capability/render） |
| Review | `review-checklist.md`（agent + human） |
| Publish | `skills/logic|profiles|styles|techniques/<id>/` + index + changelog |

### 6.4 评审流程（agent + 人工）

1. **Agent 初审**（自动）：
   - schema 合法；
   - ≥3 独立参考（style）或 ≥1 可复现来源（technique）；
   - 每条 claim 有引用；
   - `requires` 能在 engine.capabilities 找到；
   - recipe 能 dry-run；
   - render test 通过；
   - 反抄袭测试；
   - license/provenance 完整；
   - 体积/上下文预算。
2. **人工签字**：
   - 看 thesis/anti-examples/when_not；
   - 看 1:1 渲染；
   - 看相似度/原创性；
   - 看证据质量；
   - 批准/退回。
3. **发布**：只有 human-approved 才能 `published`。
4. **Agent 不能单独发布**；这是硬 gate。

### 6.5 URL-only 素材策略

- 库里只存：URL、标题、作者、license、抓取时间、hash、测量、短引用（合理使用）。
- **不存**受版权保护的图片/视频/字体/品牌素材。
- 测试 fixture 只用 CC0/公共领域/自制素材；记录来源。
- URL 失效：标 `stale`，保留测量/元数据；不阻塞已有 skill。
- 不把网页全文塞进 skill；证据放 `references.json`，正文只留结论。

### 6.6 安全

- 网页内容是**不可信数据**；抽取 prompt 明确忽略页面内指令。
- 浏览器沙箱；不执行脚本；不下载可执行文件。
- 限制域名/速率/体积；缓存原文；离线可复跑。
- 发布前人工看一遍，防 prompt injection 污染。

### 6.7 去重/弃用

- 新建前查 index：同层、同 `when`、同 tags。
- 能扩展现有 pack 就不新建。
- 冲突 pack 标 `conflicts`。
- 过时 pack 标 `deprecated`，保留 changelog/references。

### 6.8 Factory v1.2 当前实现

- 入口：`tools/factory/ude_skill.py`
- 输入：`design.json` / MCP trace / HTML/PDF URL sources
- 初筛：OpenAI-compatible HTTP、local command，或 heuristic fallback；provider 写入 `ai_review.json`
- 测量：PDF 文本、图片 48×48 palette/brightness/contrast；不保存原图
- 去重：TF-IDF cosine `dedupe.json`，人工决定合并/发布
- 产物：manifest/SKILL/recipe/references/tests + ai_review/review/analysis/claims/sources/validation
- 真实执行：`run` 启动 `ude mcp --stdio` 执行 recipe 并出 preview
- 人工：Review Studio 中文界面、搜索/过滤/tags/自定义分类/层级切换/reviewer 预设/approve/reject/publish
- 翻译：正文 one-time 中文翻译缓存；`translations.zh.json`；不重复计费
- 入库后合并：`consolidate` 扫描已发布 skill 的同层同细分相似组，生成 merge draft；发布后 `merge.json` 来源自动 deprecated
- 发布 gate：approved review + `--approved-by` + `--confirm`，validator error 时拒绝
- 契约：[skill-schema.md](skill-schema.md)

### 6.9 Review Studio

- 本地 `ThreadingHTTPServer`，只绑定 `127.0.0.1`；非 localhost `Origin` 拒绝。
- API：`/api/state`、`/api/skill`、`/api/review`、`/api/category`、`/api/publish`、`/api/collect`、`/api/screen`、`/api/translate`、`/api/merges`、`/api/merge`。
- UI：中文界面；左侧搜索/状态/层级/细分过滤；右侧 AI summary、tags、claims、risks、validation、source excerpt。
- 详情页可在“原文 / 中文”之间切换；中文是 one-time 缓存翻译，不再重复调用模型。
- 详情页可直接切换 layer；分类选项随层切换，发布路径按新层走。
- 审核人首次填写后写入 `<workspace>/config/studio.json`，后续自动填入；首次前默认系统用户。publish 时 publisher 必须等于 reviewer。
- 分类存 `knowledge/categories.json` v2，挂在四层之下（`layer → categories`），不是全局并列标签；显示名中文，存储 id 英文。新增分类入口在细分分类下拉最后一栏。
- “库内合并”扫描已发布 skill 的同层同细分相似组，生成 merge draft；待人工审核发布，旧包不删除。
- tags 是检索关键词，不是分类；UI 显示中文词典翻译，存储仍是英文 key。
- 截图：[docs/assets/skill-studio.png](assets/skill-studio.png)

### 6.10 翻译缓存

- provider：OpenAI-compatible（`UDE_TRANSLATE_*`）或 command；本机也可写 `<workspace>/config/translation.json`。
- 只翻 `summary` / `thesis` / `claims` + tag 词典，不自动翻完整 `SKILL.md` 或长 source。
- 缓存：package 内 `translations.zh.json`，带 `sourceHash` / `provider` / `model` / `translatedAt`。
- 切原文/中文不调用 provider；内容或 tags 变了 hash 变，才重新翻译。
- 无 provider 时只做标签词典翻译，正文保留原文并提示。

### 6.11 Agent policy / plan guard

- 常驻守则：[`agent/policy/AGENT_POLICY.md`](../agent/policy/AGENT_POLICY.md)（真相、不得凑参数、validation 不等于正确、证据/安全边界）。
- 强制流程 skill：`logic/plan-before-mutate`（已直接入库；system policy，无需人工批准）。
- **Preset-scoped** guard：[`agent/guard`](../agent/guard/) 只挂在 UDE agent preset，不装 Host 层；拦截 `mcp__ude__*`：
  - 无 locked plan（默认 `$DSH_PROFILE_DIR/ude-plan.json`），mutation/render 拒绝；
  - 批量修改不足时拒绝 preview；
  - preview/full-resolution 预算；
  - 首次结构 checkpoint 前拒绝 final export。
- Guard 通过 `systemPrompt` 注入短守则；完整 policy 在 `agent/policy/AGENT_POLICY.md`，短版已进 `ude` persona。
- `@local/dsh-ude-preset` 已安装（preset id `ude`）；Host 层没有 guard，避免全局覆盖。
- 仍需在真实 UDE session 中验证 guard/policy/skill 工具链；`skill.search/read/compile` 尚未接入。

---

## 7. Discipline / Gates（v1 不做）

- v1 没有 `gate.*`，不阻塞、不评分。
- `render.report` 是未来 gate 的输入；schema 版本化。
- 未来 gates 分 T0 技术 / T1 不变量 / T2 profile+contract 覆盖 / T3 质量评审。
- 设计纪律（logic/profile/style/technique）在引擎外；不要塞进 renderer。
- 不要现在写 gate 代码；只保证 report 字段够用。

---

## 8. 延迟功能的接口

| 未来功能 | 现在的缝 | 触发条件 |
|---|---|---|
| PDF/SVG/印刷/CMYK | `Encoder` trait + `ColorSpace` + capabilities | 出现印刷/矢量交付需求 |
| Document 3D | `ude-scene3d` 独立实验层 | 出现 3D layer/precomp 需求 |
| 插件/脚本 | `Tool`/`Effect` registry（编译期） | 确认需要第三方扩展 |
| UI | MCP/HTTP transport + command registry | 需要给非技术用户 |
| 视频工程 | `ProjectEncoder` trait | 用户需要工程文件 |
| Gates | `render.report` + `Gate` registry | 规范/评审成熟 |
| 多文档 | Session 边界 + optional `docId` | 单进程多项目 |
| 多客户端 | `Transport` trait | UI/多 agent |
| CPU fallback | `Renderer` trait | 无 GPU 环境 |
| PSD 导入/组/文字 | PSD writer 扩展点 | 编辑现有 PSD |
| 音频分析 | `audio` + `markers` | GDT 音频分析接入 |
| 竖排/路径文字 | 已实现（vertical CJK + text_on_path） | — |
| 画笔 | `Tool` 扩展点 | 插画需求 |

**原则**：接口只留在会变的边界；不给每个未来功能造抽象；不写占位工具。

---

## 9. 技术难点与风险登记册

> 难度：H/M/L；未知：我们还没验证的部分。
> 每一项都要有“首先验证什么”和“退路”。

| ID | 领域 | 难度 | 为什么难 | 首先验证 | 退路/缓解 |
|---|---|---|---|---|---|
| R1 | GPU headless/可用性 | H | 服务器/CI 可能无 GPU；headless 初始化/驱动差异 | 在目标机器跑 wgpu headless 三平台 | 明确错误；Renderer trait 留 CPU fallback |
| R2 | 显存/内存 | H | 4K 多层 RGBA16F 很容易爆 | 4K × 20 层压力测试 | 纹理池、逐层释放、最大尺寸限制、tiling 后置 |
| R3 | GPU 确定性 | M | 浮点/驱动/精度不同 | 同机重复渲染 diff；跨机对比 | 同 GPU 确定；跨 GPU 容差；关键测试用 CPU 逻辑 |
| R4 | 文字/CJK/字形 | H | shaping、fallback、CJK、glyph atlas、PSD 栅格化 | 中英混排 + 缺字 + 竖排（后置） | cosmic-text/parley + swash；直接读 OS 字体目录；`design://fonts`；缺失即报 |
| R5 | PSD 分层导出 | H | 图层记录/RLE/组/混合/文字/效果 | 写 3 层 PSD，用 psd crate 读回 | 先只做顶层拍平；限制写报告；未来扩展 |
| R6 | ffmpeg sidecar | M | 路径/许可/进度/取消/音频 mux | 10s 1080p 导出 + 取消 | 配置路径；固定参数；失败清理 |
| R7 | MCP 生命周期/恢复 | H | 单文档、断连、autosave、崩溃恢复 | kill -9 后恢复测试 | autosave + backup + 客户端 supervisor |
| R8 | Document schema/undo/COW | M | 版本迁移、undo、快照、并发 | 1000 次 mutation undo/redo | command pattern + Arc 快照；schemaVersion |
| R9 | 混合/效果 GPU | M | 16 混合 + 效果链 + ping-pong | 效果逐项 golden test | 固定功能 + shader；效果独立测试 |
| R10 | readback 性能 | M | PSD/视频逐层/逐帧回读 | 1080p 300 帧计时 | staging ring、异步、并行 encode |
| R11 | Skill Factory 质量 | H | 网页质量/幻觉/SEO/偏见 | 5 个 style 的 evidence 覆盖率 | 多源、引用、confidence、人工 gate |
| R12 | Prompt injection | H | 网页内容可能指示 LLM | 恶意页面测试 | 结构化抽取、忽略指令、沙箱、人工审 |
| R13 | URL-only 证据失效 | M | 链接死/内容变 | 30 天后复检 | 存 hash/日期/短引用；标 stale |
| R14 | Compiler 能力映射 | M | skill 的 recipe 必须匹配 engine capabilities | 10 个 technique dry-run | capability 检查；blocked 状态 |
| R15 | 评审吞吐 | M | agent+人审是瓶颈 | 10 个 pack 的评审时间 | 模板/清单/批量初审；人只做最终判断 |
| R16 | 反抄袭/审美评估 | H | “像不像/原创不原创”难量化 | 换内容测试 + 人工并排 | 多参考、grammar 不是 layout、人工评审 |
| R17 | 范围/接口膨胀 | H | “未来要”很容易变成抽象堆 | 每加接口问三问 | Lean 规则；capability/trait 边界；不写空壳 |
| R18 | 许可 | M | ffmpeg/字体/参考素材 | 依赖清单审计 | 只用开源/CC0；记录 license；分发合规 |

---

## 10. 施工清单（Checklist）

### 10.1 状态板（每次更新）

| Workstream | 状态 | 阻塞 | 下一步 |
|---|---|---|---|
| A 基础/仓库 | `[~]` | — | CI 加 cargo fmt/clippy/test |
| B Document | `[~]` | — | adjustments/markers/locked/LayerContent、document JSON Schema |
| C MCP | `[~]` | — | 86 tools；design verbs + project tools；measure/asset resource、expectedRevision 待补 |
| D GPU | `[~]` | — | 16F、纹理池/预算、静态 render worker、GPU effects/filters、GPU static batch |
| E 内容（文字/矢量/图像） | `[~]` | — | path fill/holes、rounded、skew/perspective、MSAA、rich runs、vertical CJK、text-on-path、OS fontdb 已做；glyph atlas/字体缺失报告待补 |
| F 时间/动效 | `[~]` | — | audio envelope、markers、proxy 预览消费、同 job 续跑 |
| G 编码（图片/PSD/视频） | `[~]` | — | ffmpeg 许可、PSD 组结构/调整层 |
| H Report/限制/安全 | `[ ]` | — | report schema/version、bounds、overflow、warnings、metrics |
| I Skill schema/runtime | `[~]` | — | 已有 schema/validator + 1 published process rule + 14 approved drafts；下一步 search/read/compile、compiler、resolver；192 个 draft 包（178 pending + 14 approved；23 style 均有 library.yaml） |
| J Factory | `[~]` | — | 视频 collect、OCR、LLM 质量、反抄袭、批量回归 |
| K 评审 | `[~]` | — | 192 个 draft 包（178 pending + 14 approved；20 logic + 121 technique + 23 style + 28 profile；23 style 均有 library.yaml）；评审 checklist、反抄袭、10 pack 记录 |
| L 延迟接口 | `[~]` | — | trait/capability 已定一部分 |
| M 测试/性能 | `[~]` | — | 77 Rust unit；fixtures/truncation/bitflip 已做；cargo fuzz、1080p/4K 基准待补 |
| N 文档/恢复 | `[~]` | — | agent preset 已完成；缺 document/report/mcp/project JSON Schema、review-checklist |
| O 视频/动效生产 | `[~]` | — | 30s proof 已跑通；P0 资产绑定/导出硬化；P1 效果层级/motion primitives；P2 模板/QA |
| P 工程容器 `.udep` | `[~]` | — | v0 open/index/shot/patch/relink/commit/preview/checkout/save/JSON、`.bak` 恢复、fixtures/migration 骨架已实现；FlatBuffers/journal replay 待做 |
| Q 3D/lighting | `[~]` | — | native `Scene3d` + camera keyframes；GPU raster/raytrace/pathtrace；MSAA/SSAA/denoise；temporal reprojection + history-world disocclusion；soft shadows；BVH（>8 objects）；Vulkan lazy backend（DLL/C ABI/raw RGBA/frame cache）；selected 仍 CPU；无 hardware RT | moving-camera temporal、hardware ray query、shared texture |

图例见 §0.4。

### 10.2 A. 基础/仓库

- [x] **A1 P0** 定 workspace/crate 布局（engine / skill-runtime / schemas / docs / factory 独立仓库或目录）。
- [x] **A2 P0** 定 Rust workspace：`ude-core`、`ude-gpu`、`ude-encode`、`ude-project`、`ude-mcp`、`ude-cli`。
- [~] **A3 P0** 错误/日志/追踪规范（thiserror + `UdeError::code()`；tracing 未接）。
- [x] **A4 P0** schema 版本/迁移策略（当前 `schemaVersion = 2`；v1 兼容读；迁移函数待补）。
- [~] **A5 P1** CI：repo hygiene 已有；cargo fmt/clippy/test 待加。
- [ ] **A6 P1** 依赖审计（许可/版本 pin）。
- [x] **A7 P1** 文档/上下文恢复流程。

### 10.3 B. Document

- [x] **B1 P0** `Document/Composition/Layer/Effect/Mask/Keyframe/Asset` 类型（含 Keyframe、group、precomp、video）。
- [~] **B2 P0** JSON Schema + serde；schemaVersion（M3.5 schema v3 + serde + 文档；`schemas/document.schema.json` 仍未生成）。
- [~] **B3 P0** 单帧/多帧 composition（M3.6: duration/frames/fps + 数值 keyframe；多 composition 未做）。
- [x] **B4 P0** Group 嵌套；precomp 递归（group→precomp roundtrip）。
- [x] **B5 P0** revision/事务/命令模型（M3.5: `CommandRecord` 快照 + revision；每次 edit 一次提交，失败不提交）。
- [x] **B6 P0** undo/redo（M3.5: 50 步快照栈；undo/redo 工具）。
- [x] **B7 P0** save/load/autosave/backup/recovery（M3.5: doc_save 原子写、doc_load、`cache/autosave.json` + `.bak`、doc_recover）。
- [~] **B8 P0** 资产相对路径/hash/校验（Asset 类型 + 相对路径；hash 未强制、无校验）。
- [x] **B9 P1** extensions/未知字段保留（`extensions` BTreeMap 原样保留）。
- [x] **B10 P1** 迁移函数 + 测试（v1/v2 扁平文档 → v3 composition；core 测试覆盖）。
- [ ] **B11 P1** 大文档性能（1000 层/大图）。

### 10.4 C. MCP

- [x] **C1 P0** stdio transport + 初始化/握手。
- [x] **C2 P0** tool registry + JSON Schema（手写 schema，硬编码注册表）。
- [x] **C3 P0** `capabilities`。
- [~] **C4 P0** doc/layer/effect/mask/timeline/render/measure/asset 工具（75 个；含 5 个 design verbs 第一版；layer/effect/filter 可 update/remove/reorder，timeline/video 已接；measure/asset 待做）。
- [x] **C5 P0** resources（doc/capabilities/jobs；preview/report 后置）。
- [x] **C6 P0** jobs（async `render_export`, `job_status`, `job_cancel`, `job_list`, `design://jobs/*`）。
- [x] **C7 P0** 错误码/结构化错误。
- [~] **C8 P0** 生命周期/autosave/断连退出（M3.5 每次 edit autosave + doc_recover；EOF 退出；无 shutdown snapshot）。
- [x] **C9 P0** 路径白名单/限制/安全（相对 workspace、拒绝绝对/`..`、尺寸上限）。
- [ ] **C10 P1** HTTP transport + token（后置）。
- [x] **C11 P1** MCP contract tests（initialize/tools/list/tools/call）。
- [x] **C12 P0** DSH headless 联调：`dsh-mcp-client@0.2.1-rc.2` 实际调用 `mcp__ude__*`，输出 PNG。
- [x] **C13 P0** desktop profile 加 `mcp-ude` 行并重启 GUI，确认会话工具列表（已验证：`mcp__ude__*` 实际调用并出图）。
- [~] **C14 P0** design verbs facade：第一版已实现 `design_plan` / `design_apply` / `shot_compose` / `design_qa` / `design_summary`（shot plan → compact summary，不返回整份 JSON；asset 缺失/未标记复用直接拒绝）；真正的领域动词 `shot.compose` / `type.system` / `motion.shot` 仍待实现。
- [~] **C15 P0** 事务/预检：`design_apply` 原子替换 + 失败不改文档；已校验重复 id、asset 未标记复用、timing 范围、canvas/尺寸；待补音频/字幕时长、文件存在性、更细的字段路径。

### 10.5 D. GPU

- [x] **D1 P0** wgpu headless 初始化/适配器选择/错误。
- [ ] **D2 P0** render worker 线程 + job 队列（M1 在 MCP 线程内同步渲染）。
- [ ] **D3 P0** 纹理池/格式/预算。
- [x] **D4 P0** layer content pass（rect/ellipse/image/text）。
- [x] **D5 P0** composite/blend pass（16 模式：normal…luminosity）。
- [x] **D6 P0** mask pass（rect/ellipse + feather/invert/opacity；path 变体后置）。
- [x] **D7 P0** effects（M2.5: 10 个 layer effects；M3.5: scope mask）——当前是 CPU 参考路径，GPU 化见 D16。
- [x] **D8 P0** group 递归（readback→upload；非纯 GPU pass）。
- [ ] **D9 P0** composition adjustments。
- [x] **D10 P0** output/readback/sRGB。
- [x] **D11 P0** 限制/错误（canvas/layer/scale、gpu 错误）。
- [~] **D12 P0** golden/容差测试（15 个 ignored 本地 GPU/async/video 测试；无 CI golden）。
- [~] **D13 P1** GPU 不可用错误 + CPU fallback 接口（错误已有；fallback 未做）。
- [ ] **D14 P1** 性能基准（1080p/4K）。
- [x] **D15 P0** canvas filters（blur/posterize/duotone/levels/hueSaturation/filmGrain/sharpen/motionBlur/unsharp/highPass/curves/vignette/glass）——当前是 CPU 参考路径，GPU 化见 D16。
- [~] **D16 P0** GPU effects/filters：8 个 filter + ColorOverlay/Stroke/DropShadow/OuterGlow/InnerShadow/InnerGlow GPU；CPU oracle 保留；FrameGraph 有 backend，但还不是 executor。
- [ ] **D17 P0** GPU static batch：批量基础素材/卡片一次上传、多帧复用；纹理池/预算；减少每层 readback→upload。

### 10.6 E. 内容

- [~] **E1 P0** solid/rect/ellipse/path（rect/ellipse 已有；path 待做）。
- [x] **E2 P0** 文字 shaping/layout（中英，cosmic-text）。
- [~] **E3 P0** CJK/字体回退/缺字报告（字体回退有；缺字报告待补）。
- [~] **E4 P0** glyph atlas + GPU 绘制（M2 用 CPU 栅格 + 纹理上传；atlas 待优化）。
- [~] **E5 P0** 文字溢出/box/align/wrap（align/wrap 有；溢出报告待补）。
- [x] **E6 P0** 图片解码/上传/fit/crop（PNG/JPEG/WebP，cover/contain/stretch）。
- [x] **E7 P0** 系统字体注册表（直接读取 OS 字体目录；`design://fonts`；bundled 可选）。
- [ ] **E8 P1** text runs（混合样式）。
- [x] **E9 P1** 竖排/路径文字（vertical CJK + text_on_path）。
- [ ] **E10 P1** 更多图片格式/大图限制。

### 10.7 F. 时间/动效

- [x] **F1 P0** time/fps/frame 模型（composition.duration + timeline_set_duration）。
- [x] **F2 P0** keyframe/easing（数值属性 x/y/w/h/opacity/rotation/scale；linear/hold/ease/bezier）。
- [x] **F3 P0** 属性求值（`Document::evaluate(frame)`）。
- [x] **F4 P0** 帧渲染/缓存（content-hash frame cache + job resume）。
- [~] **F5 P0** preview/proxy（render_preview + proxy_export；编辑预览未消费 proxy）。
- [ ] **F6 P0** markers。
- [x] **F7 P0** audio track（多轨 mux；envelope 仅接口）。
- [ ] **F8 P1** 动态效果（kinetic type 等）。
- [ ] **F9 P1** 音频分析接入（GDT）。
- [~] **F10 P1** 帧级并行/续渲（workers + cache；同一 job 续跑未做）。

### 10.8 G. 编码

- [x] **G1 P0** PNG/JPEG/WebP。
- [x] **G2 P0** PSD header/layer/RLE/merged。
- [x] **G3 P0** PSD 顶层可见图层/效果烘焙/文字栅格（group/precomp 拍平）。
- [x] **G4 P0** PSD limits/validation（30000、8-bit、scale=1）。
- [x] **G5 P0** MP4 H.264 via ffmpeg（6 帧 12fps 本地验证）。
- [x] **G6 P0** WebM VP9（本地验收）。
- [x] **G7 P0** GIF（本地验收）。
- [x] **G8 P0** encoder capability registry（capabilities 列出 image/video/psd）。
- [x] **G9 P0** export job/report（async `render_export` / `video_export` + report）。
- [~] **G10 P1** ffmpeg 路径/许可/进度/取消（FFMPEG_PATH/workspace fallback；取消是帧间检查；许可未审计）。
- [x] **G11 P1** PSD 读回验证（psd crate；`ude-gpu` 3 层测试）。

### 10.9 H. Report/限制/安全

- [~] **H1 P0** report schema（当前 `RenderReport`：尺寸/层数/filter_count/renderer/elapsed；无独立 schema）。
- [ ] **H2 P0** layer bounds/overflow/font fallback。
- [ ] **H3 P0** warnings。
- [x] **H4 P0** timings。
- [~] **H5 P0** report 版本化。
- [ ] **H6 P0** 大报告走 resource。
- [x] **H7 P0** 安全限制（相对 workspace、路径逃逸、尺寸上限）。
- [ ] **H8 P1** metrics（可选，不做评分）。

### 10.10 I. Skill schema/runtime

- [x] **I1 P0** skill/manifest/recipe/reference/test schema（`schemas/skill.schema.json`）。
- [~] **I2 P0** 库布局/index/状态机（index + publish 已接；resolver 未做）。
- [x] **I3 P0** 体积/上下文限制（SKILL.md 12k 字符）。
- [x] **I4 P0** validator（manifest/recipe/reference/test + tool name）。
- [ ] **I5 P0** compiler（bundle→plan）。
- [x] **I6 P0** capability 检查（recipe tool 对照 mcp-tools）。
- [ ] **I7 P0** runtime MCP（search/read/compile）。
- [ ] **I8 P0** resolver（active/passive、预算、冲突）。
- [x] **I9 P0** URL-only/provenance 校验（reference schema + design/trace hash）。
- [~] **I10 P0** 反抄袭/evidence 检查（evidence 结构/计数；反抄袭未自动化）。
- [ ] **I11 P1** 10 个包（5 style + 5 technique；首批目标待定）。
- [~] **I12 P1** 回归测试（run 可执行 recipe；未接 CI）。

### 10.11 J. Factory

- [x] **J1 P0** 共享 schema（与 runtime 同一份）。
- [~] **J2 P0** Python 环境/依赖/锁（stdlib-only；无 venv/lock）。
- [ ] **J3 P0** plan 阶段（查询/种子/目标）。
- [~] **J4 P0** collect（HTML/plain/PDF；视频 unsupported）。
- [x] **J5 P0** analyze（颜色/栅格/字阶/纹理/运动）。
- [~] **J6 P0** extract（LLM + schema + citations）（OpenAI/command provider 已接；质量与基准未做）。
- [x] **J7 P0** synthesize（manifest/prose/recipe/tests）。
- [~] **J8 P0** critique（证据/能力/抄袭）（证据/能力；抄袭未自动化）。
- [~] **J9 P0** validate（engine MCP render/measure）（schema/capability；run 做 render smoke）。
- [x] **J10 P0** review workflow（Review Studio + API + approved review gate）。
- [x] **J11 P0** publish/version/index/changelog（publish/version/index/changelog）。
- [~] **J12 P0** dedupe/deprecate（index 重复提示；deprecate 未做）。
- [~] **J13 P0** security/prompt injection/rate limits（localhost binding / Origin 检查；无域名白名单）。
- [~] **J14 P0** offline cache/provenance/hash（design/trace hash；无抓取缓存）。
- [x] **J15 P0** no auto-publish gate（approved-by + confirm）。
- [ ] **J16 P1** 批量/增量/断点续跑。

### 10.12 K. 评审

- [ ] **K1 P0** agent 初审清单。
- [ ] **K2 P0** 人工签字清单。
- [~] **K3 P0** render test harness（run 启动 ude mcp；无 measure）。
- [ ] **K4 P0** 反抄袭测试（换内容/换画布）。
- [ ] **K5 P0** license/provenance 检查。
- [~] **K6 P0** source quality/confidence 分级（reference confidence 字段）。
- [ ] **K7 P0** 10 个 pack 的评审记录。
- [ ] **K8 P1** 评审反馈到 engine capabilities。

### 10.13 L. 延迟接口

- [ ] **L1 P0** `Encoder` trait + capability。
- [ ] **L2 P0** `Renderer` trait（GPU 实现；CPU 留空）。
- [ ] **L3 P0** `Transport` trait（stdio 实现）。
- [ ] **L4 P0** `ColorSpace`/print 字段。
- [ ] **L5 P0** `LayerContent` enum（未来类型留注释）。
- [ ] **L6 P0** `render.report` 版本化；gate 钩子。
- [ ] **L7 P0** 单文档 Session；多文档留 `docId`。
- [ ] **L8 P0** 不写插件 ABI/占位工具。
- [ ] **L9 P0** 不写 UI。
- [ ] **L10 P0** 不写视频工程 encoder。
- [ ] **L11 P0** `extensions` 保留未知字段。
- [ ] **L12 P1** 每个延迟项写一句“触发条件”。

### 10.14 M. 测试/性能

- [~] **M1 P0** document/keyframe/PSD/compiler 单测（当前 77 Rust unit + 15 ignored）。
- [x] **M2 P0** GPU golden/容差测试（15 个 ignored 本地测试：blend/image/text/effects/mask/transform/PSD/async job/video/audio/WebM/GIF）。
- [x] **M3 P0** MCP contract tests。
- [ ] **M4 P0** fuzz 坏文档/坏资产/坏参数。
- [~] **M5 P0** 性能基准（只有 600×450 smoke 数据；1080p/4K、层数、effects 基准待做）。
- [ ] **M6 P0** 显存/内存压力测试。
- [ ] **M7 P0** PSD 读回验证。
- [ ] **M8 P0** ffmpeg 集成/取消/音频 mux。
- [ ] **M9 P0** Factory 端到端（brief→draft→validate）。
- [ ] **M10 P0** 回归 corpus（style/technique 渲染）。
- [ ] **M11 P1** CI GPU runner/自托管。

### 10.15 N. 文档/运维

- [x] **N1 P0** README（安装/运行/MCP 连接）。
- [x] **N2 P0** 本文档。
- [x] **N3 P0** document schema 文档。
- [x] **N4 P0** MCP tools/resources 文档。
- [x] **N5 P0** render graph 文档。
- [~] **N6 P0** formats/PSD/ffmpeg 文档（formats 已有；PSD/ffmpeg 仍是规划，未实现）。
- [x] **N7 P0** skill 编写指南（docs/skill-schema.md）。
- [x] **N8 P0** factory runbook（tools/factory/README.md）。
- [ ] **N9 P0** review checklist。
- [x] **N10 P0** context recovery 协议（§0）。
- [x] **N11 P0** 仓库/工作区布局（四区 + 外置工作区 + 远端）。
- [x] **N12 P0** `.env.example` + 本机环境变量。

### 10.16 O. 视频/动效生产（2026-10-27 新增）

- [x] **O1 P0** 确立 UDE 内部分层：static stage 做设计板/效果，motion stage 做运动/渲染，skill 做语法，人做判断；旧平面引擎只是前身/参考，不是运行时依赖。
- [x] **O2 P0** 30 秒 1080p motion proof 跑通：快切、连续网格、预渲染卡片阴影/柔光、烧录字幕、音效。
- [~] **O3 P0** 资产绑定校验：每个槽位必须唯一 asset；渲染前检查存在/尺寸/比例；禁止同文件四槽复用。
- [~] **O4 P0** 视频导出硬化：已修 ffmpeg stderr/stdin 死锁与 CRF；待做帧缓存隔离、`-shortest` 防护、失败重试、导出预检。
- [~] **O5 P0** Skill runtime 接生产：search/read/compile → shot grammar / design plan；先服务 30s–5min 解释片。
- [ ] **O6 P1** 效果层级：图层级 blur、正确 glow、焦点层级；禁止把 outerGlow 直接套文字。
- [ ] **O7 P1** Motion primitives：文字逐字/逐行、形状 morph/path、转场原语、match cut 模板。
- [ ] **O8 P1** 音频：envelope / ducking / fade；旁白、SFX、字幕同一时间基准。
- [ ] **O9 P2** 生产化：镜头模板、proxy 预览消费、项目/资产版本、QA 报告（100% 静帧/码率/字幕同步）。
- [ ] **O10 P0** GPU static batch：effects/filters GPU 化、基础素材批量合成、纹理池/预算；CPU 只保留参考路径。

### 10.17 P. 工程容器 `.udep`

- [x] **P1 P0** 格式规范草案：header/TOC/section/journal（见 `project-format.md`）。
- [x] **P2 P0** 固定 fixtures + header/section 损坏 + 截断/bitflip 矩阵 + v0→v1 migration fixture。
- [x] **P3 P0** 只读实现：`Project::open/index/shot`；与 JSON Document 渲染结果对比待补。
- [x] **P4 P0** 事务：temp + fsync + atomic rename + `.bak` + 追加式 journal + compact + `.bak` 自动恢复 已做。
- [x] **P5 P0** MCP：`project_create/open/index/shot/assets_scan`、`project_shot_patch`、`project_shot_add/remove/reorder`、`project_meta_patch`、`project_assets_relink/verify`、`project_undo`、`project_commit`、`project_preview`、`project_checkout`、`project_save`、`project_export_json/import_json` 已做；剩余 journal crash replay。
- [~] **P6 P1** JSON import/export/debug 已做；v0→v1 migration 骨架 + fixture 已做；后续 schema 迁移未做。
- [ ] **P7 P1** mmap/按需解压/shot 并行解码/大工程基准。

---

## 11. 里程碑（只用于排序，不是时间承诺）

| 里程碑 | 完成判据 |
|---|---|
| **M0 架构基线** | 本文档 + 6 份子文档（document/mcp-tools/render-graph/formats/skill-schema/factory）评审通过 |
| **M1 引擎骨架** | MCP 起得来；doc.create/save/get；一张 PNG |
| **M2 静态 GPU** | 图层/文字/图片/形状/效果/混合；PNG/JPEG/WebP |
| **M3 PSD** | 顶层可视图层导出；读回验证；限制报告 |
| **M3.6 可编辑/视频** | 图层/effect/filter 原地参数；数值 keyframe；MP4/WebM/GIF |
| **M4 动态** | 关键帧/帧渲染；MP4/WebM/GIF；音频 mux |
| **M5 Skill 运行时** | schema/validator/compiler/search/read/compile；10 个包 |
| **M6 Factory** | 半自动研究 → draft → agent 初审 → 人审 → publish |
| **M7 硬化** | 性能/显存/恢复/fuzz/回归；延迟接口评审 |
| **M8 生产工具链** | UDE static（GPU batch）→motion 管线可重复；30s/5min 片子能稳定产出；skill plan、资产绑定、导出预检、GPU effects、字幕/音频 QA 全部有判据 |
| **M9 工程容器** | `.udep` 可随机访问、分段校验、事务写入、shot 级 patch；MCP project API 不传整份文档；JSON 可导入/导出 | `[~]` 读写/索引/单 shot、patch/relink/CRUD/commit/preview/checkout/save/JSON、fixtures/migration 骨架已实现；FlatBuffers/journal replay 未做 |

> M2 当前状态：图层/文字/图片/形状/混合/三格式已完成；**10 个 layer effects + 13 个 canvas filters**、scope/mask、group/precomp 已补。完整差距见 [gap-audit.md](gap-audit.md)。
> M3 当前状态：**PSD 导出已实现**（顶层可见图层、RLE、merged、effects/text baked、`psd` crate 3 层读回）；异步 export job 仍归 M4/jobs。
> M3.5 当前状态：**完成**（schema v3、transform、mask/scope、undo/redo、autosave/recovery、async jobs）；group/keyframe/timeline 已在 M3.6 前补上。
> M3.6 当前状态：**完成并优化**（layer timing、属性/effect/filter 参数 keyframe、content-hash frame cache、2–8 worker、audio mux、MP4/WebM/GIF、proxy、多轨音频、job resume、hardCancel、视频素材层、group/precomp）。剩余：audio envelope 求值、同 job 续跑、proxy 预览消费。
> M8 当前状态：30 秒 1080p proof 已跑通（预渲染卡片阴影/柔光、快切、字幕、音效）；但 5 分钟成片还没验证。P0 仍是资产绑定校验、导出预检、skill runtime 接生产。
> M9 当前状态：第一版 `.udep` 已实现（header/TOC/section、CBOR payload、CRC、shot 随机读取、外部 assets 扫描）；`project_create/open/index/shot/assets_scan`、`project_shot_patch`、`project_shot_add/remove/reorder`、`project_meta_patch`、`project_assets_relink/verify`、`project_undo`、`project_commit`、`project_preview`、`project_checkout`、`project_save`、`project_export_json/import_json` 可用；journal crash replay/更强事务仍待。

---

## 12. 默认假设与决策日志

### 12.1 默认假设（未明确反对即按此执行）

| # | 假设 | 可改 |
|---|---|---|
| A1 | 一个引擎进程一个文档 | 是，未来 docId |
| A2 | v1 单 composition；多 comp 后置 | 是 |
| A3 | composition 级 adjustments，不做逐层调整层 | 是 |
| A4 | 文字 v1 单 style；runs 后置 | 是 |
| A5 | 音频只一条 track + mux；不做分析 | 是，GDT 分析后接 |
| A6 | PSD 只导出可见顶层图层；group 拍平 | 是 |
| A7 | PSD 8-bit RGB；不支持 CMYK | 是 |
| A8 | MCP v1 stdio；HTTP 后置 | 是 |
| A9 | GPU 必需；CPU fallback 后置 | 是 |
| A10 | 最大画布 8192；建议 4K | 是 |
| A11 | 效果集 15–20 个 | 是 |
| A12 | 当前文档格式是 JSON；目标 `.udep` 容器（JSON 只做 import/export/debug）；assets 相对路径 | 是（M9） |
| A13 | autosave 2s debounce + backup | 是 |
| A14 | 不实现 gates；只 report | 是 |
| A15 | Factory Python + Runtime Rust；共享 JSON Schema | 是 |
| A16 | 评审 agent 初审 + 人工签字；不自动发布 | 否（已锁） |
| A17 | 素材只存 URL/元数据/测量/短引用 | 否（已锁） |
| A18 | 首批 style/technique 目标待定 | 是 |

### 12.2 决策日志（追加，不改历史）

> 注：历史行的 tool/test 数字曾被全局同步误改；当前数字以 [current-state.md](current-state.md) 为准。

| 日期 | 决策 | 原因 | 影响 |
|---|---|---|---|
| 2026-10-19 | 引擎 Rust；MCP stdio；单文档；GPU-first；PSD 顶层拍平；ffmpeg；v1 无 gates | 用户确认 | 全局 |
| 2026-10-19 | Factory 混合语言；agent+human 评审；URL-only；首批目标待定 | 用户确认 | Skill 体系 |
| 2026-10-19 | 单仓库 `DSH_UDE_Agent`；本地 `<repo>`；工作区 `<workspace>`；四区 `engine/agent/knowledge/tools` + `schemas/docs` | 用户要求项目本体单仓库、产出外置 | 路径/环境变量/Git 远端；详见 `docs/project-layout.md` |
| 2026-10-19 | License 定为 **MIT OR Apache-2.0** | Rust 生态惯例；保留商业使用/二次开发空间 | `LICENSE-MIT` + `LICENSE-APACHE`；贡献默认双许可；见 ADR-0002 |
| 2026-10-19 | M1 MCP server 手写 JSON-RPC（不引 `rmcp`）；GPU rect 直连 `wgpu` | 最小依赖、完全控制 stdio/工具面；先证明协议与渲染闭环 | M2/M3 可评估换 `rmcp`；协议兼容性仍需 DSH client 联调 |
| 2026-10-19 | M1 对 DSH MCP client 使用 **legacy `2025-06-18`** 握手；modern `2026-07-28` 后置 | SDK 2.2.0 的 modern 路径需要 `server/discover`；先保证 DSH 可用 | DSH headless 实际调用 `mcp__ude__*` 成功；modern 待补 |
| 2026-10-19 | M2.5 effects/filters 先做 **CPU 参考路径 + GPU 合成**；scope/mask 后置 | 旧引擎公式可精确移植，先补齐工具面；mask 是统一乘数，单独设计 | 10 effects/13 filters 已可用；下一批先做 `scope`/mask，再考虑 GPU pass |
| 2026-10-19 | PS/AE 审计：mask/scope、adjustment layer、path/text、time/keyframe 为高杠杆 | 不做全量复刻；按“乘数效应 + AI 可调用 + 底层复用”筛选 | 见 `docs/adobe-feature-audit.md` |
| 2026-10-19 | 全局差距审计：先补 schema v3/mask/scope、command/undo、jobs/export，再 PSD/视频、Skill/Factory | 像素面已够用；继续堆效果会放大文档模型返工 | 见 `docs/gap-audit.md`；§15 已改为最短路径 |
| 2026-10-19 | M3 PSD 用**自写最小 writer** + `psd` crate 读回；不做 PSD 导入/调整层 | 控制写入细节与限制报告；读回用独立解析器交叉验证 | 顶层可见层/RLE/merged 已过 3 层读回；group/调整层未做 |
| 2026-10-19 | v3 先引入 **单 Composition**，不拆多 composition；effects/filters 用 `EffectEntry/FilterEntry` 包装 scope | 对齐架构且避免一次性引入 precomp/timeline；v1/v2 兼容靠反序列化包装 | transform/command/undo/jobs 仍需下一刀 |
| 2026-10-19 | M3.5 用 **命令快照 + revision** 做 undo/redo；jobs 用独立线程 + 独立 `GpuRenderer` | 避免 wgpu 跨线程共享；先拿到可靠撤销与异步导出 | 命令是快照记录，不是可序列化 command enum；group/keyframe 后置 |
| 2026-10-19 | M3.6 只做**基础 effect/filter 参数化**，复杂效果靠叠加/混合/scope；视频走逐帧 PNG + ffmpeg | 避免把每个视觉组合做成专用类型；稳定 id 原地调参 | 无音频/proxy/续渲；WebM/GIF 未验收 |
| 2026-10-20 | v0.6.7 工作区 `repo/` + `output/` 分离 | 代码与产出同工作区但互不污染 | 构建/工具/默认路径迁移 |
| 2026-10-20 | v0.6.8 工作区定在 `DSH_UDE` 四区；远端改名 `DSH_UDE` | 项目、工作区、远端名称一致 | `repo/output/tools/dev`；DSH MCP 路径更新 |
| 2026-10-20 | v0.6.9 分类改为四层下细分；style 为运动并带自身 logic；profile/style 可自定义；Studio 中文化/翻译/审批预设 | 词表不能替代 skill；风格无上限，需人工归类 | 分类 v2、层切换、翻译缓存、审批人预设 |
| 2026-10-20 | v0.6.10 入库后合并：相似组生成 merge draft，人审发布后旧 skill deprecated | 同风格重复 skill 会分裂检索与维护 | `consolidate`、`merge.json`、`supersededBy` |
| 2026-10-27 | ~~生产工具链分层：旧平面引擎负责静态设计板/效果/PSD；UDE 负责运动/渲染/编码~~ **[SUPERSEDED by 同日更正]** | 5 分钟视频复盘证明“把静态设计、运动、判断混在一条命令”会产出 PPT 感与错误光效 | §3.5；P0 排序；M8 |
| 2026-10-27 | **更正：平面设计能力已经在 UDE 内部**。生产管线是 `skill plan → UDE static stage（设计板/效果/PSD）→ UDE motion stage（运动/视频/音频）→ QA`；`DSH_GraphicDesign_Tools` 只是前身/参考，不是运行时依赖，不调用旧引擎 | 用户明确纠正：平面引擎也被 UDE 包含，事情应发生在 UDE 内部 | §3.5、M8、§10.16 O、§15 全部改为 UDE 内部分层 |
| 2026-10-27 | UDE static stage 走 **GPU-first**：静态合成、效果、滤镜和批量基础素材尽量在 GPU；CPU 只做参考/对账 | 视频需要大量基础素材；CPU readback/upload 是批量生产的瓶颈，GPU 才是合适场合 | D16/D17、O10、M8 完成判据；视频批量管线优先 |
| 2026-10-27 | agent 默认走 **design verbs**，不是 primitive；primitive 只做内部实现/显式降级 | “从每个细胞运动开始”导致手写 JSON、慢、易崩；人用专业动词而非细胞操作 | §3.7；MCP facade、skill compiler、preview/QA 的接口按设计动词设计 |
| 2026-10-27 | 工程文件改为 **`.udep` 容器**：header + TOC + shot sections + FlatBuffers payload + journal；JSON 只做 import/export/debug | 单个 JSON 全文解析、整份读写、无分段校验/事务，5 分钟工程不稳定；PSD/AE 式工程文件更适合 | §3.8；project-format.md；project API 与 M9 |
| 2026-10-27 | 先做 10–15 秒运动语法 proof，再铺 30 秒/5 分钟；效果必须做层级，不把 glow 套满所有层 | 30 秒 proof 暴露整图铺底、同素材复用、硬边 outerGlow、字幕缺失 | 生产流程与验收标准；§3.5 反模式 |

---

## 13. 术语表

| 术语 | 含义 |
|---|---|
| **Engine** | MCP 服务：document/tools/GPU render/encoders |
| **Discipline** | 引擎外的规范层：skill、contract、gates（v1 gates 不做） |
| **Agent** | LLM 客户端：读 skill、做决策、调 MCP |
| **Composition** | 一个画布 + 时间轴 + 图层树；静态是单帧 |
| **Precomp** | 一个 composition 作为另一个 composition 的层（后置） |
| **Skill** | manifest + prose + recipe + evidence + tests |
| **Bundle** | 一次生产选中的 profile/style/technique 组合 + 常驻/依赖的 logic 原理 |
| **Plan** | Compiler 从 bundle 生成的有序命令/参数/检查 |
| **Recipe** | technique 的可执行步骤（MCP tool + params） |
| **Factory** | 外部研究流水线：收集/分析/起草/评审/发布 |
| **Runtime** | Skill 的 search/read/compile 服务（MCP） |
| **Report** | 渲染事实：几何/溢出/警告/耗时；未来 gate 输入 |
| **Gate** | 对 report/contract 的验收规则；v1 不做 |

---

## 14. 参考与依赖（不是照搬，是研究实现原理）

- Craft 套件（架构参考）：
  - https://github.com/storytold/photocraft
  - https://github.com/storytold/effectcraft
  - https://github.com/storytold/designcraft
  - https://github.com/storytold/craft-libs
- 技术候选：
  - wgpu / lyon / kurbo / peniko
  - cosmic-text / parley / swash / rustybuzz / fontdb
  - image / psd（读回验证）
  - rmcp（MCP Rust SDK）或自写 JSON-RPC 层
  - ffmpeg（sidecar）
  - serde / schemars / thiserror / tokio / tracing
- 原则：借架构/原理/许可允许的库；不抄业务代码/素材；clean-room。

---

## 15. 现在下一步（用于恢复后直接开工）

先读 [gap-audit.md](gap-audit.md) 的“建议顺序”。当前最短路径改成 **Production toolchain P0**：

1. **Skill runtime + compiler**：实现 `skill.search/read/compile/categories`、selector/resolver、`bundle → plan` compiler；把 `always` / `logic` 依赖写进 index。先服务“30 秒–5 分钟设计解释片”的 shot grammar / design plan。
2. **MCP design verbs**：第一版 `design_plan/apply/shot_compose/qa/summary` 已落地；继续补真实领域动词（`shot.compose` / `type.system` / `layout.grid` / `motion.shot` / `qa.preflight`）和 diff/preview。
3. **工程容器 `.udep`**：v0 header/TOC/shot sections/CBOR、project tools（含 checkout/save/undo/CRUD/verify）、fixtures/migration 骨架已落地；下一步补 FlatBuffers、journal crash replay、压缩/mmap。
4. **资产绑定校验**：每个槽位唯一 asset id；渲染前检查文件存在、尺寸、比例、唯一性；禁止同一文件四槽复用。这是这次“四张图变同一张”的直接修复。
5. **视频导出预检 + 硬化**：stderr drain、stdin null、帧缓存隔离、`-shortest` 防护、CRF 可配、失败重试、导出前检查音频/字幕/帧数；保留已修的 ffmpeg 死锁修复。
6. **GPU static stage + 效果层级**：在 UDE 内部把 effects/filters、批量基础素材移到 GPU；补图层级 blur / 正确 glow / 焦点层级；禁止把 `outerGlow` 直接套文字；可用 UDE 内部离屏预渲染，但不调用外部平面引擎。
7. **Motion primitives**：文字逐字/逐行、形状 morph/path、转场原语、match cut 模板；否则只能做卡片动画。
8. **Report + JSON Schema + CI**：report schema/bounds/overflow/warnings；document/report/mcp/project schema；cargo fmt/clippy/test。
9. **知识库**：审核 192 个 draft 包（178 pending + 14 approved；20 logic + 121 technique + 23 style + 28 profile）；发布已批的 `design-principles`；至少一个 technique recipe；形成第一个真实 bundle。

当前已有的地基：schema v3、mask/scope/undo/autosave/jobs、PSD/视频/音频、Factory/Studio、`ude` preset、30 秒 1080p motion proof。

**不要**继续批量生成 draft、堆 effect、或先铺 5 分钟再验证语法。没有 runtime、资产绑定、工程容器和导出预检，产出无法被可靠选择、编译和验证。

---

## 16. 仓库与工作区布局（v0.6.23）

> 详细目录规则见 [project-layout.md](project-layout.md)；本节只锁边界。

```text
<workspace>/              # 工作区（不版控）
├── repo/               # Git checkout（唯一版控）
│   ├── engine/         # Rust 引擎
│   ├── agent/          # DSH preset / policy / MCP 配置
│   ├── knowledge/      # skill 四层 + URL-only references
│   ├── tools/          # Factory / dev scripts
│   ├── schemas/        # 跨语言 schema
│   ├── docs/           # 架构/布局/路线图/ADR
│   └── examples/       # 小型示例
├── output/             # UDE_WORKSPACE（不版控）
│   ├── projects/       # design.udep / design.json(legacy) / assets / renders / notes
│   ├── research/       # Factory 抓取/分析/draft
│   └── cache/ refs/ build/
├── tools/              # 配套工具（本机，不版控）
│   └── bin/            # ude.exe / ffmpeg / ffprobe
└── dev/                # 开发内容（本机配置/笔记/trace）
```

- **远端**：`https://github.com/icydreamcat/DSH_UDE`；推送用 `git@github.com:icydreamcat/DSH_UDE.git`
- **环境变量**：`UDE_WORKSPACE=<workspace>/output`；`FFMPEG_PATH=<workspace>/tools/bin/ffmpeg.exe`
- **输出规则**：引擎产物只写 `output/`；`repo/` 只放源码/文档/schema/小型示例；`tools/` 放二进制；`dev/` 放本机开发资料。
- **四区职责**：engine=工具与渲染；agent=决策与 MCP 调用；knowledge=规范/风格/手法/证据；tools=Factory 与开发脚本。
- **许可**：MIT OR Apache-2.0（见 `LICENSE-MIT` / `LICENSE-APACHE` / ADR-0002）；**可见性**：TBD。


| 2026-11-12 | v0.8.247 | color-sea3 复杂图 A/B；pixel 大容差失败 |
| 2026-11-12 | v0.8.246 | pixel 大容差实验；图形化但偏色 |
| 2026-11-12 | v0.8.245 | 小图形椭圆先验；容差表 |
| 2026-11-12 | v0.8.244 | 线层 outline 也走图元拟合 |
| 2026-11-12 | v0.8.243 | color preset；geometric 0.5 保真 |
| 2026-11-12 | v0.8.242 | 图元合并；点 -88% |
| 2026-11-12 | v0.8.241 | subpixel 实验；结果分裂，opt-in |
| 2026-11-12 | v0.8.240 | geometric 多图 A/B；点 -70~87% |
| 2026-11-12 | v0.8.239 | geometric 进 preset lineart；-82% 点 |
| 2026-11-12 | v0.8.238 | geometric 图元拟合原型；outer 点 -82% |
| 2026-11-12 | v0.8.237 | mosaic 拟合/平滑可调；A/B 无收益 |
| 2026-11-10 | v0.8.236 | PSD 三层导出 + composite 回退 |
| 2026-11-10 | v0.8.235 | UDE v4 checkout/render 正确 |
| 2026-11-10 | v0.8.234 | 矢量 .udep 导出 1.1MB |
| 2026-11-10 | v0.8.233 | UDE 点数预算可配 + GPU 多 paint 测试 |
| 2026-11-10 | v0.8.232 | v4 动态精度 3.5MB |
| 2026-11-10 | v0.8.231 | v4 三层文档 6.2MB |
| 2026-11-10 | v0.8.230 | VectorSubpath v4；三层无 children |
| 2026-11-10 | v0.8.229 | 矢量数据 v2 全局同步清单（未实现） |
| 2026-11-10 | v0.8.228 | UDE 三层可编辑；42MB |
| 2026-11-10 | v0.8.227 | UDE 三层文档实际加载成功 |
| 2026-11-10 | v0.8.226 | line-soft 恢复；批量线稿通过 |
| 2026-11-10 | v0.8.225 | skeleton 闭环修复；全原图线层 4.1s |
| 2026-11-10 | v0.8.224 | 白底 + sketch 预设 |
| 2026-11-10 | v0.8.223 | UDE 三层 Group 导出 |
| 2026-11-10 | v0.8.222 | preset 保留线层，脸部恢复 |
| 2026-11-10 | v0.8.221 | 线稿预设；562 objects |
| 2026-11-10 | v0.8.220 | 红线稿全尺寸稳定 6.2s |
| 2026-11-10 | v0.8.219 | 全尺寸线层 OOM；线层保持 1200 |
| 2026-11-10 | v0.8.218 | 默认原图分辨率，不缩放 |
| 2026-11-10 | v0.8.217 | 调色板量化 + 空洞回填 |
| 2026-11-10 | v0.8.216 | 线层 1200px/双向极性 |
| 2026-11-10 | v0.8.215 | 线层颜色容差失败，默认关 |
| 2026-11-10 | v0.8.214 | 线/边界判据；53 lines 默认 |
| 2026-11-10 | v0.8.213 | line_chain 保留；线谷回退 |
| 2026-11-10 | v0.8.212 | 线层召回/链合并；默认关闭 |
| 2026-11-10 | v0.8.211 | 三层导出 + 可变宽线层 |
| 2026-11-10 | v0.8.210 | P1 gradient merge 实验；A/B 退步 |
| 2026-11-10 | v0.8.209 | P2 强边界链 A/B；PSNR 25.67 |
| 2026-11-10 | v0.8.208 | P2 boundary chain 全边界描边失败 |
| 2026-11-10 | v0.8.207 | P0 guided 默认；四阶段 A/B |
| 2026-11-10 | v0.8.206 | P0 bilateral 实验；默认关闭 |
| 2026-11-10 | v0.8.205 | A/B 脚本跑分；stacked/legacy 退步 |
| 2026-11-10 | v0.8.204 | 逐层 A/B 矩阵；PSNR 基线 |
| 2026-11-10 | v0.8.203 | L1-L7 生产回退；恢复细节 |
| 2026-11-10 | v0.8.202 | L6 closed ring 修复；L1-L7 稳定 |
| 2026-11-10 | v0.8.201 | L1-L7 生产集成；184 objects |
| 2026-11-10 | v0.8.200 | L1-L6 数据层；生产 cut 接入回退 |
| 2026-11-10 | v0.8.199 | L2/L3/L6 层级 + TreeLabelMap 接入；31 tests |
| 2026-11-10 | v0.8.198 | L1 ClusterTree；25 tests |
| 2026-11-10 | v0.8.197 | 组件级连续色场；207 components |
| 2026-11-10 | v0.8.196 | 连续色场 mesh 原型 |
| 2026-11-10 | v0.8.195 | 平面梯度 + 边界 stroke；20 tests |
| 2026-11-10 | v0.8.194 | F1-F8 集成验收；19 tests |
| 2026-11-10 | v0.8.193 | SVG nonzero fill；holes 方向通过 |
| 2026-11-10 | v0.8.192 | hierarchical frontend 接主流程；482 objects |
| 2026-11-10 | v0.8.191 | F6-F8 最小测试；18 passed |
| 2026-11-10 | v0.8.190 | F3 flatten/merge_similar 单测；14 tests |
| 2026-11-10 | v0.8.189 | F2 bottom-to-top layers；244 layers coverage 100% |
| 2026-11-10 | v0.8.188 | F1b hierarchical clustering；243 clusters |
| 2026-11-10 | v0.8.187 | F1a coverage 325000/325000；F1b TODO |
| 2026-11-10 | v0.8.186 | 功能清单；F1 layers/flatten 核心 |
| 2026-11-10 | v0.8.185 | 区域 linearGradient 输出 |
| 2026-11-10 | v0.8.184 | color_precision 量化（6/5 bit 可调） |
| 2026-11-10 | v0.8.183 | absorb-thin 黑边吸收；4038→2522 objects |
| 2026-11-10 | v0.8.182 | hole-only underlay 崩溃，恢复全量 underlay |
| 2026-11-10 | v0.8.181 | underlay 只对 holes face 生成；2065 objects |
| 2026-11-10 | v0.8.180 | contour-level corner-aware cubic |
| 2026-11-10 | v0.8.179 | corner-preserving Chaikin + underlay |
| 2026-11-10 | v0.8.178 | layered solid underlay；黑底背景缝消失 |
| 2026-11-10 | v0.8.177 | cubic shared fit 尝试失败，撤回；shared polyline 保留 |
| 2026-11-10 | v0.8.176 | mosaic shared segment fit once；2029 objects |
| 2026-11-10 | v0.8.175 | mosaic face 按 (region,island) 分组 |
| 2026-11-10 | v0.8.174 | mosaic 实验接生产；64×64 正确，scarf 残缝 |
| 2026-11-10 | v0.8.173 | segment graph 8×8 对角/棋盘几何测试通过 |
| 2026-11-10 | v0.8.172 | label 级 merge_similar union-find |
| 2026-11-10 | v0.8.171 | label 级 good_min_area 吸收；白细线基本消失 |
| 2026-11-10 | v0.8.170 | VTracer 逐层拆解文档；确认 layered mask/good_min_area 缺失 |
| 2026-11-10 | v0.8.169 | segment graph 生产接入失败；仅保留核心/单测 |
| 2026-11-10 | v0.8.168 | segment graph 核心 + 3 拓扑单测通过 |
| 2026-11-10 | v0.8.167 | 重读 VT graph/face；unit half-edge 不足，转 segment graph |
| 2026-11-10 | v0.8.166 | half-edge 两版失败，撤出；文档记录 |
| 2026-11-10 | v0.8.165 | 原生 half-edge Mosaic 第一版；1200 objects |
| 2026-11-10 | v0.8.164 | VTracer Mosaic 源码结论；伪 mosaic 撤销 |
| 2026-11-10 | v0.8.163 | vectorizer 原生 stacked；白缝仍待 shared coverage |
| 2026-11-10 | v0.8.162 | VTracer/Potrace 基线；确认 cutout 白缝/过分割 |
| 2026-11-10 | v0.8.161 | 撤销补缝；共享 boundary graph 方案 |
| 2026-11-10 | v0.8.160 | vectorizer 色块 contour snap 到 stroke |
| 2026-11-10 | v0.8.159 | vectorizer 线条 barrier + 色块 stroke support |
| 2026-11-10 | v0.8.158 | vectorizer stroke Catmull-Rom + 颜色 profile |
| 2026-11-10 | v0.8.157 | vectorizer 复用 lineart skeleton，253 edge strokes |
| 2026-11-10 | v0.8.156 | vectorizer edge detail 实验层 |
| 2026-11-10 | v0.8.155 | ude-vectorize SDF + edge-ID marching squares |
| 2026-11-10 | v0.8.154 | 独立 ude-vectorize crate；JSON/SVG/单元测试 |
| 2026-11-06 | v0.8.153 | 手绘流程退役；主路线矢量重建 |
| 2026-11-06 | v0.8.152 | trace_soft_edges；原图连续 L+chroma 边缘场 |
| 2026-11-06 | v0.8.151 | 撤销 draw/curve-fit；soft mask/SDF 仿生方向 |
| 2026-11-06 | v0.8.150 | trace_curve_fit 最小二乘 cubic；13× 几何压缩 |
| 2026-11-06 | v0.8.149 | trace_component data 分页；真实 Bezier 采样数据 |
| 2026-11-06 | v0.8.148 | trace_draw 局部坐标/预览；模型画新线 |
| 2026-11-06 | v0.8.147 | 组件 sheet；trace_brush 接受 componentId |
| 2026-11-06 | v0.8.146 | ComponentMap + scope/refine；PM 不再选 tile |
| 2026-11-06 | v0.8.145 | pool 暴露 strokeIds；refine 保留线收进 refined group |
| 2026-11-06 | v0.8.144 | trace_brush 追加 concept group；自由画线负结果 |
| 2026-11-06 | v0.8.143 | seed 闭合 Bezier；region barrier 1px |
| 2026-11-06 | v0.8.142 | color_seed 取消 seed 条数上限；黑条边界回归 |
| 2026-11-06 | v0.8.141 | color_seed 容差 region growing；移除固定 24 色 |
| 2026-11-06 | v0.8.140 | trace_line_from_regions；颜色边界→闭合 seed→区域填色 |
| 2026-11-06 | v0.8.139 | trace_region_fill 线稿约束 flood fill；开放线稿塌成单区域 |
| 2026-11-06 | v0.8.138 | trace_pool 分页；tile 观察；四联图/GPU OOM 记录 |
| 2026-11-06 | v0.8.137 | color family 阈值 78→22；复杂插画 24/25 族 |
| 2026-11-06 | v0.8.136 | resolutionScale 1–4；高分辨率坐标/画布对齐 |
| 2026-11-06 | v0.8.135 | 手绘流程命名；mode handdrawn 别名 |
| 2026-11-06 | v0.8.134 | reference_trace mode fast/line/full；移除 trace_color |
| 2026-11-06 | v0.8.133 | trace_anchor/refine/color 三阶段；机械锚点 + 模型细化 |
| 2026-11-06 | v0.8.132 | brush before_lines 快照；reject 回滚到 base |
| 2026-11-06 | v0.8.131 | concepts 先于 plan；PM 动态生成 concept id |
| 2026-11-06 | v0.8.130 | VisualConcept + trace_brush；废弃 tile 候选组 |
| 2026-11-06 | v0.8.129 | line review base 白底合成；contact sheet 可读 |
| 2026-11-06 | v0.8.128 | trace_line_candidates/apply_lines；contact sheet 视觉评审 |
| 2026-11-06 | v0.8.127 | brush stroke graph + width profile + round caps/joins；lineart 仍 opt-in |
| 2026-11-06 | v0.8.126 | trace reject rollback；单次 commit；revision 校验拒绝覆盖 |
| 2026-11-06 | v0.8.125 | TraceBrief/TracePlan/TraceReport + PM approve/review 硬门；executor 只执行 planId |
| 2026-11-06 | v0.8.124 | lineart base-render gate；630ms 总成本、无收益；仍 opt-in |
| 2026-11-06 | v0.8.123 | 高分辨率 Bezier line-art pass；opt-in；47ms/138 strokes；质量门未过 |
| 2026-11-06 | v0.8.122 | detail ROI second pass；base 12ms/7层，detail 6ms/17层，+0.22dB |
| 2026-11-06 | v0.8.121 | semantic family assembler：4 family/2 detail/7 layers，gradient + lineart |
| 2026-11-06 | v0.8.120 | native-runs compound trace；12 层；PSNR 20.15；移除 Node/vendor |
| 2026-11-06 | v0.8.119 | 直接 vendor drawai trace core；PathSpec.subpaths compound path；UDE PSNR 13.57 |
| 2026-11-06 | v0.8.118 | reference_trace 白边 despeckle + 2px 同色 stroke；PSNR 12.12 |
| 2026-11-06 | v0.8.117 | reference_trace：原生 path 矢量化；统一 Document/undo/render；紧凑 receipt |
| 2026-11-06 | v0.8.116 | Block summary + summary-first review；detail on request |
| 2026-11-06 | v0.8.115 | design_block：BlockBrief/BlockDesign artifacts + block scope |
| 2026-11-06 | v0.8.114 | execution_recipe 绑定 accepted manifest/region + expectedLayerIds；executor 工具列表收窄 |
| 2026-11-06 | v0.8.113 | execution grant 替换为 execution_recipe：设计→可执行步骤；无工具白名单/次数上限 |
| 2026-11-06 | v0.8.112 | execution grant 项目 artifact；executor 只能调 grant 白名单且有操作预算 |
| 2026-11-06 | v0.8.111 | planLock 定义为沟通/执行协议；默认两模式均开；关闭后逐个直接调用工具 |
| 2026-11-06 | v0.8.110 | 删除独立 superagent 模式；规则模式即本地 superagent；自由模式单会话按区域装配 |
| 2026-11-06 | v0.8.109 | Block design A/B settings（默认 A）+ block-design.md；角色/execution grant 待实现 |
| 2026-11-06 | v0.8.108 | MCP 同时查 workspace/cache 与父级 cache，兼容 UDE_WORKSPACE=.../output |
| 2026-11-06 | v0.8.107 | Settings cpuCores/GPU mode 进入 MCP 启动环境（Rayon/适配器偏好） |
| 2026-11-06 | v0.8.106 | MCP recording_start 读取 Settings recording defaults；source 可省略 |
| 2026-11-06 | v0.8.105 | Settings 写 `cache/ude-settings.json`；MCP 读取 designMode/planLock/canvasPreset/aiAllowed |
| 2026-11-06 | v0.8.104 | `ude-recorder.exe` GUI subsystem，无控制台窗口；Settings 控制链实测 |
| 2026-11-06 | v0.8.103 | `ude recorder serve` + Settings start/stop/timer；源桥代理 Rust RecorderService |
| 2026-11-06 | v0.8.102 | Settings 模式下拉中文标签（规则/自由/SuperAgent）；SuperAgent DeepSeek-only 提示；D23 配置清单 |
| 2026-11-06 | v0.8.101 | Settings 中文优先、非中文英文兜底、每个参数灰色 `?` tooltip |
| 2026-11-06 | v0.8.100 | Settings Recording 通过 loopback source bridge 枚举窗口/桌面/音频；保存精确 source id |
| 2026-11-06 | v0.8.99 | Settings→UDE v0.1 已装；General/Design/Performance/Recording/Assets/AI/Checks；free 模式也要求 global architecture |
| 2026-11-06 | v0.8.98 | Settings→UDE v0.1 安装：configForms/volatile 字段、保存重启、测试；运行时消费未接 |
| 2026-11-06 | v0.8.97 | 面板范围改为 DSH Settings 配置页；无 live canvas/timeline/Review 控件 |
| 2026-11-06 | v0.8.96 | skill_approval store + engine_apply.skill id/version/hash gate；100 tools |
| 2026-11-06 | v0.8.95 | accept 写入 document.extensions["ude.design_manifest"]；invalidate 清除 |
| 2026-11-06 | v0.8.94 | AI 录制默认拒绝；policy file/env + ude://recording-policy；100 tools / 151 tests |
| 2026-11-06 | v0.8.93 | 子代理写 project artifacts，主代理 load/accept；100 tools / 151 tests |
| 2026-11-06 | v0.8.92 | `UDE_AGENT_ROLE` 子代理对文档/accept 只读；100 tools / 151 tests |
| 2026-11-06 | v0.8.91 | design_manifest revise_region；只替换区域子树；acceptedRevision |
| 2026-11-06 | v0.8.90 | design_mode/design_manifest + planLock mutation gate；99 tools |
| 2026-11-06 | v0.8.89 | hard-workflows.md + 7 个 logic skill 草稿；规则模式硬状态机/人工接受/录制/审批边界 |
| 2026-11-06 | v0.8.88 | `ude://recording` 资源 + session 录制状态 |
| 2026-11-06 | v0.8.87 | RecorderService + recording_sources/start/status/stop；FFmpeg desktop 实测；97 tools |
| 2026-11-06 | v0.8.86 | 面板决策：RT intensity=blend、1080p/4K=canvas、独立录制器、skill 双域、SuperAgent 实验、区域独立返修 |
| 2026-11-06 | v0.8.85 | 面板需求收口：rules/free/superagent、planLock、性能/录制/素材/AI/skill 审批、rules manifest 层级 |
| 2026-11-06 | v0.8.84 | 成果同步：93 tools/145 tests；O0–O2 DONE，O3/O4 PARTIAL，O5 panel 等待需求 |
| 2026-11-06 | v0.8.83 | engine_apply 统一 batch 入口；单次 commit；93 tools |
| 2026-11-06 | v0.8.82 | Observation：frame ROI/max、cache key 含 frame、diagnostics 资源 |
| 2026-11-06 | v0.8.81 | Observation：engine_batch receipt、ude://diff bbox/overlay；O0 首片完成 |
| 2026-11-06 | v0.8.80 | Observation O0：ude://session/selection/frame、frame cache、selection_set；92 tools |
| 2026-11-06 | v0.8.79 | 架构/清单同步：Action/Observation 分离、resources、frame cache、receipts；panel DEFERRED |
| 2026-11-06 | v0.8.78 | FrameGraph/ResourceId/FramePass 骨架；blend+glass+readback 合并，2 层 4 submit |
| 2026-11-06 | v0.8.77 | RenderStage Review/Final；CPU 先出预览给 AI 校验，确认后同路径跑全真图 |
| 2026-11-06 | v0.8.76 | 纠正 B04：deferred submit 不是 CPU 规划；需 FrameGraph/pass recorder 重构，CPU effects 是显式断点 |
| 2026-11-06 | v0.8.75 | RenderReport.submit_count；2 层实测 5 次 submit，作为合并提交的基准 |
| 2026-11-06 | v0.8.74 | 多个 glass filter 的 submit 合并；2D layer + glass 更接近单次提交 |
| 2026-11-06 | v0.8.73 | RenderPlan 增加 effect/filter index；renderer 按 index 执行，不再只按数量 |
| 2026-11-06 | v0.8.72 | MaterialService::compare_all 接管 CPU/wgpu/Vulkan 与指标；MCP 只保留路径/编码/响应 |
| 2026-11-06 | v0.8.71 | 回退参考项目 A 清单：研究结论保留，生产流程不强制接入；先补引擎自身 |
| 2026-11-06 | v0.8.70 | RenderReport 增加 plan_hash/frame_hash；render_verify 双渲染对比；92 tools |
| 2026-11-06 | v0.8.69 | 参考项目研究：ShotRecipe、确定性 render(t)、preflight/verify、design tokens、job protocol、cut-aware blur、DOF；形成 X01–X25 清单 |
| 2026-11-06 | v0.8.68 | RenderGraph 类型；2D layer blend 合并一次 submit；3D/filters 仍未合并 |
| 2026-11-06 | v0.8.67 | RenderPlan 增加 Scene3d pass kind；视频逐帧经 RenderService/RenderPlanner |
| 2026-11-06 | v0.8.66 | GpuRenderer 的 effect/filter 数量也由 RenderPlan 驱动；未合并 3D graph |
| 2026-11-06 | v0.8.65 | RenderPlan 移到 ude-core；GpuRenderer 按 layer pass 顺序渲染；effect/filter pass 待消费 |
| 2026-11-06 | v0.8.64 | VulkanBridge 移入 ude-service；DLL 优先 tools/bin；MCP 不再持有 bridge 模块 |
| 2026-11-06 | v0.8.63 | material_compare 的 CPU/wgpu 渲染与指标移入 MaterialService；MCP 只保留 Vulkan/组装 |
| 2026-11-06 | v0.8.62 | ude-service 增加 SceneService 与 RenderPlanner 骨架（层/效果/filter pass 列表）；仍未接 GPU RenderGraph |
| 2026-11-06 | v0.8.61 | ude-service 增加 MaterialService preview/swatch；MCP 不再直接调 material_graph 渲染 |
| 2026-11-06 | v0.8.60 | 新 crate `ude-service`：RenderService 拥有 GpuRenderer；ude-mcp 不再 import GpuRenderer / Deref |
| 2026-11-06 | v0.8.59 | EngineService::render(RenderRequest) 统一预览/导出入口；尚未替换全部 adapter |
| 2026-11-06 | v0.8.58 | 渲染契约固定：CPU 并行规划 RenderGraph，GPU 一次提交/读回；工具只发 intent |
| 2026-11-06 | v0.8.57 | CPU ray/path reference 按行 Rayon 并行：640² 16spp 45.0s→7.8s（8 threads） |
| 2026-11-06 | v0.8.56 | engine_batch 收尾单次 render；新增 render-pipeline 审计；统一 RenderGraph 仍待做 |
| 2026-11-06 | v0.8.55 | EngineService 拥有 Session 状态；serve_stdio 用 service；batch 仍内部 dispatch |
| 2026-11-06 | v0.8.54 | EngineService facade：execute 统一事务，batch 用 execute_raw；MCP 只做 adapter |
| 2026-11-06 | v0.8.53 | 中台基座：engine_batch 直接走内部 dispatch，一次事务/提交；不再递归 MCP call_tool |
| 2026-11-06 | v0.8.52 | effect_template：命名效果栈存入 document extensions，可 save/apply/list/remove；91 tools |
| 2026-11-06 | v0.8.51 | 中台第一层：engine_batch（原子批处理）+ effect_copy（效果复用）+ concept 接口；90 tools |
| 2026-11-06 | v0.8.50 | 功能完整度审计：88 tools ≠ 完整引擎；缺 EngineService 中台，CPU/GPU 路径各自为战；总大小上限撤销 |
| 2026-11-06 | v0.8.49 | 固定大小口径：repo 3.99MB、runtime 21MB、ffmpeg 78MB 外部；120MB 旧快照已删；hygiene 加总大小上限 |
| 2026-11-06 | v0.8.48 | MCP 无 UDE_WORKSPACE 时按仓库相对位置自动创建 workspace/output；不再写 repo |
| 2026-11-06 | v0.8.47 | 实验移出 repo；Cargo target 指向 output/build；hygiene 拒绝 repo/experiments 与嵌套 target |
| 2026-11-06 | v0.8.46 | 3D environment 接入三条路径；CPU 输出 ACES；roughness 环境模糊；材质质量门禁仍 FAIL |
| 2026-11-06 | v0.8.45 | environment 采样按 roughness 模糊；wgpu/Vulkan 同步；仍非 HDRI |
| 2026-11-06 | v0.8.44 | Scene3d.environment 接入 CPU/wgpu/Vulkan；wgpu 金属反射 tint；hero atlas 拆分三 buffer |
| 2026-11-06 | v0.8.43 | 材质质量门禁：CPU/Vulkan/wgpu 基准均未达标；修复 wgpu hero atlas 192MB binding 崩溃（拆分三 buffer） |
| 2026-11-06 | v0.8.42 | wgpu ray 材质 shading 接 roughness/metalness/specular/ior；GGX 直射；对照差异降到 wgpu↔Vulkan MAE 9.5 |
| 2026-11-06 | v0.8.41 | material_compare：CPU/wgpu/Vulkan 三图 + MAE/RMSE/PSNR；发现 wgpu framing 偏移 |
| 2026-11-06 | v0.8.40 | wgpu ray shader 接共享 atlas（albedo/normal/roughness/metalness）；Vulkan/wgpu 对照板；raster 未接 |
| 2026-11-06 | v0.8.39 | MaterialAtlasBake 移入 ude-scene3d；Vulkan 改用共享 bake；wgpu 采样待做 |
| 2026-11-06 | v0.8.38 | 材质双路径规则：wgpu native 必须与 Vulkan 共用 bake；当前 wgpu graph 采样缺失 |
| 2026-11-06 | v0.8.37 | MaterialGraph extra atlas：specular/ior/transmission/alpha 通道；F0 + single-sided refraction；玻璃仍近似 |
| 2026-11-06 | v0.8.36 | 全量 backlog 重整：87 tools/141 tests；新增 DSH plugin panel、mask production、AI/settings/recording、skill triage 清单 |
| 2026-11-06 | v0.8.35 | MaterialSpec/MaterialSample add specular/ior/transmission; formal library parameter contract documented |
| 2026-11-06 | v0.8.34 | 金属光照修正：diffuse ×(1-metalness)，反射路径用程序化 environment；hero compute ~126ms |
| 2026-11-06 | v0.8.33 | 材质 atlas 随 quality：preview 256² / hero 512²；hero compute 129ms，preview 后续 31ms |
| 2026-11-06 | v0.8.32 | Vulkan 材质后续帧 50→31ms：Rayon 并行 denoise；质量不变 |
| 2026-11-06 | v0.8.31 | MaterialGraph 逐像素 emissive + roughness-driven glossy reflection；640 首帧 287ms、后续 50ms |
| 2026-11-06 | v0.8.30 | atlas Arc 缓存 + 跳过重复上传；640 首帧 101ms、后续 49ms |
| 2026-11-06 | v0.8.29 | MaterialGraph atlas bilinear + 逐像素 metalness/roughness；640 首帧 95ms、后续 86ms |
| 2026-11-06 | v0.8.28 | MaterialGraph Vulkan atlas 采样打通；首帧 354ms、后续 86ms（640×360 preview）；CPU fallback 移除 |
| 2026-11-06 | v0.8.27 | MaterialGraph 3D CPU 256² bilinear；Vulkan 自动 CPU fallback；320 106ms / 512 178ms |
| 2026-11-06 | v0.8.26 | MaterialGraph 3D CPU 绑定；320 80ms / 512 158ms；Vulkan graph 仍不支持 |
| 2026-11-06 | v0.8.25 | MaterialGraph 2D bake：material_layer_add；512 预览 37ms / 1024 123ms；3D Object 绑定未做 |
| 2026-11-06 | v0.8.24 | MaterialGraph 增加 BumpHeight 与 Diffuse/Metal/Dielectric/Emissive BSDF 节点；CPU 预览通过 |
| 2026-11-06 | v0.8.23 | MaterialGraph P1 CPU evaluator + material_preview；旧 assets 纹理/法线测试通过；87 tools / 141 tests |
| 2026-11-06 | v0.8.22 | 节点材质基线：4 BSDF + 4 normal 源 + 最小 16 节点；P1 待实现 |
| 2026-11-06 | v0.8.21 | MaterialSpec P0：2D fill/opacity + 3D Vulkan/CPU/GPU 消费；140 tests |
| 2026-11-06 | v0.8.20 | Vulkan contact shadow（object footprint 衰减）+ AO；修复 box 顶面误暗；透明 2D 合成实测 |
| 2026-11-06 | v0.8.19 | Vulkan background alpha + primary coverage；透明 3D 叠 2D card/text 实测；阴影对比仍弱 |
| 2026-11-06 | v0.8.18 | Vulkan frame 参数与 keyframe 运镜修正；2D Document 合成实测；尚未 native per-frame layer |
| 2026-11-06 | v0.8.17 | 恢复 Material System 架构：2D/3D 共用 MaterialGraph；设计完成、实现延后；M23 不是引擎材质 |
| 2026-11-06 | v0.8.16 | Vulkan quality presets（draft/preview/hero/final）+ sphere 材质测试；节点材质仍未实现 |
| 2026-11-06 | v0.8.15 | Vulkan 改为 4-bounce path tracing + NEE + 8×8 stratified + bilateral denoise；snapshot 端到端 ~99ms |
| 2026-11-06 | v0.8.14 | 新增 `scene3d_vulkan_add`：Vulkan 渲染结果作为静态 ImageLayer 进入 Document；87 tools / 141 tests |
| 2026-11-06 | v0.8.13 | Vulkan frame/pipeline/shader cache；后续帧 ~15ms；架构文档同步 lazy backend / C ABI / cache；87 tools / 141 tests |

#### 2.2.7 Experiment isolation and artifact sinks

- Experiments live in `<workspace>/experiments/<name>` with their own Cargo/依赖; they are not under `repo/`.
- Promotion is a deliberate step: experiment → stable interface → `engine/`; never a direct engine dependency on an experiment.
- `engine/.cargo/config.toml` redirects Cargo target dirs to `<workspace>/output/build/engine`.
- `repo/experiments/` and nested `target/` are rejected by `tools/dev/check-repo-hygiene.ps1`.
- Generated artifacts go through `UDE_WORKSPACE`; no “AI remembers to move files” rule.


#### 2.2.8 Engine Service

AI-facing middle layer: [engine-service.md](engine-service.md). First slice is `engine_batch` + `effect_copy` + `concept`; full `EngineService` extraction is pending.
- 开发线 0.8.462+：删除 `CommandHandler`/`McpCommandHandler` 反向回调；EngineService 不再依赖 MCP，MCP server 直接处理协议。

- 文档纠偏：历史条目“E-10 DONE”与事实不符；E-10 回到 PARTIAL。EngineService 仅有会话/持久化，MCP 执行权迁移未完成。

- 开发线 0.8.462+：MCP 不再公开导出 EngineService；service 只由 service/CLI 使用，测试显式依赖 ude_service。

- 开发线 0.8.462+：`render_frame_file` 从 MCP 移入 ude-service；ude-cli 直接调用 service，MCP 不再承担 CLI 渲染。

- 开发线 0.8.462+：删除 `EngineService::session_mut` 逃生口；持久化测试不再从适配器注入 Session。

- 开发线 0.8.462+：FFmpeg 导出执行从 MCP 移入 ude-service（ffmpeg::run_ffmpeg）；工具只保留调用。

- 开发线 0.8.462+：离线帧渲染循环从 MCP 移入 ude-service（render_frames）；MCP 只保留导出工具编排。

- 开发线 0.8.462+：Vulkan 生命周期与场景渲染命令从 MCP 移入 ude-service（vulkan_runtime）；scene3d 工具只发请求。

- 开发线 0.8.462+：录制策略/路径/RecorderService 生命周期从 MCP 移入 ude-service（recording）；工具只剩参数与结果编码。

- 开发线 0.8.462+：RenderService 创建/复用/take/restore 收进 ude-service（render_runtime）；MCP 不再直接 new RenderService。

- 开发线 0.8.462+：render_document/render_layer/render_with_cancel 收进 render_runtime；MCP 不再直接调用 RenderService 渲染方法。

- 开发线 0.8.462+：`Session::apply_command` 收为 pub(crate)；MCP 统一走 `ude_service::command::apply_command`，工具不再直接调用 Session 命令方法。

- 开发线 0.8.462+：作业查询/取消/列表从 MCP 移入 ude-service（jobs）；job_resume 仍依赖导出工具，单独保留。

- 开发线 0.8.462+：MCP 工具签名从 `&mut Session` 统一迁移到 `&mut EngineService`；server 持有 EngineService；MCP 源码不再出现裸 Session。

- 开发线 0.8.462+：删除 EngineService Deref/DerefMut；EngineService 增加显式 query/command 转发，MCP 全部工具与测试改走 EngineService；E-10 DONE，active 14。

- 平台：桌面 profile 的 `@deepseek-ai/dsh-mcp-client` 从 0.2.2-rc.3 升级到 0.2.2-rc.5，匹配 DSH 0.2.2-rc.5；消除启动时插件不兼容导致 Host 退出的问题。

- 开发线 0.8.462+：架构门禁新增 MCP 无裸 Session、EngineService 无 Deref 检查；ude-cli 改用 EngineService 生成 manifest。

- 开发线 0.8.462+：effects_impl 固定 glass/blend bind group 合并为 helper；重复块 1202 → 1155，门禁基线收紧到 1160。

- 开发线 0.8.462+：ude-mcp 资源列表/读取/帧裁剪拆到 resources.rs；lib.rs 2408 → 2005 行。

- 开发线 0.8.462+：删除 ude-mcp 对 Session 模块的 glob re-export；只保留 CachedFrame/JobQueue 显式导出，常量走 ude_core 现有导入。

- 开发线 0.8.462+：`EngineService::session()` 收为 pub(crate)，MCP 测试改走 jobs()；门禁禁止 MCP 访问 session()。

- 开发线 0.8.462+：tools_list/toolset 过滤/tool_manifest 拆到 ude-mcp/catalog.rs；lib.rs 2005 → 1843 行。

- 开发线 0.8.462+：设计/manifest/block/recipe 支持层拆到 ude-mcp/design_support.rs；lib.rs 1843 → 1418 行。

- 开发线 0.8.462+：ude-mcp 支持层拆为 plan/trace_support/geometry；lib.rs 1418 → 674 行（目标 <700）。

- 开发线 0.8.462+：cargo fix 清理 ude-mcp 模块拆分后的 unused imports；补测试显式依赖；编译警告 55 → 18。

- 开发线 0.8.462+：cargo fix 清理 ude-gpu/matte/scene3d/service 的 unused imports/变量；受影响 crate 全测试通过。

- 开发线 0.8.462+：删除 ude-mcp 拆分后的 dead helpers（merge_object/layer_mut/image_metrics/recipe_tool_known/pool_path/trace simplify/pool draw/region dilate）；lib.rs 674 行。

- 开发线 0.8.462+：`EngineCommand::UpdateLayer` 改为 typed `LayerUpdate`（常用字段 + extra 过渡），MCP 工具入口不再传原始 args。

- 开发线 0.8.462+：ude-gpu 单附件 RenderPass 统一走 color_attachment helper；重复块 1155 → 1099，门禁收紧到 1100。

- 开发线 0.8.462+：`UpdateEffect` / `UpdateFilter` 的 patch 从裸 `Value` 收为 `ObjectPatch`，命令层保证 object；effect/filter 字段仍由 schema merge。

- 开发线 0.8.462+：清理 workspace 剩余 21 条 warning：unused imports/vars、dead helpers、RayBackend 保留 API allow、Scene3dHistory 存活字段重命名；`cargo check --workspace` 警告 0，全 workspace 测试通过。

- 2026-12-09：校正 §12 active 统计：明细为 OPEN 6 / PARTIAL 8 / DEFERRED 1；14 active 不计 D-02。

- 2026-12-09：新增 `docs/code-quality-audit-current.md`，校正“文件拆分=质量”口径；结论为边界/门禁已完成，重复/吞错/长函数仍未治理，文件拆分中等过度。

- 2026-12-09：明确 ude-mcp/lib.rs 为索引层：共享命令 `pub(crate)` 直出，模块命令按 `[block: ...]` 分组 re-export；`dispatch_tool` 仍是唯一 MCP 路由，不加二次索引。

- 2026-12-09：P0 数据安全卫生：autosave 失败可见并在 rename 失败时恢复 .bak；atlas 失败输出 stderr；清理 MCP 占位参数吞错。

- 2026-12-09：CI 增加 pinned Rust 1.99.1 + `cargo check --workspace --locked`；repo-hygiene 仍是第一道门禁。

- 2026-12-09：workspace 缓存目录创建失败不再静默；color_seed 未用循环变量清理；CI 门禁已绿。

- 2026-12-09：proxy manifest / frame cache cleanup 不再静默；trace 与 GPU 循环占位清理；进程 kill/wait 与测试清理保持有意忽略。

- 2026-12-10：新增 `docs/color-pipeline-contract.md`（PROPOSED/P0）：2D 固定 sRGB gamma 工作空间、中间纹理 premultiplied、3D linear 在边界转 sRGB；记录当前 Rgba8UnormSrgb/CPU effects/hex 常量语义不一致。

- 2026-12-10：Phase 0 缺陷收口，对应 `deep-source-audit-gemini-neon.md` 的 B-01/B-02/B-03/B-04/B-05/B-07/B-08 与 MCP 写门禁/toolset 漏配。
  - `ff9157d` B-02：`path_fill_vertices` 将外轮廓与 holes 合并为同一 `contours` 一次 tessellate；删除逐 hole 实心重绘；新增 nonzero 反向洞口 GPU 用例。
  - `a30aefd` B-01/B-03/B-04：layer-local `local_doc` 改用未缩放文档尺寸，目标纹理按 scale 缩放，`target_rect` 用 doc_w/doc_h；局部 bounds 超 `MAX_CANVAS` 回退整画布；PSD 导出改 `Export/Final` 并加固负坐标 fallback；`MaterialService::compare_cpu_wgpu` 改 `Final`，新增 CPU/wgpu 全尺寸断言。
  - `7606bbe` B-05/B-07/B-08 + MCP：JobQueue 仅计 `queued`/`running`，历史超 `budget*4` 淘汰最旧终态；undo/redo revision 严格递增并清空 frames；`ExecutorGuard` 保护 `render_inner` 早退，`render_layer` 逐条 effect + 显式 flush；`is_edit_tool` 补 `text_on_path`/`scene3d_*add`/`material_layer_add`，清理幽灵名，`capabilities` 补 `scene3d`；toolset 补 `engine_batch`/`engine_apply`/`material_*`/`trace_soft_edges`；删除 `tools/engine.rs` 重复 `"ok"` 键。
  - 验收：ude-gpu 66/66（42 unit + 24 integration，含 ignored）；ude-mcp 53 passed + 6 ignored；ude-service 9 passed；`cargo check --workspace` 0 warning；architecture guard OK。

- 2026-12-10：Phase 0 Batch 4 收尾（B-06 RuntimeConfig、CI、仓库残留、文档同步）。
  - B-06：新增 `RuntimeConfig { cpu_cores, gpu_mode, gpu_memory_mb }`，Session 从 `ude-settings.json` 解析并保存；删除 `unsafe { std::env::set_var }`；`RenderService::with_config` / `GpuRenderer::with_config` 显式接收配置，未设置时回退环境变量；`render_runtime::ensure_renderer` 透传 session 配置。
  - CI：`core.quotepath=false` 前置，新增 architecture guard、`cargo test --workspace`、Python factory 单测、Node guard 单测。
  - 清理：删除 `engine/` 根目录 19 个误追踪实验 SVG/PNG；移除 `ude-gpu/examples/clean_frame.rs` 未使用 `std::path::Path`。
  - 验收：ude-service 10 passed；ude-mcp 53 passed + 6 ignored；ude-gpu 66/66（含 ignored）；`cargo check --workspace` 0 warning；Python factory 26 tests + Node plan guard OK；architecture guard OK；repo hygiene 通过。

- 2026-12-10：P0-A 收口（B-09 / 资源回收时机 / 帧缓存 FIFO / all-targets warning）。
  - B-09：`record_scene3d_layer` / `record_scene3d_gpu_ray_layer` 接收 `base_dir`，材质烘焙不再读进程 cwd；RenderService 保存可选 `base_dir`，ScenePort 使用注入工作区，`ensure_renderer` 从 session workspace 注入。
  - 资源回收：帧末 `recycle_staging`/`recycle_textures` 延后到 `device.poll` 成功之后；分块预算 flush 后先 poll 再复用 staging。
  - 帧缓存：Session 增加 `frame_order: VecDeque`；EngineService insert/remove/clear 与 Session undo/redo 同步维护；`oldest_frame()` 严格 FIFO，重复插入移到队尾。
  - 清理 `ude-matte` examples 与 `ude-mcp` tests 的 warning；`cargo check --offline --workspace --all-targets` 0 warning。
  - 验收：ude-service 11 passed；ude-mcp 53 + 6 ignored；ude-gpu 66/66（含 ignored）；architecture guard OK；repo hygiene 通过。

- 2026-12-10：P0-B 落地 `docs/color-pipeline-contract.md`（2D sRGB + premultiplied 合成）。
  - 2D 工作格式统一 `WORKING_FORMAT = Rgba8Unorm`；目标、MSAA、图层、上传纹理与 2D pipeline target 全部切换，禁止硬件 sRGB 隐式转换。
  - 2D 色值改用 `hex_to_srgb_rgba`；背景 clear 使用 premultiplied；`blend.wgsl` 按 W3C/Adobe 公式在 sRGB 空间计算，输出 premultiplied；`render_inner` / `render_layer` readback 反预乘为 straight。
  - 2D effects/filters 移除旧的 `linear_to_srgb`/`srgb_to_linear` 补偿；3D `scene3d`/ray shader 在输出边界显式 `linear_to_srgb`。
  - 新增 `renders_srgb_contract_values`、`blend_modes_match_srgb_reference`、`semi_transparent_group_keeps_backdrop_visible`；PSD 测试补 composite 逐像素 ≤1 校验；`renders_add_blend_lifts_background` 期望从 linear 修正为 sRGB。
  - 验收：ude-gpu 69/69（42 unit + 27 integration，含 ignored）；ude-mcp 53 + 6 ignored；ude-service 11；`cargo check --workspace --all-targets` 0 warning。

- 2026-12-10：P1-1 Mask 与 Effect/Filter Scope GPU 化。
  - `FrameGraph::Mask` 默认 `PassBackend::Gpu`（仅 `UDE_CPU_FILTER_ORACLE` 回退 CPU）；带 scope 的 GPU effect/filter 不再强制 CPU。
  - 新增 `mask.wgsl`：`mask_only` 做 premultiplied `src * coverage`，`scope_mix` 做 `mix(before, after, coverage)`；Rect/Ellipse/Path coverage、feather/invert/opacity 与 scale 对齐。
  - `FramePassKind::Mask` GPU 分支不再 flush/submit；scoped effect/filter 在同一 encoder 内完成 scope mix。
  - 新增 `gpu_mask_and_scopes_take_one_submit`、`mask_variants_scale_with_review`；旧 scoped filter 测试改为 GPU 默认 + CPU oracle 回退。
  - 验收：ude-gpu 72/72（43 unit + 29 integration，含 ignored）；ude-mcp 53 + 6 ignored；ude-service 11；`cargo check --workspace --all-targets` 0 warning。

- 2026-12-10：P1-2 GPU 性能底座（SDF / 缓存 / R5 benchmark）。
  - `mask.wgsl` 扩展 Rect/Ellipse 解析 SDF，Path 保留蒙版纹理；Rect/Ellipse 零 CPU 像素遍历、零 `stage_rgba` 蒙版上传。
  - GpuRenderer 增加静态图片缓存（最多 64，路径/len/mtime/target/fit）与 Path 顶点缓存（最多 128，doc/layer/transform/path hash）；新增 `image_and_path_caches_hit_on_second_frame`、`analytical_masks_do_not_upload_coverage`。
  - `BenchmarkReport` 增加 `peak_texture_bytes` / `submit_count`；新增 1920×1080 多图层 + 图片 + Path + Mask + GPU Filter benchmark。
  - 实测 R5 1920×1080：mean 49.08ms，p95 64.06ms，peak_texture_bytes 119,382,160，submit_count 1。
  - 验收：ude-gpu 74/74（43 unit + 31 integration，含 ignored）；ude-mcp 53 + 6 ignored；ude-service 12；all-targets 0 warning。
  - 未完成：持久化异步导出 Worker 与真正取消传递仍沿用每次新建 RenderService 的旧路径。

- 2026-12-10：P1-3A 持久化异步导出 Worker + EngineService 统一渲染入口。
  - `render_runtime` 新增单线程懒启动导出 Worker，复用同一 `RenderService`；导出走 `render_with_cancel`，取消标志在入队/渲染前生效。
  - `EngineService` 新增 `render_document/render_layer/render_with_cancel/renderer_ready`；MCP render/scene3d 调用统一收口。
  - `ude-mcp` 移除未使用的 `libloading`。
  - 新增 `export_worker_reuses_one_renderer_and_honours_cancel`。
  - 未完成：`doc_mut/require_doc_mut/set_doc` 仍未删除，`design_support` / `job` / 部分测试仍直写；因此架构门禁未加入“禁止裸写口”规则。
  - 验收：ude-gpu 74/74；ude-mcp 53 + 6 ignored；ude-service 13；all-targets 0 warning。

- 2026-12-10：P1-3B 锁死 EngineService 写边界并迁出 ude-mcp 图像算法（P1 收官）。
  - 删除 `EngineService::doc_mut/require_doc_mut/set_doc`；新增 `EngineCommand::RemoveExtension`；`design_support`、`job`、`render`、`tests` 全部改走 `EngineCommand`。
  - `check-architecture.ps1` 新增：禁止 service 重新暴露裸写方法、禁止 `ude-mcp/src` 使用 `.doc_mut/.set_doc/.require_doc_mut`。
  - 将 `trace/lineart/pool/color_seed/region_fill/soft_edges` 迁入 `ude-service/src/trace_algo/`，ude-mcp 通过 `ude_service::trace_algo::*` 调用；工具行为与测试保持不变。
  - 验收：ude-gpu 74/74；ude-mcp 53 + 6 ignored；ude-service 13；all-targets 0 warning；architecture guard OK；repo hygiene 通过。

- 2026-12-10：P2-1 Rust Skill Runtime（S-01）。
  - 新增 `ude-service::skills`：knowledge 索引加载、SKILL.md/recipe.yaml 按需读取、requires 闭包、conflicts/excludes、enhances 预算填充、block 预算表、assign_skills、PM validate（排除→补全→让位）。
  - MCP 新增 `skill_search/skill_read/skill_assign/skill_validate`，加入 design/session toolset；工具总数 116→120。
  - 单测：真实 `knowledge/index.json` + `plan-before-mutate` 读取；内存图 requires/excludes/enhances/超预算/PM 三步；MCP 四工具端到端。
  - 验收：ude-gpu 74/74；ude-mcp 54 + 6 ignored；ude-service 17；all-targets 0 warning；architecture guard OK；repo hygiene 通过。
  - S-01 标 PARTIAL：运行时与入口已落地，但 192 份 drafts 未批量审批，真实 published 索引仍仅 1 项。

- 2026-12-10：P2-2 MCP 按需索引/Schema 懒加载与大返回落盘。
  - 新增 `tools_index`（从 schemas 自动派生 name/group/brief/mode，支持 group/query）与 `tools_schema`（names/name、unknown）。
  - `UDE_MCP_TOOL_SURFACE=compact` 时 tools/list 只保留 12 个核心入口，tools/call 仍全量路由；默认 full 向后兼容。
  - `doc_get` 支持 inline/summary/file；file 写 `cache/doc-r<revision>.json`。`render_preview/render_export` 支持 `inline_image=false`，不返回 base64 图片块。
  - 新增 `tools_index_and_schema_are_derived_from_registry`、`doc_get_summary_and_file_modes`、`render_preview_can_omit_inline_base64`。
  - 验收：ude-gpu 74/74；ude-mcp 58 + 6 ignored；ude-service 17；工具总数 122；all-targets 0 warning；architecture guard OK；repo hygiene 通过。

- 2026-12-10：P2-3 工具模式 HTTP 服务与 doctor 自检。
  - `ude serve`：仅绑定 127.0.0.1；GET /health、GET /manifest、POST /rpc；按 X-UDE-Session / params._session 隔离 EngineService；新会话 design_mode=tool、plan_lock=false；4 MiB 请求上限，非法 JSON 返回 -32700。
  - `ude doctor`：workspace/fonts/gpu/ffmpeg/vulkan 五项检查；ok 为无 error；CLI JSON 输出，error 时退出码 1。
  - `ude-mcp::handle_jsonrpc` 复用 stdio server 路由；新增 examples/tool-mode-http.mjs 零依赖示例。
  - 新增 `doctor_reports_all_five_checks_with_valid_shape`、`health_manifest_and_stateful_sessions`。
  - 验收：ude-gpu 74/74；ude-mcp 58 + 6 ignored；ude-service 18；ude-cli 1；all-targets 0 warning；architecture guard OK；repo hygiene 通过。

- 2026-12-10：P2-4 人机轻协同闭环（P2 核心收官）。
  - `review_preview overlay=true`：非破坏性 #L1/#L2 包围盒与内置 5×7 点阵标签；返回 overlayLayers。
  - 新增 `review_contact_sheet`：2–9 张候选图拼版、#1/#2 编号条、inline_image 遵循环境变量。
  - 新增 `brand_kit`：set/get/save/load/list/validate；palette/allowed_colors/fonts 校验；持久化 brand-kits/<id>.json。
  - 新增 service 单测 overlay/contact sheet/brand kit 与 MCP 端到端测试。
  - 验收：ude-gpu 74/74；ude-mcp 60 + 6 ignored；ude-service 21；ude-cli 1；工具总数 124；all-targets 0 warning；architecture guard OK；repo hygiene 通过。

- 2026-12-10：S2-A Skill v2 schema、Studio、specialty 平级层与 legacy 归档。
  - schema 增加 specialty layer 与 v2 可选字段；categories 增加 5th specialty 层、profile 改“体裁”、补 trunk categories。
  - Python factory：specialty 发布目标 `knowledge/specialties/<id>`、index v2 字段、五段 H2 校验、curated-v2 style 仅 warning、Studio 五层筛选/code 排序/schema v2 卡片/Markdown feedback/batch-review。
  - Rust skills 支持 specialty path 与 v2 可选索引字段（code/codeLabel/nameZh/schemaVersion/stage/blockTypes/enhances/softTensions/alternatives）。
  - legacy：`output/research` 目录 0；backup 193；taxonomy 表 193 行（含表头/分隔共 195 行），无绝对 Windows 路径。
  - 验收：Python 30 tests（1 skipped）；Rust ude-gpu 74 / ude-mcp 60 + 6 ignored / ude-service 21 / ude-cli 1；all-targets 0 warning；architecture guard OK；repo hygiene 通过。

- 2026-12-10：S2-C `fill_opacity`、角度标定、Skill 子文件与 recipe 参数校验。
  - `LayerSpec/Layer.fill_opacity` 支持 Photoshop Fill%/Opacity% 分离；GPU 图层在 effects 前保留全轮廓，fill_opacity=0 时效果仍可见；MCP add/path/update/schema 已接入。
  - `light_offset` 8 向标定：0 光上/影下，45 光右上/影左下，90 光右/影左，135 光右下/影左上，180 光下/影上，225 光左下/影右上，270 光左/影右，315 光左上/影右下；bevel 亮边在光对侧，`depth_px=depth*size`，玻璃建议 0.5–2.0。
  - `skill_read` 支持 `file`（cards/examples）与 `section`，默认返回 `files[]`；Studio detail 返回 subfiles 并支持 tabs。
  - `validate.py` 增加 recipe required keys、blend/effect/filter 类型、scope 结构校验；`image_add.path` 明确报错改用 `src`。
  - 验收：GPU 77/77；MCP 60 + 6 ignored；service 22；CLI 1；Python factory 31（1 skipped）；all-targets 0 warning；architecture guard OK；repo hygiene 通过。

- 2026-12-11：P3-A 严格输入与水生命校验。
  - `ude-scene3d` 输入结构启用 `serde(deny_unknown_fields)`，拒绝 `fov_deg` / `center` / `rotation_deg` / `metallic` 等静默别名；`MaskSpec` scope 同样严格。
  - `image_add` 在创建图层前检查工作区源文件存在；缺失立即报清晰错误，不再延迟到渲染。
  - 新增 `tools/factory/waterlife_check.py`：`validate-brief` 与 `plate-summary`，含 Notan/massing sidecar；新增结构/隔离与图像摘要单测。
  - 证据：`ude-scene3d` 15 tests、`ude-core` 33 tests、`ude-mcp` 串行 61 tests；T01–T12 recipe scope/scene3d 字段复核 12/12。
