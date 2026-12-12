# UDE · Universal Design Engine

**为 AI 代理与人类设计师共同打造的 MCP 原生统一设计引擎。**

> 许可：`MIT OR Apache-2.0` · 当前处于活跃研发阶段 · 实时工程快照见 [docs/current-state.md](docs/current-state.md)

---

## 我们在解决什么真问题

做 AI 视觉与设计工具的人，很快都会撞上四堵墙。UDE 不是又一个调 Prompt 的外壳，而是围绕这四堵墙从底层重新长出来的一套架构。

### 1. 现有 AI 设计路线的死胡同 → 原生嵌套 GPU 设计中台
- **端到端文生图**给的是一次性死像素：不能原位改字、不能拆层复用、跨帧与品牌一致性极难受控，局部微调等于重新抽卡。
- **纯代码 / Web 渲染式 AI 工具**（让模型手写 HTML / CSS / SVG / Canvas）看似可控，实则运行成本极高、光学与合成上限很低，且极易批量产出结构雷同的网页卡片。
- **UDE 的解法**：为 AI 定制一套对标工业级创意软件（如 Adobe 管线思路）的 **Rust + wgpu 原生设计中台**。2D 矢量、原生 3D、图层效果、画布滤镜、遮罩、时间轴视频与音频轨道全部嵌套在同一份可编辑 `Document` 和同一条 `RenderPlan → FrameGraph` GPU 管线里（静态即 `frame 0`，动态即逐帧求值）。能力原生互通并复用缓存，既压低推理与生成成本，又把成片质量拉向工业合成标准——专业人士可导出分层工程继续精修，非专业人士也能稳定获得非模板的成品。

### 2. 后训练（RL / GRPO）带来的均值坍缩与“AI 表格病” → 按目的分工 + Skill v2 + 水生命系统
- 当代推理模型经过大规模后训练（RL / GRPO 等偏好对齐），在面对**没有唯一标准答案的开放审美任务**时，会强烈收束到“局部安全高分均值”：同样的三栏网格、同样的安全字号与留白、把文字和图标当 HTML 控件平铺在最顶层。单看一张凑合，连做十张全是一个模子，所谓“换风格”只是换皮肤色。
- **UDE 的解法**：不把审美写进渲染器，也不靠一段长 Prompt 和模型硬刚，而是把专业设计过程结构化：
  - **Skill v2 按需知识体系**：拆成通用四层（设计心理学与视觉公理 `logic` / 体裁枢纽 `profile` / 风格语法 `style` / 工业实操 `technique`）+ 平级独立专项（`specialty`：文案、视频分镜、声场音频、现代 Web 交互），把人类平面/光学/影视方法论转成可执行路径，而非笼统形容词；
  - **水生命系统（Water-Life System）**：拒绝“先挑一个全画幅通用版式空壳再往格子里填素材”。平面只是最终交付态，构思期在 2.5D 纵深舞台里**由题材必载内容定下基准锚点（水源）**，再把文字、符号、线条、影像与 3D 作为同源图形材料，按**元素对元素的相对关系**逐波重叠生长与融合（戏剧海报自然由画面与纵深主导，招聘海报自然顺应逻辑成清晰秩序格网，不搞一刀切）。

### 3. 长上下文注意力稀释与角色串味 → 物理隔离 + 正反分离 + 固定三池
- 把需求理解、构图规划、风格语法、几十条技法参数和排错清单全部塞进同一个上下文窗口，模型的注意力会被迅速稀释：盯着底层坐标就顾不上整体张力，盯着否定禁令就缩手缩脚画成保守信笺；一旦规划者越权写死像素，下游制图技法就会被系统性绕过。
- **UDE 的解法**：
  - **严格角色隔离**：`PM` 只翻译意图不划块；`Design Lead` 只描述画面与空间关系（看不到、也不点名底层技法，不直写绝对参数）；`Block` 拿到相对空间与路由挂载的技法后，全权负责具体造型与参数；`Executor` 零设计知识，忠实装配与渲染。
  - **创作正向、审阅反向分离**：借助 `skill_read(section=...)` 章节裁剪，创作期只加载正向原理、美学与实操；所有否定条例、避坑与诊断表后置到成片后的**单次目标锚定全图反向审阅**（且不设一刀切审美口味禁令——冷峻科研档案与猎奇爆炸的先锋海报，各自只对照用户初始目标判定成败）。
  - **固定三池弹性复用（`blockWorkers = 3`）**：3 个常驻 `Block` 池沿水生命波次循环接单，完整绘图步骤外置写盘、对话里只留几行轻量回执；后波只读取前波渲染出的 `Wave Plate` 双轨事实（预览图 + 结构化明度/净空摘要），不读前波源码。既吃满 Prompt Prefix 缓存、控制跨波风格漂移，又彻底防住上下文滚雪球。

