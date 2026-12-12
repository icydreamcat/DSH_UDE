# UDE · Universal Design Engine

**为 AI 代理与人类设计师共同打造的 MCP 原生统一设计引擎。**

> 开发基线：`v0.8.462`（Dev Checkpoint，持续演进中） · 许可：`MIT OR Apache-2.0`  
> 实时工程快照见 [docs/current-state.md](docs/current-state.md)

---

## 我们为什么要做 UDE

如果你今天想让 AI 帮你完成一份严肃的视觉设计——一张品牌发布海报、一套信息层级清晰的主视觉、一段带音画节奏的片头——你大概率会撞进两条死胡同：

1. **端到端文生图（一次性死像素）**：第一眼可能很惊艳，但几乎无法进入真实生产。改一个汉字、把徽标往右移 12 像素、复用同一套视觉系统做 20 张延展、或者把静态海报推进成 30 秒动态视频——都只能重新抽卡祈祷。
2. **纯代码 / Web 渲染式 AI 工具（HTML / CSS / SVG / Canvas 硬写）**：看起来“可控”，代价却极高——模型需要消耗海量 token 徒手模拟视觉效果，图形与光学上限很低（在浏览器 DOM 里很难优雅地把光线追踪 3D、多 Pass 磨砂玻璃折射、17 种预乘混合模式、分层 PSD 与 1080p 多轨视频揉进同一条链路），而且一旦连做多张图，画面几乎必然坍缩为同构的三栏卡片模板，所谓的“换风格”往往只是换配色。

**UDE 想走的，是第三条路：把人类工业级创意软件的底层管线（对标 Adobe / 影视合成中台思路）拆成 AI 能直接驾驶的原生工具，再把人类设计方法论做成按需加载、分工协作的外部智能层。**

它要同时服务两类人：
- **对专业设计师**：工具能理解你的构图与材质意图，产出的不是死图，而是带稳定 ID、可原地改参数、可分层导出 PSD / `.udep` 的非破坏性工程，方便你接手精细打磨；
- **对非专业用户**：你拿到的不是千篇一律的模板套壳，而是每一次都从题材逻辑出发、具备独特结构与工业质感的完整作品。

---

## UDE 的核心逻辑：引擎管物理，多代理管创作

```text
用户真实目标
  └─► 多代理分工 & 水生命构图（PM → 专项契约 → Design Lead → 固定三池 Block → 单次反向审阅）
        └─► Skill v2 知识体系（通用四层 L/P/S/T + 平级 Specialty，创作正向 / 审阅反向分离）
              └─► MCP stdio / Loopback HTTP / CLI
                    └─► EngineService（确定性命令、撤销栈、持久化、作业队列）
                          └─► RenderPlan → FrameGraph → 原生 GPU 合成（2D / 3D / Effects / Filters / Masks）
                                └─► PNG / JPEG / WebP / 分层 PSD / MP4 / WebM / GIF / .udep
```

这套系统背后有四个我们一路踩坑才真正想明白的设计选择：

### 1. 原生嵌套中台，而不是把一堆功能拼在一起
UDE 的 Rust 核心不认识什么是“海报”“高级感”或“瑞士网格”——它只负责把 `Document` 精确、可复现地算出来。二维矢量（4× MSAA 与布尔镂空）、原生三维（光栅 / 光追 / 路径追踪，在输出边界显式执行单次 `linear_to_srgb` 进入二维合成）、10 种图层效果、13 种画布滤镜、遮罩、时间轴关键帧与音频轨道**共享同一份 `Document` 模型与同一条 `RenderPlan → FrameGraph` GPU 管线**。

静态设计只是 `frame 0`，动态视频只是逐帧 `evaluate(frame)` 送进同一个渲染器。因为能力之间原生嵌套并复用 GPU 纹理与资产缓存，AI 只需发出极少量高层结构指令，就能换来比纯代码绘形更低的运行成本和更高的光学质感。

