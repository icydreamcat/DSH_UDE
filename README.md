# UDE · Universal Design Engine

English | [简体中文](README.zh-CN.md)

An MCP-native unified design engine written in Rust + wgpu, built for AI agent orchestration and editable production outputs.

> License: `MIT OR Apache-2.0` · Active development · Live engineering snapshot: [docs/current-state.md](docs/current-state.md)

<!-- Showcase placeholder: recommended to place a rendered output + layer/mask breakdown comparison here -->

---

## System Pipeline

```text
[Orchestration]  PM (Intent) ─► [Specialty] ─► Design Lead (Spatial) ─► Block × 3 (Wave Authoring) ─► Executor ─► Reviewer (Single Reverse Audit)
                                                                            ▲       │
                                                                  Skill v2 ─┘       │ Lightweight receipts only
                                                    Wave Plate (Preview + Summary) ◄┤ Full drawing steps persisted to disk
                                                                                    ▼
[Protocol]       ude-mcp (compact lazy-loading + engine_batch + inline_image=false disk offload)
                                                                                    │
[Engine]         ude-service (Session / RenderService / JobQueue / Skill Runtime)
                       │
                       ├─► ude-core    (Document / Layer / Effect / Filter / Mask / RenderPlanner)
                       ├─► ude-gpu     (wgpu FrameGraph / 4× MSAA / Blend Modes / Filters / Masks)
                       ├─► ude-scene3d (Native 3D Raster / Ray Tracing / Path Tracing)
                       ├─► ude-encode  (PNG / JPEG / WebP / Layered PSD / 1080p Multi-track Video)
                       └─► ude-project (.udep project container & crash recovery)
```

---

## Core Design

### 1. Native Unified Pipeline: No Dead Pixels, No Web-Card Clones

- **End-to-end image generation** outputs flat, one-shot bitmaps—no in-place text edits, no layer reuse, and any local tweak forces a full reroll.
- **HTML / CSS / SVG / Canvas code generation** hits hard ceilings in optical compositing, burns excessive tokens, and easily collapses into repetitive web cards.
- **UDE's foundation**: 2D vectors, native 3D, layer effects, canvas filters, masks, timeline video, and audio tracks all live inside a single editable `Document` and a unified `RenderPlan → FrameGraph` GPU pipeline. Static layouts are simply `frame 0`; motion is per-frame evaluation. Every asset stays non-destructive and exports directly to layered PSD or `.udep` project files for further refinement.

### 2. Countering Mean Collapse: Skill v2 & Water-Life System

Models aligned via RL / GRPO tend to converge on "locally safe high-score averages" in open-ended aesthetic tasks—three-column grids, conservative font sizes, and text/icons pasted on top like UI widgets, where changing styles only swaps colors. Instead of hardcoding aesthetics into the renderer, UDE constrains the generation path through two mechanisms:

- **Skill v2 On-Demand Knowledge System**: Split into four universal layers (visual axioms `logic` / genre hubs `profile` / style grammar `style` / production execution `technique`) plus peer-level standalone specialties (`specialty`: copywriting, video storyboarding, soundscape audio, modern web interaction), turning graphic, optical, and film methodologies into routable execution paths.
- **Water-Life System**: Rejects the "pick a full-canvas layout shell first, then fill boxes" workflow. During ideation, required subject content establishes baseline anchors (water sources) in a 2.5D depth stage. Text, symbols, lines, imagery, and 3D are treated as homogeneous graphic materials that grow and layer wave by wave via **element-to-element relative relationships**. Theatrical posters naturally become depth-driven, while recruitment flyers converge into clean reading grids—no one-size-fits-all templates.

### 3. Context Isolation, Positive/Negative Split & Fixed 3-Worker Pool

Cramming intent, composition, style, technique parameters, and anti-pattern checklists into one context window dilutes attention; once a planner hardcodes absolute pixels, downstream techniques get bypassed. UDE enforces physical separation at the orchestration layer:

| Role | Responsibility | Strict Boundary |
|---|---|---|
| `PM` | Translates user input into clear design intent and factual boundaries | No region slicing, no layout dictates, no hardcoded non-brand colors |
| `Specialty` | One-way contracts for Copy / Video Beats / Soundscape / Web Interaction | Whoever defines the framework goes first; no visual coordinate control; downstream never alters frozen copy |
| `Design Lead` | Describes visual composition and relative spatial relationships | Blind to low-level technique names; never writes absolute pixel parameters |
| `Block` | Receives relative space and routed techniques to author concrete shapes and parameters | Owns full detail for its subject; never reads sibling or prior-wave source code |
| `Executor` | Deterministic assembly and engine rendering calls | Zero design knowledge; no improvisation |
| `Reviewer` | Inspects the final rendered image once against the original goal | Never edits pixels directly; routes local flaws back to the original `Block`, structural drift back to `Lead` |

