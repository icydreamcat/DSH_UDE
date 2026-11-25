# 代码结构重构（move-only）

> 状态：进行中。目标不是重写功能，而是把现有实现按架构职责搬到家。
> 原则：现有代码是行为真源；一次只迁一个域；move-only；每步测试全绿。

## 1. 目标

```text
基础能力 → 可复用模块
差异功能 → 独立文件
工具族   → tools/<domain>.rs
门面     → 只做编排，不塞实现
```

不让新方向稿继续往 `lib.rs` / `lib.rs` 里堆。

## 2. 已完成（ude-mcp 工具域拆分）

```text
crates/ude-mcp/src/tools/audio.rs       6 个 audio 工具
crates/ude-mcp/src/tools/job.rs         4 个 job 工具 + resume
crates/ude-mcp/src/tools/recording.rs   4 个 recording 工具 + policy
crates/ude-mcp/src/tools/project.rs     19 个 project 工具 + .udep 读写/shot/assets
crates/ude-mcp/src/tools/design.rs      9 个 design 工具
crates/ude-mcp/src/tools/trace.rs       10 个 trace 工具
crates/ude-mcp/src/tools/scene3d.rs     8 个 scene3d/material 工具
crates/ude-mcp/src/tools/render.rs      4 个 render/video 工具
crates/ude-mcp/src/tools/layer.rs       17 个 layer/group/precomp/mask 工具
crates/ude-mcp/src/tools/text.rs        4 个 text 工具
crates/ude-mcp/src/tools/effect.rs      8 个 effect/filter 工具
crates/ude-mcp/src/tools/timeline.rs    5 个 timeline/keyframe 工具
crates/ude-mcp/src/tools/engine.rs      3 个 batch/template/copy 工具
crates/ude-mcp/src/tools/misc.rs        2 个 skill/selection 工具
crates/ude-mcp/src/schemas.rs           工具 schema
crates/ude-mcp/src/server.rs            stdio / modern handshake
crates/ude-mcp/src/engine_service.rs    EngineService facade
tools/mod.rs                            域声明
```

行为未变；dispatch 仅改为 `tools::<domain>::...`。  
验证：`ude-mcp` 50 passed / 6 ignored；`lib.rs` 13,402 → 6,090 行（含测试）。  
剩余 lib 内容：Session/JobQueue、路由、共享 helper、测试；工具实现已全部出文件。

## 2.1 分类原则（不按相似度）

每个函数按**职责与调用边界**归一个域，而不是按代码长得像：

```text
协议/传输        protocol / server / resources
会话状态         Session / undo / jobs / manifest
门面             EngineService / RenderService
领域工具         doc layer effect filter render project design trace
                 scene3d material audio recording job skill
共享基础         args / result / workspace-path / validation
```

共享前置（本轮已抽）：

```text
bounds_arg(args, tool)           x/y/w/h 四个数值参数
add_layer_result(session, spec)  add_layer -> 标准 layer/layerCount 返回
```

替换前必须按函数边界确认，不能全局替换：本轮曾把 helper 自己的函数体替换成递归调用，被测试栈溢出抓到。

判定顺序：

```text
1. 它写哪类状态？
2. 它经哪个门面？
3. 它属于哪个工具域？
4. 只有跨域稳定复用的，才进共享基础
```

重复度不参与分类，只在迁移后做体检。

## 3. 下一批（按依赖/风险）

```text
1. project        19 个工具，独立域，先迁
2. trace          9 个工具，依赖 tools/trace 模块
3. design         9 个工具，manifest/block/recipe
4. scene3d/material 8 个工具，依赖 Scene3d/MaterialGraph
5. render/video   6 个工具，依赖 RenderService/encode
6. doc/undo/redo  7 个工具，状态基础（已完成）
7. layer/effect/filter/group/precomp  20+ 工具
8. protocol/server/session/EngineService
```

每批只做移动，不改参数、不改返回、不改错误。

## 4. 目标文件体系

```text
ude-mcp/src/
  lib.rs              serve_stdio + 导出，目标 <300 行
  protocol.rs         JSON-RPC / modern envelope / resources
  server.rs           tools/list、tools/call 路由
  session.rs          迁移期保留，最终下沉 service
  engine_service.rs   迁移期保留，最终下沉 service
  tools/
    mod.rs
    audio.rs job.rs recording.rs project.rs trace.rs
    design.rs scene3d.rs render.rs doc.rs layer.rs effect.rs filter.rs
```

```text
ude-gpu/src/
  lib.rs              GpuRenderer facade + render()
  device.rs targets.rs frame_graph.rs
  pipelines/          blend content effects filters scene3d text
  passes/             content effects mask blend filter extension
  content/            solid path image video text particle group precomp
```

```text
ude-service/src/
  lib.rs              RenderService
  engine/session.rs command.rs service.rs jobs.rs
```

## 5. 重复代码基线（仅体检，不作为分类依据）

方法：连续 6 行、去空行/纯注释、trim；同一序列出现 ≥2 次算重复块。  
可复现：`python tools/dev/check-duplication.py --scope prod`。

```text
生产 8 crate：
  重复窗口 2,141
  唯一重复块 846
  冗余出现 1,295

全仓：
  重复窗口 3,317
  唯一重复块 1,392
  冗余出现 1,925

实验 crate：
  重复窗口 300
  唯一重复块 131
  冗余出现 169

ude-gpu/lib.rs 同文件：
  重复窗口 839
  唯一重复块 272
ude-mcp/lib.rs 同文件：
  重复窗口 738
  唯一重复块 316
```

与 `code-quality-audit.md` 的差异：

```text
生产“905 个”   ≈ 本次 846 个唯一块（同量级，方法/时点不同）
全仓“1451 个”  ≈ 本次 1,392 个
实验“546 个”   ≠ 本次 131 个唯一块 / 300 个窗口
gpu“1570 次”   ≠ 本次 839 个窗口 / 272 个唯一块
```

结论：**“上千处”作为重复窗口出现量成立；但审计的具体数字不是统一口径，不能当验收 KPI。**  
真正可治理的是 wgpu 样板与工具参数/结果样板：

```text
ude-gpu/lib.rs:
  RenderPassDescriptor 35
  BindGroupDescriptor 22
  create_bind_group 29
  RenderPipelineDescriptor 26

生产 crate:
  map_err 114
  unwrap 352 / expect 229
  静默吞错 70 处
```

## 6. 门禁

```text
- 单文件 >3k 行 → 评审/拆分
- ude-mcp 不允许 use ude_gpu
- ude-mcp 工具层不允许直接 require_doc_mut
- 新域必须落在 tools/<domain>.rs
- 每批 move-only 后跑 ude-mcp + ude-gpu 测试
```

前两条对应 [code-quality-audit.md](方向研究/code-quality-audit.md) 的结构债，但先做移动，不先做行为改造。
