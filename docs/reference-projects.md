# Reference project study and adoption checklist

> Scope: read the listed projects as **references**, not as code to copy. Ideas are
> reusable; code/assets remain under their own licenses. This is an adoption
> checklist for UDE's middle layer, render pipeline and skill system.

## 0. Summary

| project | type | license | what is actually reusable |
|---|---|---|---|
| [video-shotcraft](https://github.com/Vincentwei1021/video-shotcraft) | Remotion shot library + skill | Apache-2.0 | shot recipe cards, deterministic motion code, frame QA, workbench, editable export |
| [EAC design world](https://github.com/Ebony-Vinyl/EAC-design-world) | DSH video/design plugin | AGPL-3.0 | template/design-system catalog, multi-track timeline, media jobs, color/audio pipeline, handoff exports |
| [dsh-guizang-design](https://github.com/op7418/dsh-guizang-design) | DSH design plugin | AGPL-3.0 | design tokens, output adapters, work library, voice profile, host-side tools |
| [Code2Video](https://github.com/showlab/Code2Video) | code-centric educational video agents | MIT | Planner/Coder/Critic loop, executable storyboard, benchmark/eval |
| [Multiplane](https://github.com/LBEILC/Multiplane) | headless HTML video renderer | Apache-2.0 | `render(t)` determinism, lint/verify, cut-aware motion blur, adaptive sampling, 3D DOF, job protocol |
| 洋子工作台OTA（local） | director style library + knowledge base | private / unspecified | 200 director style packs, palettes, video prompts, reference stills |

Common pattern:

```text
not "a better prompt"
but "a reusable artifact + a deterministic executor + a checker"
```

That is exactly where UDE should compete: **generic engine + reusable assets + mechanical execution**.

---

## 1. video-shotcraft

### What it does

- Agent captures real product pages.
- Selects from 124 recipe cards / 150 tuned shots in 10 categories.
- Storyboards, animates in Remotion, beat-syncs, adds sound, renders MP4.
- Frame QA, browser Motion Workbench, JianYing draft export.

### Implementation ideas worth adopting

1. **Shot card = structured contract, not prose.**
   A card carries intent, category, parameters, timing, and a reference implementation.
   This maps directly to UDE `ShotRecipe` + `skill` + `design_plan`.
2. **Executable motion recipes.** Every shot is editable code, not a rendered clip.
   UDE equivalent: a typed `MotionRecipe` compiled to keyframes/layers; never ship
   opaque video as the only source.
3. **Frame-level QA.** Check every frame, not only the last still.
4. **Workbench after delivery.** Timeline tracks per shot/transition/caption/SFX.
   UDE's plugin panel can eventually host this; the engine needs stable shot/clip IDs.
5. **Editable handoff.** JianYing draft with per-shot clips and audio tracks.
6. **Deterministic render contract.** Same source → same frames; QA compares frames.

### Do not copy

- Remotion/React as a core engine dependency.
- 124 cards as a flat prompt dump; cards need schema, parameters and tests.
- Brand assets/fonts without license review.

### UDE mapping

```text
ShotRecipe schema          → ude-core / docs/shot-recipe.md
recipe library             → knowledge/shots + Factory
motion compile             → RenderPlanner / keyframes
frame QA                   → RenderService + image diff
workbench                  → DSH plugin panel (later)
JianYing/FCP7 export       → ude-encode adapters
```

---

## 2. EAC design world

### What it does

- DSH plugin with normal / edit / design modes.
- 152 design systems + 517 OpenDesign template entries + 150 Shotcraft shots.
- Multi-track timeline, local project store/revisions/job queue.
- FFmpeg + Playwright recording/rendering, subtitles, SAPI/local music.
- Color grading: curves, HSL, hue curves, masks, LUT, scopes.
- Beat analysis, speed ramps, digital camera moves.
- Exports JianYing draft, FCP7 XML, SRT, LUT; native canvas/PDF/PPTX.

### Implementation ideas worth adopting

1. **Catalog with provenance.** Design systems/templates/skills/components/scenes are
   separate indexed entities; each has source/license and capability flags.
2. **Job queue with revisions and real files.** Long operations return job IDs and
   can be resumed/cancelled; UI reads the same jobs.
3. **Mode switch is an operation surface, not a different engine.**
4. **Color grading graph** (curves/HSL/LUT/masks/scopes) is a strong candidate for
   UDE's GPU filter graph.
5. **Handoff exports** are first-class: editability matters more than one more effect.
6. **Media ingest** (Edge/desktop recording, stock search) keeps provenance with the
   asset; license travels with the file.

### Do not copy

- AGPL code into UDE.
- Whole Electron/HyperFrames infrastructure.
- "517 templates" as a quality claim; many require external generation or assets.

### UDE mapping

```text
DesignSystem/Template catalog → asset registry + knowledge
job protocol                 → EngineService jobs
color grading                → RenderGraph GPU filter passes
handoff                      → ude-encode exporters
modes                        → plugin/agent operation policy
```

---

## 3. dsh-guizang-design

### What it does

- DSH sidebar page with five skills: web PPT, social cards, page layout,
  de-AI-ify Chinese, voice profile.
- One design system shared by PPT/cards/pages.
- Magazine (6 themes) and Swiss (4 themes), brand color constrained by OKLCH,
  WCAG/APCA contrast, subset fonts.
- Work library with "make the same", content workflows, voice profile learned
  from sessions with evidence.

### Implementation ideas worth adopting

1. **Design system tokens are the common contract**, not per-skill hard-coded styles:
   color roles, type scale, spacing, grid, radius, motion.
2. **Brand color constraint solver.** Given a brand color, generate a legal theme
   inside OKLCH lightness/chroma ranges and check contrast.
3. **Output adapters.** Same content → PPT / card / page; each adapter knows its
   dimensions and typography, while tokens stay shared.
4. **Work library as an index, not a copy.** Stores paths/metadata/thumbnails;
   "make the same" opens a new draft with the same tokens.
5. **Voice profile with evidence.** Every claimed habit needs at least two samples;
   user can correct it.
6. **Host-side tools** for filesystem/credential-adjacent operations; the agent
   calls tools, not raw host APIs.
7. **Workflows are reusable sequences**, not long prompts.

### Do not copy

- AGPL plugin code.
- Full theme/template snapshots without versioning and provenance.
- Treating a voice profile as a static prompt; it must be reviewable/editable.

### UDE mapping

```text
design tokens             → ude-core design tokens / document theme
OKLCH + contrast          → color service / QA gate
output adapters           → export profiles + RenderPlanner sizing
library                   → asset registry + project index
voice profile             → skill/profile artifact with evidence
workflows                 → engine_batch recipes
host tools                → DSH plugin Host services
```

---

## 4. Code2Video

### What it does

- Knowledge point → educational video.
- **Planner** expands a storyboard; **Coder** writes debuggable Manim code;
  **Critic** refines layout with visual anchors.
- Code is the unified medium for temporal and spatial structure.
- MMMC benchmark: 117 topics, evaluation of knowledge transfer, aesthetics, efficiency.

### Implementation ideas worth adopting

1. **Plan → code/AST → render → critic loop.** UDE should compile a storyboard to
   typed scene/keyframe operations, render a reference frame, then let a critic
   inspect it and patch the plan.
2. **Executable intermediate representation.** The plan/IR is the source of truth;
   rendered pixels are outputs.
3. **Debug loop with errors.** A failed compile/render returns structured errors to
   the agent, not a blank image.
4. **Visual anchors for layout critique.** Ask the critic to check named anchors
   (title, axis, callout) instead of "does it look good".
5. **Benchmark tasks + objective metrics.** Build UDE's own small benchmark instead
   of only demos.

### Do not copy

- Letting the model execute arbitrary code in production; UDE should compile to
  engine primitives, with code execution only in a sandbox/experiment.
- Manim as a dependency.

### UDE mapping

```text
Planner      → design/concept → plan compiler
Coder        → plan → typed scene ops (no arbitrary code)
Critic       → design_qa / vision critic with anchors
Benchmark    → UDE eval corpus + golden frames
```

---

## 5. Multiplane

### What it does

- Local headless HTML video renderer for agents.
- A shot is a normal web page implementing `render(t)`; frames are deterministic.
- `lint` catches wall-clock/random/CSS-animation/network non-determinism before render.
- `verify` renders frames shuffled/reloaded/single/multi-process and compares pixels.
- Cut-aware motion blur, adaptive sampling, supersampling, grain, transparent video.
- 3D card layer with accumulated depth of field.
- Machine-readable jobs, resume, worker autotuning, stills with the same post chain.

### Implementation ideas worth adopting

1. **Deterministic time contract**: every animated object is a function of `t`;
   no `Date.now()`, no unseeded random, no CSS animation drift.
2. **Lint before render**: reject non-deterministic code/resources early.
3. **Verify by re-render**: shuffled/reloaded/parallel frames must match.
4. **Cut-aware motion blur**: don't blur across hard cuts.
5. **Adaptive sampling**: measure motion per tile, raise samples only where needed.
6. **Stills and video share the same post chain** (cover/poster is a real frame).
7. **Worker autotuning**: benchmark this machine/browser/GPU; don't guess workers.
8. **Job protocol**: progress, cancel, resume, machine-readable errors.

### Do not copy

- Playwright/Chromium as UDE's primary renderer; UDE is a native Rust engine.
- Browser-specific hacks as core architecture.

### UDE mapping

```text
render(t) determinism    → RenderPlanner/Scene evaluation
lint/verify              → preflight + frame hash/diff
cut-aware motion blur    → 3D/2D motion pass (later)
adaptive sampling        → 3D ray samples (later)
stills/video same post   → RenderService request kind
worker autotune          → job scheduler / CPU-GPU planner
job protocol             → EngineService jobs
```

---

## 6. 洋子工作台OTA（local reference pack）

### What it contains

```text
directorStyleLibrary
  10 categories × 20 directors = 200 director packs
  200 palette.json
  200 video_prompts.md
  53 reference_director_manifest.json
  ~5,300 files / ~1 GB (mostly film stills)

知识库~MD压缩版
  ~13,272 Markdown files / ~10.5 GB
```

### Implementation ideas worth adopting

1. **Director style pack** as a reusable artifact:
   visual thesis, composition, camera, lighting, color, texture, editing,
   palette, negative constraints, reference stills, sources.
2. **Palette JSON is machine-usable**, not just a mood board.
3. **Category + director + shot** hierarchy gives a style router a real index.
4. **Reference stills are evidence**, but must carry source/license; do not
   redistribute copyrighted frames.
5. **Style prompt variants** (conversational/Midjourney/SD/video) are adapters over
   one style contract, not four separate truths.

### Do not copy

- 1 GB / 10 GB of reference assets into repo.
- Unlicensed film stills or knowledge-base text into a public release.
- Prompts as the only representation; need structured style contracts.

### UDE mapping

```text
director style pack  → knowledge/styles/directors
palette              → design tokens / color service
video prompts        → prompt adapters over StyleContract
reference stills     → external asset roots + provenance only
knowledge MD         → reference index, not bundled corpus
```

---

## 7. Cross-project conclusions

### 7.1 What they prove

```text
1. Recipe/card libraries beat one giant prompt.
2. Deterministic execution beats "generate and hope".
3. A checker (lint/verify/frame QA) is part of the product.
4. Design tokens + output adapters make one system serve many formats.
5. Jobs, revisions and editable handoff are required for production.
6. Style/voice assets need evidence and provenance.
```

### 7.2 Where UDE should be different

Most of these are **code/prompt/skill controlled** and each re-implements media
orchestration. UDE should keep the generic engine:

```text
typed design/scene IR
+ CPU RenderPlanner
+ one RenderGraph
+ reusable shot/style/effect assets
+ QA/benchmark
```

Skills and prompts select and parameterize; they do not own rendering.

## 8. Reference catalog (kept, not all active)

These tables are **reference forms**, not current commitments. Production workflows,
forms and content libraries stay here for later localization. Current engine work is
still §0.2/§0.3 and §A–H in the master backlog.

### A. Functional/technical contracts — **HOLD**

| id | item | source idea | maps to | status |
|---|---|---|---|---|
| A01 | `plan_hash` + `frame_hash` | deterministic render | RenderReport | HOLD |
| A02 | `render_verify` | Multiplane verify | QA | HOLD |
| A03 | preflight lint | Multiplane lint | design_qa | HOLD |
| A04 | `ShotRecipe` schema | video-shotcraft | ude-core / knowledge | HOLD |
| A05 | output profiles | guizang/EAC | RenderService | HOLD |
| A06 | job protocol | Multiplane/EAC | jobs | HOLD |
| A07 | asset provenance | EAC | asset registry | HOLD |
| A08 | design tokens + OKLCH/contrast | guizang | ude-core theme | HOLD |
| A09 | service benchmark | engineering | ude-service | HOLD |
| A10 | template/catalog schema | EAC/guizang | asset registry | HOLD |

Reason: these are functional techniques, but UDE's own render/service core is not
closed. Localize and integrate after B01–B05.

### B. Engine old debt — do first

| id | item | status |
|---|---|---|
| B01 | EngineService owns/adapters | PARTIAL |
| B02 | one 2D+3D RenderGraph | PARTIAL |
| B03 | filters/effects consume pass list | PARTIAL |
| B04 | one GPU submit/readback | PARTIAL |
| B05 | material PBR/HDRI | FAIL |
| B06 | mask editor | MISSING |
| B07 | DSH plugin panel | MISSING |
| B08 | skill runtime/compiler | MISSING |
| B09 | GPU effects/filters | PARTIAL |
| B10 | asset registry + job queue | PARTIAL |
| B11 | scene3d_layer_add via service | PARTIAL |
| B12 | material_compare fully in service | PARTIAL |

### C. Deferred product surface — keep for later

| id | item | source | dependency |
|---|---|---|---|
| C01 | cut-aware motion blur | Multiplane | RenderGraph |
| C02 | adaptive motion sampling | Multiplane | motion estimate |
| C03 | 3D card layer + DOF | Multiplane | 3D graph |
| C04 | color grading graph | EAC | GPU filter graph |
| C05 | editable handoff | EAC/video-shotcraft | ude-encode |
| C06 | Workbench timeline | video-shotcraft/EAC | plugin + clip model |
| C07 | template/design-system library | EAC/guizang | A10 + license |
| C08 | director style packs | 洋子 | skill/style layer |
| C09 | voice profile | guizang | skill/profile |
| C10 | Planner/Coder/Critic | Code2Video | skill runtime + QA |
| C11 | shot gallery | video-shotcraft | plugin |
| C12 | stock/media ingestion | EAC | asset service + license |

Policy:

```text
B first (engine closure)
A later (functional contracts; localize)
C last (product surface; localize content/workflows)
```

## 9. What not to import

```text
AGPL plugin code directly into UDE
Remotion / Manim / Playwright / Electron as core
arbitrary model-written code in production
prompt dumps without schema/tests
unlicensed stills/knowledge/template content
template count as a quality metric
```