- **Positive Creation / Negative Review Split**: Using `skill_read(section=...)` slicing, authoring only loads positive principles and execution steps. All negative rules, pitfalls, and diagnostics are deferred to a **single full-image reverse audit** after rendering—judged strictly against the user's initial goal rather than global taste bans.
- **Fixed 3-Worker Pool (`blockWorkers = 3`)**: Three persistent `Block` instances cycle across waves. Full drawing steps are written to disk while the conversation keeps only lightweight receipts; subsequent waves read only the prior wave's `Wave Plate` dual-track facts (preview image + structured luminance/whitespace summary), never prior source code—maximizing prompt prefix cache hits while preventing cross-wave drift.

### 4. Low-Overhead MCP Protocol

A full design engine exposes over a hundred fine-grained operations. Dumping all schemas or returning raw document JSON / Base64 images quickly blows up the context window:

- **High-Level Declarative Primitives**: Common visual operations (vector cutouts, text splitting & text-on-path, layer effects, masked local filters, native 3D scene layers) are encapsulated as single-call declarative tools—agents never hand-write pixel loops or verbose drawing scripts.
- **Toolsets Partitioning & Lazy Loading**: Uses Toolsets partitioning + `compact` surface mode (setting `UDE_MCP_TOOL_SURFACE=compact` exposes only the minimal core entry points), fetching individual definitions on demand via `tools_index` / `tools_schema`. Fonts are read directly from the host OS (`design://fonts`) with zero bundled font bloat.
- **Batched Execution (`engine_batch`)**: Bundles consecutive edits and the final render into a single tool call, cutting round-trip latency.
- **Offloaded State & Images**: `doc_get(mode=summary|file)` and `inline_image=false` return summaries and disk paths by default; during review, numbered `overlay` previews let agents target layers directly via `#L1/#L2`.

---

## Current Capabilities & Limitations

| Module | Verified Capabilities | Current Limitations / Near-Term Priorities |
|---|---|---|
| **GPU Rendering & 3D** | Unified `FrameGraph`, 4× MSAA vector cutouts, 17 premultiplied blend modes, dual-pass frosted glass refraction, native 3D raster/ray/path tracing (single color conversion + `deny_unknown_fields`) | 3D built-ins limited to `box / sphere / plane` (missing `cylinder`, glTF, HDRI); missing native `letter_spacing`, `text_to_path`, and cross-layer `alpha matte`; minor edge-case rendering bugs tracked in backlog |
| **Export & Project Format** | PNG / JPEG / WebP, layered PSD, 1080p multi-track video, `.udep` project container with crash recovery | Audio supports export muxing only (offline programmable audio graph & VST3 host are mid/long-term); unified single-encoder recording pending |
| **Multi-Agent Orchestration** | Water-Life wave growth, delegated authoring, and positive/negative split verified in controlled comparative runs | **High orchestration latency (top priority)**: GPU rendering is a tiny fraction of runtime; most time is spent on LLM-driven inter-wave assembly and per-block self-checks. Moving to deterministic inter-wave runtime, single-pass output, and low-res intermediate plates |
| **Knowledge & Routing** | Built-in Skill Factory, Schema validation, and Web Review Studio | New Skill backbone and genre profiles (piloted on posters) await cross-style anti-reskin verification, human review, and release; Rust-side full `Profile` hub routing pending |
| **Protocol & Platform** | MCP `stdio`, loopback HTTP (`ude serve`), zero-warning Rust build, automated architecture & repo-hygiene guards | Primarily verified on Windows (Vulkan / DX12); no interactive canvas GUI (intentionally deferred to harden the headless engine and protocol first) |

---

## Roadmap

- **Orchestration Speedup**: Eliminate LLMs from inter-wave assembly via a deterministic wave runtime, low-res intermediate plate reuse, and same-pool incremental feeding—bringing full-image generation back to the minute scale.
- **Knowledge Base & Anti-Reskin Verification**: Migrate remaining genres into Water-Life profiles, complete cross-style desaturated anti-reskin verification and Review Studio sign-off, and implement Rust-side `Profile` hub routing in `ude-service`.
- **Primitives & Cross-Media Loop**: Add native `letter_spacing`, `text_to_path`, cross-layer `alpha matte`, 3D meshes/HDRI, and single-encoder recording as needed, closing the loop across video parallax motion, offline audio graphs, and modern web interaction export.

---

## Repository Layout

```text
.
├── engine/                 # Rust workspace (core design engine)
│   └── crates/
│       ├── ude-core/       # Document / Layer / Effect / Filter / Mask / RenderPlanner (pure data & planning, no GPU)
│       ├── ude-gpu/        # wgpu renderer, FrameGraph, FrameExecutor, GPU effects/filters/masks
│       ├── ude-scene3d/    # Native 3D scene model, raster/ray/path tracing & material evaluation
│       ├── ude-encode/     # PNG / JPEG / WebP / layered PSD / video encoding
│       ├── ude-project/    # .udep project container & crash recovery
│       ├── ude-service/    # Engine middle layer: EngineService / Session / RenderService / JobQueue / Skill Runtime
│       ├── ude-mcp/        # Thin MCP protocol adapter: schemas & parameter translation (no rendering or raw Session exposure)
│       ├── ude-cli/        # `ude` and `ude-recorder` entrypoints (mcp / serve / doctor / render)
│       └── ude-matte/      # Boundary base (plus experimental crates: ude-vectorize / ude-pipeline)
├── knowledge/              # Controlled knowledge base (index.json / categories.json / skills / specialties / references)
├── agent/                  # Orchestration layer: DSH presets, policies, plan-guard, MCP examples & plugins
├── tools/                  # Out-of-engine tools: Skill Factory + Review Studio, waterlife_check.py, build & guard scripts
├── schemas/                # Cross-language shared JSON Schemas
├── examples/               # Minimal reproducible examples (e.g. examples/tool-mode-http.mjs)
├── docs/                   # Architecture truth, role contracts, Skill specs, protocol schemas, ADRs & research
└── AGENTS.md               # Layering boundaries & documentation sync rules
```

