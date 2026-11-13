> **Historical** — Historical gap audit (pre-v0.8.36). Active backlog: [master-backlog.md](master-backlog.md).

# UDE 全局差距审计（对照 architecture.md v0.6.27）

> 代码/配置快照：2026-11-05
> 基准：[architecture.md](architecture.md) v0.6.27
> 结论：**引擎的静态/视频/场景主链已经可用，30 秒 1080p 视频 proof 也已跑通；当前最大的缺口是 Skill runtime、MCP design verbs、`.udep` 完整化（FlatBuffers/journal replay/更强事务）、资产绑定校验、视频导出预检、GPU static batch 和效果层级。** 这些是“能不能稳定生产”的 P0，不是再堆 effect 或 draft。

## 0. 当前基线

| 项 | 现状 |
|---|---|
| Rust workspace | 6 crate：`ude-core` / `ude-gpu` / `ude-encode` / `ude-project` / `ude-mcp` / `ude-cli` |
| MCP | 83 tools、4 resources、jobs、stdio；toolsets；`mcp-ude` 行 active；含 design verbs + 19 project tools + scene3d |
| Document | schema v3；Composition / Meta / Asset / Duration / extensions |
| 图层 | rect / ellipse / image / text / video / group / precomp |
| 合成 | 17 blend、transform、mask、group pass、precomp 递归、precomp→group roundtrip |
| 时间轴 | duration/fps、layer timing、属性/effect/filter 参数 keyframe、easing |
| 音频 | 多轨 `audio_tracks`、offset/volume、ffmpeg amix；`envelope` 仅接口 |
| 视频 | MP4/WebM/GIF、多轨音频、proxy、content-hash frame cache、job resume、hardCancel |
| 输出 | PNG/JPEG/WebP、分层 PSD、MP4/WebM/GIF |
| 状态 | undo/redo 50、autosave/recovery、async jobs |
| Agent | `@local/dsh-ude-preset` 已安装，preset id `ude`；persona + preset-scoped guard；Host 层无 guard |
| Skill | 1 published（`logic/plan-before-mutate`）+ 192 个 draft 包（178 pending + 14 approved；20 logic + 121 technique + 23 style + 28 profile） |
| Skill runtime | **未实现**：无 `skill.search/read/compile/categories`，无 selector/compiler |
| Factory | schema/validator、collect HTML/PDF、AI/heuristic、图片测量、TF-IDF 去重、Studio、publish、入库后 merge |
| 测试 | 77 Rust unit + 15 ignored + 17 Factory；另有 guard 单测 |
| 工作区 | `<workspace>/repo`、`output`、`tools`、`dev` 分离 |

## 1. 已完成，不应再列为缺口

- PSD 顶层导出 + 读回；PNG/JPEG/WebP。
- MP4/WebM/GIF + 音频；proxy 文件、缓存、续渲入口、取消。
- group 独立 pass、precomp 递归、precomp roundtrip。
- 视频素材层解码（ffmpeg 抽帧 + cache）。
- 多轨音频 mix。
- effect/filter 稳定 id、原地 update/remove/reorder、scope。
- layer/effect/filter 参数 keyframe、layer timing。
- undo/redo、autosave/recovery、job 状态。
- Skill schema/validator、Factory collect/screen/compose/Studio/publish/merge。
- UDE agent preset、persona、preset-scoped plan guard、skill-filesystem junction。
- README 已回归“引擎介绍”，状态看本文件/roadmap。

## 2. 对照架构 workstream

