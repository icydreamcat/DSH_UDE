# DSH Plugin Panel — 设计规格

> 状态：**v0.1 已安装**。位置是 **Settings → UDE**，不是实时 studio：
> 没有画布/viewport/timeline 操作，只做配置、校验、保存；保存后重启 DSH 生效。
> Host+Client bundle 安装在 DSH profile，不是 engine 插件 ABI。
>
> 源：`agent/plugin/ude-settings/`。

## 1. 目标

一个 `UDE` 面板，提供：

```text
designMode：DSH 简单模式 (simple) / UDE 专业模式 (pro) / 自由模式 (free)
planLock 写入策略
性能：CPU/GPU/GPU 内存预算/RT intensity/SPP + 1080p/4K canvas 预设
内置独立录制器（窗口/显示器 + 音频）
素材：宽类型 registry（icon/material/sfx/user imports）
AI 生图 / 生视频 provider 配置与任务
Skills 浏览、官方 curator、本地审批
Material / Mask 入口
Jobs / Logs / Diagnostics
```

## 2. 边界

```text
Host:  读取 profile 配置、凭证、文件路径、启动 MCP/子进程、写 UDE 设置
Client: 面板 UI、slot 注册、用户操作
Engine: 仍通过 mcp__ude__* 执行；不新增 engine 插件 ABI
Secrets: DSH credential store；不写进 settings JSON，不回显
```

插件包放在 workspace，`plugin_manager.install_bundle` 安装；不手写 profile。

## 3. 设计模式与写入策略

模式是 **Host/skill 编排层**，不是渲染器功能。Settings 只保存默认值和默认
planLock；运行中的模式/状态由 EngineService 持有。完整定义见
[design-modes.md](design-modes.md)；硬流程边界见 [hard-workflows.md](hard-workflows.md)。

| designMode | 流程 | 默认 planLock |
|---|---|---|
| `simple` | DSH 零驻留入口（`ude-pm`）：收到需求后按需拉起 `ude serve`，调度 Water-Life 多角色 | on |
| `pro` | UDE Studio 集中启动与回复：裸 `ude.exe` / `ude studio` 自动打开 Studio | on |
| `free` | 单个模型会话，按区域按需装配工具/skill，自己设计与执行 | on |

```text
planLock 是沟通/执行协议，不是 designMode
开启：统一设计文档 + 统一入口批处理 + manifest 接受 + 角色交接
关闭：模型逐个直接调用工具，按需使用端口，不再强制 manifest 交接
```

Settings 只显示/保存：

```text
defaultDesignMode: simple | pro | free   (旧值 rules→simple, tool→pro 自动归一化)
defaultPlanLock: on | off
```

当前项目的 mode/manifest 状态是只读摘要；不在这里切换正在运行的项目。
没有独立 SuperAgent 模式：规则模式本身就是本地 superagent（PM / Design Lead / Block Designer / Executor）。

## 4. 设置

```json
{
  "version": 2,
  "designMode": "rules",
  "planLock": true,
  "workspace": "<UDE_WORKSPACE>",
  "output": "<UDE_WORKSPACE>/output",
  "cache": "<UDE_WORKSPACE>/output/cache",
  "ffmpeg": "<UDE_WORKSPACE>/tools/bin/ffmpeg.exe",
  "vulkanDll": "<UDE_WORKSPACE>/experiments/vulkan-3d/target/release/ude_vulkan_3d.dll",
  "gpu": { "backend": "auto", "denoise": true, "quality": "preview" },
  "assets": [
    { "name": "shared", "path": "<SHARED_ASSETS>", "readOnly": true, "enabled": true },
    { "name": "project", "path": "<UDE_WORKSPACE>/output/assets", "readOnly": false, "enabled": true }
  ],
  "fonts": { "systemOnly": true, "includePreview": true },
  "canvasPreset": "1080p|4k",
  "performance": {
    "cpuCores": 8,
    "gpu": "auto|discrete|integrated",
    "gpuMemoryMb": 4096,
    "raytracing": {
      "mode": "off|engine|vulkan",
      "intensity": 0.5,
      "samplesPerPixel": 16
    }
  },
  "recording": {
    "source": "display|window",
    "audioSource": "none|mic|system|mic+system",
    "fps": 30,
    "codec": "h264|h265|vp9|prores",
    "bitrateKbps": 12000,
    "outputDir": "<UDE_WORKSPACE>/output/recordings"
  },
  "assets": {
    "icons": [],
    "materials": [],
    "sfx": [],
    "userImports": []
  },
  "skillApproval": {
    "requireExplicitConsent": true,
    "riskNoticeAccepted": false
  }
}
```

