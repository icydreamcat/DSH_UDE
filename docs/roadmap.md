# 路线图（M0–M10）

> 历史路线图。当前执行清单：[master-backlog.md](master-backlog.md)。

> 只用于排序，不是时间承诺。详细架构见 [architecture.md](architecture.md)，当前差距见 [gap-audit.md](gap-audit.md)。

| 里程碑 | 目标 | 完成判据 | 状态 |
|---|---|---|---|
| **M0 架构基线** | 文档、布局、决策、风险 | 六份子文档 + 本仓库布局评审通过 | `[~]` |
| **M1 引擎骨架** | Rust workspace + 最小 MCP server + 一张 PNG | `cargo test` 绿；MCP 初始化/工具可跑；`render_preview` 出图 | `[x]` |
| **M2 静态 GPU** | 图层 / 文字 / 图片 / 效果 / 混合 | 静态海报可渲染；PNG/JPEG/WebP；GPU golden test | `[x]` 主体完成；path fill/holes、rich runs、vertical、text-on-path 已补 |
| **M3 PSD** | 顶层可视图层导出 | 3 层 PSD 可读回；限制报告 | `[x]` |
| **M3.5 地基** | schema v3 / transform / mask / scope / command / undo / jobs | 文档 v3 可回读；mask/scope 出图；undo/async job 可用 | `[x]` |
| **M3.6 可编辑/视频** | 图层/effect/filter 原地参数；数值 keyframe；MP4/WebM/GIF | 调参不重建；keyframe 求值；视频 job 完成 | `[x]` |
| **M4 动态** | 关键帧/帧渲染/视频 | 10s 1080p MP4/WebM/GIF；音频 mux；取消/续渲 | `[x]` 主体完成；audio envelope / proxy 消费未做 |
| **M5 Skill 运行时** | schema/validator/compiler/search/read/compile | skill 可编译成 plan；capability 检查 | `[~]` 只有 schema/validator + 1 published rule |
| **M6 Factory** | 半自动研究 → draft → 评审 → publish | 23 style + 5 technique 走完全流程 | `[~]` 192 个 draft 包（178 pending + 14 approved） |
| **M7 硬化** | 性能/显存/恢复/fuzz/回归 | 4K/1080p 性能预算；kill -9 恢复；CI | `[ ]` |
| **M8 生产工具链** | UDE static（GPU batch）→motion→skill→人审的可重复视频管线 | 操作模式变化：作者单位=shot；迭代=patch/diff；错误=提交前；复用=风格系统；恢复=最后一个成功 shot（不是调用次数） | `[~]` 30s proof 已跑通；5min 未验证 |
| **M9 工程容器** | `.udep` 可随机访问、分段校验、事务写入、shot 级 patch | `project.open/index/shot.get` 可用；JSON 可 import/export；损坏恢复测试通过 | `[~]` 第一版 header/TOC/shot 随机读取、shot patch、asset relink、commit/compact、preview、JSON export/import、`.bak` 自动恢复 已实现；FlatBuffers/journal replay 未做 |
| **M10 3D/lighting** | scene3d 基础模块 → precomp → GPU hybrid | raster/raytrace/pathtrace 可验证；静态 precomp 合并；GPU hybrid 预算 | `[~]` native Scene3d + GPU raster/raytrace/pathtrace + Vulkan snapshot + MaterialGraph atlas |

## 当前焦点

**当前 P0（v0.8.36）：DSH plugin panel + mask production + material PBR completion + skill runtime。**

> 重要边界：平面设计能力已经在 UDE 内部；`DSH_GraphicDesign_Tools` 只是前身/实现参考，生产时**不调用旧引擎**。所有静态设计、效果、PSD、运动、视频都在 UDE 内完成。
>
> 性能边界：UDE static stage 必须 GPU-first。静态合成已在 GPU；下一步把 effects/filters、批量基础素材、纹理池移到 GPU。视频里同一批基础素材会被复用，CPU readback/upload 是批量生产的瓶颈，GPU 才是合适场合。

不是继续批量加 skill，也不是继续堆 effect。2026-10-27 的 5 分钟视频复盘证明：

- 能渲染 ≠ 能设计；
- 能出片 ≠ 能稳定生产；
- 整图铺底 + 底部标题 = PPT；
- 同一张图被四个槽位复用 = 数据绑定错误；
- 把 `outerGlow` 直接套文字 = 硬边色块；
- 先铺 5 分钟再验证语法 = 返工。

## M8 验收：看操作模式，不看调用次数

**不要**用“3–5 次调用完成一个片子”当验收标准。
调用次数可以被“把更多东西塞进一个 JSON”优化，但操作模式没有变。

M8 要看的是工作方式是否发生这些变化：

| 之前 | 之后 |
|---|---|
| 写整份 document JSON | 描述一个 shot / 设计动作 |
| `doc_load` 整份文档 | patch 一个 shot，返回 diff |
| 渲染后才发现错误 | 提交时 preflight 拦住 |
| 人看原始几何/字段 | 人看 plan + 低清 preview |
| 改一处要重建整份 | 只改受影响的 shot/layer |
| 每个项目从零写 | 复用 profile/style/technique + shot 模板 |
| 崩溃后从 JSON 重来 | 恢复最后一个成功 shot/事务 |
| agent 当 JSON 转录员 | agent 当导演/设计助手 |

验收场景：