| Workstream | 架构要求 | 现状 | 缺口 | 状态 |
|---|---|---|---|---|
| A 基础/仓库 | 布局、错误、schema、CI、依赖审计 | 6 crate；hygiene CI；四区布局 | 无 cargo fmt/clippy/test CI；无依赖许可审计 | `[~]` |
| B Document | Composition/Layer/Effect/Mask/Keyframe/Asset、undo、autosave | v3、group/precomp、video、keyframe/timing/audio、undo/autosave | `adjustments`、`markers`、`locked`、多 mask、`LayerContent` enum、asset hash/import、JSON Schema | `[~]` |
| C MCP | doc/layer/effect/mask/timeline/render/measure/asset、resources、jobs | 83 tools、jobs、4 resources、scope、timeline；5 design verbs + 19 project tools + scene3d | `measure_report`、asset import/list、preview/report resource、expectedRevision/conflict、HTTP/token；更多 design verbs | `[~]` |
| D GPU | render worker、纹理池、16F、mask/group/adjustment pass、GPU effects | wgpu、17 blend、mask、group/precomp pass、effects/filters | 静态同步渲染、`Rgba8UnormSrgb`、CPU effects + 7 GPU filters、readback→upload group pass、无纹理池/预算、无 adjustment pass、无 4K 基准 | `[~]` |
| E 内容 | path、text runs、font registry、overflow report | text shaping/CJK/rich runs/vertical/text-on-path、image、video、group/precomp、OS 字体注册表 | shape boolean、glyph atlas、缺字/溢出报告、bundled fallback | `[~]` |
| F 时间 | fps/frame/keyframe/easing/markers/audio/proxy | keyframe/easing/timing、多轨 audio、frame cache、proxy 文件、resume、hardCancel | audio envelope 求值、markers、真正“同一 job 续跑”、proxy 被编辑预览消费、视频内嵌音频、更多 keyframe 路径 | `[~]` |
| G 编码 | PSD、MP4/WebM/GIF、音频 | 全部格式 + audio + proxy | ffmpeg 许可审计、PDF/SVG/ProRes/CMYK/硬件编码、PSD 组结构/调整层/导入 | `[~]` |
| H Report | schema、bounds/overflow/warnings/metrics/resource | 只有 width/height/layer_count/filter_count/renderer/elapsed | report schema/version、layer bounds、text overflow、font fallback、warnings、metrics、大报告 resource | `[ ]` |
| I Skill runtime | schema/validator/compiler/search/read/compile | schema/validator、Factory、1 published rule、14 approved drafts、192 draft packages（178 pending + 14 approved；含 23 style + 28 profile）；Python `style-router` 原型 | Rust compiler(bundle→plan)、MCP search/read/compile/categories、resolver/budget/conflict、`always` index、10 个发布 pack | `[~]` |
| J Factory | plan/collect/analyze/extract/synthesize/critique/validate/review/publish | URL/PDF collect、AI/heuristic、图片测量、dedupe、Studio、publish、merge | 视频 collect、扫描 PDF/OCR、LLM 质量评估、自动反抄袭、批量/回归、plan 阶段 | `[~]` |
| K 评审 | agent 初审 + 人工签字 + 反抄袭 + license | Review Studio + approve/publish gate | 评审 checklist、反抄袭、license 审计、10 个 pack 记录 | `[~]` |
| L 延迟接口 | Encoder/Renderer/Transport/ColorSpace/LayerContent | extensions 保留 | 无 trait 缝、CPU fallback、HTTP transport、多文档、ColorSpace、LayerContent enum | `[~]` |
| M 测试/性能 | fuzz/PSD/ffmpeg/Factory/回归/1080p/4K | 77+15 Rust + 17 Factory | CI cargo、fuzz、golden 基线、1080p/4K 基准、崩溃注入、属性测试 | `[~]` |
| N 文档/运维 | README、六份子文档、schema、review | README、skill/factory、layout、ADR、agent preset | document/report/mcp/project JSON Schema、review-checklist、§10 与实现同步 | `[~]` |

## 3. P0 缺口（按依赖顺序）

### 3.1 Skill runtime / compiler（架构 §5.8–§5.10）

现在只有 Factory 和索引，**没有可执行的 runtime**：

- `skill.search` / `skill.read` / `skill.compile` / `skill.categories` 不在 MCP 里；
- `bundle → plan` compiler 未实现；
- 没有 resolver：active/passive、预算、冲突、logic 依赖解析；
- `knowledge/index.json` 只有 1 条 published：
  - `logic/plan-before-mutate`；
  - 它是系统流程守则，不是“可展示的设计能力”；
