# 源码级深度审查、管线评估与产品收口建议（方向稿）[Gemini-Neon]

> **status: PLANNED / AUDIT（2026-12-10）**
> **标记：`[Gemini-Neon]`**
> 本文是基于 `v0.8.462`（HEAD `f348c77`）全仓源码、`docs/` 现状文档及 19 篇 `docs/方向研究/` 方向稿交叉核查后形成的独立深度审查与优化建议稿，**不代表现状，不自动进入 `architecture.md §12` active 清单**；落地执行需经单独需求单拆解。
> 关联：[current-state.md](../current-state.md)、[architecture.md](../architecture.md)、[code-quality-audit-current.md](../code-quality-audit-current.md)、[render-pipeline.md](../render-pipeline.md)、[engine-service.md](../engine-service.md)、[roadmap-r11.md](../roadmap-r11.md)、[engine-kernel-boundary.md](engine-kernel-boundary.md)、[complex-effects.md](complex-effects.md)、[mcp-optimization.md](mcp-optimization.md)、[product-design-audit.md](product-design-audit.md)、[repo-cleanup-direction.md](repo-cleanup-direction.md)。

## 0. 一句话结论

**UDE 的“Document-first + 审美与渲染分离 + MCP 原生”底座方向正确，但源码实证暴露出多处高频路径的 P0 正确性 Bug（0.5× Review 局部图层放大裁切、Path 镂空失效、PSD 合成回退失真、Job 队列 17 次后永久卡死、部分 3D/Text 工具绕过 `planLock` 与 `undo`），且部分方向稿（如三帧在飞游戏级管线、五维大一统 Scene IR）相对 Headless 离线设计引擎的真实负载存在明显过度设计。下一步应先修实证缺陷并补齐 CI，再收紧真服务边界与 GPU 缓存，最后聚焦 2D + 动态图文 + `tool` mode 推进可发布的 `v1.0`。**

---

## 1. 审计范围与增量说明

本次审查直接核对了 `engine/` 下全部 11 个 Rust crate 源码、`.github/workflows/hygiene.yml`、`tools/dev/` 门禁脚本以及 `docs/` 权威文档与方向稿：

- **已确认且不重复展开**：`E-10` 目录与文件拆分、`ude-mcp/src/lib.rs` 收口为索引层、[code-quality-audit-current.md](../code-quality-audit-current.md) 的 `H1`（autosave/atlas/cache/proxy 静默吞错修复）以及 [product-design-audit.md](product-design-audit.md) 的宏观产品定位分析。
- **本稿核心增量**：
  1. 现有文档尚未记录的 **9 项源码实证运行时缺陷与安全/并发隐患**；
  2. `EngineService` 表面封装与 `ude-mcp` 门禁/toolset 漏洞的精确定位；
  3. 对 `ude-gpu` 色彩空间、缓存缺失以及 `engine-kernel-boundary.md`（三帧流水 / 五维 IR）的技术反驳与替代路线；
  4. 可直接拆单执行的分阶段优化路线与机械验收口径。

---

## 2. 代码质量深度审查（源码实证）

### 2.1 高危运行时缺陷清单（建议 P0/P1 优先止血）

