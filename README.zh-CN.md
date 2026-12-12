# UDE · Universal Design Engine
[English](README.md) | 简体中文

Rust + wgpu 编写的 MCP 原生统一设计引擎，面向 AI 代理编排与可编辑工业输出。

> 许可：`MIT OR Apache-2.0` · 活跃研发中 · 实时状态见 [docs/current-state.md](docs/current-state.md)

<!-- Showcase 占位：建议在此放一张实跑成片 + 分层/遮罩拆解对比图 -->

---

## 系统链路

```text
[编排层]   PM (意图) ─► [Specialty 专项] ─► Design Lead (空间) ─► Block × 3 (按波次造型) ─► Executor ─► Reviewer (单次反向审阅)
                                                                       ▲       │
                                                             Skill v2 ─┘       │ 仅回传轻量回执
                                                       Wave Plate (预览+摘要) ◄─┤ 完整绘图步骤外置写盘
                                                                               ▼
[协议层]   ude-mcp (compact 懒加载 + engine_batch 合批 + inline_image=false 外置落盘)
                                                                               │
[引擎层]   ude-service (Session / RenderService / JobQueue / Skill Runtime)
                 │
                 ├─► ude-core    (Document / Layer / Effect / Filter / Mask / RenderPlanner)
                 ├─► ude-gpu     (wgpu FrameGraph / 4× MSAA / 混合模式 / 滤镜 / 遮罩)
                 ├─► ude-scene3d (原生 3D 光栅 / 光追 / 路径追踪)
                 ├─► ude-encode  (PNG / JPEG / WebP / 分层 PSD / 1080p 多轨视频)
                 └─► ude-project (.udep 工程容器与崩溃恢复)
```

---

## 核心设计

### 1. 原生统一管线：不做死像素，也不拼网页卡片

- **端到端文生图**产出一次性位图，无法原位改字或拆层复用，局部修改等同重新抽卡。
- **HTML / CSS / SVG / Canvas 代码生成**在复杂光学合成上存在明显上限，Token 消耗高，且容易退化成雷同的网页卡片。
- **UDE 的底座**：2D 矢量、原生 3D、图层效果、画布滤镜、遮罩、时间轴视频与音频轨道全部落在同一份可编辑 `Document` 和同一条 `RenderPlan → FrameGraph` GPU 管线里。静态画布即 `frame 0`，动态影像即逐帧求值；所有资产保留非破坏编辑结构，可直接导出分层 PSD 或 `.udep` 工程继续精修。

### 2. 对抗均值坍缩：Skill v2 与水生命系统

经过 RL / GRPO 偏好对齐的模型面对开放审美任务时，会向“局部安全高分”收束——三栏网格、保守字号、把文字和图标当 UI 控件平铺在最上层，换风格只剩换配色。UDE 不把审美写死在渲染器里，而是拆分出两套机制约束生成路径：

- **Skill v2 按需知识体系**：拆分为四层通用模块（视觉公理 `logic` / 体裁枢纽 `profile` / 风格语法 `style` / 工业实操 `technique`）和平级独立专项（`specialty`：文案、视频分镜、声场音频、现代 Web 交互），将平面、光学与影视方法论转成可路由的执行路径。
- **水生命系统（Water-Life System）**：放弃“先选定全画幅版式空壳再往格子里填素材”的做法。构思期在 2.5D 纵深舞台中由题材必载内容定下基准锚点（水源），再将文字、符号、线条、影像与 3D 视为同源图形材料，按**元素对元素的相对关系**逐波生长与叠加。戏剧海报由画面纵深主导，招聘信息顺应阅读逻辑自然收敛为秩序格网，不搞一刀切版式。

### 3. 上下文隔离、正反分离与固定三池

把意图、构图、风格、技法参数和避坑清单塞进同一个窗口，模型会因注意力稀释而顾此失彼；规划者一旦写死绝对像素，下游技法会被直接绕过。UDE 在编排层做物理切分：