- 192 个 draft 包（178 pending + 14 approved；`plan-before-mutate` 与已发布版本重复）；selector 只接受 published；
- `always` 字段已进 index，但 runtime 尚未消费；`plan-before-mutate` 还不能被 runtime 当 core logic 加载；
- Factory 能生成 recipe，但 agent 没有运行时去检索/编译它。

这是架构中最完整的一条“设计好了但没接上”的链。

### 3.2 Skill 知识库（不是 runtime）

- 14 个 style draft，均已建立 `library.yaml`，仍待审；
- 15 个 profile skill：6 个动态体裁 + 9 个静态/舞台体裁（editorial / poster / brand / social / product / packaging / web / environment / presentation）；
- technique 121 个 draft：119 个有可执行 recipe（39 native + 80 approximated），2 个 process-only blocked（reference-analysis / storyboard-music-map）；
- 没有一个真实 `profile + style + technique + logic` bundle；
- 因此即使 selector 现在写好，也没有足够的已发布候选可以选。

### 3.3 Agent preset / policy（架构 §3.1、§6）

已落地：

- `@local/dsh-ude-preset` 安装为 preset id `ude`；
- persona 内含中文工作方式、真实性纪律、plan-first 规则；
- guard 是 preset-scoped，不在 Host 层；
- `mcp-ude` 仍是 Host 行；
- `skill-filesystem` 指向 profile 的 `ude-skills` junction → `knowledge/skills`。

还没完成：

- 没有在真实 UDE session 里验证 guard/policy/skill 工具链；
- 没有把 `skill.search/read/compile` 接进 preset；
- 没有实现 active/passive 模式；
- full `AGENT_POLICY.md` 还未作为独立 `ude-policy` section 挂载（当前短版在 persona）；
- `@local/dsh-ude-plan-guard` 的 fresh-install 依赖需要验证；
- 没有 review checklist / 与 Studio 的职责边界。

### 3.4 Report + JSON Schema（架构 §4.6、H、B2）

- `RenderReport` 只有尺寸/层数/filter 数/renderer/elapsed；
- 没有 report schema/version、layer bounds、text overflow、font fallback、warnings、metrics；
- 没有 `schemas/document.schema.json`、`report.schema.json`、`mcp-tools.schema.json`、`project.schema.json`；
- 大报告没有走 resource。

没有 report，后面的 gates 和 skill validate 都缺输入。

### 3.5 CI / 硬化（架构 §10 A5、D、M）

- GitHub Actions 只有 repo hygiene；
- 没有 `cargo fmt --check`、`clippy -D warnings`、`cargo test`；
- 没有 GPU/PSD 读回 CI；
- 没有 fuzz、1080p/4K 基准、纹理预算/显存压力；
- `Rgba8UnormSrgb` + CPU effects 对 4K/视频仍会受限；
- 静态渲染仍在 MCP 线程同步执行，没有 §3.2 的 render worker/job queue。

### 3.6 视频/动效生产管线（2026-10-27 新增）

30 秒 1080p proof 已经证明“能出片”，但还不能证明“能稳定生产 5 分钟”。实际缺口：

- **资产绑定**：同一 asset 可被多个槽位复用；没有槽位唯一性、尺寸/比例、存在性预检；这次四格复用同一张图就是直接证据。
- **导出预检**：`-shortest` 会把 30 秒截成 1.4 秒；帧缓存目录可能串帧；没有导出前帧数/音频/字幕检查；失败重试未做。
- **效果层级**：`outerGlow` 直接套文字会出硬边；没有图层级 blur / glow 的“焦点层级”约束；目前靠预渲染 PNG 绕开。
- **GPU static batch**：静态合成已在 GPU，但 effects/filters 仍走 CPU readback；批量基础素材没有纹理池/一次上传多帧复用。视频生产会反复 upload/readback，越做越慢。
- **Motion primitives**：无文字逐字/逐行、形状 morph/path、转场原语；只能用卡片位移/缩放/字幕，天然接近 PPT。
- **音频**：只有静态 volume；没有 envelope / ducking / fade；旁白、SFX、字幕只能预混。
- **长片结构**：没有镜头模板、场景模板、资产注册表；5 分钟仍要靠手写 JSON。
- **UDE 内部效果管线**：平面设计能力已并入 UDE；问题是 UDE 的静态效果/图层级 blur/glow 还不够可靠（文字 outerGlow 会硬边），不能靠调用旧引擎绕过。正确做法是在 UDE 内部完成 static stage 的设计板/效果，再进 motion stage。