### 2. 把审美知识拆出引擎，并把“创作”和“排雷”分开
把几万字设计规范全塞进一个全能 Prompt 里，强推理模型反而会走最短路径——一边满足数字指标一边交出呆板安全的行货。在 UDE 里，设计知识被抽成引擎之外的 **Skill v2 体系**：
- **通用四层**：`logic`（设计心理学、影调、负空间、比例与图形材料观）、`profile`（体裁枢纽）、`style`（风格谱系与原语转译）、`technique`（对标专业后期的分步实操 SOP 与真跑验证配方）；
- **平级独立专项（`specialty`）**：文案逻辑、电影分镜 Beats、Wwise 式音频图、现代 Web 交互——不硬塞进视觉四层，而是遵循“谁定框架谁先走、下游在框架内发挥”的单向硬契约。

更重要的是我们在实测中验证了一条反直觉的教训：**绝不能把否定条例、避坑表和“刻板失真判退回”提前灌进起稿阶段。** 一边画第一稿一边被几十条“禁止/不得”盯梢，模型只会把所有视觉冲突磨平，画出一张畏手畏脚的安全信笺。借助已实现的 `skill_read(section=...)` 章节裁剪，创作期只投喂正向原理、美学与技法；所有否定条例后置到成片后的**单次目标锚定全图反向审阅**——且不设一刀切的审美口味禁令（冷峻科研档案与猎奇爆炸的先锋海报，各自只相对用户初始目标判定成败）。

### 3. 水生命系统（Water-Life System）：从根上治掉“AI 表格病”
我们曾做过严格对照实验：哪怕把底层 5 个绘图代理全部换成零历史新会话，只要上游规划者照着全画幅通用版式模板写死每个区域的像素框，最后画出来的依然是 95% 重合的“精装规格表”。原因有三个：规划者越权代笔绕过了技法层、平面被当成了互不碰触的二维地图、文字和图标被当成了浮在最顶层的 HTML 控件。

由此诞生了 UDE 的 **水生命系统（Water-Life System）**——*源于同一个水源，在一层一层浪花中衍生出江河湖海*：
- **平面只是最终交付态，创作期永远在 2.5D 纵深舞台里思考**：文字、icon、线条、色块与 3D 器物不是隔离的控件，而是同源的点、线、面、场，可以出血裁切、前后遮挡、跨色域反色叠印或穿透折射介质；
- **由题材必载内容定源（Wave 1），而非套用通用版式壳**：同样叫“海报”，戏剧宣传信息极轻，天生应由画面与纵深主导；招聘海报承载大量结构化硬信息，顺应逻辑采用格网与表格反而是正确设计；科技发布则落在一主一副的双锚区间。先钉下“拿掉就不成立”的基准锚点（水源），再让其余完整主体按**元素对元素的相对关系**逐波重叠生长（下层画完整，不做拼图式抠边停笔）；
- **规划者只描述画面，制图者掌握造型与参数**：`Design Lead` 不加载也不点名任何 `Txx` 技法短码，不直写绝对像素与 3D 坐标；具体造型、细节与参数由 **固定三池 Block（`blockWorkers = 3`）** 沿波次循环接单自由发挥——后波只看前波渲染出的 `Wave Plate` 双轨事实（成图 + 明度/净空摘要），不读前波源码，兼顾隔离、风格收敛与前缀缓存复用。

---

## 坦诚评估：现在的优势与短板

公开这个仓库，我们不想只放精修过的亮点。站在当前 `v0.8.462` 节点，以下是我们对自己工程最诚实的体检表：

### 已经站得住的地方（优势）
- **扎实的 Rust 引擎底座**：11 个边界清晰的 crate、`cargo check --workspace --all-targets` 零警告、303 项 Rust 单测 + 38 项 Python 工具单测全绿、严格的架构分层守卫与仓库卫生守卫，MCP `stdio`（124 工具 / 12 资源）与本机回环 HTTP（`ude serve`）均可实跑。
- **真正工业级的合成原语**：GPU `FrameGraph` 统一驱动 2D/3D/Effects/Filters/Masks；支持 `fill_opacity` 分离实现真实定向内斜角与双 Pass 磨砂玻璃折射；17 种 W3C 混合模式（可实跑跨明暗中缝笔画中途精确反色）；分层 PSD 与 1080p MP4/WebM/GIF 导出；`ude-scene3d` 与 `MaskSpec` 启用 `serde(deny_unknown_fields)`、`image_add` 提前校验缺失文件，拒绝静默吞参数。
- **经过实图对照验证的编排范式**：受控对照已证实，水生命逐波生长 + 造型放权 + `L07` 要素图形化，确实能把同一份冻结文案从“三栏参数表 + 卡通圆标”跃迁到“大尺度出血、3D 实体切挡巨字墙、原创精密几何印记”的视觉层级。
- **可人工治理的知识生产链**：内置 Skill Factory、Schema 校验器与 Web Review Studio，任何新 Skill 都需先在外部工作区实跑验证、经人工审阅批准后才能进入仓库索引，避免劣质提示词污染主干。

