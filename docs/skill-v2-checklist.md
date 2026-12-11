# Skill v2.2 工作守则与推进清单

> **status: ACTIVE TRACKER（更新于 2026-12-11，40/40 主干已达 `v2.2` · 12/12 配方实跑出图，维护者 `[Gemini-Neon]`）**
> 权威规范：[skill-v2-architecture.md](skill-v2-architecture.md) · 全链路角色契约与水生命系统：[agent-role-contract.md](agent-role-contract.md)
> 当前架构与现状仍以 [architecture.md](architecture.md) 与 [current-state.md](current-state.md) 为准。

---

## 一、核心工作守则（Working Rules，不得回退）

### 1. 产品与知识库底线
- **原生高维中台定位**：所有成熟能力（2D / 3D / Effects / Filters / Masks / Video / Audio）统一嵌套在 `EngineService` + `FrameGraph` 中台内，不以低维纯代码/Web 绘形替代原生 GPU 引擎渲染。
- **母本质量红线**：严禁用网页教程摘要或粗糙代码动画样板正文充当视觉 Skill；历史 193 条代码动画转译草稿已移出 staging 至仓库外备份，仅保留纯名称对照表 [legacy-code-anim-taxonomy.md](../knowledge/references/legacy-code-anim-taxonomy.md)，永不进 `knowledge/index.json`。
- **平级专项分工**：通用设计四层（`logic / profile / style / technique`）与独立专项包（`specialty`：`copywriting / video-ta / audio / web-interaction`）严格平级；专项协作遵循“谁定框架谁先走，下游在框架内发挥，单向流转”。
- **人机发布门禁**：新 Skill 一律先以 `draft / pending` 进入外部 `<workspace>/research/<slug>/draft/` 接受 Skill Review Studio 人工审阅，未经人工批准不得写入 `knowledge/index.json`（系统级流程守则除外）。

### 2. 多代理编排与 Token 纪律
- **严格角色分工**：
  - 编排主模型（`[Gemini-Neon]`）：架构决策、**高质量 Skill 正文与 micro-card 主笔**、逐份 `git diff` 审查、`git commit` / `git push` 与真图视觉验收；
  - DeepSeek（经 `dsh-relay`）：按严密任务包执行 Rust / Python / HTML 引擎与工具链改造、单测与**单角色消费端盲审**；**不负责撰写设计审美类 Skill 正文**，不擅自 `commit` / `push`。
- **批量作业省 Token**：读写、生成、校验、重铸一律按层级/批次一次性执行，禁止为单条 Skill 反复扫全库或逐条多轮交互。
- **跨层隔离 + 同层按需盲测**：验证 Skill 可执行性时，**严禁**把多层或多条同层 Skill 一次性灌进同一个代理上下文；每次必须按 **“单个真实任务 × 单个角色本次命中的极小包体”** 模拟（理想情况下每个角色使用干净上下文）。
- **水生命系统与固定三池弹性调度（替代旧“二维切地图”表述）**：`PM` 禁预设 Block 数或死 hex；`Design Lead` 仅描述画面与相对空间关系，**禁加载/点名 `Txx`、禁直写绝对参数**（不设死字数上下限，不设自然语言关键词黑名单）；构图采用 **水生命系统（`Water-Life`）**——先按体裁×题材×必载内容量定 Wave 1 基准锚点，再按**元素对元素相对关系**在 2.5D 纵深中逐波生长，允许 2D 包围盒自然重叠（下层画完整、不做拼图式抠边停笔）；运行时复用 **3 个常驻 Block 池**（`blockWorkers = 3`，软亲和派单 + 增量加载 `Txx` + 步骤外置仅留 `BlockReceipt`），后波仅读 `Wave Plate` 双轨渲染事实（图路径 + `plate-summary`），不读前波源码 JSON。详情见 [agent-role-contract.md](agent-role-contract.md)。

