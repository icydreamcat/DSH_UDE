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

## 2. 已完成（第一刀）

```text
crates/ude-mcp/src/tools/audio.rs       6 个 audio 工具
crates/ude-mcp/src/tools/job.rs         4 个 job 工具 + resume
crates/ude-mcp/src/tools/recording.rs   4 个 recording 工具 + policy
tools/mod.rs                            域声明
```

行为未变；dispatch 仅改为 `tools::<domain>::...`。  
验证：`ude-mcp` 50 passed / 6 ignored。

## 3. 下一批（按依赖/风险）

```text
1. project        19 个工具，独立域，先迁
2. trace          9 个工具，依赖 tools/trace 模块
3. design         9 个工具，manifest/block/recipe
4. scene3d/material 8 个工具，依赖 Scene3d/MaterialGraph
5. render/video   6 个工具，依赖 RenderService/encode
6. doc/undo/redo  7 个工具，状态基础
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

## 5. 门禁

```text
- 单文件 >3k 行 → 评审/拆分
- ude-mcp 不允许 use ude_gpu
- ude-mcp 工具层不允许直接 require_doc_mut
- 新域必须落在 tools/<domain>.rs
- 每批 move-only 后跑 ude-mcp + ude-gpu 测试
```

前两条对应 [code-quality-audit.md](方向研究/code-quality-audit.md) 的结构债，但先做移动，不先做行为改造。
