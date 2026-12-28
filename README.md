# UDE · Universal Design Engine

English | [简体中文](README.zh-CN.md)

UDE is a headless design and rendering engine built with Rust and wgpu. It represents layers, vector paths, text, 3D scenes, and timing in an editable document. Applications and agents can use the Model Context Protocol (MCP) or a local HTTP interface to modify the document, render individual frames, and export results.

The repository also specifies a multi-agent method for studying how task decomposition and shared context affect composition. The engine can run independently. Visual quality, latency, and context use are separate evaluation criteria for the orchestration method.

[Technical overview](docs/technical-explainer.md) · [Build and run](#build-and-run) · [API reference](docs/mcp-tools.md) · [Example client](examples/README.md)

## System architecture

```text
MCP (stdio) / HTTP (JSON-RPC) / CLI
                 ↓
          EngineService ──→ Document ──→ .udep
                               ↓
                        RenderPlanner
                               ↓
                          RenderPlan
                               ↓
                          FrameGraph
                               ↓
                         FrameExecutor
                               ↓
                             RGBA ──→ PNG / JPEG / WebP
                               └────→ PNG frames → FFmpeg → MP4 / WebM / GIF
```

1. **Documents and sessions.** `ude-mcp` parses protocol messages and translates arguments. In `ude-service`, `EngineService` manages document revisions, commands, rendering resources, and asynchronous jobs. Session internals remain within the service layer.
2. **Frame evaluation and rendering.** A still image is a single-frame composition. For animation, the engine evaluates layer timing and keyframes at the requested frame. `ude-core` constructs a render plan and `ude-gpu` assigns a backend to each pass. The frame graph incorporates 2D compositing and 3D scene layers. Some effects and filters require CPU processing.
3. **Observation and feedback.** Clients can retrieve document summaries, annotated previews, and structured diagnostics. `perception_observe` distinguishes estimates of visual salience from rule-based document checks. Salience estimates cannot substitute for eye-tracking data or human assessment.

### Output formats and editability

| Output | Information retained | Constraints |
|---|---|---|
| Document JSON and `.udep` projects | Layers, parameters, timing, and asset references | The project container stores data in sections. Transfer external assets with the project and check font availability on the destination system. |
| Layered PSD | Rasterized top-level layers and a composite image | Text is rasterized. Effects and masks are applied to pixels. Keep the UDE document to edit the original parameters. |
| PNG, JPEG, WebP | A composited frame | Layer structure is omitted. JPEG discards transparency. |
| MP4, WebM, GIF | Frames evaluated along the timeline | Requires FFmpeg. MP4 and WebM support audio mixing. GIF has no audio track. |

## Multi-agent design method

The [role specification](docs/agent-role-contract.md) defines composition as a set of interdependent tasks. The project calls this method **Water-Life**. A wave groups subjects that can be processed concurrently. Each subject may span several layers.

- **Task decomposition.** The `PM` records requirements and factual constraints. Specialists specify copy, timing, or interaction constraints. The `Design Lead` selects initial subjects from the required content and describes later subjects in terms of relative position, occlusion, and depth.
- **Composition in waves.** The specification assigns three reusable `Block` workers. Each worker specifies the geometry, materials, and parameters of a complete subject. The `Executor` assembles drawing operations in layer order. The next wave receives a preview and spatial statistics (`Wave Plate`) in place of earlier drawing instructions.
- **Knowledge retrieval and review.** [Skill v2](docs/skill-v2-architecture.md) organizes principles, genre profiles, styles, techniques, and specialist knowledge by role. Authors retrieve procedural guidance as needed. The `Reviewer` compares the composite with the initial requirements. The [published index](knowledge/index.json) identifies available packages.

Direct calls in `tool` mode do not instantiate these roles. Comparisons between orchestration strategies should control the input assets, model configuration, and rendering conditions, isolate sessions and files across groups, and report task completion, human assessments, model usage, and elapsed time separately.

### Research questions and implementation scope

The development build provides headless rendering and a DSH settings panel. An interactive canvas, complete profile-based routing, and an offline audio processing graph remain areas for future work. The following questions can be evaluated experimentally.

- With tasks and model settings held constant, how does substituting previews and summaries for full drawing instructions affect model input volume, task completion, and end-to-end latency?
- When style constraints change for the same content, do composition, typographic hierarchy, and spatial relationships change? Grayscale comparisons and independent human review can help assess these differences.
- With a fixed document and output scale, how do CPU fallback, texture budgets, and frame caching affect render time and memory use?

The [evaluation methodology](docs/technical-explainer.md) describes measurement boundaries and controls. Single-frame benchmarks exclude agent scheduling and media encoding.

## Build and run

Run the following commands in Windows PowerShell from the repository root. The build requires Git, Rustup, the [pinned Rust toolchain](engine/rust-toolchain.toml), and access to the [JIANGTUN submodule](.gitmodules). Rendering requires a wgpu-compatible graphics device. The HTTP example uses Node.js with global `fetch`. The knowledge management tools use Python 3.11 or later.

The build and runtime directories are under `ude-work` alongside the checkout. The `doctor` command reports the status of the workspace, fonts, graphics device, FFmpeg, and Vulkan.

```powershell
git submodule update --init --recursive
$root = Join-Path (Split-Path -Parent $PWD.Path) 'ude-work'
$env:UDE_WORKSPACE = Join-Path $root 'output'
$env:CARGO_TARGET_DIR = Join-Path $root 'build'
$env:UDE_KNOWLEDGE_DIR = Join-Path $PWD.Path 'knowledge'
powershell -NoProfile -ExecutionPolicy Bypass -File tools/dev/bootstrap.ps1 -Workspace $root
Push-Location engine
cargo build --locked --release -p ude-cli --bin ude
Pop-Location
$ude = Join-Path $env:CARGO_TARGET_DIR 'release/ude.exe'
& $ude doctor --workspace $env:UDE_WORKSPACE
```

### Check the local HTTP interface

In the same terminal, start the server. It listens on `127.0.0.1` only.

```powershell
& $ude serve --port 43120 --workspace $env:UDE_WORKSPACE
```

Run the example from the repository root in a second terminal. The expected output follows the command.

```powershell
node examples/tool-mode-http.mjs
```

```text
health true tool
layers 1
```

The client creates a 640 × 360 pixel document, adds one rectangle, and reads the layer count. This checks document operations within a session. It does not render an image.

### Connect over MCP

Run `& $ude mcp --stdio` to start the server directly. For DSH, replace `<root>` and `<repo>` below with the absolute paths of `$root` and the checkout.

```yaml
serverName: ude
transport: stdio
command: '<root>/build/release/ude.exe'
args: ['mcp', '--stdio']
env:
  UDE_WORKSPACE: '<root>/output'
  UDE_KNOWLEDGE_DIR: '<repo>/knowledge'
  UDE_MCP_TOOL_SURFACE: 'compact'
```

`compact` reduces the definitions returned by `tools/list`. Clients can query `tools_index` and retrieve individual definitions with `tools_schema`. An `engine_batch` request can group edits and request one subsequent preview. To limit response size, explicitly select `doc_get(mode="summary")`, `doc_get(mode="file")`, or `inline_image=false`.

## Source and verification

| Area | Resources |
|---|---|
| Engine and measurement | [Rust workspace](engine/README.md) · [Document model](docs/document.schema.md) · [Render pipeline](docs/render-pipeline.md) · [Output formats](docs/formats.md) |
| Agents and observation | [DSH integration](agent/README.md) · [MCP configuration](agent/mcp/README.md) · [JIANGTUN observation protocol](docs/jiangtun-protocol.md) |
| Knowledge and review | [Packages](knowledge/README.md) · [Schemas](schemas/README.md) · [Skill Factory](tools/factory/README.md) |
| Development and testing | [Tools and checks](tools/dev/README.md) · [Contribution guidelines](AGENTS.md) · [Architecture](docs/architecture.md) |

## License

Available under either the [MIT License](LICENSE-MIT) or the [Apache License 2.0](LICENSE-APACHE).