这不是“再堆 effect”能解决的；P0 是 runtime、绑定校验、导出预检。

### 3.7 MCP 抽象层级（2026-10-27 新增）

现在 MCP 是**细胞级 primitive**：

- `layer_add` / `keyframe_set` / `doc_load` / `video_export`；
- agent 要自己把“一个镜头”翻译成几十个字段；
- `doc_get` 返回整份文档，`doc_load` 再灌回去；
- 错误到渲染才发现，DSH 一崩状态就丢。

第一版 design verbs 已落地：

```text
design_plan   只校验/编译 shot plan，返回 compact summary + warnings
design_apply  原子替换文档，返回 revision + summary，不返回整份 JSON
design_qa     validate / asset 共享 / 越界预检
design_summary compact summary，替代 doc_get
```

仍缺更领域化的动词：

```text
scene.plan / shot.compose / layout.grid / type.system
color.system / image.treat / motion.shot / transition.add
subtitle.build / qa.preflight / render.preview
```

要求：事务性、可验证、返回 plan/diff/preview、可显式降级到 primitive。
这不是 UI 问题，是 API 抽象层级问题；第一版只解决了“一次 shot plan 不再手写整份文档”，还没有解决“专业动作”。

### 3.8 工程容器 `.udep`（2026-10-27 新增）

第一版 `.udep` 已实现：

- header/TOC/CRC；
- shot sections 随机读取；
- 外部 `assets/` 扫描与缺失检测；
- `project_create/open/index/shot/assets_scan` MCP 工具；
- temp + fsync + atomic rename + `.bak`。

仍缺：

- FlatBuffers（当前 CBOR，encoding=2 预留）；
- journal 崩溃重放 / undo；
- mmap / 按需解压；
- schema migration；
- 更强的事务/批量 commit。

规范见 [project-format.md](project-format.md)。

## 4. P1/P2 引擎缺口

### 4.1 Audio 自动化

- `AudioTrack.envelope` 只是字段，没有求值；
- 没有 audio gain automation → ffmpeg volume/afade；
- 没有音频关键帧工具；
- 视频内嵌音频不会被视频层使用。

### 4.2 Proxy / resume / hard cancel

- `proxy_export` 产出独立文件，但编辑/预览没有消费 proxy；
- `job_resume` 是新 job 复用缓存，不是同一 job 续跑；
- `hardCancel` 每帧一个 worker 进程且 `workers=1`，正确但慢。

### 4.3 内容 / 文字

- 无 path/vector（lyon 未接）；
- 系统字体注册表已有（`design://fonts`）；缺 bundled fallback、glyph atlas；
- 无 text runs（混合字体/颜色）；
- 无缺字/溢出报告；
- 竖排、路径文字未做。

### 4.4 场景模型

- `Composition.adjustments`、`markers` 未实现；
- `Layer.locked`、多 mask 未实现；
- 仍是 `kind + Option`，没有 `LayerContent` enum；
- precomp 缺少直接编辑子层工具；
- precomp 只有直接自引用保护，缺深度/间接环检测。

### 4.5 Factory 质量

- 视频 collect 未做；扫描 PDF/OCR 未做；
- AI provider 可选，默认 heuristic；没有质量评估/基准；
- 无自动反抄袭/语义相似度；
- 无批量/增量/断点续跑；
- 无 10 个 pack 的评审回归；
- 依赖是 stdlib-only，没有 lock/venv。

## 5. 架构文档自身的漂移

以下不是代码缺口，但会影响下一次审计：

