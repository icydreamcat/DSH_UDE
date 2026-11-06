# DSH Plugin Panel — 设计规格

> 状态：**设计，未实现**。目标是一个安装在 DSH profile 的 Host+Client bundle，
> 不是 engine 插件 ABI。Engine 继续只暴露 MCP tools；面板是操作台。

## 1. 目标

一个 `UDE` 面板，提供：

```text
规划模式 / 自由模式切换
AI 生图 / 生视频 provider 配置与任务
自定义素材路径
系统注册字体一览
录制模式控制
Settings（workspace/output/cache/ffmpeg/Vulkan/GPU）
Skills 浏览与发布状态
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

模式是 **Host/skill 编排层**，不是渲染器功能。完整定义见
[design-modes.md](design-modes.md)。

| designMode | 流程 | 默认 planLock |
|---|---|---|
| `rules` | 主代理 + 需求/skill 子代理 + 架构子代理（全局→分区→合并） | on |
| `free` | 主代理 + 需求/skill 子代理，主代理直接设计执行 | off |
| `superagent` | dsh-superagent PM + skill/需求/架构/执行四个子代理 | on |

```text
planLock 是写入策略，不是 designMode
rules/superagent 在 manifest 接受前禁止 mutation
free 允许 mutation，但仍强制 preview/QA
```

面板 Header 必须同时显示：

```text
designMode: rules | free | superagent
planLock: on | off
manifest: none | global | regions | merged | accepted
```

SuperAgent 是可选适配器：未安装时置灰并说明原因，不静默降级。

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
  "performance": {
    "cpuCores": 8,
    "gpu": "auto|discrete|integrated",
    "raytracing": {
      "mode": "off|engine|vulkan",
      "intensity": 0.5,
      "resolution": "1080p|4k",
      "samplesPerPixel": 16
    }
  },
  "recording": {
    "source": "canvas|dsh-window|screen",
    "fps": 30,
    "resolution": "source|1080p|4k",
    "codec": "h264|h265|vp9|prores",
    "bitrateKbps": 12000,
    "outputDir": "<UDE_WORKSPACE>/output/recordings",
    "audio": false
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

```text
source: canvas | dsh-window | screen
fps / resolution / cursor / audio
codec: h264 | h265 | vp9 | prores
bitrateKbps
output folder
start / stop / cancel
output path → asset/video layer
```

- 优先 Client MediaRecorder；失败回退 engine 视频导出。
- 录制必须显示红点/计时/停止按钮；不静默后台录。
- 录制源默认 canvas，screen 需明确选择。

## 8.1 性能设置

```text
CPU cores       1..N（应用到 Rayon/worker 池，需重启渲染器或重建池）
GPU             auto / discrete / integrated；检测 adapter type
Ray tracing     off / engine / vulkan
Intensity       0..1（语义待确认：混合比例还是质量强度）
Resolution      1080p / 4k（预览/最终目标需与 canvas 区分）
SPP             单像素光线数
```

- 面板显示实际 adapter、后端、是否独显，不只显示下拉值。
- 不支持的组合禁用并说明；不静默回退。
- 1080p/4K 必须明确是预览、最终还是录制目标。

## 8.2 素材配置

```text
icon 素材
材质素材
音效素材
用户导入素材
```

- 每类有独立 root / 索引 / 许可字段。
- 导入只建索引，不复制大文件；缺失/重复/不可读可见。
- 素材必须带 source/license/hash；未知许可标 warning。

## 8.3 Skill 审批台

```text
local skill approval
  pending / approved / blocked
  skill id + version + hash
  permissions / risk summary
  approve once / revoke
  audit log
```

- 用户明确承担启用后的 skill 风险；UI 必须显示风险声明。
- 未批准的 skill 不能被 agent 自动执行。
- 审批绑定版本+hash；skill 更新后重新审批。
- 与 192 draft / 1 published 的现状一致，不自动信任草稿。

## 8.4 素材分类

```text
icons        SVG/PNG，按主题/风格索引
materials    MaterialSpec / MaterialGraph / texture set
sfx          wav/mp3，时长/响度/许可
user imports 任意文件，进入项目 asset root
```

每类都要显示 missing/duplicate/无许可；导入不复制大文件。

## 9. 面板结构（信息架构）

```text
Header: UDE / designMode / planLock / manifest status / GPU / jobs
Tabs:
  Design    当前 document / preview / export / design mode
  Performance CPU cores / GPU / RT / resolution / SPP
  Material  MaterialSpec / MaterialGraph / atlas quality
  Mask      mask list / editor
  Skills    search / category / status / preview / approval
  Assets    icon / material / sfx / user imports / roots / fonts
  AI        image/video providers / jobs
  Record    source / controls / output
  Settings  paths / engine / cache / logs
Footer: version / tools / tests / backend
```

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
P0  shell + design modes (rules/free) + planLock + performance + asset roots
P1  AI provider config/test + jobs
P1  recording (resolution/codec/bitrate/folder)
P1  skills browser + local approval station
P2  material graph editor
P2  mask editor
P2  SuperAgent adapter + diagnostics/command palette
```

## 12. 验收

- 不手改 profile 即可安装/卸载。
- designMode/planLock 切换对 guard 行为实际生效，有测试。
- rules 模式能产出 global → regions → merged manifest，层级校验通过。
- SuperAgent 未安装时模式不可选，且有原因。
- 设置重启后保留；路径缺失可恢复。
- 字体列表来自当前机器，不内置。
- AI job 有超时/取消/预算/错误报告。
- 录制有明确红点、停止、输出文件。
- 所有 secret 不出现在日志/设置文件。


## 13. Open decisions before implementation

```text
1. Ray tracing "intensity" semantics: blend ratio, quality, or light strength?
2. Recording source: UDE canvas only, or DSH window/screen too?
3. SuperAgent availability: is dsh-superagent installed? What is its API/contract?
4. 1080p/4K: preview target, final target, recording target, or canvas preset?
5. Skill approval trust boundary: per skill, per version+hash, sandbox, network?
6. Asset categories: exact file types and license metadata?
7. Rules mode merge: who accepts the manifest, and can regions be revised independently?
```

These must be answered before wiring the panel to engine settings.
