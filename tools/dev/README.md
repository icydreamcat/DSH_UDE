# Development tools

## Portable MCP launch

A fresh clone must not rely on the original user's absolute paths.

```text
powershell -NoProfile -ExecutionPolicy Bypass -File tools/dev/bootstrap.ps1
```

Then register the MCP server with:

```text
command: <clone>/tools/dev/ude-mcp.cmd
args:    (none)
```

The launcher resolves:

```text
workspace  = $env:UDE_WORKSPACE, else clone parent when it has output/, else clone root
ffmpeg     = workspace/tools/bin/ffmpeg.exe, repo/tools/bin, clone parent/tools/bin
Vulkan DLL = workspace/experiments/..., repo/experiments/...
UDE binary = repo/engine/target/{release,debug}/ude.exe, workspace/tools/bin/ude.exe
```

No absolute Windows path is stored in the repository.
