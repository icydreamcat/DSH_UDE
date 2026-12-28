# UDE · Universal Design Engine

[English](README.md) | 简体中文

UDE 是一个用 Rust 和 wgpu 实现的无界面设计与渲染引擎。它将图层、矢量路径、文字、三维场景和时间轴表示为可编辑的结构化文档。应用程序和智能体可以通过模型上下文协议（MCP）或本地 HTTP 接口修改文档、渲染指定帧并导出结果。

本仓库同时提供一套多智能体设计方法，用于研究任务分解、上下文共享与构图之间的关系。引擎可独立运行。编排方法对视觉质量、延迟及上下文用量的影响需要分别评估。

[技术原理](docs/technical-explainer.md) · [构建与运行](#构建与运行) · [接口说明](docs/mcp-tools.md) · [调用示例](examples/README.md)

## 系统结构

```text
MCP (stdio) / HTTP (JSON-RPC) / CLI
                 ↓
          EngineService ──→ Document ──→ .udep
                               ↓
                        RenderPlanner
                               ↓
                          RenderPlan
                               ↓
                          FrameGraph
                               ↓
                         FrameExecutor
                               ↓
                             RGBA ──→ PNG / JPEG / WebP
                               └────→ PNG frames → FFmpeg → MP4 / WebM / GIF
```

1. **文档与会话。** `ude-mcp` 负责协议解析和参数转换。`ude-service` 通过 `EngineService` 管理文档修订、命令、渲染资源与异步任务。会话内部状态由服务层维护。
2. **帧求值与渲染。** 静态图像对应单帧合成。动画按目标帧求值图层时序和关键帧。`ude-core` 生成渲染计划，`ude-gpu` 为各阶段指定执行后端。二维合成与三维场景层共享帧图，部分效果和滤镜需要 CPU 处理。
3. **观察与反馈。** 客户端可读取文档摘要、带图层编号的预览及结构化诊断。`perception_observe` 返回的视觉显著性估计与文档规则检查有不同的证据来源。显著性估计不能替代眼动测量或人工评价。

### 输出与可编辑性

| 输出 | 保留的信息 | 使用限制 |
|---|---|---|
| 文档 JSON、`.udep` 工程 | 图层、参数、时间信息及素材引用 | 工程容器按区段组织数据。迁移时需同时保留外部素材，并核对字体环境。 |
| 分层 PSD | 顶层图层的栅格结果与合成图 | 文字已栅格化，图层效果与蒙版已应用到像素。继续编辑原始参数时应保留 UDE 文档。 |
| PNG、JPEG、WebP | 指定帧的合成图像 | 不含图层结构。JPEG 不保留透明度。 |
| MP4、WebM、GIF | 按时间轴求值的帧序列 | 依赖 FFmpeg。MP4 和 WebM 可混入音轨，GIF 不含音频。 |

## 多智能体设计方法

[角色规范](docs/agent-role-contract.md)将构图过程定义为一组有依赖关系的任务。项目将这种分波构图方法称为 **Water-Life**。波次表示可并行处理的一组主体，主体可以跨越多个图层。

- **任务分解。** `PM` 整理需求和事实约束。专项角色提供文案、时间或交互约束。`Design Lead` 依据必需内容选择基准主体，并以相对位置、遮挡和深度关系描述后续主体。
- **分波构图。** 规范设定三个可复用的 `Block` 工作实例。每个实例负责一个完整主体的几何、材质和参数。`Executor` 按层序装配绘制步骤。下一波读取前一波的预览和空间统计摘要（`Wave Plate`），不读取此前的绘制步骤。
- **知识检索与审阅。** [Skill v2](docs/skill-v2-architecture.md) 按角色区分原理、体裁、风格、技法及专项知识。创作阶段按需读取操作说明，审阅阶段由 `Reviewer` 对照初始需求检查合成图。实际可用的知识包以[发布索引](knowledge/index.json)为准。

上述分工属于编排规范。直接调用 `tool` 模式不会启动这些角色。比较不同编排策略时，应控制输入素材、模型配置和渲染条件，隔离各组会话与文件，并分别报告任务完成度、人工评审结果、模型用量和耗时。

### 研究问题与实现范围

当前开发版本提供无界面渲染与 DSH 设置面板。交互式画布、完整的体裁路由和离线音频处理图仍属于后续工作。以下问题可通过对照实验检验。

- 在相同任务和模型配置下，使用预览与摘要替代完整绘制步骤，对模型输入量、任务完成度和端到端耗时有何影响？
- 对同一组内容改变风格约束后，构图、字形层级和空间关系是否发生变化？可结合灰阶图像比较和独立人工评审进行判断。
- 在相同文档与输出尺度下，CPU 回退、纹理预算和帧缓存如何影响渲染时间与内存占用？

[评估方法](docs/technical-explainer.md)给出测量范围和对照条件。单帧渲染基准不包含智能体调度和媒体编码。

## 构建与运行

以下示例在 Windows PowerShell 中从仓库根目录执行。需要 Git、Rustup、[指定的 Rust 工具链](engine/rust-toolchain.toml)和可访问的 [JIANGTUN 子模块](.gitmodules)。渲染需要 wgpu 支持的图形设备。HTTP 示例使用提供全局 `fetch` 的 Node.js。知识库工具使用 Python 3.11 或更高版本。

构建目录与运行工作区均位于仓库同级的 `ude-work` 目录。`doctor` 输出工作区、字体、图形设备、FFmpeg 与 Vulkan 的检测结果。

```powershell
git submodule update --init --recursive
$root = Join-Path (Split-Path -Parent $PWD.Path) 'ude-work'
$env:UDE_WORKSPACE = Join-Path $root 'output'
$env:CARGO_TARGET_DIR = Join-Path $root 'build'
$env:UDE_KNOWLEDGE_DIR = Join-Path $PWD.Path 'knowledge'
powershell -NoProfile -ExecutionPolicy Bypass -File tools/dev/bootstrap.ps1 -Workspace $root
Push-Location engine
cargo build --locked --release -p ude-cli --bin ude
Pop-Location
$ude = Join-Path $env:CARGO_TARGET_DIR 'release/ude.exe'
& $ude doctor --workspace $env:UDE_WORKSPACE
```

### 验证本地 HTTP 接口

在同一终端启动仅监听 `127.0.0.1` 的服务。

```powershell
& $ude serve --port 43120 --workspace $env:UDE_WORKSPACE
```

在第二个终端从仓库根目录运行示例。预期输出如下。

```powershell
node examples/tool-mode-http.mjs
```

```text
health true tool
layers 1
```

示例创建 640 × 360 像素的文档，添加一个矩形并读取图层数。该检查覆盖会话内的文档读写，不涉及图像渲染。

### 通过 MCP 接入

客户端可直接运行 `& $ude mcp --stdio`。以下配置以 DSH 为例。将 `<root>` 和 `<repo>` 替换为上述 `$root` 和仓库根目录的绝对路径。

```yaml
serverName: ude
transport: stdio
command: '<root>/build/release/ude.exe'
args: ['mcp', '--stdio']
env:
  UDE_WORKSPACE: '<root>/output'
  UDE_KNOWLEDGE_DIR: '<repo>/knowledge'
  UDE_MCP_TOOL_SURFACE: 'compact'
```

`compact` 缩减 `tools/list` 返回的定义。客户端可通过 `tools_index` 检索工具，通过 `tools_schema` 获取参数定义。`engine_batch` 支持批量编辑及一次可选预览。需要控制响应大小时，可显式指定 `doc_get(mode="summary")`、`doc_get(mode="file")` 或 `inline_image=false`。

## 源码与验证

| 范围 | 入口 |
|---|---|
| 引擎与性能测量 | [Rust 工作区](engine/README.md) · [文档模型](docs/document.schema.md) · [渲染管线](docs/render-pipeline.md) · [输出格式](docs/formats.md) |
| 智能体与观测 | [DSH 集成](agent/README.md) · [MCP 配置](agent/mcp/README.md) · [JIANGTUN 观察协议](docs/jiangtun-protocol.md) |
| 知识库与评审 | [知识包](knowledge/README.md) · [数据模式](schemas/README.md) · [Skill Factory](tools/factory/README.md) |
| 开发与测试 | [开发工具及检查命令](tools/dev/README.md) · [贡献约定](AGENTS.md) · [架构说明](docs/architecture.md) |

## 许可

可选择 [MIT](LICENSE-MIT) 或 [Apache-2.0](LICENSE-APACHE) 许可。
