# UDE · Universal Design Engine

**UDE（Universal Design Engine / 通用设计引擎）** 是一套面向 AI 代理与专业设计工作流的、**MCP 原生统一设计引擎中台**。

> 当前处于开发阶段（`v0.8.462` dev checkpoint，未正式发布），双许可 `MIT OR Apache-2.0`。  
> 实时项目快照与恢复入口见 [docs/current-state.md](docs/current-state.md)。

---

## 为什么做 UDE：核心逻辑与产品价值

当前主流的 AI 视觉生成路线，普遍卡在两条死胡同里：

1. **端到端文生图（一次性死像素）**：输出无法逐层拆解、文字错字难以原位修改、跨帧与品牌体系一致性差、不能做局部返修与断点续渲。
2. **纯代码 / Web 渲染式 AI 工具（HTML / CSS / SVG / Canvas 拼接）**：模型用代码硬写画面导致推理与迭代成本极高、图形自由度与光学合成上限受限，且在多任务下极易坍缩为“换色不换骨”的机械模板。

**UDE 选择第三条路：为 AI 定制一套对标工业级中台（如 Adobe 管线理念）的原生设计引擎，配合按目的分工的多代理与知识体系。**

- **更低的运行成本，更高的视觉上限**：引擎中台把二维矢量、原生三维、图层效果、画布滤镜、遮罩、时间轴视频与多轨音频统一嵌套在同一条 `RenderPlan → FrameGraph` GPU 渲染管线中，各能力不是割裂拼贴，而是原生互通与复用缓存。
- **可编辑、可复现、可审阅的 `Document`**：图层、效果、滤镜、遮罩与关键帧均有稳定 ID，所有操作命令化，支持原地修改、撤销/重做、持久化 `.udep` 工程与确定性配方复现；静态海报与动态视频共享同一套图元与渲染器（静态即 `frame 0`，动态即逐帧 `evaluate(frame)`）。
- **服务两类用户**：专业人士可以让代理真正理解创作意图并逐层精细打磨；非专业人士也能稳定拿到**不是模板刻出来、每一次都符合题材逻辑且具有独立设计感**的成品。

---

## 核心设计理念与系统架构

```text
用户意图
  └─► 多代理分工 & 水生命构图（PM / 专项 / Design Lead / 固定三池 Block / 单次反向审阅）
        └─► Skill v2 知识体系（通用四层 L/P/S/T + 平级 Specialty，创作正向 / 审阅反向分离）
              └─► MCP stdio / Loopback HTTP / CLI
                    └─► EngineService（命令 / 撤销 / 持久化 / 作业调度）
                          └─► RenderPlan → FrameGraph → GPU 统一合成（2D / 3D / Effects / Filters / Masks）
                                └─► PNG / JPEG / WebP / 分层 PSD / MP4 / WebM / GIF / .udep
```

### 1. 引擎与审美严格解耦
- **引擎只负责「文档 + 工具 + 渲染 + 编码」**：不把风格、排版品味或业务流程写死在渲染器里；MCP 层只是薄协议适配器，不持有渲染器或裸 `Session`，所有执行权收敛在 `EngineService`。
- **审美、构图与创作决策留在引擎之外**：由上层多代理结合可演进、可人工评审的 `Skill` 知识库完成，通过 MCP 工具面驱动引擎落盘。

### 2. 多代理按目的分工 + 按需加载的 Skill v2 体系
让单个代理同时包办需求翻译、宏观构图、底层参数与质量审查，极易触发最短路径偷懒并产出同质化模板。UDE 将专业设计知识拆分为 **通用四层 + 平级专项**：

