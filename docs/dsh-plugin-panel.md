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

## 3. 模式开关

```text
plan   规划模式：必须先锁定 ude-plan.json；mutation/render 受 guard 约束
free   自由模式：允许 mutation；保留 preview/预算警告
```

持久化候选：

```text
$DSH_PROFILE_DIR/ude-mode.json
{ "mode": "plan|free", "scope": "profile|project", "updatedAt": ... }
```

- Guard 读取 mode；plan 模式保持现行为，free 模式跳过 locked-plan 拒绝。
- 面板显示当前 mode、plan 是否存在、最近一次 preview 预算。
- 切换必须显式确认；不静默改 guard。
- 项目级覆盖优先于 profile 级；默认 profile。

## 4. 设置

```json
{
  "version": 1,
  "mode": "plan",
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
  "recording": {
    "source": "canvas|dsh-window|screen",
    "fps": 30,
    "resolution": "source",
    "audio": false,
    "timelapse": false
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
external roots (旧 DSH_GDT assets)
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
start / stop / cancel
output path → asset/video layer
timelapse: capture every N frames, encode at target fps
```

- 优先 Client MediaRecorder；失败回退 engine 视频导出。
- 录制必须显示红点/计时/停止按钮；不静默后台录。
- 录制源默认 canvas，screen 需明确选择。

## 9. 面板结构（信息架构）

```text
Header: UDE / mode badge / plan status / GPU / jobs
Tabs:
  Design    当前 document / preview / export
  Material  MaterialSpec / MaterialGraph / atlas quality
  Mask      mask list / editor
  Skills    search / category / status / preview
  Assets    roots / fonts / library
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
P0  shell + settings + mode toggle + asset roots + font list + status
P1  AI provider config/test + jobs
P1  recording
P1  skills browser
P2  material graph editor
P2  mask editor
P2  diagnostics/command palette
```

## 12. 验收

- 不手改 profile 即可安装/卸载。
- plan/free 切换对 guard 行为实际生效，有测试。
- 设置重启后保留；路径缺失可恢复。
- 字体列表来自当前机器，不内置。
- AI job 有超时/取消/预算/错误报告。
- 录制有明确红点、停止、输出文件。
- 所有 secret 不出现在日志/设置文件。