### 仍然粗糙或欠账的地方（缺点与诚实边界）
- **多代理编排目前偏慢**：当前水生命验证跑在通用编程代理夹具上，整张海报动辄 30–45 分钟——其实 `ude.exe` 真正渲染只占不到 5% 的时间，90%+ 耗在中间波次唤醒 LLM 做机械装配、以及编程子代理单块内反复写探针自审。把波间调度彻底去 LLM 化、改为确定性运行时，是眼下最高优先级的工程提速项。
- **Skill 知识库处于 v2.2 → v2.3 过渡期**：42 条精编标杆草案（含 `L07` 要素图形化、`T13` 展示字融图与水生命试点体裁 `P01`）目前停留在外部 staging 等待人工终审发布，仓库内置索引里仅有 8 个基础 `logic` 包；其余 7 座体裁（`P02–P08`）也尚未按新的水生命无框模具完成批量翻新。
- **引擎原语还有明显天花板**：
  - `ude-scene3d` 当前仅原生内置 `box / sphere / plane`，尚缺 `cylinder`、外部 glTF 网格与 HDRI 贴图；
  - 排版尚无 `text_add` 原生 `letter_spacing`（目前靠 `text_split(advance=...)` 曲线实现，对宽窄悬殊的拉丁比例词不完美）与 `text_to_path` 轮廓编辑；
  - 尚无跨图层 `alpha matte / track matte`；音频目前仅支持混流导出，Wwise 式 `AudioGraph` 离线合成与 VST3 宿主仍在规划中；
  - 个别渲染边界问题（如 `text_on_path` 开放折线展开行为、大半径椭圆遮罩羽化在最新二进制上的回归核实）已登记在清单待修。
- **平台与界面现状**：目前主要在 Windows + Vulkan / DX12 环境深度实测；附带的 `ude-settings` 是 DSH 配置面板，并非完整交互式画布编辑器（在无头引擎与代理协议彻底定型前，交互式 Studio GUI 刻意延后）。

---

## 未来方向与长期价值

我们对 UDE 接下来要走的路非常务实——先打通速度与质量闭环，再按实测瓶颈扩原语：

1. **近期（把水生命跑快、跑稳、跑出多样性）**
   - 将波间装配（按 `z_plane` 合并、烘焙 `Wave Plate`、调用 `plate-summary`）下沉为纯确定性调度，关闭 `Block` 单块内冗余探针循环，支持同池前缀缓存增量投喂与中间低清底板复用，把整图生成从 ~40 分钟压回 **5–8 分钟级**；
   - 严格落回 `skill_read(section=...)` 正反分离加载，完成极端异风格（如精密科研档案 vs 东方侘寂 vs 粗野实验拼贴）的去色横向防换皮验收；
   - 把 `P02–P08` 全部迁入水生命体裁模具，经 Studio 人工终审向公开索引发布首批高质量 Skill，并在 `ude-service` 落地 Rust 侧 `Profile` 枢纽路由（`S2-Next`）。
2. **中期（拓宽专业创作上限与跨媒介协同）**
   - 按实测刚需补齐高价值原语：原生 `letter_spacing`、`text_to_path`、跨图层 `alpha matte`、`scene3d` 扩展几何体与 glTF/HDRI、统一单 encoder 录制；
   - 打通真正嵌套的音画与交互闭环：由水生命完整叠搭主体直接衍生视差动效与 `Video Beats` 分镜、落地 `AudioGraph` 离线声场合成、对接现代 Web 交互规范（`modern-web-guidance`）。