| 角色 | 职责 | 严格边界 |
|---|---|---|
| `PM` | 将用户输入翻译为明确设计意图与事实边界 | 不划区块、不给版式、不写死非品牌色值 |
| `Specialty` | 文案 / 视频 Beats / 声场 / Web 交互单向契约 | 谁定框架谁先走；不代管视觉坐标，下游不私改冻结原稿 |
| `Design Lead` | 描述画面构成与元素间相对空间关系 | 不可见底层技法名、不写绝对像素参数 |
| `Block` | 接收相对空间与路由挂载的技法，完成具体造型与参数 | 全权负责本主体细节，不读兄弟或前波源码 |
| `Executor` | 确定性装配与调用引擎渲染 | 零设计知识，不自行发挥 |
| `Reviewer` | 终局直看渲染图，对照初始目标做 1 次反向核查 | 不手改像素；局部失手返原池 `Block`，根源跑偏返 `Lead` |

- **正向创作 / 反向审阅分离**：通过 `skill_read(section=...)` 裁剪章节，创作期只加载正向原理与实操；否定规则、避坑表与诊断项全部后置到成片后的**单次全图反向审阅**，且仅对照用户初始目标判别成败，不设全局口味禁令。
- **固定三池复用（`blockWorkers = 3`）**：3 个常驻 `Block` 实例沿波次循环接单。完整绘图步骤外置写盘，对话内只留轻量回执；后波只读取前波产出的 `Wave Plate` 双轨事实（预览图 + 结构化明度/净空摘要），不读前波源码，兼顾 Prompt Prefix 缓存命中与跨波防漂移。

### 4. 低开销 MCP 协议

设计引擎包含上百个细粒度操作，全量暴露 Schema 或直接回传整份 JSON / Base64 大图会迅速打爆上下文：

- **高层指令封装**：常用视觉原语（矢量镂空、拆字与路径排字、图层效果、局部遮罩滤镜、原生 3D 场景层等）均封装为可单命令直接调用的声明式工具，代理无需从底层手写像素或繁琐绘图代码。
- **分区与懒加载**：采用 Toolsets 分区 + `compact` 精简工具面（设置 `UDE_MCP_TOOL_SURFACE=compact` 后常驻仅暴露最小核心入口），按需通过 `tools_index` / `tools_schema` 拉取单条定义；字体只读本机 OS 目录（`design://fonts`），零内置字体包负担。
- **合批执行（`engine_batch`）**：将连续多次编辑与最终渲染合并为单次工具调用，压低往返轮次。
- **状态与图像外置**：`doc_get(mode=summary|file)` 与 `inline_image=false` 默认返回摘要与磁盘路径；审阅时配合带编号标注的 `overlay` 预览图直接按 `#L1/#L2` 定位图层。

---

## 当前能力与短板

| 模块 | 已实跑能力 | 当前短板 / 近期优先事项 |
|---|---|---|
| **GPU 渲染与 3D** | 统一 `FrameGraph`、4× MSAA 矢量镂空、17 种预乘混合模式、双 Pass 磨砂玻璃折射、原生 3D 光栅/光追/路径追踪（单次色彩转换 + `deny_unknown_fields`） | 3D 仅内置 `box / sphere / plane`（缺 `cylinder`、glTF、HDRI）；缺原生 `letter_spacing`、`text_to_path` 与跨图层 `alpha matte`；个别边界渲染缺陷见 backlog |
| **导出与工程格式** | PNG / JPEG / WebP、分层 PSD、1080p 多轨视频、`.udep` 工程容器与崩溃恢复 | 音频仅支持导出混流（离线可编程音频图与 VST3 宿主属中长期规划）；待统一单 encoder 录制 |
| **多代理编排** | 水生命逐波生长、分权制图、正反分离已在受控对比实验中验证有效 | **编排耗时仍高（头号优化项）**：GPU 渲染仅占极小比例，大头耗在波间由 LLM 做机械装配及单块自查。近期推进波间确定性调度去 LLM 化、单轮直出与中间低清底板复用 |
| **知识库与路由** | 自带 Skill Factory、Schema 校验与 Web Review Studio | 新版 Skill 主干与体裁模具（已在海报体裁跑通试点）尚待跨极端风格防换皮验证、人工终审与发布；Rust 侧完整 `Profile` 路由待实现 |
| **协议与平台** | MCP `stdio`、本机回环 HTTP（`ude serve`）、Rust 零警告编译、架构与仓库卫生守卫 | 主要验证平台为 Windows（Vulkan / DX12）；无交互式画布 GUI（刻意延后，优先打透无头引擎与协议） |

