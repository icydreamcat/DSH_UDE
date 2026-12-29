# Design orchestration modes

> Status: unified 3-mode architecture (`simple`, `pro`, `free`). Legacy `rules` normalizes to `simple`, and legacy `tool` normalizes to `pro`. Hard gates live in
> [hard-workflows.md](hard-workflows.md); block strategy in
> [block-design.md](block-design.md). Modes are host/skill orchestration, not
> renderer features.

## 1. Mode model

```text
designMode: simple | pro | free
planLock:   on | off        (write policy, independent from designMode)
```

Defaults:

```text
simple  planLock=on    DSH zero-idle lazy boot via ude-pm; orchestrates Water-Life roles on demand
pro     planLock=on    UDE Studio centralized launch & reply; bare ude.exe / ude studio auto-opens Studio
free    planLock=on    single model session, region-scoped tool/skill assembly
```

In `simple` mode, DSH starts with zero idle `ude.exe` processes. When a requirement arrives, `ude-pm` calls `POST http://127.0.0.1:43117/control-plane/ensure` to lazily spawn `ude serve`, syncs shared settings, and dispatches Water-Life roles (`ude-lead`, `ude-block-designer`, `ude-block-executor`, `ude-reviewer`, `ude-specialist`).

In `pro` mode, bare `ude.exe` or `ude studio` starts the Control Plane and opens UDE Studio (`http://127.0.0.1:43120/studio`) for centralized orchestration, cross-harness dispatch, and direct reply.

`planLock` is a **communication/execution protocol**, not a safety afterthought:

```text
on   → typed design artifact, unified entry, batch, revision, acceptance,
       handoff between roles, engine-executable

off  → model calls tools one by one, using ports on demand,
       no manifest handoff / unified batch
```

Either mode can opt out of lock. There is no `superagent` mode: **Rules is the
local superagent** (PM, Design Lead, Block Designer, Executor). Settings stores
the defaults; the live state is exposed by `ude://session`.

## Tool mode (first slice)

`tool` is the third mode for external software/AI:

```text
rules  local multi-role design pipeline
free   one model session, on-demand tool/skill ports
tool   no implicit LLM decision; direct structured calls
```

Implemented now:

```text
design_mode accepts tool
tool forces planLock=false
doc/layer tools work without manifest
panel exposes tool option
panel auto-disables planLock in tool mode
```

Still R11-4 follow-up:

```text
capability manifest / HTTP-JSON-RPC / SDK examples
session vs stateless contract
external integration tests
```

## 2. Multi-role pipeline (`simple` / `pro`)

```text
PM
  translate requirements, route, accept manifest; no tool allowlist
Design Lead
  design skills only; global architecture, BlockBrief[], summary-first review
Block Designer
  one BlockBrief only; no siblings; design artifact only
Executor
  tool skills only; compiles and runs an ExecutionRecipe
```

The design lead may use:

```text
A  one-session block isolation (default, small tasks)
B  persistent block-designer pool (large tasks)
```

See [block-design.md](block-design.md) for A/B, artifacts, and cost.

### 2.1 Required artifacts

```text
ProjectBrief
RoutePlan
SkillAssignment[]
GlobalArchitecture
BlockBrief[]
BlockDesign[]
BlockSummary[]
DesignReview
DesignManifest
ExecutionRecipe
```

### 2.2 Hierarchy

`DesignManifest` is a tree:

```text
DesignNode {
  id, parent, kind, bounds, tokens, assets, children[], qa
}
```

Rules:

- every region has exactly one owner;
- child bounds stay inside parent bounds, or declare overflow;
- z-order derives from tree order;
- tokens inherit parent → child;
- merge is deterministic and produces a `plan_hash`;
- no duplicate IDs, no orphan nodes;
- validation runs before `design_apply`.

### 2.3 Writer boundary

```text
PM        only accepter; routes; no tool allowlist
Lead      writes design artifacts; no live document
Block     writes its own BlockDesign; no live document
Executor  writes live document only while running an ExecutionRecipe
```

## 3. Free mode = one session, region-scoped assembly

```text
one model session
  owns the tool/skill ports
  writes the architecture itself
  loads skills by region and need
  designs and executes
```

Free mode is **not** a global dump of every skill and tool, and not name-based
matching. The catalog is already partitioned into regions:

```text
management   routing, acceptance, recipes, jobs, skill approval
design       hierarchy, typography, composition, style, block design
execution    UDE authoring tools, render/export, scene/material operations
observation  frames, selection, diff, diagnostics
assets       icons, materials, audio, fonts, templates
qa           checks, anchors, visual acceptance
```

A free-mode session sees the ports but loads only the region it is using:

```text
read the region manifest
→ request the skill/port subset
→ load on demand
→ unload/replace when the region changes
```

This keeps the single-session model flexible without mixing all skills together
or letting it collide by skill name.

### 3.1 Workflow ports

Free mode exposes stable ports for external composition:

```text
engine operation port      typed document/scene commands
observation port           state/selection/frame/diff resources
skill-region port          region-scoped skill manifests
workflow port              ordered operations + checkpoints
artifact port              project files and receipts
```

External users can compose their own workflows through these ports. With
`planLock=on` the same hard protocol applies: architecture, unified batch,
manifest acceptance, ExecutionRecipe, skill approval. With `planLock=off` they
call tools directly and use ports on demand; manifest handoff is not required.

### 3.2 Free mode rules

- One session manages the composition; it does not preload all skills.
- Skills are selected by **region + need**, never by fuzzy name alone.
- Default `planLock=on`: architecture + unified batch + manifest acceptance.
- `planLock=off`: direct sequential tool calls, on-demand ports, no manifest
  handoff. This is the explicit opt-out.
- Preview/QA still required; no silent final.
- External workflows use ports, not direct engine internals.

## 4. Manifest acceptance and region revisions

- The **PM / main producing agent** accepts the merged manifest.
- A region can be revised independently: produce `RegionRevision`, validate against
  its parent/contracts, merge only the changed subtree.
- Accepted regions stay accepted unless global architecture/tokens invalidate them.
- Every merge/revision produces a new manifest version + `plan_hash`.

```text
DesignManifest { version, root, acceptedBy, acceptedAt, planHash }
RegionRevision { regionId, baseVersion, node, reason }
```

## 5. State machine

```text
draft
  → brief_ready
  → skills_assigned
  → global_arch_ready
  → regions_ready
  → blocks_ready
  → manifest_merged
  → manifest_accepted (planLock may open)
  → executing
  → review
  → final
```

Failure keeps the last accepted manifest and returns a structured error.

## 6. Acceptance

```text
rules:
  global + regions + block artifacts + merged manifest
  hierarchy validates
  merge deterministic
  PM accepts
  executor has an ExecutionRecipe
  no live-document write by Lead/Block

free:
  one session
  architecture exists
  skills loaded by region/need
  no full skill preload
  preview/QA applied

both:
  no dsh-superagent dependency
  no name-based global skill matching
```

## 7. Non-goals

```text
no superagent mode / external PM adapter
no orchestration inside renderer/GPU
no automatic trust of generated skills
no parallel document writers
no mode that skips validation/QA
no global skill dump in free mode
```