### 3. Skill v2.2 编写硬标准（冻结模具）
- **零元话术**：`SKILL.md`、`thesis`、`summary` 与子卡正文严禁出现后训练策略、模型缺陷或系统控制意图等元话术（只使用设计心理学、光学、摄影、印刷、音频与 Web 平台本行语言）。
- **先查证、后落笔**：外部标准（公式、安全区、焦段视场角、曝光分区、缓动 Token 等）与引擎参数必须查证一手权威资料与源码，禁止凭记忆凑数或伪造外部 URL；`curated-v2` 经典著作条目如实使用 `urn:book:` / `urn:standard:` / `urn:internal:` 并在有效时附官方规范链接。
- **按层专属章节（禁止一刀切模板，`section_schema: "layer-native"`）**：
  - `logic`：`感知与物理机制` / `可执行检验方法` / `症状诊断表` / `跨媒介表现对照`
  - `profile`：`物理边界与硬指标` / `视觉域与槽位词典` / `结构原型小库` / `选型决策表` / `体裁专属参考子库` / `下游 BlockBrief 模板`
  - `style`：`美学内核与谱系` / `八大视觉原语转译表` / `真风骨与刻板模仿对照` / `技法路由授权区间` / `混血权重让渡规则`
  - `technique`：`输入前提与前置条件` / `图层树与通道拓扑` / `分步施工流程` / `强度档位参数表` / `渲染排错表` / `引擎能力边界与降级`
  - `specialty`：`管线顺位与硬契约` / `专业操作方法库` / `差稿与成稿对照` / `交接与验收门`
- **倒金字塔单文件体积预算**（单次读取确保 `profile 枢纽 < technique 施工单`）：
  - `logic` `SKILL.md`：约 `2.0–3.2k` 字符
  - `style` `SKILL.md`：约 `2.2–3.5k` 字符
  - `profile` `SKILL.md`：约 `1.8–4.0k` 字符 + `cards/*.md` **6–8 张独立微卡**（每张 `0.6–1.3k` 字符，运行时仅 `skill_read` 命中的 1 张）
  - `specialty` `SKILL.md`：约 `2.4–3.9k` 字符 + 可运行代码外置 `examples/*`（写代码时按需读）
  - `technique` `SKILL.md`：约 `3.5–7.0k` 字符 + **全真实字段 `recipe.yaml`（零 `note` 占位）** + 实跑 `preview.png`
- **域覆盖与块级互斥**：`Profile` 定义几何槽位、画幅适配与 `key_dir_deg`；权重 `>= 0.30` 的 `Style` 覆盖 `style_tokens`（光比/光质/色温剧本/雾色）；冲突与禁用均按 **Block 作用域**声明，跨块允许显式拆出顶层例外块。
- **正文与配方一致**：`SKILL.md` 提及的步骤数、透明度、相对公式与 `recipe.yaml` 实例化分辨率须严格一致；相对参数表全部写相对 `S = min(W, H)` 公式，数值举例必须显式标注 `@900` / `@1080`。

### 4. UDE 引擎已核实硬事实（写 `technique` 前必读）
- **`fill_opacity` 分离**：隐藏图形主体而保留 `dropShadow / bevel / innerShadow / stroke` 满血可见，必须使用 `fill_opacity: 0.0`（不可用极低 `opacity`，否则 `bevel`/`stroke(inside)` 的 `alpha > 127` 阈值会跳过像素）；同时需要 `screen` 增亮与 `multiply` 压暗的叠加层载体底色应填 `#808080` 中灰（填 `#FFFFFF` 时 `screen` 无差值）。
- **8 向角度标定表（屏幕 `+x` 右 / `+y` 下，`0°` 正顶顺时针）**：
  `0°` 光上/影下 · **`45°` 光右上/影左下** · `90°` 光右/影左 · `135°` 光右下/影左上 · `180°` 光下/影上 · `225°` 光左下/影右上 · `270°` 光左/影右 · **`315°` 光左上/影右下**（`bevel` 光向量一致；**左上光是 `315°` 而非 `135°`**）。
