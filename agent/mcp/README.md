# DSH 的 MCP 客户端配置

[配置模板](dsh-patch.example.yml)通过标准输入输出连接 UDE。本文对应 DSH 和 `@deepseek-ai/dsh-mcp-client` 的 `0.4.0-rc.1` 配置。其他版本的适用条件见[兼容性说明](../DSH-COMPATIBILITY.md)。

## 安装与版本

将 `<profile>` 替换为目标配置名称，在 DSH 宿主中安装客户端。

```bash
dsh plugin --profile <profile> add '@deepseek-ai/dsh-mcp-client@0.4.0-rc.1'
```

客户端默认使用 `eager` 加载工具。如需按需加载，可设置 `toolLoading: on-demand`。此选项与引擎的 `UDE_MCP_TOOL_SURFACE` 分别生效。

## stdio 配置

将路径占位符替换为本机绝对路径。以下示例沿用[构建说明](../../README.zh-CN.md#构建与运行)中的目录结构。模板使用仓库内默认构建路径，使用外部构建目录时需同步更新 `command`。

```yaml
- insert:
    - id: mcp-ude
      name: '@deepseek-ai/dsh-mcp-client'
      config:
        serverName: ude
        transport: stdio
        command: '<root>/build/release/ude.exe'
        args: ['mcp', '--stdio']
        cwd: '<repo>'
        env:
          UDE_WORKSPACE: '<root>/output'
          UDE_KNOWLEDGE_DIR: '<repo>/knowledge'
          FFMPEG_PATH: '<tools>/ffmpeg.exe'
          # 可选的 ONNX 感知后端。无法加载时使用 classical-v0。
          # UDE_JIANGTUN_ONNX: '<models>/jiangtun-fovea-periph.onnx'
          # ORT_DYLIB_PATH: '<tools>/onnxruntime.dll'
        failOnStartupError: true
        startupTimeoutMs: 30000
        toolCallTimeoutMs: 300000
        reconnect:
          enabled: true
          maxAttempts: 20
```

## 连接验证

`serverName` 取值应符合 `[A-Za-z0-9_-]{1,32}`。使用 `ude` 时，工具名具有 `mcp__ude__` 前缀。可通过 `tools/list` 查询当前会话可见的工具，参数定义见[MCP 接口说明](../../docs/mcp-tools.md)。

在独立测试会话中先检查 `capabilities`，再调用 `doc_create`、`layer_add` 和 `render_preview`。桌面客户端还可通过 `doc_save` 和 `doc_get` 检查持久化路径与文档修订号。启用计划检查的预设需先满足[计划和批次条件](../guard/README.md)。

### 无界面客户端示例

```bash
dsh --profile headless \
  --patch "auth-patch.yml" \
  --patch "ude-mcp-patch.yml" \
  --json "Use mcp__ude__capabilities; then doc_create 320x200; layer_add; render_preview"
```

`auth-patch.yml` 为无界面配置提供本地身份验证信息。已配置凭据的桌面客户端可以省略此文件。包含凭据和本机路径的配置保留在本地。

## 启动与超时

客户端可能在正式连接前启动临时探测进程。`failOnStartupError: true` 使启动失败反映在对应的配置项上。`toolCallTimeoutMs` 限制单次调用等待时间。长时间导出宜采用异步模式，保留返回的 `jobId` 并通过 `job_status` 读取结果。

在上述版本的既有联调记录中，无界面客户端生成了 320 × 200 画布的预览，桌面客户端使用 900 × 600 画布并保存了 `design.json`。画布尺寸与预览文件的像素尺寸需分别核对。
