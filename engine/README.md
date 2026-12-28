# UDE 引擎与服务层

本目录是 [Rust 工作区](Cargo.toml)。设计文档保存可编辑状态，渲染计划描述单帧的计算顺序，服务层管理跨请求保留的资源。模型调用和角色调度由外部客户端负责。

## 模块职责

| 模块 | 主要职责 |
|---|---|
| [ude-core](crates/ude-core/src/) | 定义 `Document`、图层、蒙版、效果与关键帧，校验输入并生成 `RenderPlan`。 |
| [ude-gpu](crates/ude-gpu/src/) | 构造 `FrameGraph`，记录 wgpu 命令，管理纹理并读回合成结果。 |
| [ude-scene3d](crates/ude-scene3d/src/) | 定义三维场景、相机与材质，提供 CPU 渲染及场景后端接口。 |
| [ude-encode](crates/ude-encode/src/) | 编码 PNG、JPEG、WebP 和分层 PSD。视频编码由服务层调用 FFmpeg 完成。 |
| [ude-project](crates/ude-project/src/) | 读写 `.udep` 容器、镜头区段与素材索引。 |
| [ude-service](crates/ude-service/src/) | 管理会话、文档命令、渲染、导出、作业与录制。提供知识包检索、分配及 JIANGTUN 观察接口。 |
| [ude-mcp](crates/ude-mcp/src/) | 处理 MCP 消息、工具定义和参数转换，经 `EngineService` 请求执行。 |
| [ude-cli](crates/ude-cli/src/) | 提供 `ude` 和 `ude-recorder` 命令行入口。 |
| [ude-matte](crates/ude-matte/src/) | 计算选区、边缘与透明度。 |
| [ude-vectorize](crates/ude-vectorize/src/)、[ude-pipeline](crates/ude-pipeline/src/) | 用于矢量重建和处理流程的实验。实验结果需单独评估。 |

`ude-core` 的文档模型独立于 GPU 与 MCP。`Session` 是服务层内部状态。适配器通过服务接口提交命令，不持有渲染设备。知识包的选择与校验位于服务层，图像合成只依赖文档、素材和渲染配置。

## 构建与测试

先按[构建说明](../README.zh-CN.md#构建与运行)初始化子模块和环境变量。在仓库根目录执行以下命令。GPU 测试按单线程运行，视频测试还需要 FFmpeg。

```powershell
Push-Location engine
cargo test --locked --workspace -- --test-threads=1
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked -p ude-gpu --test render -- --ignored --test-threads=1
cargo test --locked -p ude-mcp -- --ignored --test-threads=1
Pop-Location
$env:UDE_BIN = $ude
node tools/dev/mcp-smoke.mjs
```

## 单帧渲染与重复测量

将[文档示例](../docs/document.schema.md#json-示例)的第一个 JSON 对象以 UTF-8 编码保存为工作区中的 `design.json`。示例不依赖外部图片或字体。

```powershell
$doc = Join-Path $env:UDE_WORKSPACE 'design.json'
$png = Join-Path $env:UDE_WORKSPACE 'frame-0.png'
& $ude render-frame --doc $doc --base $env:UDE_WORKSPACE --frame 0 --out $png
& $ude benchmark --doc $doc --base $env:UDE_WORKSPACE --frames 30 --scale 1
```

`render-frame` 对指定帧求值。[benchmark](crates/ude-service/src/benchmark.rs) 在同一个 `RenderService` 中重复渲染同一文档，`--frames` 指重复次数。命令输出总耗时、均值、第 95 百分位数、最小值和最大值，单位均为毫秒。计时包含首次渲染，排除文档读取、服务创建、视频编码和智能体调用。比较结果时应记录提交版本、输入文件、硬件、驱动、后端、缩放比例与重复次数。

参见[渲染管线](../docs/render-pipeline.md)、[帧图](../docs/render-graph.md)和[接口参考](../docs/mcp-tools.md)。