3. **长期价值（为什么值得公开与共建）**
   - 随着基础模型能力继续上升，行业很快就会不再缺“又一个会写几行 SVG 的套壳应用”，真正稀缺的是**把图形学渲染管线、严肃的平面/影视/声场设计方法论，以及可编辑的工业工程格式，拧成一套对 AI 与人类同时友好的开源基础设施**。
   - 如果你在意确定性图形渲染（Rust / wgpu）、MCP 工具面设计、多代理上下文经济学，或者单纯受够了千篇一律的“AI 模板味”——欢迎翻代码、提 Issue、挑刺，也欢迎一起把它往真正的工业标准推。

---

## 仓库构成（面向开发者）

### 目录地图

```text
.
├── engine/                 # Rust workspace（核心引擎，11 个 crate）
│   └── crates/
│       ├── ude-core/       # Document / Layer / Effect / Filter / Mask / RenderPlanner（纯数据与规划，零 GPU）
│       ├── ude-gpu/        # wgpu 渲染器、FrameGraph、FrameExecutor、GPU effects/filters/masks
│       ├── ude-scene3d/    # 原生 3D 场景、CPU/ScenePort 渲染与 PBR 材质求值
│       ├── ude-encode/     # PNG / JPEG / WebP / 分层 PSD / 视频编码
│       ├── ude-project/    # .udep 工程容器读写与崩溃恢复
│       ├── ude-service/    # 引擎中台：EngineService / Session / RenderService / JobQueue / Skill Runtime
│       ├── ude-mcp/        # 薄 MCP 协议适配器：tool schema、资源与参数翻译（零渲染实现）
│       ├── ude-cli/        # `ude` 与 `ude-recorder` 可执行入口（mcp / serve / doctor / render）
│       ├── ude-matte/      # 边界基座：EdgeField / AlphaMatte / 选区原型
│       ├── ude-vectorize/  # 独立矢量化技术验证 crate
│       └── ude-pipeline/   # 图像边界与矢量化实验管线（不被生产适配器调用）
├── knowledge/              # 受控发布知识库（index.json / categories.json / skills / specialties / references）
├── agent/                  # Agent 编排层：DSH preset、工作策略、plan-guard 门禁、MCP 配置示例与插件
├── tools/                  # 引擎外研发工具：Skill Factory + Review Studio、waterlife_check.py、构建与守卫脚本
├── schemas/                # 跨语言共享 JSON Schema（skill / style-decision 等）
├── examples/               # 小型可复现调用示例（如 examples/tool-mode-http.mjs）
├── docs/                   # 当前架构、角色契约、Skill 规范、Schema、ADR 与方向研究稿
└── AGENTS.md               # 仓库开发与文档同步硬规则
```

**不可逾越的分层边界**（由 `tools/dev/check-architecture.ps1` 自动校验）：
- `ude-core` 不构造 GPU、不读工作区文件；
- `ude-mcp` 只是协议适配器，所有能力必须经 `ude-service::EngineService` 调度，严禁直接持有渲染器或外泄裸 `Session`。

---

### 快速开始

#### 前置环境
- **Rust**：固定工具链 `1.99.1`（见 [engine/rust-toolchain.toml](engine/rust-toolchain.toml)）
- **GPU**：支持 Vulkan / DX12 / Metal 的驱动
- **Python 3.11+**：用于 Skill Factory、Review Studio 与 `waterlife_check.py`（图像摘要需 `Pillow`）
- **Node.js**（可选）：运行 `agent/guard` 门禁测试与 HTTP 示例
- **FFmpeg**（可选）：仅视频导出与屏幕录制需要，置于工作区 `tools/bin/` 并通过 `FFMPEG_PATH` 指定

#### 初始化与构建
为了不把数 GB 的编译缓存和设计产出塞进代码仓库，UDE 默认使用**仓库外置的 `UDE_WORKSPACE` 与 `CARGO_TARGET_DIR`**：

```powershell
# 1) Windows 便携初始化（创建外部工作区目录并打印 MCP 启动路径）
powershell -NoProfile -ExecutionPolicy Bypass -File tools/dev/bootstrap.ps1

# 2) 构建到外置 target 目录
$env:CARGO_TARGET_DIR = "<workspace>/build/repo-target"
cd engine
cargo build --release
```