1. `docs/architecture.md` §3.3 仍把 Skill Runtime 标成 ✅；实际 Skill Runtime 尚未实现。Vector 已补 path fill/holes/rounded/transform。
2. `docs/architecture.md` §10.1 的 I/N 状态早于本次 preset/skill 变更。
3. `docs/mcp-tools.md` 只列引擎工具，没有 `skill.*`；这正确反映“尚未实现”，但容易被误读为完整工具面。
4. 旧 gap-audit 中“agent preset 还是 .gitkeep”“index 为空”的结论已过时，本文件已替换。
5. `docs/roadmap.md` 已在本次同步为当前状态；后续以 roadmap + 本文件为准。

建议：以本文件作为**当前差距单**；architecture §10 在下一次维护时按本表回填，不重复维护两套结论。

## 6. 建议顺序

1. **Skill runtime + compiler + resolver**
   先做 `skill.search/read/compile/categories`、bundle→plan、active/passive、预算/冲突/logic refs；把 `always` 写入 index。先服务 30 秒–5 分钟解释片的 shot grammar / design plan。
2. **MCP design verbs**
   `scene.plan` / `shot.compose` / `layout.grid` / `type.system` / `color.system` / `image.treat` / `motion.shot` / `transition.add` / `subtitle.build` / `qa.preflight`；返回 plan/diff/preview，不返回整份 JSON；primitive 只做内部实现/显式降级。
3. **工程容器 `.udep`**
   第一版 header/TOC/shot sections/CBOR + open/index/shot/assets_scan + shot_patch/assets_relink + commit/compact + preview + JSON export/import 已落地；`.bak` 自动恢复和 preview metadata section 已做；下一步补 FlatBuffers、journal replay/undo、schema migration。
4. **资产绑定校验**
   每个槽位唯一 asset id；渲染前检查文件存在、尺寸、比例、唯一性；禁止同文件四槽复用；输出绑定清单。
5. **视频导出预检 + 硬化**
   stderr drain、stdin null、帧缓存隔离、`-shortest` 防护、CRF 可配、失败重试；导出前检查帧数、音频、字幕、绑定清单。
6. **GPU static stage + 效果层级 + Motion primitives**
   effects/filters GPU 化、批量基础素材/纹理池；图层级 blur / 正确 glow / 焦点层级；文字逐字/逐行、形状 morph/path、转场原语、match cut 模板。
7. **Skill 知识库**
   审核 192 个 draft 包（178 pending + 14 approved；20 logic + 121 technique + 23 style + 28 profile）；发布已批的 `design-principles`；静态 profile 已补齐（待审）；170/170 technique recipe 已跑过 UDE；下一步形成第一个真实 bundle。
8. **UDE preset 实测 + 接线**
   在 `ude` preset 里跑一个 30 秒解释片；接入 skill runtime；验证 guard 的 blocker、checkpoint、导出、QA。
9. **Report + JSON Schema + CI**
   report schema/bounds/overflow/warnings；document/report/mcp/project schema；cargo fmt/clippy/test。
10. **GPU / 内容 / 时间**
   render worker、纹理池/预算、16F、GPU effects；path/text runs/glyph atlas/overflow；audio envelope、proxy 消费、同 job 续跑。
11. **Factory 质量**
    视频 collect、OCR、LLM 评估、反抄袭、批量回归。
12. **场景模型收尾**
    adjustments/markers/locked/LayerContent、precomp 直接编辑与循环检测。

## 7. 不建议现在做

- 继续加 effect/filter 数量：primitive 已够，先补 runtime/report。
- 做 UI：Studio 已覆盖人工评审；引擎 UI 不是当前瓶颈。
- 做 AE/PS 全量复刻：与 D14/瘦身规则冲突。
- 在没有 report schema 前做 gates：没有稳定输入。
- 继续批量生成 draft：没有 selector/runtime，draft 只会增加审阅负担。
- 先铺 5 分钟再验证运动语法：先 10–15 秒 proof，再 30 秒，再长片。
- 用整图铺底 + 底部标题冒充 motion design：素材必须裁切/采样/重组。
- 把 `outerGlow` 直接套在 UDE 文字上：先在 UDE 内部做离屏预渲染/图层级 blur；不要调用旧平面引擎。
- 用同一 asset 填多个槽位：渲染前必须做唯一性校验。
