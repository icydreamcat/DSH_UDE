# 生成式 AI 流程：任务节点、生成 skill 与质量验收（方向稿）

> **status: PLANNED / DRAFT（2026-11-19）**
> 本文是方向稿，不是现状；当前实现以 [current-state.md](../current-state.md) 与 [architecture.md](../architecture.md) 为准。
> 关联：[engine-kernel-boundary.md](engine-kernel-boundary.md)（内核/模块/后端）、[complex-effects.md](complex-effects.md)（DesignGraph）、[interaction-specialty.md](interaction-specialty.md)（执行代理与验收）。
> 交接对象：Windows 侧开发会话。落地前先读 §14。
> **注意：本文只定义"生成如何接入 UDE"，不定义具体模型；模型能力与参数以 provider 契约为准。**

## 0. 一句话

**生成走路径 A：复用 UDE 的 Graph 基座，生成节点是"任务节点"（异步、可取消、绑定 revision），由任务执行器跑；生成内部有独立的 skill 与局部逻辑，产出经质量验收后作为资产回到主图。**

## 1. 背景与目标

AI 生成（生图/生视频/生音乐/语音）在 UDE 里不是"一次性导出"，而是**项目开着时的持续输入**：

```text
项目常开 → 生成任务随时插入 → 结果即时接入 → 继续编辑/渲染
```

目标：

```text
一套引擎：不写第二套 graph 执行器
异步可控：任务由文档发起、可取消、有预算、绑定 revision
质量可保证：生成 skill + 局部逻辑 + 验收
可复用：缓存/种子/版本，结果作为资产
```

## 2. 路径取舍

| 路径 | 做法 | 结论 |
|---|---|---|
| **A 融合基座** | 生成节点是"任务节点"，与渲染 pass 共享图/校验/缓存；执行器分 pass/task 两类 | **采纳** |
| B 砍掉控制件 | 生成只做 provider 调用，产出回 UDE | 舍弃：复杂生成工作流（多步/局部重绘/放大）无法表达 |
| 独立 ComfyUI 引擎 | 生成侧自带节点/执行/缓存 | 舍弃：等于写两套引擎 |

**采纳 A 的理由**：项目常开、随时接入、任务由执行代理按文档发起——异步是"计划内"的，不是后台随机，因此可以安全地并进同一张图。

## 3. 架构

```text
Graph 基座（一套）
├── 节点/边/类型/校验/序列化/缓存
├── 执行器 pass：渲染/效果/合成（同步 GPU/CPU）
└── 执行器 task：生成（异步外部）
      ├── provider（本地 CLI / 远程 API）
      ├── 状态机 + 配额 + 取消
      └── 结果 → 资产（hash/seed/版本）
```

两个执行器共享同一张图、同一套校验与缓存，只是"节点类型决定走哪条执行路径"。

## 4. 任务节点

### 4.1 schema（示意）

```yaml
node: gen-shot-3
type: task.generate
provider: image.cli          # 或 video.cli / music.cli / voice.cli
inputs:
  prompt: "..."
  negative: "..."
  reference: asset:ref-12
  style: contract:ST-7K3F
params:
  size: "1024x1024"
  steps: 28
  cfg: 6.5
  sampler: dpmpp_2m
  seed: 12345
outputs:
  image: asset:gen-3
state: queued                 # queued|running|done|failed|cancelled
revision: 42                  # 发起时的文档 revision
cost: {estimate_ms: 9000}
```

### 4.2 状态机

```text
queued → running → done
              ├── failed（可重试 / 不可重试 + 原因）
              └── cancelled（释放配额）
done 后：结果写入资产，节点变"就绪"；渲染只消费就绪结果
```

### 4.3 revision 绑定

- 任务发起时记录**输入快照**的 revision（prompt/asset/style/参数），不是文档全局 revision；
- 生成期间项目可继续编辑（项目常开），只要输入快照不变，任务不受影响；
- 完成时把结果与输入快照对齐；仅当输入引用失效（asset 被删、style 改版、prompt 来源变更）时才标记 `stale`；
- 这样既防止"用旧输入的结果污染当前项目"，也不会因为持续编辑而产生假 stale。

## 5. 生成 skill

每个 provider/模型一套：

```text
prompt 构造：正向/负面模板、风格词、构图词、语言/长度规则
参数选择：steps/cfg/sampler/分辨率/时长/seed 策略
模型画像：擅长/不擅长、已知失败模式（文字/手/多主体/长视频）
质量检查：生成后看什么（构图/文字/一致性/伪影）
成本预估：时间/显存/费用
```

与现有 skill 分层一致：logic / profile / style / technique，**generation 是新增一层**。

## 6. 生成局部逻辑（任务节点内部）

参考 ComfyUI 的子图，但限定在任务节点内部：

```text
GenerationSubgraph
├── 条件：prompt / negative / reference / style contract
├── 采样：steps/cfg/sampler/scheduler/seed
├── latent 处理：放大 / 重绘 / 局部编辑
├── 输出：image / frames / audio
└── 重试/降级：失败分类 → 换参数 / 换 provider / 降分辨率
```

规则：

- 子图**不进入主图 pass 执行器**，由任务执行器在 provider 调用前编译成 provider 指令（或由 provider 侧执行）；
- 主图不调度子图节点，只看到"任务节点 + 状态 + 结果"；
- 子图参数/预设可序列化、可复用（生成模板）。

