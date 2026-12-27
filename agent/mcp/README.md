# MCP client 配置

## 已验证（2026-12-28）

- DSH：0.4.0-rc.1（桌面 profile）
- `@deepseek-ai/dsh-mcp-client@0.4.0-rc.1`
- 引擎：`ude mcp --stdio`
- 目标：DSH 0.4.0-rc.1；见
  [../DSH-COMPATIBILITY.md](../DSH-COMPATIBILITY.md)

**headless**：agent 实际调用 `mcp__ude__capabilities`、`mcp__ude__doc_create`、
`mcp__ude__layer_add`、`mcp__ude__render_preview`，输出 320×200 PNG。

**desktop GUI**：重启后新会话工具列表出现 `mcp__ude__*`；实际调用
`capabilities → doc_create → layer_add ×3 → render_preview → doc_save → doc_get`，
输出 900×600 PNG，并保存 `design.json`。

**协议**：UDE server 支持 `2024-11-05`、`2025-06-18`、`2026-07-28`；
当前 DSH 客户端使用 modern 2026-07-28 握手。

## 版本策略

匹配 DSH 0.4.0-rc.1：

```text
@deepseek-ai/dsh-mcp-client@0.4.0-rc.1
```

安装：

```bash
dsh plugin --profile <profile> add '@deepseek-ai/dsh-mcp-client@0.4.0-rc.1'
```

共享配置不写 `toolLoading`：默认即为 eager；需要 on-demand 时再显式加入。

## stdio 配置

模板见 [dsh-patch.example.yml](dsh-patch.example.yml)。最小行：

```yaml
- insert:
    - id: mcp-ude
      name: '@deepseek-ai/dsh-mcp-client'
      config:
        serverName: ude
        transport: stdio
        command: '<repo>/engine/target/release/ude.exe'
        args: ['mcp', '--stdio']
        cwd: '<repo-parent>'
        env:
          UDE_WORKSPACE: '<workspace>'
          UDE_KNOWLEDGE_DIR: '<repo>/knowledge'
          FFMPEG_PATH: '<tools>/ffmpeg.exe'
          # 可选：启用江豚 v12 ONNX 视觉感知（未设置时自动无声回退到 classical-v0）
          # UDE_JIANGTUN_ONNX: '<models>/jiangtun-fovea-periph.onnx'
          # ORT_DYLIB_PATH: '<tools>/onnxruntime.dll'
        failOnStartupError: true
        startupTimeoutMs: 30000
        toolCallTimeoutMs: 300000
        reconnect:
          enabled: true
          maxAttempts: 20
```

工具会以 `mcp__ude__<tool>` 出现：

```text
mcp__ude__capabilities
mcp__ude__doc_create
mcp__ude__doc_get
mcp__ude__doc_save
mcp__ude__doc_load
mcp__ude__doc_recover
mcp__ude__undo
mcp__ude__redo
mcp__ude__layer_add
mcp__ude__layer_update
mcp__ude__layer_delete
mcp__ude__layer_reorder
mcp__ude__layer_duplicate
mcp__ude__group_add
mcp__ude__group_ungroup
mcp__ude__precomp_add
mcp__ude__precomp_list
mcp__ude__precomp_ungroup
mcp__ude__ellipse_add
mcp__ude__image_add
mcp__ude__video_add
mcp__ude__text_add
mcp__ude__effect_add
mcp__ude__effect_update
mcp__ude__effect_remove
mcp__ude__effect_reorder
mcp__ude__filter_add
mcp__ude__filter_update
mcp__ude__filter_remove
mcp__ude__filter_reorder
mcp__ude__mask_set
mcp__ude__transform_set
mcp__ude__layer_timing_set
mcp__ude__audio_set
mcp__ude__audio_clear
mcp__ude__audio_add
mcp__ude__audio_update
mcp__ude__audio_remove
mcp__ude__audio_list
mcp__ude__timeline_set_duration
mcp__ude__keyframe_set
mcp__ude__keyframe_remove
mcp__ude__keyframe_list
mcp__ude__render_preview
mcp__ude__render_export
mcp__ude__proxy_export
mcp__ude__video_export
mcp__ude__job_status
mcp__ude__job_cancel
mcp__ude__job_list
mcp__ude__job_resume
mcp__ude__perception_observe
```

## Headless 联调命令

```bash
dsh --profile headless \
  --patch <auth-patch.yml> \
  --patch <ude-mcp-patch.yml> \
  --json "Use mcp__ude__capabilities; then doc_create 320x200; layer_add; render_preview"
```

`auth-patch.yml` 只为 headless 启用本地 credentials（`credentials` / `deepseek-account`）；
desktop profile 不需要。两个 patch 都是本机文件，**不要提交**。

## 注意

- stdio 会先起一个临时 probe 进程，再起正式进程；引擎启动无副作用。
- `toolCallTimeoutMs` 默认 60 秒；export 必须立即返回 job id，不能阻塞。
- 正式环境用 `failOnStartupError: true`；引擎缺失会让该行激活失败，但不会拖垮整个 host。
- serverName 只能是 `[A-Za-z0-9_-]{1,32}`；`ude` 合法。
- 工具名用下划线（`doc_create`），不要用点号。
- **desktop GUI 已验证**：desktop profile 安装 `dsh-mcp-client@0.4.0-rc.1` 并加入 `mcp-ude` 行（本机配置，不在仓库）；重启后新会话实际调用了全部关键工具。
