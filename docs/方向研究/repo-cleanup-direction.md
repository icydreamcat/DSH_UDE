# 仓库整理方向（清点稿）

> **status: PLANNED / 清点稿（2026-11-19）**
> 本文只做清点与建议，**不修改任何现有文档或代码**；执行整理由后续开发会话按 §7 进行。
> 交接对象：Windows 侧开发会话（或后续整理会话）。
> 关联：[skill-allocation-direction.md](skill-allocation-direction.md)、[complex-effects.md](complex-effects.md)、[graphics-research-map.md](graphics-research-map.md)。
> 备注：本文尚未登记到 `doc-inventory.md`；登记动作留给执行整理的会话（避免本次改动扩散）。

## 0. 一句话

**文档体系方向正确，但存在三类债务：同一事实多口径（矛盾）、被取代的页面仍在入口链路（多余）、活跃页面未被清点（未登记）。整理顺序：先标注、再归档、最后重生成数字，不删内容。**

## 1. 清点方法

- 只读扫描 `docs/`、`README.md`、`agent/`，不改文件；
- 矛盾判定：同一事实在两份及以上文档中给出不同值/状态；
- 多余判定：已被新文档取代、自标 historical、或快照版本明显落后；
- 未登记判定：`doc-inventory.md` 未列出但实际存在的文档；
- 数字口径以生成物/脚本为准（`tool-inventory.md`、`cargo test` 输出）。

## 2. 矛盾清单

| id | 位置 A | 位置 B | 冲突内容 | 影响 | 建议处置 |
|---|---|---|---|---|---|
| C-01 | `roadmap-r11.md` §0 | `architecture.md` §12.1、`current-state.md` | A 说"release 构建冻结、最新源码未构建成功"；B 说"本次 release 构建成功、exe 已替换" | 维护者无法判断当前能否构建 | 以 §12.1 为准；roadmap-r11 更新为"曾冻结、已恢复" |
| C-02 | `current-state.md`（112 tools）、`tool-inventory.md`（112） | 旧文档：87 / 88 / 91 / 92 / 93 / 97 / 99 / 100 tools | 工具数口径混乱 | 交接/排期按错误数量估算 | 以 `tool-inventory.md` 为唯一数字源；旧文档标注快照 |
| C-03 | 旧文档：77 / 135 / 141 / 145 / 151 tests | 实际 `cargo test` 运行数 | 测试数多种说法 | 质量判断失真 | 由脚本生成"当前测试数"并写入一处，其余引用该处 |
| C-04 | 旧文档：5 / 6 crate | 实际 11 个 crate（core/gpu/encode/scene3d/project/mcp/service/cli/vectorize/matte/pipeline） | 架构规模口径过时 | 读者低估工程规模 | 以 `architecture.md` §3 为准；旧文档标注 |
| C-05 | `docs/` 多处 `@local/dsh-ude-preset` | `agent/preset/ude/cordis.patch.yml` 使用 `@deepseek-ai/dsh-agent-preset`（preset id `ude`） | preset 名称不一致（旧名 vs 新体系） | 按旧名安装/排障会找不到 | 区分"历史名称"与"当前名称"；README/agent 文档统一 |
| C-06 | `effects.md` §"UDE 当前实现" | `architecture.md` §5、`frame_graph.rs`（GPU 8 filters） | A 说"当前 effects/filters 是 CPU 参考路径"；B 说 GPU 8 条已实现 | 性能预估错误 | 以 §5 与代码为准；effects.md 该段标注过时 |
| C-07 | `render-graph.md`（M2：无 group/mask/effects） | 现状（group/precomp/mask/effects 已实现） | 渲染图文档停留在 M2 | 新会话误读能力 | 标注 historical 或重写为当前链路 |
| C-08 | `README.md` 文档表（roadmap.md = "里程碑与当前阶段"；gap-audit = "差距与下一步"） | `doc-inventory.md` 把它们列为 D 类"不能当现状" | 入口文档把过时页标为现状 | 新会话从入口读错 | README 改为指向 `current-state.md` / `architecture.md` §12 / `roadmap-r11.md` |
| C-09 | `tool-inventory.md` 头注 "counts can lag" | 实际数字 112 正确 | 生成物与手写文档混用 | 不知该信哪个 | 明确生成物为数字源；手写文档只引用不复制 |
| C-10 | `completeness-audit.md`、`roadmap.md` 的"面板未实现/已安装" | `frozen-project.md` 修正记录、`current-state.md` | 面板状态说法不一 | 产品面判断错误 | 以 `current-state.md` 为准；旧页标注 |
| C-11 | 快照日期：`roadmap.md` 0.8.36/10-27、`gap-audit.md` 11-05、`3d-renderer-flow.md` 0.8.47、`tool-gaps.md` 11-06 | 当前 0.8.462 | 旧快照未标注 | 读者误认为现状 | 统一加 "Historical snapshot" 头，或移入 `docs/archive/` |
| C-12 | 活跃文档中的版本号 0.8.462 | 历史文档保留 0.8.36/0.8.47/0.8.236 等 | 版本号看似矛盾，实为历史引用 | 误判 | 历史文档标注"历史版本"；活跃文档只写当前 |