- **字段与公式**：
  - `layer_add` / `ellipse_add`：`x, y, w, h, fill`（可选 `corner_radius`, `fill_opacity`, `opacity`, `blend`）；
  - `image_add`：图片路径字段为 **`src`**（不是 `path`）；
  - `path_add`：**`points` 与 `holes` 须严格归一化到图层包围盒内 `[0.0, 1.0]`**（相对 `(x, y, w, h)`，**不是**像素坐标，传 `> 1.0` 会触发 `invalid_document`；与 `MaskSpec.points` 的文档绝对像素坐标相反）；
  - `gradientOverlay.angle`：**`0°` = 左→右、`90°` = 上→下、`180°` = 右→左**（与 `light_offset` 阴影角 `0°` 正顶不同，已在 `T03 / T06 / T11` 实跑目视核实）；且 `stops` 中 8 位 `#RRGGBBAA` 透明渐变在部分路径下不按 alpha 羽化，边缘融雾宜改双 Pass 叠 `blur` 或 `screen` 黑→色渐变；
  - `fill_opacity: 0.0` 细描边/压框：如只需低不透明极细线（`T12` 边框 / `T09` 盲压框），通过降低**图层 `opacity`**（如 `0.16–0.38`）控显隐，避免仅调 effect `opacity` 偏亮；
  - `text_add`：必填 `x, y, w, h, text, size, color`（可选 `font, weight, line_height, italic, vertical, align, runs`；**`runs[].start/end` 为 UTF-8 字节偏移**，常用汉字 3 bytes）；展示字自定义字距可通过 `text_split(mode="chars", advance=...)` 实现（**注意：当 `blend != "normal"` 时务必设 `group: false`，否则父组默认 `normal` 会隔离混合模式导致 `difference` 失效**）；实测 `text_on_path` 对开放归一化折线呈水平展开（待后续排查 `text_path_polyline`），竖排优先用 `text_add(vertical: true)`；
  - `BlendMode`：17 种全为 `kebab-case`（加法是 `"add"`，非 `"Plus"`）；
  - `bevel.depth`：`depth_px = depth * max(size, 1.0)`（系数语义，玻璃细边 `0.5–2.0`，非百分比）；
  - `hueSaturation.saturation`：乘法增量 `s' = clamp(s * (1.0 + saturation), 0.0, 1.0)`；
  - `CanvasFilter`（`filter_add`）：全在整张画布图层合成**之后**执行；含清晰前景字的 `glass` 必须走双 Pass（`render_export` → `image_add(src)`），且双 Pass 设 `glass.reflection: 0.0` 防与 Pass B `stroke(inside)` 叠出双细白线；大半径（`>30px`）拆前置 scoped SAT `blur` + `glass.blur = 20` 防 9×9 重影；
  - `MaskSpec`：文档像素坐标 `rect / ellipse / path`（3–4096 点），当前**无**跨图层 `alpha matte / track matte`；
  - `scene3d`：输出边界显式执行单次 `linear_to_srgb` 进入 2D 预乘 `Rgba8Unorm`；实测 `objects[].shape` 原生支持 **`box / sphere / plane`**，相机必填 **`camera.position` / `camera.fov`**（非 `pos / eye / fov_deg`），物件使用 **`objects[].position`**（非 `center`）、**`rotation`**（非 `rotation_deg`）、3 元组 **`size`**（球体 `size: [2r, 2r, 2r]`，非 `r / radius / diameter`；平面 `size: [x, 0, z]`，非 `[x, z]`），材质金属度 **`metalness`**（非 `metallic`）；**PBR 实测：`metalness >= 0.8` 导体严禁设 `env.intensity: 0.0`**（否则无环境反射、金属球死黑）；视频非 `raster` 需 `scope: "selected"`（或显式 `allow_global_pathtrace: true`）。
  - `render_export`：必填 `format: "png"` 与 `path`。
  - `image_add`：缺失 `src` 路径（待 P3-A 早校验生效后将在 add 阶段处理，不再拖至 `render_export` 静默崩溃）。
  - `filter_add.scope`：`MaskSpec` 已启用 `deny_unknown_fields`（`Rect` 原生支持 `corner_radius` / `feather` / `invert` / `opacity`）；旋转图层滤镜不可依赖轴对齐 `scope` 矩形旋转裁剪。