1. 给 brief + 资产，能做出 3 个镜头的序列，**全程不手写 document JSON**。
2. 改第 2 个镜头，不影响第 1/3 个镜头，能看到 diff。
3. 缺资产、重复绑定、时间越界在渲染前被拦住。
4. 同一套 style system 能复用到第二个序列，而不是复制一套数值。
5. 会话崩溃后能回到最后一个成功 shot，不需要重新 `doc_load`。

硬指标可以记录为诊断（改一个 shot 的时间、上下文大小、返工次数），但**不作为目标**。目标是操作模式变了。

## 当前事实

- `knowledge/index.json` 只有 1 条 published：`logic/plan-before-mutate`；
- 14 个 approved draft（其中 `plan-before-mutate` 与已发布版本重复；`logic/design-principles` 是其中之一）；
- 192 个 draft 包：178 pending + 14 approved（20 logic + 121 technique + 23 style + 28 profile）；
- 没有 `skill.search/read/compile/categories`；
- 没有 selector / resolver / compiler；
- `@local/dsh-ude-preset` 已安装，guard 是 preset-scoped；尚未在真实 UDE session 验证；
- 30 秒 1080p motion proof 已完成；5 分钟成片尚未完成；
- 视频导出 ffmpeg stderr/stdin 死锁已修；`-shortest`、帧缓存串帧、资产绑定错误仍需防护。

## 顺序

### P0：不做就不能稳定生产

1. **Skill runtime**：`skill.search/read/compile/categories` + selector + compiler + resolver；先服务 30 秒–5 分钟设计解释片的 shot grammar / design plan。
2. **MCP design verbs**：第一版已落地 `design_plan` / `design_apply`（原子替换）/ `shot_compose`（单镜头增量）/ `design_qa` / `design_summary`（asset 缺失/未标记复用会被拦）；下一步补 `scene.plan` / `shot.compose` / `layout.grid` / `type.system` / `color.system` / `image.treat` / `motion.shot` / `transition.add` / `subtitle.build` / `qa.preflight`；返回 plan/diff/preview，不返回整份 JSON；primitive 只做内部实现/显式降级。
3. **工程容器 `.udep`**：v0 header/TOC/shot sections/CBOR、project tools（checkout/save/undo/CRUD/verify/relink/commit/preview/JSON）、fixtures/migration 骨架已落地；下一步补 FlatBuffers、journal crash replay。
4. **资产绑定校验**：每个槽位唯一 asset id；渲染前检查存在/尺寸/比例/唯一性；禁止同文件四槽复用。
5. **视频导出预检 + 硬化**：stderr drain、stdin null、帧缓存隔离、`-shortest` 防护、CRF 可配、失败重试、导出前检查音频/字幕/帧数。
6. **GPU static stage + 效果层级**：静态合成已在 GPU；把 effects/filters、批量基础素材、纹理池移到 GPU；在 UDE 内部补图层级 blur / 正确 glow / 焦点层级；不把 `outerGlow` 直接套文字；不调用旧平面引擎。
7. **Motion primitives**：文字逐字/逐行、形状 morph/path、转场原语、match cut 模板；否则只能做卡片动画。

### P1：决定“像不像设计工具”

8. **Report / Schema / CI**：report schema、bounds/overflow、document/report/mcp/project schema、cargo fmt/clippy/test。
9. **知识库**：审核 192 个 draft 包（178 pending + 14 approved）；发布已批的 `design-principles`；至少一个 technique recipe；形成第一个真实 bundle。
10. **音频**：envelope / ducking / fade；旁白、SFX、字幕同一时间基准。
11. **Preset 实测**：在 `ude` preset 里跑一个 30 秒解释片，验证 plan guard、skill 工具链、checkpoint、导出。

### P2：决定“能不能做长片”

12. 镜头模板 / 项目模板 / 资产注册表。
13. proxy 预览消费、同 job 续跑、项目版本。
14. Factory 视频 collect、OCR、反抄袭、批量回归。

## 当前不做

- 不再批量生成 draft；没有 runtime，draft 只会增加审阅负担。
- 不再堆 effect/filter 数量；先补效果层级和 motion primitives。
- 不先铺 5 分钟；先 10–15 秒语法 proof，再 30 秒，再 5 分钟。
- 不用整图铺底 + 底部标题冒充 motion design。
- 不用同一 asset 填多个槽位后靠肉眼检查。
- 不在没有导出预检的情况下承诺交付时间。

## 已完成的关键节点

- M1：Rust workspace 5 crate；stdio MCP；wgpu rect → PNG。
- M2：rect/ellipse/image/text/video/group/precomp；17 blend；10 effects；13 filters；mask/scope。
- M3：PSD 顶层导出 + 读回；PNG/JPEG/WebP。
- M3.5：schema v3、transform、mask、effect/filter scope、undo/redo、autosave/recovery、async jobs。
- M3.6：原地 update/remove/reorder；keyframe/easing；MP4/WebM/GIF；audio mux；frame cache；proxy；resume；hardCancel。
- Agent：`@local/dsh-ude-preset`（preset id `ude`），persona + preset-scoped plan guard + skill-filesystem junction。
- Factory：URL/PDF collect、AI/heuristic、图片测量、TF-IDF 去重、Review Studio、publish、merge。
- M8 初步：30 秒 1080p motion proof；预渲染卡片阴影/柔光；快切；烧录字幕；音效；ffmpeg 死锁修复。
- 测试：77 Rust unit + 15 ignored + 17 Factory；guard 单测。

## 记账

- 构建规模/成本预估见对话记录；不进架构文档。
- 每个里程碑完成后更新本表，并在 [master-backlog.md](master-backlog.md) 同步。
