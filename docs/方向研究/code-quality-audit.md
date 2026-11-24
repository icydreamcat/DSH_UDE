# 代码质量审查：分层落地与顽固习惯（方向稿）

> **status: PLANNED / AUDIT（2026-11-25）**
> 本文是审查结论与优化方向，不是现状修复；改动以需求单形式进入开发。
> 关联：[architecture.md](../architecture.md) §3 crate 边界、§12 active 清单；[frozen-project.md](../frozen-project.md)。
> 交接对象：Windows 开发会话。落地前先读 §1（范围）与 §7（优先级）。

## 0. 一句话

**架构方向成立，但边界只落到"功能正确"，没落到"结构分离"：EngineService 门面在 mcp 里、工具直接改 Document、13k 行 god crate——所以架构优化（可替换/可测试/可并行）大部分被抵消；加上重复样板、深层嵌套、大量 as 转换和静默吞错，维护成本在持续变高。**

## 1. 审查范围（按架构文档区分）

依据 `architecture.md` §3 crate 边界与 `current-state.md`：

```text
固定/生产（32349 行）：
  ude-core 4768 / ude-gpu 8623 / ude-service 966 / ude-mcp 15197
  ude-cli 336 / ude-project 1814 / ude-encode 645 / ude-matte 3610（基座）

实验/技术验证（8506 行，不按生产标准审）：
  ude-scene3d 2940（current-state 明确"实验"）
  ude-vectorize 5300 / ude-pipeline 266（§3："技术验证，不被生产 adapter 调用"）

PARTIAL 项（§12）：E-01/02/03/04/07/09、V-01、D-03 —— 按"部分实现"看，不按完成品审
```

## 2. 分层现状：架构 vs 代码

| 架构设计 | 代码实际 | 结论 |
|---|---|---|
| ude-core 只放 schema 与 RenderPlanner | 成立 | ✅ 落地 |
| ude-gpu 只放 renderer/passes | 基本成立（但 lib.rs 6124 行） | ⚠️ 部分 |
| **ude-service 是 adapter/renderer 唯一门面** | **RenderService 在 service；但 EngineService 定义在 ude-mcp（2779 行）** | ❌ 未落地 |
| **MCP tool → EngineService::handle_message → Document** | **工具直接 `session.require_doc_mut()` → `document.add_layer(...)`** | ❌ 未落地 |
| ude-mcp 只做协议/工具翻译 | 13k 行混了协议、工具实现、Session、jobs、文档操作、渲染调用 | ❌ 未落地 |
| 渲染走 service、不绕过 | `renderer.render_document(...)` 走 RenderService（6 处） | ✅ 落地 |
| crate 依赖方向 | core → encode → gpu → service → mcp，方向正确 | ✅ 落地 |

结论：**渲染边界和依赖方向是实的；门面边界和"adapter 只翻译"没落地。** 换 adapter（CLI/面板）要改 mcp 内部、单测工具逻辑要拉起整个 MCP——架构收益被 god crate 抵消。

## 3. 四类结构问题（固定内容）

### 3.1 重复代码

```text
固定内容 6 行重复块：905 个（全仓 1451，实验占 546）
ude-gpu/lib.rs 同文件 1570 次：wgpu 样板（RenderPassDescriptor/BindGroupEntry/vertex layout）
ude-mcp/lib.rs 同文件 607 次：tool_* 参数提取/结果组装
document.rs 84 次：layer 查找 ×7、keyframe 校验 ×3
effect.rs / filter.rs：id() 函数完全相同
ude-mcp ↔ ude-project：22 次（plan/shot 相关）
```

判断：主要是**样板重复**（不是算法重复），危害是"改一处要改多处"。

### 3.2 组装混乱（god crate）

```text
ude-mcp/lib.rs：13402 行、318 fn、115 tool_*
ude-gpu/lib.rs：6124 行；new() 908 行、render_inner 489 行、record_scene3d_gpu_ray_layer 449 行
ude-service：966 行（边界层，反而最干净）
```

边界在文档里成立，在文件结构里没有。

### 3.3 数据结构原始

```text
serde_json::Value：869 次（工具面）
document.rs：3064 行 god struct + 40+ 方法
无 tuple 返回（好）
```

### 3.4 循环与 panic

```text
固定内容 loop 无出口嫌疑：region_graph.rs:384（ude-matte 基座）需人工确认
（实验 crate 另有 3 处，不算生产债）
unwrap/expect/panic：固定内容 537 处（全仓 638）
```

## 4. 常见顽固代码习惯检查

| 习惯 | 数据 | 判断 |
|---|---|---|
| 超长函数（>200 行） | 13 个（new 908、render_inner 489、apply_filter 278…） | 高：难测难改 |
| 深层嵌套 | ude-mcp:9664 达 11 层；vectorize 10、recorder 9、gpu 8 | 高：可读性/错误处理 |
| 重复错误处理 | `map_err(|e|...)` 7 + `map_err(|error|...)` 94 = 101 处 | 中：样板，可宏/辅助函数 |
| 静默吞错 | `let _ =` / `.ok();` 81 处 | 中高：失败不可见 |
| `as` 类型转换 | 1299 处（as f32/f64/u8/u32…） | 中：精度/溢出风险，坐标计算密集 |
| 魔法数字 | ude-mcp 2854、ude-gpu 2379、effects 998 | 中：参数不可读，应常量化 |
| bool 参数 | 10 处 | 低：数量少 |
| TODO/FIXME/HACK | 0 | 好 |
| `allow(dead_code)` | 4 处 | 低 |
| 全局可变状态 | OnceLock 字体缓存 1 处 | 合理 |
| 重复 match 分支 | effect/filter 的 id()、filter/effect 的 validate 系列 | 中 |