### 5. 仓库卫生、构建与双文档同步
- **双文档强制同步**：每次代码/边界/行为变更必须同步更新 [architecture.md](architecture.md)（仅写当前真相）与 [architecture-history.md](architecture-history.md)（变更日志含 what/why/evidence）；测试数/工具数/状态变化同步更新 [current-state.md](current-state.md)。
- **零本机路径泄漏**：git 跟踪文件内严禁出现绝对 Windows 路径、本机用户名、机器名或密钥；始终使用相对路径。
- **离线构建与串行 GPU 测试**：不新增 crates.io 依赖（`cargo ... --offline`）；复用外置 `CARGO_TARGET_DIR` 避免在 `engine/target` 重复冷编；GPU 测试串行运行（`RUST_TEST_THREADS=1 ... -- --test-threads=1`）。
- **高频原子提交推送 & CI 额度保护**：每完成一个通过校验的原子批次立即审查 diff、Conventional Commits 提交（body 带 `[Gemini-Neon]`）并 `git push origin main`。因 GitHub Actions 额度已用尽（`.github/workflows/hygiene.yml` 默认在 `windows-latest` 全量触发），**本地跑完守卫/单测后，非必须跑远端 CI 的提交一律在 commit 标题或正文加 `[skip ci]`**。
- **中文路径守卫参数**：Windows 下跑 `check-repo-hygiene.ps1` 时需临时设 `core.quotepath=false`（`GIT_CONFIG_COUNT=1`）。

---

## 二、阶段性基线清单

