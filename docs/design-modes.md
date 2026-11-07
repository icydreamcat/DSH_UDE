# Design orchestration modes

> Status: requirements captured; hard gates in [hard-workflows.md](hard-workflows.md);
> implementation pending. Modes are **host/skill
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
design mode. Settings stores the defaults; the running session exposes the live
mode/policy via `ude://session`.

## 2. Rule mode

> The design subagent may use strategy A (one session, default) or B (persistent
> block pool). See [block-design.md](block-design.md). The PM remains the only
> accepter and grants execution to the executor.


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
main agent writes the architecture itself, then designs and executes
```

- **All modes require an architecture artifact before mutation.** Free mode may be
  a lightweight architecture authored by the main agent; it cannot skip explaining
  what it is about to build.
- No separate architecture subagent.
- `planLock=off` by default, but the architecture-required gate still applies.
- Preview/QA still required; no silent final.
- Good for small edits/one-off layouts; not for large multi-region designs.

## 4. SuperAgent mode (experimental)

```text
dsh-superagent project manager
  ├─ skill arrangement agent
  ├─ requirements breakdown agent
  ├─ design architecture agent
  └─ design execution agent
```

Status: **experimental spike only**. `dsh-superagent` is a new DeepSeek technology;
currently **DeepSeek-only**. Run it in the isolated experiments area before a
production adapter. Configuration (provider/model/route/credentials/roles and
availability) is tracked as D23 and is not wired yet.

- Integration is an **adapter**, not a hard dependency.
- If `dsh-superagent` is unavailable, the mode is disabled with a clear reason.
- Do not enable it in production/panel until the experiment reports its API,
  lifecycle, failure modes, and write/lease behavior.
- Project manager owns global state/lease; execution agent writes through the same
  `EngineService`; no second document store.
- Four roles may be separate agents/sessions, but writes remain lease-serialized.
- Status is readable from resources; Settings only stores the default/availability.

## 5. Manifest acceptance and region revisions

- The **main producing agent** accepts the merged manifest. It owns final design
  responsibility and is the only writer.
- A region can be revised independently: produce `RegionRevision` for that node,
  validate it against its parent/contracts, then merge only the changed subtree.
- Accepted regions stay accepted unless the global architecture/tokens invalidate
  them explicitly.
- Every merge/revision produces a new manifest version + `plan_hash`; resources
  expose accepted version and dirty regions.
- Revision of a child cannot silently change sibling regions or global tokens.

```text
DesignManifest { version, root, acceptedBy, acceptedAt, planHash }
RegionRevision { regionId, baseVersion, node, reason }
```

## 6. State machine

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

## 7. Acceptance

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
  experiment report exists
  adapter reports available/roles/status
  unavailable mode cannot be selected silently
  lease prevents concurrent writes
  manifest/revision readable from resources
```

## 8. Non-goals

```text
no orchestration inside renderer/GPU
no automatic trust of generated skills
no parallel document writers
no mode that skips validation/QA
no hard dependency on dsh-superagent for rules/free
```
