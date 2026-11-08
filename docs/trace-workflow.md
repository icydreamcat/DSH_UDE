# Trace workflow: PM → Lead → Executor → PM acceptance

Trace is no longer an executor free-for-all. The parameter surface is owned by a
TracePlan; the executor only runs an approved plan.

## Flow

```text
1. PM
   trace_task { action: "brief", traceId, brief }
   TraceBrief: reference, purpose, fidelity, budgets, acceptance

2. Design Lead
   trace_task { action: "plan", traceId, plan }
   TracePlan: base params, detail ROI policy, lineart policy, order

3. PM
   trace_task { action: "approve", traceId }
   plan.json approved=true

4. Executor
   reference_trace { action: "run", planId }
   ignores direct parameters; reads plan.json
   writes report.json (status=pending_review)

5. PM
   trace_task { action: "review", traceId, decision, notes }
   decision=accepted|rejected
   report.json status updated
```

Artifacts:

```text
projects/<project>/artifacts/trace/<traceId>/
  brief.json
  plan.json
  report.json
  review.json
```

## Hard gates

```text
reference_trace without planId        rejected
plan not approved                     rejected
executor writing plan/brief/review    rejected
executor trace_task visible           no
PM acceptance without report          rejected
rejected review requires notes
```

## Roles

```text
PM        brief, approve, review
Lead      plan
Executor  reference_trace(planId)
```

`trace_task` is a management tool: hidden from the executor's tool list.
An executor may run `reference_trace` directly with a planId without an
execution recipe; the approved plan is the authorization.

## Acceptance data

`report.json` includes:

```text
planId
engine
layerCount
basePaths / detailPaths
metrics
cost { baseMs, detail{rois,paths}, lineart, totalMs }
status
```

PM reviews this summary, not the live document. A negative stage is rejected and
the plan is changed before another run.

## Anchor → refine → color

The mechanical line pass is not the final line art. It is a scaffold with one
layer per stroke.

```text
1. trace_anchor
   mechanical line layers, noisy allowed
   anchor.json: strokeId, layerId, bbox per stroke

2. PM / Lead
   read reference + anchor + concepts
   decide which strokes are eye / hair / seam / noise

3. trace_refine
   operations on strokeIds:
     delete
     replace
     merge
     keep
   refined curves are new native path layers

4. color
   the base trace already carries color; no separate trace_color pass
   the refined lines sit above the base families
```

The anchor gives spatial priors and layer separation. The model gives semantics
and continuity. Color is last, using the refined line art as boundary.

Measured smoke test:

```text
anchor   120 strokes, revision 1
refine   delete 1 + merge 2 → 1 refined curve, revision 2
color    125 layers, revision 3
```

Visual concepts are still PM-generated per task; anchor stroke ids are the
spatial vocabulary, concept text is the semantic vocabulary.

## One entry, three modes

`reference_trace { mode }` is the only trace entry:

```text
fast        base + detail only; default
line        base + anchor scaffold; executor refines by strokeId
handdrawn   full hand-drawn pipeline; alias full kept for compatibility
```

The PM-facing name for the whole staged pipeline is **手绘流程 /
Hand-drawn pipeline**; see [hand-drawn.md](hand-drawn.md).

`fast` never auto-applies raw line art. `line/full` never auto-applies noisy
final lines either; they return an anchor scaffold. `trace_anchor` remains a
low-level tool for explicit anchor regeneration.

`trace_color` was removed as a separate stage: the base trace already produces
the color families, and a second color pass was redundant.

## PM analysis before plan

`trace_task plan` is refused until `trace_task concepts` exists. The PM must
inspect the reference and name what is actually there; the Design Lead cannot
plan against an empty or pre-baked concept list.

## Anchor observation pool

`trace_pool` pages the mechanical anchor so neither context nor GPU receives the
whole batch:

```text
open   → tiles + cursor
next   → 4 tiles, reference | anchor overlay
apply  → trace_refine for this page
status → cursor / applied
```

The pool is backed by `anchor.json`; it is a paged view, not a second copy of the
truth. A page that is not applied is not silently dropped: status exposes the
cursor and last page.

## Rollback on rejection

`reference_trace` saves `before.json` (document + revision) before the run.
The first `trace_brush` saves `before_lines.json` at the base revision. On
`review rejected`, PM rollback checks `afterRevision` and restores the latest
stage snapshot: `before_lines.json` if brush ran, otherwise `before.json`. A
changed document refuses the rollback instead of overwriting newer work.

Measured flow:

```text
run      7 layers, revision 1
brush    8 layers, revision 2
reject   7 layers, revision 3
report   status=rejected, rolledBack=true
```

`reference_trace` owns its transaction; the generic dispatch auto-commit excludes
it so a run is exactly one revision.