- [x] **P0 缺陷与色彩契约收官**（`ff9157d`..`d6854fc`）
- [x] **P1 GPU Mask / 缓存 / 导出 Worker / 边界收口**（`a30b4b6`..`bae8a42`）
- [x] **P2 Skill Runtime / MCP 减负 / `ude doctor` & `ude serve` / Review Overlay & Brand Kit**（`c08bd86`..`850b5dc`）
- [x] **S2-A Skill v2 架构稿、平级 `specialty` 层、Studio 速审与 193 旧草稿归档**（`a3d8df2`）
- [x] **S2-C `fill_opacity`、8 向角度标定、`skill_read` 子文件按需读、Studio 子文件 Tab 与 `recipe.yaml` 参数校验**（`4681e00`）
- [x] **v2.2 单层校准样板闭环（5/40）**：`L02 / P04 / S04 / T04 (+preview.png) / X-WB01`，三角色单任务隔离测试通过
- [x] **同步 [skill-v2-architecture.md](skill-v2-architecture.md)**：补入 `v2.2` 按层专属章节、`cards/`/`examples/` 子文件目录、零元话术与倒金字塔体积预算
- [x] **按 `v2.2` 冻结模具批量重铸全部剩余 35 条主干 Skill**（`40 / 40` 通过 `draft` & `publish` 校验、零元话术、零悬空引用，共 `56` 张 `profile/cards/*.md` + `4` 份 `specialty/examples/*`）
- [x] **全部 `T01–T12` 实跑 `preview.png`**：`12 / 12` 经 `ude.exe mcp --stdio` 零报错导出并目视验收
- [x] **跨领域多任务单角色 DeepSeek 抽样盲测**：`3 / 3` 完成且 `BLOCKERS: 0`（`B5-1` 发布会混血 Lead `40.6s`、`B5-2` `T08` Riso 叠印 Block `31.2s`、`B5-3` `X-VD01→X-AU01` ATSC A/85 交接 `35.1s`；*注：受 `dsh-relay` 限制复用同一既有会话并加头部隔离声明*；揪出的 `T08` 错位 `@900` 相对公式标注与 `X-AU01` `24/48fps` 帧毫秒换算、`AMB` 真空例外及 4 内容总线+Master 表述已当场修完复验）
- [x] **`v1` 基线对照（`v1a` 模块拆分 vs `v1b` 5 新子代理全量重跑）**：证实渲染管线与技法可靠（`162/162 OK`），定位旧版表格感根因为 `Lead` 越权代笔 `61.5 kB` + 旧 `Profile` 盒线坐标模具 + 缺 `L07` 统一材料观；归档于 `output/showcase/ude-biotech-poster/05-baseline-v1-report.md`
- [x] **P3-A 严格 Schema 校验 & `Water-Life` 水生命系统定稿与试点**（`144f595` / `f98c17c` / `e3c7b09`）：`ude-scene3d` 8 结构体与 `ude-core::MaskSpec` 启用 `deny_unknown_fields`、`image_add` 缺失源文件早校验、`tools/factory/waterlife_check.py` 上线；新增 `L07` 与 `T13`（含实跑 `preview.png`）、按 `section_schema: "water-life"` 重铸 `P01` 试点、热修 `T12 / T04` 并微调 `L03 / L05 / S01 / S05 / S10`（staging 共 `42` 草案 `ISSUES=0`）
- [x] **`v2a-waterlife-raw` 首次水生命 + 固定三池实测回收**（`output/showcase/ude-biotech-v2-waterlife/poster-v2a-waterlife-raw.png`，`1,607,858 B`）：`Lead` 产出 `29.8 kB` 零像素 / 零 `Txx` / 零 hex 发包单（`validate-brief` 一次 `0 error / 0 warn`），固定三池（原生会话复用至 `lastTurn: 2..7`）与 8 份 `step-w*.json` 零跨源码越界跑通 4 波（对照图 `poster-compare-v1b-vs-v2a.png`、演化图 `waterlife-progression-w1-w4.png`）。验证水生命架构成立，同时暴露：① `Lead` 提前读入否定章节导致“防御性退让散文”压弱左半幅与信号色；② 通用编程代理逐波自查过慢（~45 min）；③ **`[ENV / HARNESS]`** `executor-w12` 误调了旧版 `tools/bin/ude.exe`（缺 `fill_opacity` 等更新），导致 `W4` 磨砂玻璃高光边缺失。
- [ ] **【P0·夹具防呆】清理/同步旧 `tools/bin/ude.exe`**（避免后续代理误调旧版二进制，并在启动装配前校验 `ude.exe` mtime / 版本与 `fill_opacity` 支持）
- [ ] **【P1·编排提速】工程化水生命调度（目标整图 `~35 min → ~5–8 min`）**：
  - 波间装配彻底去 LLM 化（`z_plane` 排序、全局 `filmGrain` 后置、Pass A/B 烘焙、调 `ude.exe` 与 `plate-summary` 改由确定性代码自动跑，仅引擎报错时按需拉修复）；
  - 关闭 `Block` 单块内“自写探针—试跑—复盘”循环（`Block` 单轮拿齐上下文 → 一次性产出 `step-*.json` 立即交卷，审阅统一收口到终局单次全图反向审阅）；
  - 调度器内联打包投喂 + 固定三池真增量（`continuity` 与已读 `SKILL.md` 锁在首轮前缀吃缓存，后波仅传新 `subject` 与 `wave-summary` 增量，省去连发 `read_file`）；
  - 中间 `Wave Plate` 复用上一波已烘焙底图并出低清 `draft` 供定位，终稿再走一次全精度 `1920×1080` `raytrace/pathtrace`；
  - 收紧串行波次深度（默认 `2` 波，含跨界透射介质时 `3` 波）。
- [ ] **【P1·创作质量】落回“正反分离按章节加载”并跑正反分离对比 + 防换皮验真**：
  - 创作期经 `skill_read(section=...)` 仅向 `Lead` 投喂正向章节，把 `症状诊断表 / 刻板失真 / 塌陷警报 / when_not` 统一后置到终局单次目标锚定全图反向审阅；移除 `Wave 2+` 的 `overflow: "none"` 硬围栏与非正文主体间互排 `keep_clear_for`，清理 `PM brief` 过度重复的“克制”提示；
  - 重跑正反分离版 `16:9` UDE 海报（并与 `v1b` / `v2a` 对照），达标后加测极端相反风格（如 `S02` 东方侘寂或 `S06` 粗野实验拼贴）去色验横向防换皮（灰度剪影 / 字体类别熵 / 技法原语差异）。