| ID | 优先级 | 缺陷摘要 | 源码位置 | 机理与影响 |
|---|---|---|---|---|
| **B-01** | **P0** | **`Review` 预览（`scale != 1.0`）局部图层 2× 放大裁切** | [`engine/crates/ude-gpu/src/frame.rs#L169-L206`](../../engine/crates/ude-gpu/src/frame.rs#L169-L206)<br>[`engine/crates/ude-gpu/src/lib.rs#L1431-L1569`](../../engine/crates/ude-gpu/src/lib.rs#L1431-L1569) | 对无 effect/mask 的简单层，`render_inner` 创建 `local_doc = Document::new(lw, lh, ...)`（`lw = bw * scale`），但 `local_layer.w/h` 仍为未缩放的文档坐标。`solid_vertices`/`path_*`/`textured_vertices` 用 `doc.canvas()`（即 `lw, lh`）做 NDC 归一化，导致所有 `render_preview`（`RenderStage::Review` 强制 `scale ≤ 0.5`）把普通 Rect/Ellipse/Path/Image/Video **放大 2 倍并裁切到左上 1/4**。 |
| **B-02** | **P0** | **Path 镂空（`holes`）失效，变为实心叠加** | [`engine/crates/ude-gpu/src/lib.rs#L987-L1005`](../../engine/crates/ude-gpu/src/lib.rs#L987-L1005) | `path_fill_vertices` 先对 `[top]` 单独调用 `tessellate_contours`，再循环对每个 `[hole]` 单独以相同 `path.fill` 调用 `tessellate_contours`，而非将 `[top, holes...]` 联合传入做 even-odd/nonzero 绕数裁剪，导致洞口被实心重绘而非挖空。 |
| **B-03** | **P0** | **PSD 导出强制走 0.5× 预览并跌入残缺 CPU 合成** | [`engine/crates/ude-mcp/src/tools/render.rs#L234-L298`](../../engine/crates/ude-mcp/src/tools/render.rs#L234-L298) | PSD 导出要求 `scale == 1.0`，却用 `RenderStage::Review`（`effective_scale = 0.5`）渲染 `composite`，导致 `composite.rgba.len() == expected` 恒为 `false`。每次导出白跑一次半分辨率 GPU 渲染，随后回退至朴素 CPU alpha-over 循环——**丢弃画布背景色、图层 opacity、17 种 blend mode、全画布 filter**，且负坐标 `layer.x/y < 0` 转 `usize` 会触发整数下溢。 |
| **B-04** | **P0** | **`material_compare` 跨后端比对必错/必崩** | [`engine/crates/ude-service/src/lib.rs#L240-L277`](../../engine/crates/ude-service/src/lib.rs#L240-L277)<br>[`engine/crates/ude-mcp/src/tools/scene3d.rs#L198-L224`](../../engine/crates/ude-mcp/src/tools/scene3d.rs#L198-L224) | `compare_cpu_wgpu` 中 CPU 渲染 `width × height`，wgpu 传 `RenderStage::Review`（`0.5×`，仅 1/4 字节数）；`image_metrics` 逐字节错位计算导致 MAE/RMSE/PSNR 全部失真，随后 `encode_image(..., width, height, &native, None)` 因缓冲区长度不匹配报错。 |
| **B-05** | **P0** | **异步 `JobQueue` 达 16 次后会话永久拒绝新任务** | [`engine/crates/ude-service/src/session.rs#L67-L99`](../../engine/crates/ude-service/src/session.rs#L67-L99) | `JobQueue::create` 检查 `inner.jobs.len() >= self.budget`（16），但 `jobs` 表从不驱逐 `succeeded`/`failed`/`cancelled`/`interrupted` 任务，也不按活跃态统计。长会话第 17 次异步导出必报 `job budget exceeded`。 |
| **B-06** | **P1** | **构造函数内 `unsafe { std::env::set_var }` 存在 UB 风险** | [`engine/crates/ude-service/src/session.rs#L407-L426`](../../engine/crates/ude-service/src/session.rs#L407-L426) | `Session::load_workspace_settings()` 直接改写进程全局环境变量（`RAYON_NUM_THREADS`/`UDE_GPU_MODE`/`UDE_GPU_TEXTURE_BUDGET_MB`）。在并发测试或未来多会话 HTTP 服务下构成多线程数据竞争 UB，且造成跨会话污染。 |
| **B-07** | **P1** | **`undo()` 回退 `revision` 引发帧缓存碰撞 + 随机驱逐** | [`engine/crates/ude-service/src/session.rs#L465-L484`](../../engine/crates/ude-service/src/session.rs#L465-L484)<br>[`engine/crates/ude-service/src/command.rs#L624`](../../engine/crates/ude-service/src/command.rs#L624)<br>[`engine/crates/ude-mcp/src/tools/render.rs#L38-L74`](../../engine/crates/ude-mcp/src/tools/render.rs#L38-L74) | `undo()` 将 `revision` 改回旧值且未清理 `frames`，而 `frame_id` 仅依赖 `revision` 不含文档内容哈希；“编辑→预览→撤销→新编辑→预览”会命中旧分支缓存。另 `oldest_frame()` 使用 `HashMap::keys().next()` 实为随机淘汰。 |
| **B-08** | **P1** | **`render_inner` 早退污染 `FrameExecutor`；`render_layer` 含无效空提交** | [`engine/crates/ude-gpu/src/frame.rs#L71-L87`](../../engine/crates/ude-gpu/src/frame.rs#L71-L87)<br>[`engine/crates/ude-gpu/src/frame.rs#L598-L607`](../../engine/crates/ude-gpu/src/frame.rs#L598-L607) | `render_inner` 在 `executor.begin()` 后若触发取消或参数校验失败，未调用 `executor.end()` 即返回，导致 `deferred` 滞留为 `true`。`render_layer` 连续两次调用 `self.submit_many(Vec::new())`（空 Vec 直接 return）为纯 no-op。 |
| **B-09** | **P2** | **3D 材质贴图基准目录硬编码 `current_dir()` / `"."`** | [`engine/crates/ude-gpu/src/content.rs#L404-L409`](../../engine/crates/ude-gpu/src/content.rs#L404-L409)<br>[`engine/crates/ude-service/src/lib.rs#L194`](../../engine/crates/ude-service/src/lib.rs#L194) | `record_scene3d_gpu_ray_layer` 与 `RenderService as ScenePort` 未透传 `base_dir`/workspace，当进程 cwd 与 `UDE_WORKSPACE` 不一致时，3D `MaterialGraph` 外部贴图无法解析。 |

### 2.2 分层边界与工程卫生债

1. **`EngineService` 封装仍偏形式化**：
   - [`engine/crates/ude-service/src/command.rs#L600-L687`](../../engine/crates/ude-service/src/command.rs#L600-L687) 的 `EngineService` 暴露了 80+ 个逐字段透传 getter/setter，包括 `doc_mut()`、`set_doc()`、`require_doc_mut()`、`bump_revision()`、`set_jobs()`，实质等价于手动 `DerefMut`；
   - [`tools/dev/check-architecture.ps1`](../../tools/dev/check-architecture.ps1) 仅检查 `ude-mcp/src/tools/*.rs` 中的 `require_doc_mut` 与 `session.doc =`，未拦截 `doc_mut()` / `set_doc()`；
   - `LayerUpdate`（[`command.rs#L89-L107`](../../engine/crates/ude-service/src/command.rs#L89-L107)）反序列化后又经 `to_value()` 转回 `serde_json::Value` 交给 `update_layer_from_args` 解析，形成“伪强类型”往返开销。
2. **Crate 依赖与算法滞留**：
   - [`engine/crates/ude-core/Cargo.toml`](../../engine/crates/ude-core/Cargo.toml) 直接依赖 `ude-scene3d`，把整套 CPU 光追与材质求值器拉进了核心 schema crate；
   - [`engine/crates/ude-mcp/Cargo.toml`](../../engine/crates/ude-mcp/Cargo.toml) 仍直接依赖 `libloading`、`image`、`ude-encode`、`ude-project`、`ude-scene3d`，且 `ude-mcp/src/` 仍驻留 `lineart.rs`、`color_seed.rs`、`region_fill.rs`、`soft_edges.rs`、`trace.rs`、`pool.rs` 及 61 KB 的 `tools/trace.rs`，`lib.rs` 仍需 `#![recursion_limit = "512"]`。
3. **CI 门禁薄弱与产物残留**：
   - [`.github/workflows/hygiene.yml`](../../.github/workflows/hygiene.yml) 仅运行 `check-repo-hygiene.ps1` 和 `cargo check --workspace --locked`，未接入 `check-architecture.ps1`、`cargo test`、`cargo clippy` 以及 Python/Node 单元测试；
   - `engine/` 根目录仍被 git 跟踪 19 个实验输出 SVG/PNG（含 524 KB 的 `edge-two-sided.svg` 等约 800 KB 产物），违背 [project-layout.md](../project-layout.md)；
   - [`engine/crates/ude-mcp/src/tools/engine.rs#L103-L104`](../../engine/crates/ude-mcp/src/tools/engine.rs#L103-L104) 存在连续重复键 `"ok": !failed`。

---

## 3. MCP 工具面深度审查

### 3.1 权限门禁与 Toolset 路由漏洞（源码实证）

1. **多个写工具漏登 `is_edit_tool`，绕过硬门禁与撤销栈**：
   对照 [`ude-mcp/src/lib.rs#L136-L204`](../../engine/crates/ude-mcp/src/lib.rs#L136-L204) 与 `dispatch_tool`：
   - `text_on_path`、`scene3d_add`、`scene3d_layer_add`、`scene3d_vulkan_add`、`material_layer_add` 均向 `Document` 写入新图层，但**均不在 `is_edit_tool` 白名单内**；
   - 直接后果：① 绕过 `planLock`、`architecture_required`、只读 `actor_role`（子代理）以及 `executor` recipe 门禁；② 不触发 `snapshot()`/`commit()`，**不进 `undo` 栈、不涨 `revision`、不触发 `autosave`**；
   - 同理，`project_shot_patch` / `project_shot_add` / `project_commit` 等工程写工具未受写门禁保护；`execute_on_session` 第 197 行还残留已不存在的工具名 `"trace_draw" | "trace_curve_fit"`。
2. **`tool_in_toolset` 存在关键漏配**：
   [`ude-mcp/src/catalog.rs#L19-L108`](../../engine/crates/ude-mcp/src/catalog.rs#L19-L108) 中：
   - 引擎推荐的批量主入口 **`engine_batch` / `engine_apply`**，以及 `material_*`、`trace_soft_edges`、`recording_*`，在 `UDE_TOOLSET=design`（及除 `all` 外的所有子集）下**全部被过滤消失**；
   - `scene3d` toolset 仅含 3 个预览/Vulkan 工具，割裂了 `scene3d_add` / `scene3d_layer_add` 与 `material_*`；
   - [`capabilities_result`](../../engine/crates/ude-mcp/src/lib.rs#L423) 的 `layers.types` 遗漏 `"scene3d"`。

### 3.2 工具面膨胀与上下文成本治理建议

- **先语义收敛，再按需加载**：116 个工具（`schemas.rs` 84 KB）中，仅图层添加就有 11 个工具，历史 trace 族占 10 个，`.udep` 工程操作占 19 个。[mcp-optimization.md](mcp-optimization.md) 的“L1 索引常驻 + L2 按需 schema”思路正确，但若不先压缩语义冗余，只做动态检索会让每次操作多付 1 轮往返延迟。建议将高频核心工具折叠至 **35–45 个声明式工具**（如统一 `layer_add(kind, ...)`、批量变更归口 `engine_batch`），长尾与实验工具再走按需 schema；
- **默认大返回落盘 + 缩减预览缓存内存**：`render_preview` / `render_export`（[`tools/render.rs#L70,L128,L362`](../../engine/crates/ude-mcp/src/tools/render.rs#L70)）默认内联 base64 图片，且 `CachedFrame` 同时常驻压缩 `bytes` 与未压缩 `rgba`（4K × 16 帧 ≈ 530 MB RAM）。建议默认返回路径与摘要（`inlineImage` 显式 opt-in），`CachedFrame` 只保留压缩字节或按需解码；
- **消除跨文档数字漂移**：`README.md`（112 tools）、`current-state.md`（116 tools）、`tool-inventory.md` 口径不一致，应由单测/脚本自动生成单一事实源。

---

## 4. 渲染管线规划深度审查

### 4.1 当前 `ude-gpu` 管线的真实瓶颈

1. **色彩空间与预乘 Alpha 契约不一致**：
   [`engine/crates/ude-gpu/src/blend.wgsl#L190-L207`](../../engine/crates/ude-gpu/src/blend.wgsl#L190-L207) 在 `Rgba8UnormSrgb` 渲染目标上执行混合，导致 Photoshop 混合模式（`Overlay`/`Screen`/`SoftLight`/`Hue`/`Luminosity` 等）实际跑在**线性光空间**，与 PS/CSS 及 CPU `effects.rs`（sRGB 空间）产生系统性色差；同时未对透明 Group/Precomp 的 `backdrop` 反预乘，却输出非预乘 `co`，导致半透明嵌套边缘发黑/发亮。
2. **静态图片与 Path 几何零缓存**：
   - [`content.rs#L295-L307`](../../engine/crates/ude-gpu/src/content.rs#L295-L307) 每帧重新 CPU 解码/缩放并 `stage_rgba` 上传图片；
   - [`lib.rs#L1009-L1089`](../../engine/crates/ude-gpu/src/lib.rs#L1009-L1089) 每帧 CPU 扫描线梯形化重建 Path 顶点（含 $O(E^2)$ 交点求算，超过 512 边静默跳过导致自交破面），每帧新建 `wgpu::Buffer`；
   - [`tools/render.rs#L174-L185`](../../engine/crates/ude-mcp/src/tools/render.rs#L174-L185) 异步导出每个任务都新建完整 `GpuRenderer`（重新编译 26 个 Pipeline + 加载系统字体库），且在渲染期间不检查 `cancelled`。
3. **资源回收早于 GPU Fence 完成**：
   [`frame.rs#L305-L318`](../../engine/crates/ude-gpu/src/frame.rs#L305-L318) 分块提交与 [`frame.rs#L489-L510`](../../engine/crates/ude-gpu/src/frame.rs#L489-L510) 帧末提交后，在 `device.poll` 之前即回收 `staging_buffers` 和 `textures`，存在多块覆盖风险。
4. **单层导出多效果强退 CPU**：
   [`frame.rs#L595`](../../engine/crates/ude-gpu/src/frame.rs#L595) 的 `render_layer` 一次传入全部 `effect_indices`，跳过 [`effects_impl.rs#L402`](../../engine/crates/ude-gpu/src/effects_impl.rs#L402) 的单条 GPU 快速路径，导致 PSD 导出中凡有 ≥2 个效果的图层均强退 CPU readback。

### 4.2 对现有管线方向稿的批判性研判

| 方向稿 | 研判 | 理由与替代方案 |
|---|---|---|
| [render-pipeline.md](../render-pipeline.md)（`R1–R6`） | **高优先级推进** | 统一 `EngineService::render(RenderRequest)`、收编 2D/3D/Vulkan、补齐 `R5` 服务级 benchmark、把 Mask/Scope 迁上 GPU，是直接解决当前性能与架构碎片化的最短路径。 |
| [engine-kernel-boundary.md](engine-kernel-boundary.md) §7（三帧在飞双管线） | **建议暂缓 / 降级** | 三帧在飞（Snapshot N / Command N-1 / Resource N-2，3× 显存峰值，1–2 帧延迟）面向 **60fps 实时交互游戏循环**。UDE 当前为 **Headless 离线引擎**（Live Studio `DEFERRED`），静态单帧根本无 N-1/N-2 帧；离线视频各帧 `evaluate(frame)` 相互独立，采用 **CPU 并行预准备 + 单渲染器顺序 GPU 录制 + 双槽异步 Readback 管道直喂 FFmpeg** 即可吃满吞吐，复杂度仅为三帧流水的 1/5。 |
| [engine-kernel-boundary.md](engine-kernel-boundary.md) §3（五维大一统 `Scene IR`） | **警惕过度抽象** | 用单一 IR 同时承载 2D 排版、3D 场景图、Web DOM（flow/flex/grid/CSS）与物理仿真，极易滑向弱类型属性袋（Inner-Platform 反模式）。建议改为 **共享 Core Substrate（资产、时间线、命令/事务、作业、能力声明）+ 强类型领域子图（2D Document / 3D Scene / DesignGraph）**。 |
| [complex-effects.md](complex-effects.md)（统一 `DesignGraph`） | **条件成立，分步落地** | 先把 Mask 与 Effect/Filter Scope 迁上 GPU 消除全画布回读断点，再用 5–6 个基础可融合 GPU 算子验证 `DesignGraph` 性能不劣于单 shader 预设，再评估水墨/流体等论文线。 |

---

## 5. 产品设计定位审查与取舍建议

1. **收缩 `v1.0` 发版边界，停止“万物皆引擎”并行扩张**：
   - 版本已到 `v0.8.462`（仍未发布），19 篇方向稿却横跨 2D、视频、3D/Vulkan、自研矢量化、录屏、Wwise/VST3 音频、Web 交互演出与物理仿真；
   - 建议锁定 **`v1.0` 唯一硬主场**：**强规范、可局部返修的 2D 平面/品牌物料 + 文档驱动的可复用动态图文/短片**，并与外部 AIGC 划清“生成管像素素材，UDE 管结构/文字/合成”的分工红线；
   - 3D/Vulkan、`ude-vectorize`、录屏、`R11-1/2/3` 全部以独立 feature / 实验包隔离，不阻塞 2D 主干发版。
2. **扭转 Skill 体系“供给过剩、消费为零”的失衡**：
   - `tools/factory/` 已累计产出 192 份未审 draft，而仓库仅发布 1 份（`plan-before-mutate`）且 Rust Runtime（`S-01`）尚未开工；
   - 建议暂停批量造草稿，先精选 **10–15 个高频排版/色彩/版式 Skill** 跑通 `S-01` 与端到端成图 A/B 验收，并将 `Style Contract` 产品化为可复用的 **Brand Kit**。
3. **补齐人机轻协同与外部生态入口**：
   - 保留 Headless 克制（不做重型 Studio），但补上 **`rules` 前置 Explore 多方案拼版（Contact Sheet）** 与 **轻量 Review 编号叠加图（`#L1`/`#L2` 包围盒索引）**，解决模糊探索慢与局部改图指代难；
   - 优先交付 **`R11-4`（`tool` mode HTTP JSON-RPC + SDK）** 与 **`R11-5`（`ude doctor` 环境自检）**，让外部工作流可直接把 UDE 当作“可编程 Headless PS/AE”集成调用；
   - Settings 面板拆分“创作者视图（设计语言质量档与模式）”与“开发者高级折叠区（`planLock`/`SPP`/`Vulkan`）”。

---

## 6. 分阶段优化路线与机械验收（供立项参考）

### Phase 0：止血、正确性与 CI 底线（1–2 周）

| 项 | 动作 | 机械验收 |
|---|---|---|
| **0.1 修 P0 渲染/导出缺陷** | 修 `B-01`（`local_doc` 坐标系缩放）、`B-02`（`path.holes` 联合裁剪）、`B-03`（PSD 改 `RenderStage::Final`）、`B-04`（`compare_cpu_wgpu` 改 `Final`） | 新增 `scale=0.5` 全图层单测、`holes` 中心透明单测、PSD 含 blend/filter 回归测试、`material_compare` 尺寸与 PSNR 断言全绿 |
| **0.2 修会话与门禁漏洞** | 修 `B-05`（`JobQueue` 仅计活跃并淘汰完成项）、`B-06`（去除 `unsafe set_var`，改 `RuntimeConfig`）、`B-07`（单调 `revision` + 内容哈希 `frame_id` + FIFO/LRU 缓存）、`B-08`（`FrameExecutor` RAII Guard + `render_layer` 修复）；补全 `is_edit_tool` 与 `catalog.rs` toolset 漏配 | 连续创建 32 个异步导出任务不报 budget 错误；只读 `subagent` / `planLock=on` 调用 `text_on_path` / `scene3d_layer_add` / `material_layer_add` 被拒绝；`UDE_TOOLSET=design` 包含 `engine_batch` |
| **0.3 补齐 CI 与卫生** | `.github/workflows/hygiene.yml` 接入 `check-architecture.ps1`、`cargo test --workspace`、`cargo clippy`、Python/Node 单测；清理 `engine/*.svg`、`engine/*.png` 残留 | PR CI 全绿；`git ls-files engine/*.svg engine/*.png` 为空 |

### Phase 1：服务真边界与渲染核心性能（2–4 周）

| 项 | 动作 | 机械验收 |
|---|---|---|
| **1.1 收紧 `EngineService` 边界** | 移除 `EngineService::doc_mut`/`require_doc_mut`/`set_doc`，扩展 `check-architecture.ps1` 拦截；将 `ude-mcp` 残留 trace/lineart 算法迁出并移除 `libloading`/`image` 依赖；解耦 `ude-core` 对 `ude-scene3d` CPU 光追实现的依赖 | `ude-mcp/Cargo.toml` 不再依赖 `libloading`/`image`；`EngineService` 零裸 `&mut Document` 公开方法 |
| **1.2 GPU 管线核心加速与对齐** | 修复 `blend.wgsl` 色彩空间与透明组预乘契约；增加 GPU 静态图片纹理缓存与 Path 顶点缓存；将 Mask 与 Scope 迁上 GPU Shader；异步导出复用持久化渲染 worker 并响应 `cancelled`；资源回收延后至 `device.poll` 之后；建立 `R5` 1080p/4K benchmark | 1080p 含 Mask/Scope 帧 `submit_count == 1`；重复帧图片不重复解码上传；`ude benchmark` 输出稳定基线 |

### Phase 2：工具面瘦身、产品闭环与 `v1.0` 发布（4–8 周）

| 项 | 动作 | 机械验收 |
|---|---|---|
| **2.1 MCP 语义收敛 + 按需化** | 将 116 工具折叠为 ~35–45 个核心声明式工具（保留旧名 alias）；实现 L1 索引 + 按需 schema + 大返回默认落盘；脚本自动生成工具数/测试数单一事实源并落实 `repo-cleanup-direction.md` | 常驻工具描述 token 下降 ≥60%；`README` / `current-state` / `tool-inventory` 工具数零漂移 |
| **2.2 产品体验与外部集成** | 交付 `R11-4`（`tool` mode HTTP JSON-RPC + 最小 SDK）、`R11-5`（`ude doctor`）；新增 Review 编号叠加图（`#L1`…）与 `rules` 前置 Explore 拼版；精选 10–15 个 Skill 打通 `S-01` 并包装 `Brand Kit` | 外部脚本无 Agent 经 HTTP 完成建文档→排版→导出；`ude doctor` 可准确诊断字体/FFmpeg/GPU 缺失；2D+视频主干具备可发布 `v1.0` 候选基线 |