---

## Quick Start

**Prerequisites**: Rust `1.99.1` (see [engine/rust-toolchain.toml](engine/rust-toolchain.toml)), Vulkan / DX12 / Metal capable GPU, Python `3.11+` (Factory / validation scripts); Node.js (plan-guard) and FFmpeg (video export/recording) as needed.

All build artifacts and design outputs default to external `UDE_WORKSPACE` and `CARGO_TARGET_DIR` directories to keep the repository clean:

```powershell
# 1) Windows portable bootstrap (creates external workspace and prints MCP setup paths)
powershell -NoProfile -ExecutionPolicy Bypass -File tools/dev/bootstrap.ps1

# 2) Build into external target directory
$env:CARGO_TARGET_DIR = "<workspace>/build/repo-target"
cd engine
cargo build --release
```

```bash
# Diagnostics / MCP stdio / Local HTTP JSON-RPC / Skill Review Studio
<ude-binary> doctor
UDE_WORKSPACE=<workspace>/output <ude-binary> mcp --stdio
<ude-binary> serve --port 43120 --workspace <workspace>/output
python tools/factory/ude_skill.py studio --workspace <workspace>/output --port 8765
```

MCP client configuration (on Windows, you can also invoke the portable launcher `tools/dev/ude-mcp.cmd`):

```yaml
serverName: ude
transport: stdio
command: '<ude-binary>'
args: ['mcp', '--stdio']
env:
  UDE_WORKSPACE: '<workspace>/output'
  UDE_MCP_TOOL_SURFACE: 'compact' # Optional: low-token compact surface with on-demand tools_schema lazy-loading
  FFMPEG_PATH: '<workspace>/tools/bin/ffmpeg.exe'
```

### Local Tests & Guards

Run all checks locally before committing (GPU tests must run serially):

```powershell
$env:RUST_TEST_THREADS = '1'
cd engine
cargo check --workspace --all-targets
cargo test --workspace -- --test-threads=1

cd ..
python -m unittest discover -s tools/factory/tests
node agent/guard/test-plan-guard.mjs
powershell -ExecutionPolicy Bypass -File tools/dev/check-architecture.ps1
$env:GIT_CONFIG_COUNT='1'; $env:GIT_CONFIG_KEY_0='core.quotepath';$env:GIT_CONFIG_VALUE_0='false'
powershell -ExecutionPolicy Bypass -File tools/dev/check-repo-hygiene.ps1
```

Contributor rules are defined in [AGENTS.md](AGENTS.md): when modifying architecture or crate boundaries, update both [docs/architecture.md](docs/architecture.md) (current truth only) and [docs/architecture-history.md](docs/architecture-history.md) (changelog). Never commit generated images, videos, binaries, dependency folders, secrets, or local absolute paths.

---

## Documentation

Full document inventory (separating authoritative specs from history/research): [docs/doc-inventory.md](docs/doc-inventory.md).

| Area | Documents |
|---|---|
| **Status & Architecture** | [current-state.md](docs/current-state.md) · [architecture.md](docs/architecture.md) · [architecture-history.md](docs/architecture-history.md) · [master-backlog.md](docs/master-backlog.md) · [rejected.md](docs/rejected.md) · [AGENTS.md](AGENTS.md) |
| **Orchestration, Water-Life & Skills** | [agent-role-contract.md](docs/agent-role-contract.md) · [skill-v2-architecture.md](docs/skill-v2-architecture.md) · [skill-v2-checklist.md](docs/skill-v2-checklist.md) · [skill-schema.md](docs/skill-schema.md) · [block-design.md](docs/block-design.md) |
| **Engine Protocol & Formats** | [document.schema.md](docs/document.schema.md) · [render-pipeline.md](docs/render-pipeline.md) · [color-pipeline-contract.md](docs/color-pipeline-contract.md) · [mcp-tools.md](docs/mcp-tools.md) · [project-format.md](docs/project-format.md) · [project-layout.md](docs/project-layout.md) |
| **Roadmap & Research** | [roadmap-r11.md](docs/roadmap-r11.md) · [decisions/](docs/decisions/) · [方向研究/](docs/方向研究/) |

---

## License

Dual-licensed under **MIT OR Apache-2.0** (at your option): [Apache License 2.0](LICENSE-APACHE) · [MIT License](LICENSE-MIT).