Settings 需 schema version + migration；保存前校验路径；缺失路径显示 warning，不崩。

## 5. AI providers

```json
{
  "image": {
    "enabled": true,
    "kind": "cli|api",
    "provider": "comfyui|openai|local-cli",
    "command": "",
    "endpoint": "",
    "model": "",
    "timeoutMs": 600000,
    "budget": { "maxJobsPerDay": 20, "maxCost": null },
    "dryRun": false
  },
  "video": { "...": "same shape" }
}
```

- API key 从 credential store 读取，UI 只显示“已配置”。
- “Test connection” 只做最小请求；失败显示 provider 原始错误摘要。
- Generate → job → output file → asset index → optional layer import。
- CLI adapter：command + args template + stdin prompt + output glob。
- API adapter：POST + poll；超时/取消/重试。
- Prompt 可来自 Material/Skill/项目 brief；保存 provenance（provider/model/prompt/license）。
- 没有 key/网络时 dry-run 用 fake provider 测试。

## 6. 素材路径

```text
shared roots (read-only 可配)
project roots (read-write)
external roots（旧外部资产）
```

- 顺序决定优先级；同文件只保留一个 canonical。
- 扫描只建索引，不复制大文件。
- 显示 missing / duplicate / unreadable。
- 与 `design_qa`、`asset` 绑定共享同一路径解析。

## 7. 字体

- 从 OS font DB 读取 family/style/path，不内置字体。
- 面板提供搜索、预览、复制 family 名。
- MCP 侧增加 `fonts.list` resource/tool；capabilities 只保留摘要。
- 缺失字体在 UDE 渲染时仍按显式 family 报错。

## 8. 录制

Settings 的 Recording 区域既是默认值配置，也是**录制控制台**：

```text
source/audio/codec/bitrate/folder 配置
开始录制 / 停止录制
红点 + elapsed timer + current path
```

底层调用独立 `ude-recorder.exe`（Rust RecorderService，Windows GUI
subsystem，不弹控制台），不是浏览器 MediaRecorder。AI 仍通过 MCP tools 调用同一服务。

```text
Settings:
  default source: display / window
  default audio: none / mic / system loopback / mic+system
  codec: h264 / h265 / vp9 / prores
  bitrate, fps, output folder
  aiAllowed
```

Recording controls remain in RecorderService/MCP tools.

### 8.0 边界

```text
独立进程/服务，可单独启动
Settings 不控制开始/停止
AI 可通过 MCP tools 调用同一服务
录制源自选窗口/显示器 + 音频源
录制时不静默、不后台偷录；必须有红点/计时
```

AI tools（计划）：

```text
recording_sources  列出窗口/显示器/音频设备
recording_start    显式开始，返回 recording_id/path
recording_status   状态、时长、丢帧、文件大小
recording_stop     停止并返回文件
```

- 录制是 user-visible action；工具调用也必须显示录制状态。
- 录制文件进入 asset registry，带 source/license/hash。
- 优先 Windows；跨平台后端后置。
- 后端优先 FFmpeg（display/window + audio device），OBS WebSocket 只作为可选适配器，不把 OBS 变成硬依赖。

## 8.1 性能设置

```text
Canvas preset   1080p (1920×1080) / 4K (3840×2160)
CPU cores       1..N（应用到 Rayon/worker 池，需重建池）
GPU             auto / discrete / integrated；检测 adapter type
GPU memory      64..65536 MB；默认 4096；写入 UDE_GPU_TEXTURE_BUDGET_MB
Ray tracing     off / engine / vulkan
Intensity       0..1，光追结果与光栅结果的混合比例
SPP             单像素光线数
```

- 1080p/4K 是 **canvas 预设**，不是 RT 输出，也不是录制目标。
- Intensity 不是灯光强度，也不是质量档位；它是 blend ratio。
- 面板显示实际 adapter、后端、是否独显，不只显示下拉值。
- 不支持的组合禁用并说明；不静默回退。

