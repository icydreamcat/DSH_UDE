# Hard workflows vs skills

> Core rule: if violating a mechanism must be impossible (or must fail), it is a
> **hard workflow** enforced by tools/engine. A skill only teaches judgement,
> decomposition and execution strategy inside that workflow.

## 1. Split

| concern | hard workflow (tool/engine) | skill (agent judgement) |
|---|---|---|
| design mode | state machine, allowed transitions, planLock | how to decompose and route work |
| manifest | schema/tree validation, merge, hash, acceptance | how to design global/regions, what to revise |
| recording | service state, source/audio validation, visible session, stop | when/how to record, which source is useful |
| skill approval | approval record/hash gate, no execution without it | how to curate, what risks to flag |
| performance | caps, backend availability, budget accounting | tradeoff choice within caps |
| assets | registry, type/license/hash, missing checks | classification and selection |
| AI generation | provider/job/budget/provenance | prompt and selection strategy |

A skill must not claim it can enforce a hard gate. A tool must not rely on a skill
being followed.

## 2. Rules mode pipeline (hard)

`designMode=rules` starts a persisted state machine:

```text
project_init
  → brief_ready
  → skills_assigned
  → global_arch_ready
  → regions_ready
  → manifest_merged
  → manifest_accepted
  → executing
  → review
  → final
```

Hard rules:

- `planLock=on` (default for rules/free; tool forces off) requires a global architecture and
  `manifest_accepted` before document mutation. This is the unified communication
  protocol: typed artifacts, batch entry, revision, acceptance, handoff.
- `planLock=off` is the explicit opt-out: the model calls tools one by one and uses
  ports on demand; no manifest handoff is required.
- Implemented: `architecture_required` follows `planLock`; `design_mode` defaults
  lock on; explicit `planLock=false` enables direct calls.
- The main producing agent is the only writer and the only accepter.
- Subagents return validated artifacts; they cannot mutate the document.
- Every transition is recorded with revision, actor, timestamp and artifact hash.
- `global_arch_ready` requires a `GlobalArchitecture` artifact.
- `regions_ready` requires every declared region to have a `RegionDesign`.
- `manifest_merged` requires a valid `DesignManifest` tree and deterministic hash.
- `manifest_accepted` binds a specific manifest version/hash; later changes reopen it.
- `RegionRevision` merges only that subtree; unchanged accepted regions keep their hash.
- A global token/contract change invalidates dependent regions explicitly, not silently.

Artifacts:

```text
ProjectBrief
SkillAssignment[]
GlobalArchitecture
RegionDesign[]
DesignManifest
RegionRevision
```

Tools/engine enforce the transition table and validation. Agents decide content.

## 2.1 Implemented tool slice

```text
design_mode                    get/set rules|free|tool + planLock
design_manifest status/get     inspect artifacts
design_manifest set_global     global architecture
design_manifest set_region     per-region design
design_manifest merge          root tree + duplicate/parent validation + hash
design_manifest revise_region  replace one region subtree only
design_manifest accept         main-session acceptance + accepted revision
execution_recipe compile       executor translates design into steps[]
execution_recipe load/run      load project recipe; run atomically
recipe gate                    executor mutations only while running a recipe; design roles read-only
document binding               accepted manifest hash/revision in document.extensions["ude.design_manifest"]
design_manifest load           main reads project artifact handoff
manifest persistence           projects/<project>/artifacts/design/manifest.json
manifest→document binding      accept writes hash/revision; invalidation removes it
UDE_AGENT_ROLE=subagent        live-document read-only; project artifacts writable; cannot accept

mutation gate                  planLock blocks layer/edit/undo/load until accepted
ude://session                  exposes designMode/planLock/manifest
```

Implemented:

```text
RegionRevision replaces only the named region subtree
other regions keep their content
manifest hash changes; acceptance reopens
acceptedRevision recorded
```

Implemented subagent boundary:

```text
UDE_AGENT_ROLE != main
  → doc_create/layer/edit/undo/load rejected (live document)
  → design_manifest set_global/set_region/merge allowed
  → artifacts written under projects/<project>/artifacts/design/manifest.json
  → design_manifest accept rejected
main
  → design_manifest load reads subagent artifacts
  → accept, then live-document writes
```

Pending:

```text
state transition timestamps/history
panel controls
```

## 3. Manifest tree

```text
DesignNode {
  id, parent, kind, bounds, tokens, assets, children[], qa
}
```

Validation:

```text
unique IDs
no orphan nodes
parent/child containment (or explicit overflow)
z-order from tree order
token inheritance legal
every region owned once
deterministic merge hash
```

## 4. Recording (hard)

- RecorderService owns the active recording and child process.
- Start validates source, audio, codec, fps, bitrate, output dir.
- Only one visible active recording.
- AI start/stop uses the same service; no hidden capture.
- Stop finalizes the file and returns path/metadata.
- Skill decides when recording is useful; engine decides whether it is allowed.

## 5. Skill approval (hard)

First slice:

```text
skill_approval list/approve/revoke/check
engine_apply.skill { id, version, hash }
approval store: cache/skill-approvals.json
resource: ude://skill-approvals
no matching id+version+hash → skill_not_approved (batch rejected)
```

The panel approval station will write the same store; until then this is a local
file/API gate, not a claim of user authentication.


```text
skill id + version + hash
  → official curator report OR user-local approval
  → approval record
  → execution gate
```

No approval record → no execution. Local skills are user-responsibility; official
curation is a separate trust domain.

## 6. Performance (hard caps)

- Canvas preset: 1080p / 4K; render scale is separate.
- Ray tracing intensity is a 0..1 blend ratio, not light strength.
- SPP and backend availability are validated by the engine.
- CPU core count applies to the worker pool; unsupported values fail/clamp visibly.
- Review/Final budgets are engine decisions; skills choose within them.

## 7. Asset intake (hard)

- Registry detects type/MIME, stores license/source/hash.
- Unknown types are indexed as `other`, not silently rejected.
- Missing/duplicate/unreadable assets are reported.
- Skills choose assets; registry enforces metadata.

## 8. AI generation (hard)

- Provider config in Host/credential store; no plaintext keys.
- Generation is a job with budget/timeout/cancel.
- Output enters asset registry with provenance.
- Skill writes prompts/selection; engine enforces job and provenance.

## 9. Acceptance

```text
attempted mutation before manifest accepted → rejected by tool
subagent tries to write → rejected
region revision changes sibling → rejected
recording starts without explicit source → rejected
unapproved local skill executes → rejected
skill claims it enforces a gate → rejected in review
```
