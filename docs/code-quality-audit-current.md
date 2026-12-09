# 代码质量现状审计（2026-12-09）

> 目的：校正“文件拆分 = 质量提升”的偏差，区分**真实缺陷**、**已完成结构修复**、**卫生问题**和**过度拆分**。
> 本审计不改行为；执行项在 §6 决定，不直接混入功能开发。

## 1. 审计口径

对照 [方向研究/code-quality-audit.md](方向研究/code-quality-audit.md) 的四类问题：

```text
A. 边界/god crate
B. 重复样板（wgpu、tool_*、effect/filter）
C. 长函数、深层嵌套、吞错
D. 原始 Value、长文件、as/魔数
```

验收看指标，不看“文件数量”：

```text
重复块 redundant
长函数 >200 行数量
静默吞错数量（生产路径）
unwrap/expect（生产路径）
工具参数/结果样板
CI 是否覆盖 cargo check/test
```

## 2. 基线与现状

| 指标 | 初始审计（2026-11-25） | 当前 | 判断 |
|---|---:|---:|---|
| ude-mcp 总行数 | 15,197 | 14,049 | -7.5%，不是根治 |
| ude-mcp/lib.rs | 13,402 | 649 | 文件变小，代码总量没变 |
| ude-gpu 总行数 | 8,623 | 8,465 | -1.8% |
| ude-service 行数 | 966 | 3,560 | 边界下沉，代码迁入，不是膨胀 |
| 重复块 redundant | 905 unique（旧口径） | 1,099 redundant / 801 unique | 口径不同，不能直接说下降；当前门禁 1,100 |
| `create_render_pipeline` | 26 附近 | 26 | 未治理 |
| 长函数 >200 行 | 13 | 16 | 未改善 |
| 静默吞错（非测试） | 81（全仓口径） | 42（四核心 crate，除 tests.rs） | 有减少，但未逐条判定 |
| unwrap/expect（非测试） | 537（全仓口径） | 220（四核心 crate，除 tests.rs） | 口径不同，仍需治理 |
| `args.get(` / `json!` / `text_result` | 未量化 | 189 / 226 / 134 | tool_* 样板仍在 |

结论：**边界迁移有真实收益；重复、长函数、吞错没有同比例改善。**

## 3. 已完成，且有证据

| 项 | 状态 | 证据 |
|---|---|---|
| EngineService 拥有 Session，迁入 ude-service | DONE | E-10；`engine-service.md` |
| MCP 只接 EngineService | DONE | 无裸 Session / Deref / `session()`，架构门禁 |
| 工具层不直接改 Document | DONE | 工具只走 EngineService/EngineCommand |
| architecture guard | DONE | `tools/dev/check-architecture.ps1`，17 tool files / 146 sources |
| workspace warning 0 | DONE | `cargo check --workspace` 无 warning |
| BindGroup 固定布局 helper | DONE | `glass_bind_group` / `blend_bind_group` |
| 单附件 RenderPass helper | DONE | 16 处迁到 `color_attachment` |
| 命令入口 typed | DONE | `LayerUpdate`、`ObjectPatch` |
| dead helper 清理 | DONE | MCP 拆分遗留函数、跨 crate dead code |
| 重复门禁 | DONE | 1,160 → 1,100 |

注意：这些是**结构/卫生/接口**修复，不等于运行时缺陷修复。

## 4. 过度拆分审计

### 事实

```text
ude-mcp/src 共 16 个 .rs
lib.rs        649
schemas.rs   1515
tests.rs     2887
resources.rs  409
design_support.rs 431
plan.rs       462
trace.rs      517
catalog.rs    175
geometry.rs   153
trace_support.rs 118
server.rs     186
pool.rs       195
```

`lib.rs` 仍有 18 条 `pub(crate) use` 回挂：

```text
pub(crate) use resources::{...}
pub(crate) use catalog::{...}
pub(crate) use geometry::{...}
pub(crate) use trace_support::{...}
pub(crate) use plan::{...}
pub(crate) use design_support::{...}
```

### 判断

```text
过度拆分：中等，不是灾难
```

具体表现：

1. **总行数几乎没变**。lib.rs 13,402 → 649，但 ude-mcp 只从 15,197 → 14,049；主要是搬移。
2. **按“代码形状”切，不按领域切**。`geometry`/`trace_support`/`catalog` 都是工具函数集合，体积 118–175 行，却各自成模块。
3. **回挂式 re-export 让模块边界不可见**。调用方仍从 crate root 取函数，模块只提供文件拆分，不提供边界。
4. **测试仍集中在 tests.rs 2,887 行**，没有随域拆分；结构收益没有传导到测试。

### 结论

```text
停止继续拆文件。
不要求回滚现有拆分（回滚也是 churn），但不再以行数作为 KPI。
只有 3 类情况允许再拆：
  - 单文件 >3,000 行
  - 出现真实循环依赖/边界错误
  - 一个函数 >400 行且能按命令/域切
```

## 5. 未完成卫生问题（按风险）