## 8.2 素材配置

素材类型尽量宽，不把面板写死成四类：

```text
image       png/jpg/webp/avif/tiff
vector      svg/pdf/eps
icon        svg/png（image 的视图，不是独立存储）
video       mp4/webm/mov/mkv
audio       wav/mp3/flac/ogg/aac
font        ttf/otf/woff/woff2
3d          glb/gltf/obj/fbx/usd
material    MaterialSpec / MaterialGraph / texture set
texture     png/exr/hdr/ktx2
lut         cube/3dl
template    UDE/skill/project template
document    pdf/docx/pptx/md
other       保留类型，索引但不预览
```

- 面板提供 icon/material/sfx/user imports 快捷筛选，但底层是统一 asset registry。
- 每项带 type/MIME/license/source/hash/preview。
- 未知类型可导入但标记 `other`；不静默拒绝。
- 大文件只索引，不复制。

## 8.3 Skill 审批台

分两层，不能混：

```text
官方策展
  skill-curator 子 agent：精通 UDE 规范
  负责整合、校验、去重、版本/许可/recipe 检查
  产出 official catalog + 审批建议

用户自定义
  本地导入
  用户自行承担风险与责任
  UDE 不提供兼容性/安全保证
  本地审批 + 明确风险声明
```

审批台：

```text
pending / approved / blocked
skill id + version + hash
permissions / risk summary
approve once / revoke
audit log
official vs local 标识
```

- 未批准 skill 不可被 agent 自动执行。
- 审批绑定版本+hash；更新后重新审批。
- 用户自定义 skill 不进入官方 catalog，不随 UDE 发布。
- `skill-curator` 是官方策展角色，不是用户 skill 的担保人。

## 9. Settings 信息架构

```text
Settings → UDE
  General       workspace/output/cache/ffmpeg/Vulkan
  Design        defaultMode / defaultPlanLock / block strategy
  Performance   CPU cores / GPU / GPU memory MB / RT mode+intensity / SPP / canvas preset
  Recording     live source/audio, codec/bitrate/folder, aiAllowed, start/stop/timer
  Assets        roots / broad types / missing report
  AI            image/video provider / credential status / test
  Skills        official/local / approvals / curator status
  Diagnostics   version/tools/tests/backend paths (read-only)
```

没有画布、时间线、图层检查器、素材拖拽。录制控制只在 Recording 区域：
开始 / 停止 / 红点 / 计时 / 当前文件。

录制源/音频不是静态字符串：Settings 打开时通过插件 Host 的
`http://127.0.0.1:43117/sources` 读取当前窗口、桌面和音频设备；Refresh 重新扫描。

## 10. Host / Client 分工

Host：

```text
settings read/write + migration
credential store
path validation/scan
spawn CLI providers
write mode file
expose service/actions to client
```

Client：

```text
slot registration
forms, lists, dialogs, toasts
job polling via host service
recording controls
```

具体 slot/API 在实现前用 `cordis_inspect_query` 查询当前 DSH 版本，不猜名字。

## 11. 分期

```text
P0  Settings shell + design defaults + performance + recording defaults + asset roots
P1  AI provider config/test (jobs run outside Settings)
P1  recording defaults + aiAllowed
P1  skills approval settings + curator status
P2  material graph editor
P2  mask editor
P2  diagnostics
```

## 12. 验收

- 不手改 profile 即可安装/卸载。
- designMode/planLock 切换对 guard 行为实际生效，有测试。
- rules 模式能产出 global → regions → merged manifest，层级校验通过。
- 设置重启后保留；路径缺失可恢复。
- 字体列表来自当前机器，不内置。
- AI job 有超时/取消/预算/错误报告。
- 录制默认值/aiAllowed 保存后生效到 RecorderService。
- 所有 secret 不出现在日志/设置文件。


## 12.0 Language and help

- Chinese is the default copy. `zh`/`zh-CN`/`zh-Hant` use the Chinese dictionary.
- Any other DSH locale falls back to English (`ja/es/fr/de/ru/pt` explicitly map to
  English until translated).
- Every configuration field has a small gray `?`; hovering shows the parameter
  meaning and constraints. The same text should be used by future server-side
  validation messages.