## 7. 质量保证

```text
生成前：prompt 契约校验、参数校验、成本预估、seed 固定
生成中：进度 / 可取消 / 超时
生成后：验收（尺寸/内容/风格对齐/伪影）、失败分类、可重试
回归：固定 seed + 对照基线（同 prompt 两次结果差异）
```

验收不通过时：不静默接入，标记 `rejected` 并给原因。

## 8. 缓存与资产

```text
key = (provider, 模型版本, 输入 hash, seed, 参数)
命中 → 复用资产，不重复生成
未命中 → 入队
```

结果作为资产进入 Scene/DesignGraph；分轨/多帧/多段按任务链组合。

## 9. 与 UDE 体系映射

| 现有 | 生成侧 |
|---|---|
| Graph 基座 | 任务节点挂同一基座 |
| DesignGraph / Scene IR | 生成结果作为 source（纹理/帧/音频） |
| 风格契约 | 生成参数的一部分（风格词/参考） |
| 技能分层 | 新增 generation 层 |
| 验收/QA | 生成后检查 + 回归 |
| job/queue | 任务执行器的底座 |
| 工作台 | 图视图显示任务状态（running/done） |

## 10. 并发、预算与成本

```text
并发上限：按 provider 配置
优先级：前台预览 > 批处理
预算：单任务预估 + 总量上限
降级：高成本失败 → 降分辨率/换 provider/提示用户
```

## 11. 理由

| 设计 | 理由 |
|---|---|
| 路径 A 融合 | 项目常开、随时接入；避免两套引擎 |
| 任务节点 | 异步/长时/外部进程与 pass 分离，但不分家 |
| revision 绑定 | 防旧输入污染当前项目 |
| 生成 skill | 质量不能全靠模型碰运气 |
| 局部子图 | 保留 ComfyUI 式控制，但不写第二套执行器 |
| 三层验收 | 生成前/中/后 + 回归，防止"生成了就算过" |
| 缓存 key 含 seed/版本 | 可复现、可去重、可回归 |

## 12. 舍弃方案

| 方案 | 舍弃理由 |
|---|---|
| 路径 B（只做 provider 调用） | 多步生成（放大/重绘/局部）无法表达 |
| 独立 ComfyUI 引擎 | 两套引擎，缓存/调度/验收重复 |
| 无状态机、纯同步调用 | 长任务阻塞项目，不可取消 |
| 不绑定 revision | 旧结果污染当前项目 |
| 生成不做 skill | 质量靠运气，不可回归 |
| 生成子图进主 pass 执行器 | 主渲染被外部进程拖累 |
| 无验收直接接入 | 坏结果进入时间线，返工成本高 |

## 13. 风险

1. **provider 黑盒**：参数/版本不透明 → 锁版本 + 记录 hash；
2. **可复现性**：跨设备/驱动差异 → 容差 + seed；
3. **长任务资源**：并发/配额/优先级；
4. **失败模式复杂**：可重试分类 + 降级链；
5. **成本失控**：预算 + 预估 + 缓存；
6. **子图复杂度**：局部逻辑可能长成第二套引擎 → 限定在任务节点内部，不扩散。

## 14. 交接任务（Windows 开发会话）

### 14.1 必读

1. 本文档 §2–§9；
2. [engine-kernel-boundary.md](engine-kernel-boundary.md)（基座/模块/后端）；
3. [complex-effects.md](complex-effects.md)（DesignGraph）；
4. `docs/architecture.md` §4（渲染与数据流）、§7（Agent 编排）。

### 14.2 实现顺序与验收

| 步骤 | 做什么 | 验收 |
|---|---|---|
| 1 | 任务节点 schema + 状态机 | 节点可入队/运行/完成/取消；状态可查 |
| 2 | 任务执行器 + provider 契约 | 本地 CLI 可调用；失败分类可见 |
| 3 | revision 绑定 + stale 标记 | 旧 revision 结果不自动接入 |
| 4 | 缓存（provider/hash/seed/版本） | 同 key 不重复生成 |
| 5 | 生成 skill（prompt/参数/模型画像） | 同一 prompt 两次结果差异有基线 |
| 6 | 生成子图（局部逻辑） | 多步（生成→放大→重绘）可表达 |
| 7 | 三层验收 + 回归 | 坏结果被拒绝；固定 seed 可复现 |

### 14.3 不做（out of scope）

- 不做独立生成引擎；
- 不把生成子图并入主 pass 执行器；
- 不承诺具体模型/画质；
- 不在第一版做复杂条件图（先任务链 + 子图）。

### 14.4 交接边界

- 本文是方向稿，落地需单独立项，不进 `architecture.md` §12；
- 依赖 [engine-kernel-boundary.md](engine-kernel-boundary.md) 的基座与执行器边界；
- 生成质量依赖 provider 与生成 skill，验收标准先于实现。

## 15. 待确认问题

1. 任务执行器与现有 job/queue 是复用还是包装？
2. 生成子图用"任务内部 JSON"还是"基座子图"？
3. revision 冲突时：丢弃、标记 stale、还是提示用户？
4. 生成 skill 的 prompt 模板是否进风格契约？
5. 并发/预算的默认值（按设备/provider）？
6. 验收的自动指标（尺寸/伪影/一致性）先用哪些？