### 4. MCP 工具面膨胀与大返回 Token 开销 → 精简懒加载 + 合批 + 状态外置
- 真正够用的设计引擎必然拥有上百个细粒度能力（图层、路径、排版、效果、滤镜、遮罩、3D、时间轴、音频、导出）。传统 MCP 把全部工具的完整 JSON Schema 常驻塞进上下文，每次对话先白烧数万 Token 并稀释注意力；再加上逐条调工具的往返延迟，以及把整份文档 JSON 或 Base64 大图直接吐进对话流，成本和上下文很快双双失控。
- **UDE 的解法**：
  - **Toolsets 分区 + `compact` 精简工具面**：常驻上下文仅保留最小核心入口，通过 `tools_index` 与 `tools_schema` 按需懒加载单条工具定义，不为用不到的域买单；
  - **合批执行（`engine_batch`）**：将连续多次编辑与单次收尾渲染打包成一次调用，显著压低工具往返轮次；
  - **状态与图像外置落盘**：`doc_get(mode=summary|file)` 与 `inline_image=false` 默认返回摘要与磁盘路径（审阅时配合带编号标注的 `overlay` 预览图直接按 `#L1/#L2` 定位），杜绝大 JSON 和 Base64 图片淹没模型窗口。

---

## 坦诚的现状：优势与短板

我们把仓库公开，不是为了展示一份粉饰过的宣传单。当前阶段，这套工程最真实的一面是：

### 已经成立的优势
- **硬朗的原生渲染与协议底座**：Rust 分层清晰、零警告编译、自动化架构守卫与仓库卫生守卫齐备；统一 `FrameGraph` 已实跑多图层 GPU 合成、4× MSAA 矢量镂空、17 种预乘混合模式、双 Pass 磨砂玻璃折射、原生 3D 光追/路径追踪（单次色彩转换 + 严格 `deny_unknown_fields` 校验）、分层 PSD 与 1080p 多轨视频导出，支持 MCP `stdio` 与本机回环 HTTP（`ude serve`）。
- **已验证有效的反模板方法论**：受控对比实验证实，水生命逐波生长、规划与制图分权、要素图形化与正反分离加载，确实能打破 AI 默认的表格/卡片惯性，同时保留全非破坏编辑能力。
- **可治理的外部知识生产链**：自带 Skill Factory、Schema 校验与 Web Review Studio，新设计知识先在外部工作区实跑出图、经人工终审后再发布进受控索引。

### 尚未解决的短板
- **编排速度仍偏慢**：当前多波次水生命实验跑在通用编程代理夹具上，实际 GPU 渲染只占极小头，绝大多数耗时浪费在波间由 LLM 充当机械装配器以及子代理单块内反复自查。波间装配去 LLM 化、单轮直出与中间低清底板复用是眼下头号提速任务。
- **知识库仍在过渡与发布前夕**：精编 Skill 主干与水生命新体裁模具（已在海报体裁跑通试点）尚在外部工作区等待批量迁移、跨极端风格防换皮验真与人工终审发布；Rust 侧完整 `Profile` 枢纽路由也在待实现队列中。
- **部分高级创作原语待补齐**：原生 3D 目前仅内置 `box / sphere / plane`（缺 `cylinder` / glTF / HDRI）；文字缺原生 `letter_spacing` 与 `text_to_path`；缺跨图层 `alpha matte`；音频目前仅混流导出（离线程控音频图与 VST3 宿主属中长期规划）；另有个别边界渲染缺陷已登记在待办清单中。
- **平台与界面**：目前主要在 Windows（Vulkan / DX12）深度实测，无完整交互式画布编辑器 GUI（刻意延后，优先打透无头引擎与代理协议）。

---

## 未来方向与长期价值

1. **近期**：把水生命波间调度改造成纯确定性运行时，彻底砍掉中间搬运耗时；严格落回正反章节分离加载并完成跨极端风格的横向防换皮验证；全量翻新体裁模具并经人工审阅发布首批高质量公开 Skill 索引，落地引擎侧完整路由。
2. **中期**：按实测刚需补齐高价值创作原语（排版字距/转路径、跨图层蒙版、3D 网格与环境贴图、统一单 encoder 录制），并打通视频分镜视差、离线声场合成与现代 Web 交互转接的跨媒介闭环。
3. **长期价值**：随着基础模型不断迭代，纯 Prompt 套壳的生命周期越来越短；真正能沉淀下来的，是把人类几十年积累的图形学管线、专业设计方法论与可编辑的工业工程格式，做成 AI 与人类都能共同驾驶的开放基础设施。如果你关心 Rust/wgpu 渲染、MCP 低开销工具协议、多代理上下文工程，或受够了千篇一律的 AI 模板设计，欢迎一起参与建设。

---