### 演进方向

- **编排提速**：波间装配彻底去 LLM 化，改为确定性波次运行时 + 中间低清底板复用 + 同池增量投喂，将整图耗时拉回分钟级。
- **知识库与防换皮**：将其余体裁全面迁入水生命模具，完成跨极端风格的去色横向防换皮验证、Review Studio 人工终审发布，并在 `ude-service` 落地 Rust 侧 `Profile` 枢纽路由。
- **原语与跨媒介闭环**：按实测刚需补齐原生 `letter_spacing` / `text_to_path` / 跨图层 `alpha matte` / 3D 网格与 HDRI / 单 encoder 录制，打通视频视差动效、离线音频图与现代 Web 交互转接。

---

## 仓库结构

```text
.
├── engine/                 # Rust workspace（核心设计引擎）
│   └── crates/
│       ├── ude-core/       # Document / Layer / Effect / Filter / Mask / RenderPlanner（纯数据与规划，无 GPU）
│       ├── ude-gpu/        # wgpu 渲染器、FrameGraph、FrameExecutor、GPU 效果/滤镜/遮罩
│       ├── ude-scene3d/    # 原生 3D 场景模型、光栅/光追/路径追踪与材质求值
│       ├── ude-encode/     # PNG / JPEG / WebP / 分层 PSD / 视频编码
│       ├── ude-project/    # .udep 工程容器与崩溃恢复
│       ├── ude-service/    # 引擎中台：EngineService / Session / RenderService / JobQueue / Skill Runtime
│       ├── ude-mcp/        # 薄 MCP 协议适配器：Schema 与参数翻译（禁止实现渲染或暴露裸 Session）
│       ├── ude-cli/        # `ude` 与 `ude-recorder` 入口（mcp / serve / doctor / render）
│       └── ude-matte/      # 边界基座（另含实验 crate：ude-vectorize / ude-pipeline）
├── knowledge/              # 受控发布知识库（index.json / categories.json / skills / specialties / references）
├── agent/                  # 编排层：DSH preset、策略、plan-guard 门禁、MCP 示例与插件
├── tools/                  # 引擎外工具：Skill Factory + Review Studio、waterlife_check.py、构建与守卫脚本
├── schemas/                # 跨语言共享 JSON Schema
├── examples/               # 最小可复现示例（如 examples/tool-mode-http.mjs）
├── docs/                   # 架构真相、角色契约、Skill 规范、协议 Schema、ADR 与方向研究
└── AGENTS.md               # 分层边界与文档同步约束
```

---

## 快速开始

**前置环境**：Rust `1.99.1`（见 [engine/rust-toolchain.toml](engine/rust-toolchain.toml)）、支持 Vulkan / DX12 / Metal 的 GPU、Python `3.11+`（Factory / 校验脚本）；Node.js（计划门禁）与 FFmpeg（视频导出/录制）按需安装。

所有编译产物与设计输出默认外置到仓库外的 `UDE_WORKSPACE` 与 `CARGO_TARGET_DIR`，保持代码仓库无污染：