- [ ] **【P2·体裁全量翻新】将 `P02–P08` 批量迁入 `water-life` 体裁模具**（沿用 `P01` 3 节精简枢纽 + 元素相对挂靠融合卡，废除 `+---+` 盒线图与竖版死坐标表；顺手统一 `Style` 路由授权表元化，不混入 `Lead` 正文）
- [ ] **【P2·`[ENGINE]`】待排查渲染 bug 与小摩擦**：
  - `MaskSpec::Ellipse` 大半径 `feather`（`200–240`、`invert: true/false`）叠 `multiply / screen` 出现过曝白晕+硬边弯曲斑与未羽化硬边圆，以及 `filmGrain(0.036, 0.017)` 8-bit 零像素变化（**须先用最新编译 `ude.exe` 复现核实**，因 `v2a` 实测误跑了旧版 `tools/bin/ude.exe`；复现用例：`output/showcase/ude-biotech-v2-waterlife/step-w1-ground-dual-domain-field.json` step `[04]`/`[14]`）；
  - `text_on_path` 对开放归一化折线呈水平展开（待查 `text_path_polyline`）；
  - `waterlife_check.py plate-summary --massing-out` 右侧 Notan 改对左侧 massing 块面做模糊（而非对占位图模糊）；
  - 中长期创作原语（按需再扩）：`text_add` 原生 `letter_spacing`、`text_to_path`、跨图层 `alpha matte`、`scene3d` 透明底选项 / `cylinder` / 多灯轮廓光 / glTF+HDRI、RGB 曲线 / `.cube` LUT、AudioGraph / VST3。
- [ ] **【P2·评审发布】Skill Review Studio 人工终审 → 批准并发布 42 条草案至 `knowledge/index.json`**
- [ ] **【P3·引擎路由】S2-Next 引擎路由完整升级**（Rust 侧 `Profile` 枢纽展开、多风格加权 `owns`、跨块 `soft_tensions`、`pm_additions`、`budget_boost`、`Water-Life` 波次调度接线）
- [ ] **【P3·外部接线】外部 MWG CLI/MCP 接线**（`GoogleChrome/modern-web-guidance` `search / retrieve / legacy-scan`）
- [ ] **【可选·夹具】`dsh-relay` 增量优化**：补 `--new-session`、父会话 `abort` 级联子会话、按需调整 `.github/workflows/hygiene.yml` 路径过滤/手动触发（GitHub Actions 额度恢复前继续带 `[skip ci]`）

---

## 三、40 条阶段一主干 Skill 状态（`40 / 40` 已完成 `v2.2`）

> 状态标记：`[x] v2.2` = 已按一手资料 + `layer-native` 按层结构 + 体积预算重铸，并全部通过 `validate_package(draft & publish)` 与零元话术检查（待 Studio 人工批准后发布）。

### `logic` 通用设计规律与诊断（7 / 7）
- [x] `L01` `visual-flow-gestalt` — 视觉动线与格式塔分组 (`v2.2` · `2.2k`)
- [x] `L02` `value-architecture-thumbnail` — 明度架构与亮度诊断 (`v2.2` · `3.2k`)
- [x] `L03` `negative-space-subtraction` — 负空间、视线留白与认知减法 (`v2.2` · `2.3k`，已注记以缩略图感性评估替代 1px 算数)
- [x] `L04` `color-psychology-temperature` — 色彩心理学、色温关系与明度锚定 (`v2.2` · `2.3k`)
- [x] `L05` `proportion-rhythm-equilibrium` — 比例系统、韵律节奏与视觉力学平衡 (`v2.2` · `2.3k`，已补反假非对称核查)
- [x] `L06` `medium-physics-optical-correction` — 媒介物理约束与光学修正 (`v2.2` · `2.6k`，已从旧 slug 更名并清理旧目录)
- [x] `L07` `graphic-element-unification` — 要素图形化与场域整合 (`v2.3` · `2.9k` · `Water-Life` Step-0 统一材料观)