## 仓库构成与开发者指南

### 目录总览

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
│       ├── ude-mcp/        # 薄 MCP 协议适配器：工具 schema 与参数翻译（严禁实现渲染或暴露裸 Session）
│       ├── ude-cli/        # `ude` 与 `ude-recorder` 可执行入口（mcp / serve / doctor / render）
│       └── ude-matte/      # 边界基座（另含实验验证 crate：ude-vectorize / ude-pipeline）
├── knowledge/              # 受控发布知识库（index.json / categories.json / skills / specialties / references）
├── agent/                  # Agent 编排层：DSH preset、策略、plan-guard 门禁、MCP 示例与插件
├── tools/                  # 引擎外工具：Skill Factory + Review Studio、waterlife_check.py、构建与守卫脚本
├── schemas/                # 跨语言共享 JSON Schema
├── examples/               # 最小可复现示例（如 examples/tool-mode-http.mjs）
├── docs/                   # 架构真相、角色契约、Skill 规范、协议 Schema、ADR 与方向研究
└── AGENTS.md               # 仓库开发、分层边界与双文档同步规则
```

### 快速开始

**环境**：Rust `1.99.1`（见 [engine/rust-toolchain.toml](engine/rust-toolchain.toml)）、支持 Vulkan / DX12 / Metal 的 GPU、Python `3.11+`（Factory / 校验工具）、可选 Node.js（计划门禁）与 FFmpeg（视频导出/录制）。

所有编译产物与设计输出默认外置到仓库外的 **`UDE_WORKSPACE`** 与 **`CARGO_TARGET_DIR`**，保持代码仓库零污染：

```powershell
# 1) Windows 便携初始化（创建外部工作区目录并输出 MCP 接入路径）
powershell -NoProfile -ExecutionPolicy Bypass -File tools/dev/bootstrap.ps1

# 2) 构建到外置 target 目录
$env:CARGO_TARGET_DIR = "<workspace>/build/repo-target"
cd engine
cargo build --release
```

```bash
# 环境自检 / 启动 MCP stdio / 启动本机 HTTP JSON-RPC / 启动 Skill 审阅台
<ude-binary> doctor
UDE_WORKSPACE=<workspace>/output <ude-binary> mcp --stdio
<ude-binary> serve --port 43120 --workspace <workspace>/output
python tools/factory/ude_skill.py studio --workspace <workspace>/output --port 8765
```

MCP 客户端接入示例（Windows 也可直接调用便携启动器 `tools/dev/ude-mcp.cmd`）：

```yaml
serverName: ude
transport: stdio
command: '<ude-binary>'
args: ['mcp', '--stdio']
env:
  UDE_WORKSPACE: '<workspace>/output'
  FFMPEG_PATH: '<workspace>/tools/bin/ffmpeg.exe'
```

### 本地测试与守卫

提交前请在本地跑齐（GPU 测试建议串行执行）：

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

贡献须遵守 [AGENTS.md](AGENTS.md)：修改架构或代码边界时同步更新 [docs/architecture.md](docs/architecture.md)（仅写当前真相）与 [docs/architecture-history.md](docs/architecture-history.md)（变更日志）；严禁向仓库提交生成图、视频、二进制、依赖目录、密钥或本机绝对路径。

---

## 文档导航

全量文档清点（区分权威现状与历史/方向研究）见 [docs/doc-inventory.md](docs/doc-inventory.md)。

| 领域 | 权威文档 |
|---|---|
| **现状与架构** | [current-state.md](docs/current-state.md) · [architecture.md](docs/architecture.md) · [architecture-history.md](docs/architecture-history.md) · [master-backlog.md](docs/master-backlog.md) · [rejected.md](docs/rejected.md) · [AGENTS.md](AGENTS.md) |
| **编排、水生命与 Skill** | [agent-role-contract.md](docs/agent-role-contract.md) · [skill-v2-architecture.md](docs/skill-v2-architecture.md) · [skill-v2-checklist.md](docs/skill-v2-checklist.md) · [skill-schema.md](docs/skill-schema.md) · [block-design.md](docs/block-design.md) |
| **引擎协议与格式** | [document.schema.md](docs/document.schema.md) · [render-pipeline.md](docs/render-pipeline.md) · [color-pipeline-contract.md](docs/color-pipeline-contract.md) · [mcp-tools.md](docs/mcp-tools.md) · [project-format.md](docs/project-format.md) · [project-layout.md](docs/project-layout.md) |
| **规划与研究** | [roadmap-r11.md](docs/roadmap-r11.md) · [decisions/](docs/decisions/) · [方向研究/](docs/方向研究/) |

---

## License

双许可 **MIT OR Apache-2.0**（任选其一）：[Apache License 2.0](LICENSE-APACHE) · [MIT License](LICENSE-MIT)。
