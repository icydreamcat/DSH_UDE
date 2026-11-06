# Design orchestration modes

> Status: requirements captured; implementation pending. Modes are **host/skill
> orchestration**, not renderer features. The engine exposes capabilities/contracts;
> it does not decide which agent runs.

## 1. Mode model

```text
designMode: rules | free | superagent
planLock:   on | off        (write policy, independent from designMode)
```

Defaults:

```text
rules       planLock=on    until merged design manifest is accepted
free        planLock=off   direct mutations allowed
superagent planLock=on    until SuperAgent execution plan is accepted
```

`planLock` is the existing plan/free guard, renamed so it is not confused with the
design mode. The panel must show both: design mode + write policy.

## 2. Rule mode

```text
main agent
  ├─ subagent 1: requirements breakdown + skill assignment
  └─ subagent 2: architecture
       1. global architecture
       2. per-region detailed architecture
       3. merge into one design manifest
main agent executes the merged manifest
```

Why:

```text
one-shot full design → low complexity
global frame → region details → merge → higher quality
```

Required artifacts:

```text
ProjectBrief
SkillAssignment[]
GlobalArchitecture
RegionDesign[]
DesignManifest
```

### 2.1 Design hierarchy

`DesignManifest` is a tree, not a flat layer list:

```text
DesignNode {
  id,
  parent,
  kind: frame | section | region | component | layer-group,
  bounds,
  tokens,
  assets,
  children[],
  qa
}
```

Rules:

- every region has exactly one owner node;
- child bounds stay inside parent bounds (or explicitly declare overflow);
- z-order derives from tree order;
- tokens inherit parent → child, child may override;
- merge is deterministic and produces a `plan_hash`;
- no duplicate node IDs, no orphan nodes;
- validation runs before `design_apply`.

### 2.2 Subagent contracts

```text
requirements-skill agent:
  input: user brief + project constraints + skill catalog
  output: ProjectBrief + SkillAssignment[] (validated JSON)
  cannot mutate document

architecture agent:
  input: ProjectBrief + SkillAssignment[] + references
  output: GlobalArchitecture + RegionDesign[] + DesignManifest
  cannot mutate document

main agent:
  owns merge acceptance + document mutations
```

Subagents are read-only producers. Only the main agent writes, and only after the
manifest validates. This prevents parallel writes and inconsistent regions.

## 3. Free mode

```text
main agent
  └─ subagent 1: requirements breakdown + skill assignment
main agent designs and executes directly
```

- No architecture subagent.
- `planLock=off` by default.
- Preview/QA still required; no silent final.
- Good for small edits/one-off layouts; not for large multi-region designs.

## 4. SuperAgent mode

```text
dsh-superagent project manager
  ├─ skill arrangement agent
  ├─ requirements breakdown agent
  ├─ design architecture agent
  └─ design execution agent
```

- Integration is an **adapter**, not a hard dependency.
- If `dsh-superagent` is unavailable, the mode is disabled with a clear reason.
- Project manager owns global state/lease; execution agent writes through the same
  `EngineService`; no second document store.
- Four roles may be separate agents/sessions, but writes remain lease-serialized.
- The panel shows PM status, four role statuses, current manifest, revision, jobs.

## 5. State machine

```text
draft
  → brief_ready
  → skills_assigned
  → global_arch_ready
  → regions_ready
  → manifest_merged
  → manifest_accepted (planLock may open)
  → executing
  → review
  → final
```

Failure at any stage returns a structured error and keeps the last accepted manifest.

## 6. Acceptance

```text
rules:
  global + every region + merged manifest exist
  hierarchy validates
  merge deterministic
  main agent only writer

free:
  one requirements/skill subagent
  main writes with planLock off
  preview/QA still applied

superagent:
  adapter reports available/roles/status
  unavailable mode cannot be selected silently
  lease prevents concurrent writes
  manifest/revision visible in panel
```

## 7. Non-goals

```text
no orchestration inside renderer/GPU
no automatic trust of generated skills
no parallel document writers
no mode that skips validation/QA
no hard dependency on dsh-superagent for rules/free
```
