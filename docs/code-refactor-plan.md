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

## 2. 已完成（本轮）

### 2.1 ude-mcp：工具实现全部出 lib.rs

```text
src/schemas.rs          工具 schema
src/server.rs           stdio / modern handshake / resources
src/engine_service.rs   EngineService facade
src/tests.rs            测试（从 lib.rs 移出）
src/tools/
  audio.rs  job.rs  recording.rs  project.rs  doc.rs
  design.rs trace.rs scene3d.rs render.rs layer.rs
  text.rs effect.rs timeline.rs engine.rs misc.rs
```

`lib.rs` 只保留 Session/JobQueue、路由、共享 helper、测试。

### 2.2 ude-gpu：renderer 按执行职责拆开

```text
src/lib.rs          GpuRenderer struct、共享类型、纹理/staging、测试
src/device.rs       device/queue/pipelines/new
src/frame.rs        render/render_inner/render_layer
src/content.rs      record_* 内容录制
src/effects_impl.rs layer effect / mask
src/filters.rs      canvas filter
src/effects.rs      CPU effects
src/assets.rs       AssetSource
src/extension.rs    FrameExtension
src/frame_graph.rs  FrameGraph
src/text.rs fonts.rs
```

### 2.3 数字

```text
ude-mcp/lib.rs     13,402 → 674；unused import 清理完成
ude-mcp/tests.rs   （测试独立）2,842
ude-gpu/lib.rs      6,124 → 2,452
```

验证：

```text
ude-mcp tests        50 passed / 6 ignored
ude-gpu tests        42 passed
cargo check --workspace  通过
release build         通过
command-boundary smoke 116 tools / 2026-07-28
```

`cargo test --workspace` 在主机修复后已全绿。

## 3. 分类原则（不按相似度）

每个函数按**职责与调用边界**归一个域，而不是按代码长得像：

```text
协议/传输        server / resources
会话状态         Session / undo / jobs / manifest
门面             EngineService / RenderService
领域工具         doc layer effect filter render project design trace
                 scene3d material audio recording job skill
共享基础         args / result / workspace-path / validation
```

判定顺序：

```text
1. 它写哪类状态？
2. 它经哪个门面？
3. 它属于哪个工具域？
4. 只有跨域稳定复用的，才进共享基础
```

重复度不参与分类，只在迁移后做体检。

共享前置（已抽）：

```text
bounds_arg(args, tool)           x/y/w/h 四个数值参数
add_layer_result(session, spec)  add_layer -> 标准 layer/layerCount 返回
```

替换时必须按函数边界确认，不能全局替换：本轮曾把 helper 自己的函数体替换成递归调用，被测试栈溢出抓到。

## 4. 剩余边界

```text
1. Session/JobQueue 迁到 session.rs，字段改 pub(crate) 或访问器
2. EngineService/Session 下沉 ude-service；先定义领域命令 API
3. ude-mcp 工具层禁止直接 require_doc_mut
4. ude-gpu 的 wgpu 样板 helper（RenderPass/BindGroup/Pipeline）
5. 架构门禁脚本
```

这些是行为/依赖边界改造，不混入本轮 move-only。

## 4.1 全架构迁移/验证状态（2026-11-25）

逐 crate 实际验证，不只看 mcp/gpu：

| crate | 文件/行数 | 结构状态 | 测试 | 结论 |
|---|---:|---|---:|---|
| ude-mcp | 27 / 15,376 | schema/server/service/tools 已拆 | 51 + 6 ignored | 工具层已迁 |
| ude-gpu | 12 / 8,653 | device/frame/content/effects/filters 已拆 | 42 | 渲染层已迁 |
| ude-service | 5 / 966 | lib + recorder/vector/vulkan/benchmark | 2 | 已分层，测试已修 |
| ude-core | 11 / 4,768 | document.rs 3,064 → 2,098；eval/校验/测试已拆 | 31 | 部分完成 |
| ude-project | 3 / 1,826 | file.rs / assets.rs 已拆，impl Project 留门面 | 18 + 9 | 已拆 |
| ude-scene3d | 5 / 2,953 | lib 583 + cpu 1,105 + graph 318 + material 875 + port 72 | 10 | 已拆 |
| ude-vectorize | 15 / 5,300 | 已按算法分文件，lib 2,147 | 48 | 技术验证，暂不动 |
| ude-matte | 13 / 3,610 | 已按 edge/region/curve 分文件 | 41 | 基座，暂不动 |
| ude-encode | 2 / 645 | lib + psd | 9 | 小，暂不动 |
| ude-cli | 3 / 336 | 入口/recorder | 0 | 小，暂不动 |
| ude-pipeline | 8 / 266 | 技术验证 | 1 | 不接生产 |

验证说明：

```text
每个 crate 单独 cargo test 通过
ude-cli 第一次测试遇到主机 STATUS_ILLEGAL_INSTRUCTION，重试通过
cargo test --workspace 已全绿；GPU 测试仍保持串行
```

未迁移 ≠ 未验证：其余 crate 已跑通测试，但没有按架构继续拆文件。  
引擎 crate 的结构拆分已完成：ude-mcp/gpu/project/scene3d 已拆，ude-core/document 部分拆；剩余是 Session/service 边界与 core document 主体。workspace warning 0。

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
tools/dev/check-architecture.ps1
  - tools/*.rs 不得 require_doc_mut / session.doc =
  - 单文件 >3000 行失败
  - ude-service 不得依赖 ude-mcp
  - EngineService 不得在 mcp 重新定义
  - MCP 不得出现裸 Session / EngineService::Deref
- ude-mcp 不得依赖 ude-gpu
```

当前结果：

```text
architecture guard OK: 16 tool files, 133 sources
```

仍需补的门禁：

```text
- use crate::* 收敛为显式 import（已清 misc/timeline/effect/doc/command_handler/schemas/engine，其余 5 个模块待清（design/render/scene3d/trace/server））
- ude-mcp 不得直接依赖 ude-gpu
- 重复块阈值
```

前两条对应 [code-quality-audit.md](方向研究/code-quality-audit.md) 的结构债，但先做移动，不先做行为改造。