#### 运行、接入与审阅

```bash
# 运行五项环境自检
<ude-binary> doctor

# 启动 MCP stdio 服务（接入任何兼容 MCP 的 Agent 客户端）
UDE_WORKSPACE=<workspace>/output <ude-binary> mcp --stdio

# 启动本机回环 HTTP JSON-RPC（工具模式 / 外部程序直调，示例见 examples/tool-mode-http.mjs）
<ude-binary> serve --port 43120 --workspace <workspace>/output

# 启动 Skill Review Studio（审阅外部工作区 research/ 中的 Skill 草案）
python tools/factory/ude_skill.py studio --workspace <workspace>/output --port 8765
```

MCP 客户端配置示例（Windows 也可直接指向便携启动脚本 `tools/dev/ude-mcp.cmd`）：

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

### 测试、守卫与贡献约定

提交改动前请在本地跑齐以下检查（GPU 单测建议串行执行以避免 Vulkan 多设备并发冲突）：

```powershell
# Rust 零警告检查与全量单测
$env:RUST_TEST_THREADS = '1'
cd engine
cargo check --workspace --all-targets
cargo test --workspace -- --test-threads=1

# 回到仓库根目录运行工具单测与双守卫
cd ..
python -m unittest discover -s tools/factory/tests
node agent/guard/test-plan-guard.mjs
powershell -ExecutionPolicy Bypass -File tools/dev/check-architecture.ps1
$env:GIT_CONFIG_COUNT='1'; $env:GIT_CONFIG_KEY_0='core.quotepath'; $env:GIT_CONFIG_VALUE_0='false'
powershell -ExecutionPolicy Bypass -File tools/dev/check-repo-hygiene.ps1
```

参与开发请遵守 [AGENTS.md](AGENTS.md) 的三条硬规则：
1. **双文档同步**：凡涉及架构或代码边界改动，必须同步更新 [docs/architecture.md](docs/architecture.md)（只写当前真相）与 [docs/architecture-history.md](docs/architecture-history.md)（变更日志）；计数或状态变化同步 [docs/current-state.md](docs/current-state.md)。
2. **仓库零垃圾、零本地信息**：不向仓库提交生成图、视频、PSD、二进制、依赖目录、密钥或任何本机绝对路径（由 `check-repo-hygiene.ps1` 自动拦截）。
3. **Skill 审阅门禁**：新 Skill 草案先进入外部工作区 `research/` 验证与实跑，经人工批准后再发布至 `knowledge/`。

---

## 核心文档导航

全量文档清点（区分“当前权威源”与“历史/研究参考”）见 [docs/doc-inventory.md](docs/doc-inventory.md)。

| 领域 | 权威入口 |
|---|---|
| **现状与架构** | [current-state.md](docs/current-state.md) · [architecture.md](docs/architecture.md) · [architecture-history.md](docs/architecture-history.md) · [master-backlog.md](docs/master-backlog.md) · [rejected.md](docs/rejected.md) · [AGENTS.md](AGENTS.md) |
| **多代理与水生命** | [agent-role-contract.md](docs/agent-role-contract.md) · [skill-v2-architecture.md](docs/skill-v2-architecture.md) · [skill-v2-checklist.md](docs/skill-v2-checklist.md) · [skill-schema.md](docs/skill-schema.md) · [block-design.md](docs/block-design.md) |
| **引擎协议与格式** | [document.schema.md](docs/document.schema.md) · [render-pipeline.md](docs/render-pipeline.md) · [color-pipeline-contract.md](docs/color-pipeline-contract.md) · [mcp-tools.md](docs/mcp-tools.md) · [project-format.md](docs/project-format.md) · [project-layout.md](docs/project-layout.md) |
| **规划与研究** | [roadmap-r11.md](docs/roadmap-r11.md) · [decisions/](docs/decisions/) · [方向研究/](docs/方向研究/) |

---

## License

本项目采用双许可（**MIT OR Apache-2.0**），任选其一：

- [Apache License 2.0](LICENSE-APACHE)
- [MIT License](LICENSE-MIT)

除非另有声明，提交至本仓库的贡献默认按上述双许可授权。
