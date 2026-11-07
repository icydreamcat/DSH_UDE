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

## Visual concepts, not tile groups

Tile candidate groups were removed. They cut an eye across buckets and gave the
executor coordinates instead of meaning.

```text
PM/Lead writes VisualConcept[]:
  id, semantic, description, continuity, width, colorRole, zOrder, acceptance

Executor:
  reads the concept text
  opens reference/base crops
  draws continuous strokes with trace_brush
  reports per-concept

PM:
  reviews the final image and the concept checklist
```

Example concepts:

```text
eye-upper-lid   continuous, dark, tapered, no gaps
eye-lower-lid   continuous, thinner
apron-stitch    short evenly spaced stitches, low contrast
lace-scallop    repeated arcs, not a wavy polyline
gold-filigree   thin, continuous decorative line
```

`trace_brush { planId, conceptId, strokes[] }` writes native path strokes under
`concept/<id>`, one concept group. It does not accept tile group IDs.

## Rollback on rejection

`reference_trace` saves `before.json` (document + revision) before the run. On
`review rejected`, PM rollback checks `afterRevision`, restores the snapshot, and
commits a `trace_rejected_rollback` revision. A changed document refuses the
rollback instead of overwriting newer work.

Measured flow:

```text
run      7 layers, revision 1
reject   0 layers, revision 2
report   status=rejected, rolledBack=true
```

`reference_trace` owns its transaction; the generic dispatch auto-commit excludes
it so a run is exactly one revision.