### H1 静默吞错 / 文件状态失败（P0，已处理主路径）

当前非测试候选 42 处。不能一律当缺陷：kill/wait/send/临时目录清理多为有意忽略；但以下属于真实风险：

```text
ude-service/src/session.rs:503  create_dir_all(parent) 失败被忽略
ude-service/src/session.rs:510  copy backup 失败被忽略
ude-service/src/session.rs:511  remove_file 失败被忽略
ude-service/src/session.rs:513  rename(tmp,path) 失败被忽略
ude-service/src/session.rs:533  cache create_dir 失败被忽略
ude-gpu/src/content.rs:410      bake_scene_atlas(...).ok() 丢弃 atlas 失败
ude-service/src/font_catalog.rs:288/327  remove_dir_all 失败被忽略
ude-mcp/src/design_support.rs:165  let _ = session（参数占位）
ude-mcp/src/region_fill.rs:186     let _ = (labels,label,height)（参数占位）
ude-mcp/src/resources.rs:304       let _ = revision（未使用）
```

风险最高的是 `session.rs` 的 autosave/rename 路径：失败不可见会直接造成丢失或半写入。`content.rs` 的 atlas 失败会导致材质退化但无日志。

**2026-12-09 处理：** autosave 的 mkdir/serialize/write/backup/remove/rename 全部输出错误；rename 失败且目标缺失时从 `.bak` 恢复。atlas 失败输出 stderr。MCP 的 `let _ = session/labels/revision` 占位删除。workspace 缓存目录失败也已改为显式错误；proxy manifest/frame cache 失败已可观测；进程 kill/wait 与测试清理保留为有意忽略。

### H2 长函数（P1）

当前 >200 行 16 个，主要：

```text
schemas.rs all_tools            1476  （schema 生成，按业务可接受，不按行数强拆）
device.rs new                    908
frame.rs render_inner            485
content.rs record_scene3d_gpu_ray_layer 410
command.rs apply_command         403
trace.rs trace_raster            363
plan.rs compile_design_plan      285
recorder.rs sources              280
effects.rs apply_filter          279
tools/render.rs tool_video_export 271
resources.rs read_resource       265
```

优先级：`apply_command`（403）和 `record_scene3d_gpu_ray_layer`（410）可切；`all_tools` 是 schema 清单，拆了反而难查；`new` 按 pipeline group 切才有意义。

### H3 工具参数/结果样板（P1）

```text
args.get(       189
json!           226
text_result     134
map_err         109
```

不建议一次抽 189 处；先做**三个高频模式**：

```text
1. optional_string / string_arg / numeric_arg 已有，统一缺失的边界
2. add_layer_result 标准返回
3. 统一 tool_* 的 ok/error envelope
```

### H4 effect/filter Entry 重复（P2）

`EffectEntry` / `FilterEntry` 的以下方法结构相同：

```text
id()
scope()
ensure_id()
set_scope()
validate() 包装
```

可抽泛型 `ScopedEntry<T>` 或 macro；但会影响公开枚举布局，需单独评估，不能顺手改。

### H5 wgpu PipelineDescriptor（P2）

26 个 pipeline，top 重复 11x。当前决定：

```text
不强行统一。
BindGroup 和单附件 RenderPass 已收；
Pipeline 跨 shader/layout/vertex buffer，模块内样板，强抽会降可读性。
若做，只抽“同 shader + 同 layout + 同 vertex layout”的稳定形状，先做一个样本。
```

### H6 其他

```text
as 转换 717 处（四核心 crate，含测试/坐标边界）→ 不批量改
G-01 文档去重 → 保留，低风险
CI 只有 repo-hygiene，无 cargo check/test → 应补
```

## 6. 执行建议（先决定，不直接开工）

### 先做

1. **H1 数据安全**：autosave/rename/backup 失败改为返回/记录；atlas 失败至少 trace。测试覆盖半写入。
2. **CI 最低门禁**：cargo check + 关键 crate test（GPU 可单独串行），不改业务。
3. **停止结构拆分**：把本条写入 refactor plan，避免继续 churn。

### 再做

4. `apply_command` / `record_scene3d_gpu_ray_layer` 两个长函数按命令/阶段切；只切这两个，不搞全仓。
5. tool_* 三个高频模式收敛；先统计替换前后的 `args.get/json!` 数量。
6. effect/filter Entry 去重评估；不通过就明确记为“接受重复”。

### 不做

```text
继续拆 mcp 小模块
全仓 as 转换重写
强行统一 26 个 pipeline
把 warning 清零当质量 KPI
```

## 7. 判定

```text
真实缺陷：有，主要在 autosave/文件失败静默、atlas 失败静默。
真实重复：有，GPU pipeline、tool_*、Entry 方法；尚未系统治理。
已完成：边界、门禁、warning、少量样板、命令 typed。
过度拆分：存在，中等；主要损失是模块边界不可见和总行数未降。
```

**下一步应优先修数据安全与 CI，不再拆文件。**