- Keep labels short; put detail in the tooltip, not in a permanent paragraph.

## 12.1 Implemented v0.1

```text
Settings section: UDE (order 35)
Config namespace: ude-settings (volatile fields)
Sections: General / Design / Performance / Recording / Assets / AI / Checks
Save: configForms.mutate
Restart: page states restart required
Checks: range validation + browser WebGPU adapter probe
```

Workspace note: dsh may launch MCP with `UDE_WORKSPACE=<root>/output`, while the
Settings snapshot lives at `<root>/cache`. The engine checks both the workspace's
and its parent's `cache/ude-settings.json` / `recording-policy.json`.

Runtime consumption v0.1:

```text
designMode / planLock      read at MCP startup from cache/ude-settings.json
canvasPreset               doc_create default (1080p/4K)
recording aiAllowed        mirrored to cache/recording-policy.json
recording defaults         source/audio/codec/bitrate/output consumed by MCP recording_start
```

Still pending:

```text
CPU cores / GPU / RT mode/intensity/SPP consumption
recorder source/audio/codec defaults consumption
AI provider credential storage + real provider test
asset registry scan
skill approval UI
server-side engine checks (vs browser checks)
```

## 13. Resolved decisions

```text
RT intensity           = ray-traced / raster blend ratio (0..1)
1080p / 4K             = canvas presets, not RT/recording target
Recording              = standalone OBS-like recorder + AI-callable tools
Skill approval         = official curator vs user-local, user bears risk
Assets                 = broad registry; panel categories are views
Manifest acceptance    = main producing agent
Region revision        = independent; merge only changed regions
```

## 14. Remaining before implementation

```text
2. Windows recorder backend: FFmpeg first, OBS WebSocket optional?
3. Exact permission model for AI starting/stopping recording
4. Skill curator role/skill packaging and official catalog ownership
```

## 15. SSOT 设置迁移与内置 Web Studio

> 边界说明：本节记录已接入的设置单一事实源（SSOT）与控制平面 Web 界面入口；第 1–14 节保留 v0.1 规格与待办上下文，二者按实际实现边界区分理解。

### 15.1 单一事实源：`ude-settings.json`（schema v2）

- 设置主存储迁移至由 `ude serve` 托管的 **`ude-settings.json`（schema v2）**，通过 `GET/PATCH /api/settings` 读写。
- `@local/ude-settings` 默认不随 DSH 启动 `ude.exe`（待命 · 0 引擎占用）。通过既有回环桥接服务 `127.0.0.1:43117` 上的 `/control-plane/{status,ensure,stop,push,pull}` 按需拉起/停止 `ude serve` 并双向同步配置；`POST /control-plane/ensure?open=1` 会在就绪后打开 Studio。控制平面不可达时回退为离线本地模式。

新增配置字段：

| 字段 | 说明 |
|---|---|
| `supervisionMode` | 监督模式配置。 |
| `maxLayersPerBlock` | 单主体最大图层数上限（规范默认为 `65`）。 |
| `roleRoutes` | 角色路由配置映射（含 `lead`、`specialist`、`blockDesigner`、`blockExecutor`、`reviewer`、`pm`）。 |
| `agentProfiles` | 按角色定义的执行画像，包含目标 `harness`、可选 `model` 覆盖与预设（`preset`）。 |
| `concurrency` | 跨 Harness 并发配置，包含 `maxParallelWorkers`（1–12，默认 3）与 `autoSpawnOnDispatch`（默认 `false`）。 |
| `harnessBinaries` | 外部 Harness adapter 可执行文件映射（`dsh`、`codex`、`agy`、`agy-conv`、`claude`、`host`、`custom`），由 `ude serve` 读取。 |
| `blockStrategy` | 主体执行策略，规范值为 `split`。 |

### 15.2 内置跨宿主 Web Studio

`ude serve` 内置跨宿主 Web Studio，默认监听地址为 `http://127.0.0.1:43120/studio`，直接复用同一 Rust 服务进程的设置、协同与事件流接口。

其中 **Concurrent Dispatcher（并发调度器）** 视图用于查看 `coord-state.json` 持久化的派发队列、活动 worker 槽位（受 `concurrency.maxParallelWorkers` 约束）、角色 `agentProfiles` 路由与回执状态；面板本身不绕过引擎执行门控。