## 5. 根因

```text
1. 功能优先：接口先长在入口层（ude-mcp），分层后补不了
2. AI 实现默认路径：一个文件写完最省事，模块拆分需要额外决策
3. 缺 review gate：没有"边界检查"的 CI/评审项（架构文档有边界，但代码无门禁）
4. 复制粘贴比抽象快：region_graph/mosaic_graph、effect/filter 的 id() 都是这样
```

## 6. 改造顺序（三步，不可颠倒）

```text
第一步 整理：分好位置
  文件/文件夹按架构分层对齐；接口按边界放（adapter 只依赖服务层入口）
  边界：只移不改——不改行为、不改功能
  验收：能编译、测试全绿、工具输出不变

第二步 优化旧代码：在整理好的位置上做
  去重、拆长函数、处理吞错、减少嵌套
  边界：不改结构位置、不混入功能变更
  验收：测试全绿 + 指标下降（重复块/长函数/panic 数）

第三步 写新功能：在整理后的结构上长
  不再往旧文件里塞；新模块按刚定好的位置放
  边界：不回头破坏前两步的结构
```

顺序的理由：**结构不对时优化旧代码会搬错地方；旧代码不优化就加新功能，会在混乱结构上叠新债。**

## 7. 优化清单（对应第一步/第二步）



### 第一步：整理（让分层生效）

```text
1. EngineService 挪回 ude-service（mcp 只 import）
2. tool_* 改成"翻译 JSON → 调 EngineService 门面"，不直接碰 Session/Document
3. 验收：换 adapter（CLI 或测试）不改 mcp 内部；工具逻辑可单测
```

### 第二步：优化旧代码（去重与拆文件）

```text
4. 抽 wgpu 样板辅助（RenderPass/BindGroup/vertex layout）→ 砍 ude-gpu 1570 重复块
5. 抽 tool_* 参数/结果辅助（numeric_arg 等已有，推广到所有工具）
6. ude-mcp 按域拆模块（doc / render / design / project / job / trace）
7. 抽 effect/filter 的 id() 与校验公共函数
```

### 第二步：优化旧代码（习惯治理）

```text
8. 深层嵌套：ude-mcp:9664 等 3 处 >8 层拆函数
9. 静默吞错：`let _ =`/`.ok()` 81 处逐个判定（该报错就报错）
10. 魔法数字：effects/coordinate 常量提命名常量
11. as 转换：坐标/颜色边界处改用显式转换（f32::from / TryFrom）
```

## 8. 与架构的关系

```text
架构没有错，错在没门禁：
  - 需要"边界检查"（mcp 不允许直接 use ude_gpu 渲染 / 工具不允许直接拿 &mut Document）
  - 需要"文件规模检查"（单文件 >3k 行触发评审）
  - 需要"重复块检查"（>50 行重复触发抽象评审）
```

## 9. 风险

```text
1. P0 改动面大（EngineService 迁移 + 115 个工具调用点）→ 分阶段，先迁门面再改调用
2. 拆 ude-mcp 可能引入循环依赖 → 按域拆且保持依赖方向
3. 去重可能过度抽象 → 只抽"稳定形状"的样板，算法不强行统一
4. 无 CI 门禁时，改完会回潮 → 先落检查脚本，再做大改
```

## 10. 交接任务

### 10.1 必读

1. 本文 §1–§4；
2. `docs/architecture.md` §3（crate 边界）、§4（数据流）、§12（active）；
3. `docs/frozen-project.md`（冻结项，改动需 Freeze-Impact）。

### 10.2 实现顺序与验收

| 步骤 | 做什么 | 验收 |
|---|---|---|
| 1 | 整理：EngineService 迁到 ude-service | mcp 只 import，无定义 |
| 2 | 整理：tool_* 改为经门面 | 换 adapter 不改 mcp；工具可单测 |
| 3 | 整理：目录/文件镜像架构 | 每层/每职责有位置；测试全绿、输出不变 |
| 4 | 优化：wgpu 样板辅助 | ude-gpu 重复块下降 ≥50% |
| 5 | 优化：ude-mcp 拆文件 | 单文件 ≤3k 行 |
| 6 | 优化：吞错/嵌套/魔法数字 | 各清单下降并记录 |

### 10.3 不做（out of scope）

- 不重构实验 crate（scene3d/vectorize/pipeline）；
- 不为去重强行统一算法；
- 不做全量重写（渐进，每步可验收）。

## 11. 待确认问题

1. 边界检查脚本放在 CI 还是本地 hook？
2. EngineService 迁移是否影响现有 MCP 协议行为？
3. 工具面拆分粒度（按域 6 个模块？）
4. 吞错 81 处如何分级（哪些必须报错）？
5. 重复块阈值（50 行？）与例外流程？
