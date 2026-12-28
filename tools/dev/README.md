# Development and verification

Run commands from the repository root. The [build instructions](../../README.md#build-and-run) define `$root`, `$ude`, `UDE_WORKSPACE`, and `CARGO_TARGET_DIR` for the examples below.

## Workspace and MCP server

[bootstrap.ps1](bootstrap.ps1) creates an `output` directory under its `-Workspace` argument. Pass the parent directory to the script and the resulting `output` directory to the engine.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools/dev/bootstrap.ps1 -Workspace $root
& $ude paths
& $ude doctor --workspace $env:UDE_WORKSPACE
```

For an external Cargo target directory, register the absolute path of `$ude` with arguments `mcp` and `--stdio`. The alternative Windows launcher [ude-mcp.cmd](ude-mcp.cmd) takes no arguments. Its search order is fixed.

| Resource | Resolution order |
|---|---|
| Working directory for outputs | `UDE_WORKSPACE`, parent checkout directory's `output` if present, then the checkout's `output` |
| Engine executable | `engine/target/release`, `engine/target/debug`, then `tools/bin` under the workspace and its parent |
| FFmpeg | `FFMPEG_PATH`, then `tools/bin` under the workspace, its parent, and the checkout |
| Vulkan library | `UDE_VULKAN_DLL`, then `tools/bin` under the workspace and its parent |

## Local checks

The architecture check examines module boundaries. The repository check inspects tracked files. The Rust, Python, and Node.js tests exercise different components. Run GPU tests serially.

```powershell
$env:RUST_TEST_THREADS = '1'
Push-Location engine
cargo check --workspace --all-targets --locked
cargo test --workspace --locked -- --test-threads=1
Pop-Location
python -m unittest discover -s tools/factory/tests
node agent/guard/test-plan-guard.mjs
powershell -NoProfile -ExecutionPolicy Bypass -File tools/dev/check-architecture.ps1
$env:GIT_CONFIG_COUNT = '1'
$env:GIT_CONFIG_KEY_0 = 'core.quotepath'
$env:GIT_CONFIG_VALUE_0 = 'false'
powershell -NoProfile -ExecutionPolicy Bypass -File tools/dev/check-repo-hygiene.ps1
```

For a protocol and rendering check, set `UDE_BIN` to the built executable and use a dedicated output directory.

```powershell
$env:UDE_BIN = $ude
node tools/dev/mcp-smoke.mjs
```

See the [engine documentation](../../engine/README.md) for individual frame rendering and benchmark methodology.