- **`logic`（通用设计原理）**：视觉动线、影调架构、负空间减法、色彩心理、比例平衡、媒介光学修正，以及打破“文本框/图标位/分割线”扁平控件思维的**要素图形化与场域整合**原理。
- **`profile`（体裁枢纽）**：以体裁为结构枢纽，按题材信息密度定锚点形态，驱动下游路由展开。
- **`style`（风格语法）**：美学谱系、视觉原语转译与多风格按权重认领视觉域（`owns`）的混血规则。
- **`technique`（工业实操 SOP）**：对标专业后期/合成手法的分步施工单、相对比例参数与真实可运行 `recipe.yaml`。
- **`specialty`（平级独立专项）**：文案逻辑、电影分镜 Beats、Wwise 式音频图、现代 Web 交互，遵循“谁定框架谁先走、下游在框架内发挥”的单向硬契约。

运行时支持按角色裁剪与 `skill_read(section=...)` 章节按需加载：**创作阶段只向规划与执行代理投喂正向原理、美学与技法，否定条例与诊断表后置到终局审阅**，既控制上下文成本，又避免起稿阶段用成串禁令扼杀画面张力。详见 [docs/skill-v2-architecture.md](docs/skill-v2-architecture.md)。

### 3. 水生命系统（Water-Life System）与固定三池调度
UDE 反对“先选一个全画幅通用版式空壳，再把素材硬塞进互不接触的格子”的表格化生成：

- **由内向外逐波生长**：平面只是最终交付态，构思期按 2.5D 纵深舞台排布——先由“体裁 × 题材 × 必载内容量”判断信息密度（画面主导 / 双锚平衡 / 信息秩序主导）并钉下 **Wave 1 基准锚点（水源）**，再让文字、符号、线条、立体主体与透射介质作为同源图形材料相对锚点逐波重叠生长；后波只读前波渲染出的 `Wave Plate` 双轨事实（预览图 + 结构化明度/净空摘要），不读前波源码。
- **规划与制图彻底分离**：`Design Lead` 只描述画面、空间关系与搭配意图（不知晓、不点名具体 `Txx` 技法短码，不直写绝对像素与渲染参数）；具体造型、边缘、材质与引擎参数全权交由 `Block` 结合路由自动挂载的技法自由发挥。
- **固定三池弹性调度（`blockWorkers = 3`）**：复用 3 个常驻 `Block` 池沿波次循环承接完整主体，兼顾 Prompt Prefix 缓存复用、并发可控与跨波风格稳定。
- **单次目标锚定全图反向审阅**：成片后由具备视觉能力的 Reviewer 对照用户初始目标与主体意图执行 1 次反向核查（不设一刀切审美口味禁令），局部失手返原池微调，根源跑偏返 Lead 重定水源。详见 [docs/agent-role-contract.md](docs/agent-role-contract.md)。

---

## 当前能力与边界（`v0.8.462`）

| 维度 | 当前已落地 | 边界与在研方向 |
|---|---|---|
| **2D 图层与合成** | `rect / ellipse / path`（fill / holes / even-odd / nonzero / 4× MSAA）、`image / text / video / particle / group / precomp`；17 种 `BlendMode`、2D 透视变换、`rect / ellipse / path` Mask（`feather / invert / opacity`） | 暂无跨图层 `alpha matte / track matte`；交互式画布/Mask 编辑器 UI 延后 |
| **排版与文字** | 富文本 `runs`、竖排 CJK、`text_split`（自定义 `advance` 字距）/ `text_reflow`、`text_on_path`；只读本机 OS 字体库，缺失字体直接报错 | 暂无 `text_add` 原生 `letter_spacing` 与 `text_to_path` 轮廓布尔编辑 |
| **效果与滤镜** | `10` 项 Layer Effects（`7` 项 GPU 加速）、`13` 项 Canvas Filters（`8` 项 GPU 加速），统一走 `RenderPlan → FrameGraph`，支持局部 `scope` 与 `fill_opacity` 分离 | 持续补齐剩余 CPU 回退算子的 GPU 化与统一单 encoder 录制 |
| **原生 3D（实验）** | `LayerKind::Scene3d` 已进入 `Document`，支持 `box / sphere / plane`、`raster / raytrace / pathtrace`、三段程序化环境光、相机关键帧、Vulkan 后端桥接；严格 `serde(deny_unknown_fields)` 校验 | 尚未内置 `cylinder`、外部 glTF 网格与 HDRI 贴图加载 |
| **导出与工程** | PNG / JPEG / WebP、分层 PSD、1080p MP4 / WebM / GIF（多轨音频 mux、proxy、frame cache、断点续渲、可取消 Job）；`.udep` 工程容器、undo/redo、autosave | 音频目前为混流导出，Wwise 式 AudioGraph 合成与离线 VST3 宿主属规划项 |
| **接口与运行时** | MCP `stdio`（**124 tools / 12 resources**，支持 `all / design / session / project / audio / output / scene3d` 与 `compact` 精简面）、`ude serve` 回环 HTTP JSON-RPC、`ude doctor` 自检、DSH Settings 插件 | 完整 active 缺口与路线见 [docs/architecture.md](docs/architecture.md) §12 与 [docs/roadmap-r11.md](docs/roadmap-r11.md) |