```powershell
# 1) Windows 便携初始化（创建外部工作区并输出 MCP 接入路径）
powershell -NoProfile -ExecutionPolicy Bypass -File tools/dev/bootstrap.ps1

# 2) 构建到外置 target 目录
$env:CARGO_TARGET_DIR = "<workspace>/build/repo-target"
cd engine
cargo build --release
```

```bash
# 环境自检 / MCP stdio / 本机 HTTP JSON-RPC / Skill 审阅台
<ude-binary> doctor
UDE_WORKSPACE=<workspace>/output <ude-binary> mcp --stdio
<ude-binary> serve --port 43120 --workspace <workspace>/output
python tools/factory/ude_skill.py studio --workspace <workspace>/output --port 8765
```

MCP 客户端接入配置（Windows 可直接调用便携启动器 `tools/dev/ude-mcp.cmd`）：

```yaml
serverName: ude
transport: stdio
command: '<ude-binary>'
args: ['mcp', '--stdio']
env:
  UDE_WORKSPACE: '<workspace>/output'
  UDE_MCP_TOOL_SURFACE: 'compact' # 可选：启用低 Token 精简工具面，按需 tools_schema 懒加载
  FFMPEG_PATH: '<workspace>/tools/bin/ffmpeg.exe'
```

### 本地测试与守卫

提交前需在本地跑齐以下检查（GPU 测试需串行执行）：

```powershell
$env:RUST_TEST_THREADS = '1'
cd engine
cargo check --workspace --all-targets
cargo test --workspace -- --test-threads=1

cd ..
python -m unittest discover -s tools/factory/tests
node agent/guard/test-plan-guard.mjs
powershell -ExecutionPolicy Bypass -File tools/dev/check-architecture.ps1
$env:GIT_CONFIG_COUNT='1'; $env:GIT_CONFIG_KEY_0='core.quotepath'; $env:GIT_CONFIG_VALUE_0='false'
powershell -ExecutionPolicy Bypass -File tools/dev/check-repo-hygiene.ps1
```

开发约束见 [AGENTS.md](AGENTS.md)：变更架构或模块边界时须同步更新 [docs/architecture.md](docs/architecture.md)（仅记录当前实现）与 [docs/architecture-history.md](docs/architecture-history.md)（变更日志）；禁止向仓库提交生成图、视频、二进制、依赖目录、密钥或本机绝对路径。

---

## 文档导航

全量文档清单（区分权威现状与历史/研究）见 [docs/doc-inventory.md](docs/doc-inventory.md)。

| 领域 | 文档 |
|---|---|
| **现状与架构** | [current-state.md](docs/current-state.md) · [architecture.md](docs/architecture.md) · [architecture-history.md](docs/architecture-history.md) · [master-backlog.md](docs/master-backlog.md) · [rejected.md](docs/rejected.md) · [AGENTS.md](AGENTS.md) |
| **编排、水生命与 Skill** | [agent-role-contract.md](docs/agent-role-contract.md) · [skill-v2-architecture.md](docs/skill-v2-architecture.md) · [skill-v2-checklist.md](docs/skill-v2-checklist.md) · [skill-schema.md](docs/skill-schema.md) · [block-design.md](docs/block-design.md) |
| **引擎协议与格式** | [document.schema.md](docs/document.schema.md) · [render-pipeline.md](docs/render-pipeline.md) · [color-pipeline-contract.md](docs/color-pipeline-contract.md) · [mcp-tools.md](docs/mcp-tools.md) · [project-format.md](docs/project-format.md) · [project-layout.md](docs/project-layout.md) |
| **规划与研究** | [roadmap-r11.md](docs/roadmap-r11.md) · [decisions/](docs/decisions/) · [方向研究/](docs/方向研究/) |

---

## License

双许可 **MIT OR Apache-2.0**（任选其一）：[Apache License 2.0](LICENSE-APACHE) · [MIT License](LICENSE-MIT)。