## 3. 多余/过时清单

| id | 文档 | 现状 | 引用数 | 建议 |
|---|---|---|---|---|
| D-01 | `roadmap.md` | 自标"历史路线图"，内容停在 0.8.36/10-27 | 1 | 归档，README 改指向 `roadmap-r11.md` |
| D-02 | `gap-audit.md` | 自标 Historical（pre-0.8.36） | **5** | 归档；先清理引用（引用数最多） |
| D-03 | `completeness-audit.md` | 旧完整度审计 | 1 | 归档 |
| D-04 | `adobe-feature-audit.md` | 旧对标审计 | 2 | 归档 |
| D-05 | `feature-inventory.md` | 功能库存，需重生成 | 2 | 归档或重生成 |
| D-06 | `tool-gaps.md` | 0.8.36 快照 | 2 | 归档 |
| D-07 | `tool-capability-map.md` | 工具能力映射，需复核 | 1 | 归档 |
| D-08 | `tool-usage-audit.md` | 使用审计，历史 | 1 | 归档 |
| D-09 | `3d-renderer-flow.md` | v0.8.47 快照 | 2 | 归档或重写（3D 已变） |
| D-10 | `render-graph.md` | M2 状态 | 3 | 标注 historical 或重写 |
| D-11 | `effects.md` 的"当前实现"段 | 后端口径过时（见 C-06） | — | 只改该段，不整篇归档 |

## 4. 未登记文档（`doc-inventory.md` 只列 46/67）

实际 67 份 md，清点表登记 46 份，**24 份未登记**。按性质分组：

**活跃契约/规范（应登记为 A 或 C 类）**

```text
block-design.md         角色管线与隔离契约
design-modes.md         rules/free/tool 三种模式
hard-workflows.md       硬门与流程
skill-schema.md         skill 合同
skill-governance.md     skill 治理
project-layout.md       仓库/工作区布局
git-workflow.md         提交与仓库卫生
frozen-project.md       冻结项与变更规则
versioning.md           版本号/发布/tag
size-budget.md          体积预算
rejected.md             已否决方案（必须保留）
render-extension.md     AssetSource / FrameExtension
engine-service.md       EngineService 边界
experiments-archive.md  实验记录
frame-recorder-progress.md  FrameRecorder 进度
```

**参考/专题（登记为 C 类，标"参考"）**

```text
agent-observation.md    观察通道
biomimetic.md           仿生设计参考
lighting-performance.md 光照性能
lighting-strategy.md    光照策略
material-parity.md      材质对照
material-quality.md     材质质量
planar-partition.md     共享边界拓扑
reference-projects.md   参考项目研究
trace-workflow.md       trace 工作流
vector-feature.md       矢量特性
doc-inventory.md        清点表自身（可自登记）
```

问题：`block-design.md`、`design-modes.md`、`hard-workflows.md` 是被架构引用的活跃契约，却没进清点——**新会话按清点表读文档会漏掉它们**。

## 5. 重复/重叠