---

## 仓库构成与开发者指南

### 目录总览

```text
.
├── engine/                 # Rust workspace（核心设计引擎，11 个 crate）
│   └── crates/
│       ├── ude-core/       # Document / Layer / Effect / Filter / Mask / RenderPlanner（纯数据与规划，无 GPU）
│       ├── ude-gpu/        # wgpu 渲染器、FrameGraph、FrameExecutor、GPU effects/filters/masks
│       ├── ude-scene3d/    # 3D 场景模型、CPU/ScenePort 渲染与材质求值
│       ├── ude-encode/     # PNG / JPEG / WebP / PSD / 视频编码
│       ├── ude-project/    # .udep 工程容器读写与恢复
│       ├── ude-service/    # 引擎中台：EngineService / Session / RenderService / JobQueue / Skill Runtime
│       ├── ude-mcp/        # 薄 MCP 协议适配器：tool schema、资源与参数翻译（零渲染实现）
│       ├── ude-cli/        # `ude` 与 `ude-recorder` 可执行入口（mcp / serve / doctor / render）
│       ├── ude-matte/      # 边界基座：EdgeField / AlphaMatte / 选区原型
│       ├── ude-vectorize/  # 独立矢量化技术验证 crate
│       └── ude-pipeline/   # 图像边界/矢量化实验管线（不被生产适配器调用）
├── knowledge/              # Skill 知识库（受控发布区）
│   ├── index.json          # 运行期轻量总索引
│   ├── categories.json     # 四层 + 平级 specialty 受控分类表
│   ├── skills/             # logic / profiles / styles / techniques
│   ├── specialties/        # 平级专项知识包
│   └── references/         # 冷参考目录（不进运行期索引）
├── agent/                  # Agent 编排层：DSH preset、工作策略、Plan Guard、MCP 示例与插件
│   ├── preset/             # Agent preset（ude / font-review）
│   ├── policy/             # 常驻策略与工作合同
│   ├── guard/              # plan-guard 计划门禁与单测
│   ├── mcp/                # MCP client 连接配置说明
│   └── plugin/             # DSH 插件（ude-settings / dsh-relay-bridge）
├── tools/                  # 引擎外研发与知识生产工具
│   ├── factory/            # Skill Factory、Review Studio 与 waterlife_check.py 校验工具
│   ├── dev/                # 环境初始化、构建脚本、架构守卫、仓库卫生守卫与冒烟测试
│   ├── research/           # 研究辅助脚本
│   └── bin/                # 本地第三方二进制占位目录（内容已 gitignore）
├── schemas/                # 跨语言共享 JSON Schema（skill / style-decision 等）
├── examples/               # 小型可复现调用示例（如 tool-mode-http.mjs）
├── docs/                   # 架构、契约、Schema、决策记录（ADR）与方向研究稿
└── AGENTS.md               # 仓库开发与文档同步硬规则
```