### `profile` 体裁结构枢纽 + `cards/` 微卡小库（8 / 8，共 56 张微卡）
- [x] `P01` `print-poster` — 平面海报体裁与水生命锚点枢纽 (`v2.3` · `water-life` 试点 · `2.0k` + 6 张元素相对挂靠融合卡 + 1 张印刷冷查卡；零盒线图/零死坐标/零 `Txx` 泄漏)
- [x] `P02` `brand-identity-system` — 品牌标识与视觉识别系统枢纽 (`v2.2` · `3.0k` + 7 张 `cards/*.md`)
- [x] `P03` `commercial-compositing` — 商业静物与多图层合成枢纽 (`v2.2` · `3.4k` + 7 张 `cards/*.md`)
- [x] `P04` `cinematic-widescreen-frame` — 电影宽银幕构图枢纽 (`v2.2` · `4.0k` + 7 张 `cards/*.md`)
- [x] `P05` `motion-title-frame` — 动态图形与片头标题帧枢纽 (`v2.2` · `3.3k` + 7 张 `cards/*.md`)
- [x] `P06` `editorial-infographic-spread` — 编辑部版面与高密信息图枢纽 (`v2.2` · `3.2k` + 7 张 `cards/*.md`)
- [x] `P07` `interactive-ui-hero` — 数字产品与交互空间首屏枢纽 (`v2.2` · `3.5k` + 7 张 `cards/*.md`)
- [x] `P08` `scene3d-spatial-showcase` — 3D 空间场景与材质陈列枢纽 (`v2.2` · `3.4k` + 7 张 `cards/*.md`)

### `style` 风格语法与原语转译字典（10 / 10）
- [x] `S01` `swiss-international-grid` — 瑞士国际主义与功能网格 (`v2.2` · `2.5k`)
- [x] `S02` `east-asian-wabi-sabi` — 东方留白与侘寂意境 (`v2.2` · `2.5k`)
- [x] `S03` `classical-editorial-luxury` — 古典编辑部与人文静奢 (`v2.2` · `2.6k`)
- [x] `S04` `cinematic-chiaroscuro` — 暗调电影感与戏剧布光 (`v2.2` · `2.9k`)
- [x] `S05` `precision-optical-futurism` — 精密未来与光学科技 (`v2.2` · `2.7k`)
- [x] `S06` `brutalist-collage` — 粗野主义与先锋实验拼贴 (`v2.2` · `2.5k`)
- [x] `S07` `chromatic-pop-riso` — 高饱和波普与复古孔版印刷 (`v2.2` · `2.5k`)
- [x] `S08` `organic-tactile-craft` — 有机自然与手工触感 (`v2.2` · `2.4k`)
- [x] `S09` `cyberpunk-neon-night` — 赛博霓虹与高反差夜景 (`v2.2` · `2.6k`)
- [x] `S10` `bauhaus-constructivism` — 包豪斯与几何构成主义 (`v2.2` · `2.5k`)