| id | 重叠 | 说明 | 建议 |
|---|---|---|---|
| R-01 | `technical-explainer.md`（1170 行） vs `architecture.md` / `render-graph.md` | why 叙事与当前架构重叠，且自标"可能落后 v4" | 保留为"叙事参考"，头部标注"非状态源" |
| R-02 | `render-graph.md` vs `render-pipeline.md` | 一个 M2 旧链路、一个当前"未统一"状态 | 保留 `render-pipeline` 为当前参考；`render-graph` 标注历史 |
| R-03 | `mcp-tools.md` vs `tool-inventory.md` | 工具说明与工具清单重叠 | `mcp-tools` 只写传输/分组（已声明），数字引用 `tool-inventory` |
| R-04 | `architecture-history.md` vs `roadmap.md` / `gap-audit.md` | 历史架构 vs 旧规划 | 历史统一收进 `architecture-history` 与 `archive/` |
| R-05 | `effects.md` vs `effects` 相关专题 | 效果清单在 effects.md 与 material 文档重复 | 以一处为准，其余引用 |

## 6. 整理原则与顺序

### 6.1 原则

```text
1. 不删内容：只标注、归档、移动；保留 git 历史
2. 先标注后归档：加 status 头（current / reference / historical），再决定是否移动
3. 数字单一源：工具数/测试数/crate 数只由生成物或脚本产出一处，其余引用
4. 入口唯一：README 只指向三件套（current-state / architecture §12 / roadmap-r11）
5. 一次只改一类：标注 → 修数字 → 归档 → 重生成，分四次提交
```

### 6.2 顺序

```text
第 1 步：给 D 类文档加 "Historical snapshot" 头（不改正文）
第 2 步：修 C-01/C-05/C-06/C-08（活跃文档与 README 的矛盾）
第 3 步：重跑工具/测试数字生成（C-02/C-03/C-04），写入单一源
第 4 步：把 D 类移入 docs/archive/（保留 git 历史）
第 5 步：补登记 24 份未登记文档（§4）
第 6 步：处理 R 类重叠（标注引用关系）
```

### 6.3 验收（可机械检查）

```text
- 活跃文档（current-state / architecture / master-backlog / README）不引用 D 类
- doc-inventory 覆盖 docs/ 下全部 md（除 archive/）
- 工具数、测试数、crate 数各只有一处权威值
- 所有相对链接可解析
- 文件只增不减（归档为移动，不删除）
```

## 7. 交接给开发会话

### 7.1 执行前

1. 读本文档 §2–§6；
2. 读 `doc-inventory.md` 与 `architecture.md` §12；
3. **先备份/打 tag**（整理前的最后状态），避免误删；
4. 不要一次完成全部六步；按 §6.2 顺序分批提交。

### 7.2 每步验收

| 步骤 | 验收 |
|---|---|
| 标注 | 每份 D 类文档头部有 status 行；正文未改 |
| 修矛盾 | C-01/C-05/C-06/C-08 的两处说法一致 |
| 数字 | 工具/测试/crate 数各一处；其余文档引用它 |
| 归档 | 文件在 `docs/archive/`；git 历史保留；无活跃引用 |
| 补登记 | `doc-inventory` 覆盖全部 md |
| 重叠 | 每对重叠文档互相引用并标注主从 |

### 7.3 不要做

- 不要删除任何文档（只归档/标注）；
- 不要重写历史（`architecture-history.md` 不动）；
- 不要在整理的同时改功能代码；
- 不要一次提交六个步骤；
- 不要把本文档的"建议"当成"已决定"——D 类哪些归档、哪些保留，需用户确认。

## 8. 待确认问题（需用户决定）

1. D 类文档是"归档"还是"保留但标 historical"？（影响引用处理）
2. `roadmap.md` 是否保留为长期分期参考（M0–M10），还是完全退役？
3. `technical-explainer.md` 保留为"叙事参考"还是重写？
4. 24 份未登记文档中，哪些应进 A 类（权威）而不是 C 类？
5. 归档目录是否统一为 `docs/archive/`（现有 `archive/` 只有 1 个旧 backlog）？

## 9. 开放风险

1. 归档后旧链接失效（需同步改引用，或保留转发页）；
2. 数字源如果仍靠手写，会再次漂移（应脚本化）；
3. 整理期间若同时开发，冲突会增加（建议冻结文档改动窗口）；
4. "不删内容"会让仓库继续变大，需要接受"归档也是负债"；
5. README 是入口，改它影响所有新会话，需单独验证。
