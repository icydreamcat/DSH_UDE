# Size budget and measurement scope

> Purpose: stop mixing source, build artifacts, runtime binaries, external tools and
> experiments into one number. Every future size claim must name the scope.

## Current measurements (2026-11-06)

| scope | size | notes |
|---|---:|---|
| Git checkout (source + `.git`) | **4.20 MB** | 193 tracked files |
| tracked source only | **2.04 MB** | docs/engine/tools/schemas |
| engine source | 0.97 MB | Rust crates only |
| `ude.exe` release | **16 MB** | runtime binary |
| `ude_vulkan_3d.dll` | **4.6 MB** | optional Vulkan backend |
| engine runtime pair | **~21 MB** | `ude.exe` + Vulkan DLL |
| `ffmpeg.exe` | 78 MB | external tool; optional, not engine |
| `tools/bin` total | **98 MB** | engine pair + ffmpeg |
| old `ude.exe.old-*` snapshots | **0 MB** | deleted; previously ~114 MB |
| repo/engine/target | **0 MB** | deleted; was 19.3 GB |
| repo experiment target | **0 MB** | deleted; was 612 MB |

## Definitions

```text
engine source      = repo/engine/crates + Cargo files
engine runtime     = ude.exe + optional Vulkan DLL
plugin             = DSH Host/Client package; NOT implemented yet, no size claim
external tool      = ffmpeg / ffprobe / OS fonts
experiment         = workspace/experiments/<name>
build artifact     = workspace/output/build
project output     = UDE_WORKSPACE
```

## Budgets

| item | budget | enforcement |
|---|---:|---|
| repo checkout | no total cap | will grow with engine/plugin |
| tracked single file | ≤ 1 MiB | hygiene |
| engine runtime pair | ≤ 30 MB | release packaging check |
| repo `target/` | 0 | hygiene rejects nested target |
| repo `experiments/` | 0 | hygiene rejects |

## Rules

1. Never quote one number without scope. “120 MB” previously meant stale local binaries, not engine or plugin.
2. `ffmpeg` is optional external; do not include it in engine/plugin size.
3. Anything in `output/` or `experiments/` is not part of repo size.
4. A DSH plugin bundle does not exist yet; once built, measure it as its own package.