> **核心分层红线**（由 `tools/dev/check-architecture.ps1` 自动校验）：`ude-core` 不得依赖 GPU 或工作区 I/O；`ude-mcp` 仅作协议适配器，只能调用 `ude-service::EngineService`，禁止直接持有渲染器或暴露裸 `Session`。

---

### 快速开始

#### 1. 环境准备
- **Rust**：固定工具链 `1.99.1`（见 [engine/rust-toolchain.toml](engine/rust-toolchain.toml)）
- **GPU**：支持 Vulkan / DX12 / Metal 的显卡驱动
- **Python 3.11+**：运行 Skill Factory、Review Studio 与 `waterlife_check.py`（图像摘要需 `Pillow`）
- **Node.js**（可选）：运行 `agent/guard` 计划门禁与 HTTP 示例
- **FFmpeg**（可选）：仅视频编码与录制需要，放在工作区 `tools/bin/` 下并通过 `FFMPEG_PATH` 指定

#### 2. 初始化工作区与构建
所有生成产物、临时缓存与编译 target 默认放在**仓库之外的 `UDE_WORKSPACE`**，保持代码仓库干净：

```powershell
# 1) Windows 便携初始化（创建工作区目录并打印 MCP 启动路径）
powershell -NoProfile -ExecutionPolicy Bypass -File tools/dev/bootstrap.ps1

# 2) 构建到外置 target 目录（避免在 engine/target 堆积数 GB 中间产物）
$env:CARGO_TARGET_DIR = "<workspace>/build/repo-target"
cd engine
cargo build --release
```

#### 3. 运行与接入

```bash
# 环境五项自检
<ude-binary> doctor

# 启动 MCP stdio 服务（供 Claude / Cursor / DSH 等 MCP 客户端接入）
UDE_WORKSPACE=<workspace>/output <ude-binary> mcp --stdio

# 启动本机回环 HTTP JSON-RPC（工具模式 / 外部程序直调，示例见 examples/tool-mode-http.mjs）
<ude-binary> serve --port 43120 --workspace <workspace>/output

# 启动 Skill Review Studio（人工审阅 staging 草案后方可发布到 knowledge/）
python tools/factory/ude_skill.py studio --workspace <workspace>/output --port 8765
```

MCP 客户端最小配置示例（Windows 也可直接调用便携启动器 `tools/dev/ude-mcp.cmd`）：

```yaml
serverName: ude
transport: stdio
command: '<ude-binary>'
args: ['mcp', '--stdio']
env:
  UDE_WORKSPACE: '<workspace>/output'
  FFMPEG_PATH: '<workspace>/tools/bin/ffmpeg.exe'
```

---

### 测试、守卫与贡献纪律

提交代码前请确保以下本地检查全部通过（GPU 测试建议串行执行以避免多设备并发初始化冲突）：

```powershell
# Rust 编译与全量单测（零警告要求）
$env:RUST_TEST_THREADS = '1'
cd engine
cargo check --workspace --all-targets
cargo test --workspace -- --test-threads=1

# 回到仓库根目录运行工具单测与两项守卫
cd ..
python -m unittest discover -s tools/factory/tests
node agent/guard/test-plan-guard.mjs
powershell -ExecutionPolicy Bypass -File tools/dev/check-architecture.ps1
$env:GIT_CONFIG_COUNT='1'; $env:GIT_CONFIG_KEY_0='core.quotepath'; $env:GIT_CONFIG_VALUE_0='false'
powershell -ExecutionPolicy Bypass -File tools/dev/check-repo-hygiene.ps1
```

