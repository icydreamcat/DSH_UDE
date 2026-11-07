# Block design: A/B strategies and role pipeline

> Status: design + Settings v0.1. The role pipeline and execution grant are not
> implemented yet. Settings already stores the strategy and block limits.

## 1. Three fixed roles, transient block designers

```text
PM (main)
  translate requirements, route work, accept manifest, issue execution grant

Design Lead (2号)
  design skills only; global architecture, BlockBrief[], summary-first review

Executor (1号)
  tool skills only; execute an accepted manifest under an execution grant
```

Transient:

```text
Block Designer
  one BlockBrief only; no sibling designs; no live-document access
```

All fixed roles use the same model for portability.

## 2. Strategy A — Lead single session (default)

```text
2号 loads design skills once
  → global architecture
  → BlockBrief[]
  → isolate one block at a time in its own session context
  → BlockDesign summary
  → discard task-specific detail
  → next block
  → review summaries
```

Best for:

```text
small/medium tasks
one coherent visual system
skill cache reuse
```

Risks:

```text
parent design visible in context → child block may slack
context grows with each block
no hard context isolation unless DSH supports reset/scope
```

Hard limits still apply:

```text
blockMaxDepth (default 3)
blockMaxWidth (default 5)
```

## 3. Strategy B — persistent block pool (large tasks)

```text
PM routes BlockBriefs from 2号
  → K persistent Block Designers (default 3)
  → each gets only its brief
  → returns BlockDesign + Summary
  → task context cleared
  → next brief
2号 reviews summaries; asks for detail only when a summary flags a problem
PM merges and accepts
```

Best for:

```text
large multi-region work
strict isolation
parallelizable independent blocks (still sequential by default)
```

Costs:

```text
K skill prefixes stay warm
K idle contexts
one extra scheduler hop
```

## 4. Isolation contract

Block Designer may receive:

```text
block id, bounds, parent tokens, intent, required/forbidden, acceptance
```

It must not receive:

```text
sibling block designs
full global layout
previous block's visual details
executor/tool recipes
```

Design Lead review is summary-first:

```text
summary = block id + hierarchy + relations + density + tokens + QA flags
detail requested only for conflicts, missing coverage, token drift, density failure
```

## 5. Artifacts

```text
RequirementSpec
RoutePlan
GlobalArchitecture
BlockBrief[]
BlockDesign[]
BlockSummary[]
DesignReview
ExecutionGrant
DesignManifest
```

A `BlockBrief` must state:

```text
intent, bounds, tokens inherited, required elements, forbidden moves,
childrenAllowed, maxDepth, acceptance, density expectation
```

## 6. Hard gates (to implement)

```text
PM        only accepter; issues execution grant
Lead      writes design artifacts; cannot write live document
Block     writes only its own BlockDesign; cannot read siblings
Executor  writes live document only with accepted manifest + grant
```

No grant, no document mutation. No accepted manifest, no grant.

## 7. Cost model (tokens, same model)

```text
fixed ≈ PM + Lead + K*Block + Executor
marginal ≈ Σ(BlockBrief + BlockDesign + Summary) + review + execution + images
```

Illustrative, 8 blocks, K=3:

| strategy | fixed | per-block | total (rough) |
|---|---|---|---|
| A single session | ~20k | ~5.3k × 8 | ~78k |
| B pool K=3 | ~44k | ~5.3k × 8 | ~106k |
| fresh agent per block | ~64k + | ~5.3k × 8 | ~126k |

A is cheapest but has contamination risk; B costs about 15–20% more than fresh
agents but saves skill reloads and gives isolation; fresh-per-block is the most
expensive.

## 8. Routing table

| task | role | skills | tools |
|---|---|---|---|
| requirement translation | PM | requirements/routing | none |
| global architecture | Lead | architecture | none |
| block design | Block | design detail | none |
| summary review | Lead | design review | none |
| execute plan | Executor | UDE tool skills | grant list only |
| accept manifest | PM | acceptance | design_manifest |

PM may override the table when it has a concrete reason; it must record the reason.

## 9. Defaults

```text
blockStrategy = single (A)
blockWorkers = 3
blockMaxDepth = 3
blockMaxWidth = 5
review = summary first, detail on flag
```

The user can switch to B for a large or conflict-heavy task. Settings are
profile-level; save and restart to apply.
