# UDE Water-Life role presets

Lightweight, preset-scoped DSH agent presets for split-role execution. None of these presets mount `persistent-shell`, `tool-pwsh-persistent`, or `dsh-terminal`.

| Preset ID | Order | Role | Guard policy |
|---|---:|---|---|
| `ude-lead` | 32 | Design Lead | Denies `mcp__ude__*` live writes and shell mutations. |
| `ude-block-designer` | 33 | Block Designer | Denies shell, `mcp__ude__*` write/render tools, and sibling `block-*` filesystem access. |
| `ude-block-executor` | 34 | Block Executor | Denies shell, `doc_create`/`render_export`/`project_save`, and enforces `maxLayersPerBlock` (default `65`). |
| `ude-reviewer` | 35 | Visual Reviewer | Denies `mcp__ude__*` mutations and shell writes. |

Each preset uses `@local/dsh-ude-scope-guard` (implemented by [scope-guard.mjs](../../guard/scope-guard.mjs) and exported via `../../guard/package.json`).