仓库开发硬规则（详见 [AGENTS.md](AGENTS.md)）：
- **双文档同步**：任何架构或代码边界变更，必须同步更新 [docs/architecture.md](docs/architecture.md)（只描述当前真相）与 [docs/architecture-history.md](docs/architecture-history.md)（变更记录与证据）；工具数、测试数或状态变化同步更新 [docs/current-state.md](docs/current-state.md)。
- **仓库零污染**：严禁提交生成图、视频、PSD、编译二进制、依赖目录、密钥或任何本机绝对路径；所有设计产出与研究草案一律落在 `UDE_WORKSPACE`。
- **Skill 人工门禁**：新 Skill 草案先进入外部工作区 `research/` 经 Review Studio 审核批准，再发布进 `knowledge/index.json`。

---

## 文档导航

全量文档清点与“当前真相 vs 历史参考”分级请见 [docs/doc-inventory.md](docs/doc-inventory.md)。以下为常用权威入口：

### 状态、架构与治理
| 文档 | 说明 |
|---|---|
| [docs/current-state.md](docs/current-state.md) | 当前开发快照、关键计数与下一步入口 |
| [docs/architecture.md](docs/architecture.md) | 当前引擎分层、crate 边界、数据流与唯一 active 缺口清单（§12） |
| [docs/architecture-history.md](docs/architecture-history.md) | 架构演进与历史变更日志（不作现状源） |
| [docs/master-backlog.md](docs/master-backlog.md) | 活跃任务与技术债索引 |
| [docs/rejected.md](docs/rejected.md) | 已推翻路线登记（避免重复踩坑） |
| [AGENTS.md](AGENTS.md) | 仓库协作与分层约束红线 |

### 多代理契约与 Skill 体系
| 文档 | 说明 |
|---|---|
| [docs/agent-role-contract.md](docs/agent-role-contract.md) | 全链路 8 角色边界、水生命系统（Water-Life）、固定三池调度与单次全图反向审阅 |
| [docs/skill-v2-architecture.md](docs/skill-v2-architecture.md) | Skill v2 四层 + 平级专项、Profile 枢纽路由与低 Token 协作规范 |
| [docs/skill-v2-checklist.md](docs/skill-v2-checklist.md) | 核心工作守则、引擎实测硬事实、42 条草案推进与待办清单 |
| [docs/skill-schema.md](docs/skill-schema.md) | Skill 包目录契约与 Skill Factory 说明 |
| [docs/block-design.md](docs/block-design.md) | Strategy A/B 与常驻 Block 池（`blockWorkers = 3`）设计 |

### 引擎规范与协议
| 文档 | 说明 |
|---|---|
| [docs/document.schema.md](docs/document.schema.md) | `Document` / `Layer` / `Effect` / `Filter` / `Timeline` 数据结构 |
| [docs/render-pipeline.md](docs/render-pipeline.md) | `RenderPlan → FrameGraph` 渲染链与合成约定 |
| [docs/color-pipeline-contract.md](docs/color-pipeline-contract.md) | 2D sRGB 预乘合成与 3D `linear_to_srgb` 单次色彩转换契约 |
| [docs/mcp-tools.md](docs/mcp-tools.md) | MCP 工具面、资源 URI 与错误约定 |
| [docs/project-format.md](docs/project-format.md) | `.udep` 工程容器、事务与崩溃恢复格式 |
| [docs/project-layout.md](docs/project-layout.md) | 仓库与外部工作区（`UDE_WORKSPACE`）布局规范 |

### 规划与决策
| 文档 | 说明 |
|---|---|
| [docs/roadmap-r11.md](docs/roadmap-r11.md) | R11 中长期规划（PLANNED） |
| [docs/decisions/](docs/decisions/) | 架构决策记录（ADR） |
| [docs/方向研究/](docs/方向研究/) | PLANNED 方向研究稿与独立审查报告（不自动进入 active） |

---

## License

本项目采用双许可（**MIT OR Apache-2.0**），你可以任选其一：

- [Apache License 2.0](LICENSE-APACHE)
- [MIT License](LICENSE-MIT)

除非另有明确声明，向本仓库提交的贡献均按上述双许可授权。
