# Block design: A/B strategies and role pipeline

> Status: design + Settings v0.1. The role pipeline is partially implemented;
> Settings stores the strategy and block limits. Execution uses `execution_recipe`.

## 1. Three fixed roles, transient block designers

```text
PM (main)
  translate requirements, route work, accept manifest; no tool allowlist

Design Lead (2号)
  design skills only; global architecture, BlockBrief[], summary-first review

Executor (1号)
  tool skills only; compile and run an ExecutionRecipe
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
ExecutionRecipe
DesignManifest
```

`design_block` writes these under `projects/<project>/artifacts/design/blocks/`:

```text
brief-<blockId>.json
design-<blockId>.json
summary-<blockId>.json
review-<blockId>.json
```

Roles:

```text
brief    main / design-lead
design   main / block-designer (scope: UDE_BLOCK_ID)
summary  main / block-designer (scope: UDE_BLOCK_ID)
review   main / design-lead
get      all roles (block-designer is scoped to its block)
list     all roles
```

A design write requires the brief to exist and its `briefHash` to match. A summary
requires the design and records its `designHash`. Review reads the summary first;
`requestDetail` records that detail was requested, and `decision=revision` requires
notes. The review never mutates the live document.

A `BlockBrief` must state:

```text
intent, bounds, tokens inherited, required elements, forbidden moves,
childrenAllowed, maxDepth, acceptance, density expectation
```

## 6. Hard gates (to implement)

```text
PM        only accepter; routes and accepts; no tool allowlist
Lead      writes design artifacts; cannot write live document
Block     writes only its own BlockDesign; cannot read siblings
Executor  compiles ExecutionRecipe; writes only while running that recipe
```

No recipe, no document mutation. No accepted manifest, no recipe run.


## 6.1 Tool surface by role (keep tools, restrict visibility)

Tools are not deleted. Each role sees a different subset; the backend keeps the
full tool library.

| role | sees | does not see |
|---|---|---|
| PM | manifest accept, route/plan, skill approval, jobs/agents, settings/assets management | layer/text/scene authoring, render/export, recipe execution |
| Design Lead | design_read/design_apply, BlockBrief/BlockDesign review, observation resources | live-document mutation, recipe execution, jobs |
| Block Designer | design_read (own block), design_apply (own block), design skill | siblings, live document, executor tools |
| Executor | execution_recipe compile/run, engine I/O/authoring, render/export, QA receipts | manifest accept, design review, skill approval |

Rules:

```text
PM manages; it does not design or execute.
Executor executes; it does not design, accept, or issue recipes to itself without design input.
Design Lead designs; it does not mutate the live document.
Block Designer receives only its brief and its own artifact scope.
```

`execution_recipe` is the executor's translation artifact:

```text
execution_recipe compile   design → steps[] (executor)
execution_recipe load      read recipes/<recipeId>.json
execution_recipe run       execute steps atomically
```

```json
{
  "recipeId": "hero-title-v1",
  "blockId": "hero-title",
  "manifestHash": "...",
  "steps": [
    { "tool": "text_add", "arguments": { "...": "..." } },
    { "tool": "layer_add", "arguments": { "...": "..." } }
  ],
  "checks": ["plannedLayerIds match", "no extra layers", "text overflow"]
}
```

There is no `allowedTools` list and no operation quota. The recipe is the
complete process; tools appear because the process needs them.

Compile binds the recipe to the accepted manifest:

```text
accepted manifest artifact exists
manifestHash matches (or is filled from the accepted artifact)
blockId is an accepted region (or "main")
step tools exist and are not control tools
expectedLayerIds is optional but checked after run
```

The engine validates the recipe before running: tools exist, parameters are
valid, dependencies are ordered, declared nodes are covered, no extra nodes,
block bounds hold, and structure cardinality is preserved. A post-run
`expectedLayerIds` mismatch rolls the run back.


## 6.2 Executor micro-adjustment contract

The executor may refine execution, but it may not change the block's structural
cardinality.

Allowed after materialization:

```text
position / size / rotation
fill / stroke / opacity
text content correction when it does not add/remove a run or layer
small alignment/spacing fixes inside the allocated block
layer order inside the block, when the block artifact allows it
```

Forbidden:

```text
add a layer that is not declared in BlockDesign
delete a declared layer
duplicate a layer
create/remove groups or precomps
change block bounds beyond declared overflow
change global tokens or manifest
move content into another block
```

Materialization is the exception: the executor may create exactly the layers
declared by `BlockDesign.nodes[]` with their stable ids. It may not create extra
decorative layers "while it is there".

Hard check after execution:

```text
plannedLayerIds == actualLayerIds
plannedLayerCount == actualLayerCount
no layer belongs to another block
block bounds/tokens unchanged
structureHash unchanged (micro-adjust only)
```

A micro-adjust batch that changes the layer-id set is rejected, not warned.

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
| execute plan | Executor | UDE tool skills | any tool the recipe needs |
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