### `technique` UDE/Adobe 实操施工单 + 真跑 `recipe.yaml`（13 / 13，全部 0 error 出图）
- [x] `T01` `swiss-grid-optical-align` — 数学栅格与非对称光学对齐 (`v2.2` · `3.0k` · 18 步 `0 error` · `preview.png`)
- [x] `T02` `typographic-scale-cjk` — 多级字阶、光学字距与中西混排 (`v2.2` · `2.9k` · 15 步 `0 error` · `preview.png`)
- [x] `T03` `contact-shadow-light-wrap` — 合成接地投影与环境光包裹 (`v2.2` · `3.3k` · 18 步 `0 error` · `preview.png`)
- [x] `T04` `frosted-glass-rim` — 磨砂玻璃与定向内描边 (`v2.2+` · 21 步 `0 error` · `preview.png`，已补装配模式下 `pass_b` 禁自带 Pass-A 底板 `image_add`)
- [x] `T05` `cinematic-depth-atmosphere` — 电影纵深三层构图与大气透视 (`v2.2` · `3.0k` · 19 步 `0 error` · `preview.png`)
- [x] `T06` `split-tone-film-grain` — 明暗分区调色与保护性胶片颗粒 (`v2.2` · `2.9k` · 17 步 `0 error` · `preview.png`)
- [x] `T07` `multi-radius-optical-bloom` — 多半径光学辉光与白热灯芯 (`v2.2` · `2.9k` · 21 步 `0 error` · `preview.png`)
- [x] `T08` `vector-knockout-overprint` — 矢量负形穿透与专色/半调叠印 (`v2.2` · `3.3k` · 16 步 `0 error` · `preview.png`)
- [x] `T09` `organic-paper-ink-texture` — 有机纸感、活版凹印与斑驳树影 (`v2.2` · `3.0k` · 18 步 `0 error` · `preview.png`)
- [x] `T10` `bento-modular-elevation` — Bento 模块容器与界面层级分离 (`v2.2` · `2.7k` · 26 步 `0 error` · `preview.png`)
- [x] `T11` `motion-blur-kinetic-trail` — 动态模糊、速度动势与抽帧残影 (`v2.2` · `2.4k` · 18 步 `0 error` · `preview.png`)
- [x] `T12` `scene3d-2d-hybrid-integration` — 3D 材质光影映射与 2D/3D 混合融合 (`v2.2+` · 10 步 `0 error` · `preview.png`，已补 `position/fov/rotation/size` 全字段与 `metalness >= 0.8` 禁清零 `environment.intensity`)
- [x] `T13` `display-type-and-sign-integration` — 展示字、符号与导引线的图形化融图 (`v2.3` · 23 步 `0 error` · `preview.png` · `text_split(group=false)` / `vertical` / `difference` / `multiply` / Z 轴夹层)

### `specialty` 平级独立专项作业手册（4 / 4）
- [x] `X-CP01` `specialty-copywriting` — 文案逻辑、重心链与信息层级 (`v2.2` · `3.1k` + `examples/copy-contract-and-audit.yaml`)
- [x] `X-VD01` `specialty-video-beats` — 电影分镜节奏与时间轴 Beats 契约 (`v2.2` · `3.2k` + `examples/beats-contract-15s.yaml`)
- [x] `X-AU01` `specialty-audio-graph` — 声场设计、Wwise 式音频图与节拍对齐 (`v2.2` · `3.1k` + `examples/audiograph-cue-sheet.yaml`)
- [x] `X-WB01` `specialty-web-interaction` — 现代 Web 交互演出与平台转接手册 (`v2.2` · `3.9k` + `examples/native-patterns.html`)

---

## 四、下一步队列 & 常用命令

1. **Skill Review Studio 人工终审发布**：启动下方 Studio 逐条检视 40 条 `pending` 草案（含 `cards/`、`examples/` 与 12 张 `preview.png`），按意见返修或批量批准发布进 `knowledge/index.json`；
2. **可选视觉微调项**：`T05` `far-haze-band` 顶缘（受 `gradientOverlay` 8 位色 alpha 忽略影响）与 `T09` `blind-frame` 压框透明度（调低图层 `opacity` 至 `~0.35`）；
3. **S2-Next 引擎路由升级**：在 `ude-service::skills` 落地 `Profile` 枢纽展开、多风格加权 `owns`、跨块 `soft_tensions`、`pm_additions` 与 `budget_boost`；
4. **远端提交注意**：GitHub Actions 额度恢复前，本地跑完守卫后使用 `[skip ci]` 提交（或按需将 `.github/workflows/hygiene.yml` 改为 `workflow_dispatch` / 路径过滤）。
*(注：3 轮 DeepSeek 盲测已于 2026-12-11 通过；若后续 `dsh-relay` 支持创建全新空会话，可再复测一次零历史隔离基线。)*

```powershell
# 启动 Skill Review Studio（在仓库根目录执行）
python tools/factory/ude_skill.py studio --workspace ../output --port 8765

# 跑 factory 单测与守卫
python -m unittest discover -s tools/factory/tests
$env:GIT_CONFIG_COUNT='1'; $env:GIT_CONFIG_KEY_0='core.quotepath'; $env:GIT_CONFIG_VALUE_0='false'
powershell -ExecutionPolicy Bypass -File tools/dev/check-architecture.ps1
powershell -ExecutionPolicy Bypass -File tools/dev/check-repo-hygiene.ps1
```
