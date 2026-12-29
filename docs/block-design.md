# Subject allocation and execution scope

A block is the unit assigned to a designer. In the [Water-Life specification](agent-role-contract.md), this unit is a complete visual subject, which may occupy several layers and overlap other subjects. These scheduling rules describe an orchestration method. Setting a worker count alone does not start workers.

## 1. Roles

The PM translates requirements and accepts the design manifest. The Design Lead specifies relationships among subjects and prepares individual briefs. A Block Designer produces a scoped design and summary. The Executor compiles and runs authorized operations. An independent visual review can then evaluate the composite against the initial requirements.

## 2. Strategy A — single session

The Design Lead processes briefs in sequence within one session. After each brief, a summary carries the information needed for subsequent review. Earlier task details may influence later decisions unless the host resets or isolates context.

## 3. Strategy B — worker pool

The scheduler assigns each brief to one of `K` persistent workers. Each receives the applicable shared constraints and a single subject brief. Workers return design files and summaries. Work may proceed concurrently when all dependencies are satisfied.

The [role specification](agent-role-contract.md) fixes `K = 3` for its proposed configuration. The general DSH setting permits values from 2 to 6.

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

## 6. Role constraints under plan locking

```text
PM        only accepter; routes and accepts; no tool allowlist
Lead      writes design artifacts; cannot write live document
Block     writes only its own BlockDesign; cannot read siblings
Executor  compiles ExecutionRecipe; writes only while running that recipe
```

No recipe, no document mutation. No accepted manifest, no recipe run.


### 6.1 Intended tool visibility by role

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


### 6.2 Scope of execution adjustments

The executor may refine execution, but it may not change the block's structural
cardinality.

The following operations require authorization in the design. The Water-Life protocol reserves changes to design parameters for the original author.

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

## 7. Measuring context use

For each model request, record uncached input, cached input, output, and image usage according to the provider's accounting rules. Aggregate these observations by role and task. Report wall-clock time separately because worker requests can overlap.

Compare strategies on identical briefs, models, tool permissions, and rendering conditions. Include initial worker instructions, scheduling requests, review, retries, and file reads. Worker count alone cannot establish a cost ranking.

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

## 10. Canonical Split Strategy & DSH Role Enforcement

The canonical block workflow uses the **Split** strategy (`Block Designer → Block Executor`) with a `maxLayersPerBlock = 65` cap per block.

Role-scoped execution in DSH is enforced by two companion components:

- Lightweight native role presets under `agent/preset/ude-roles/`
- `@local/dsh-ude-scope-guard` (`agent/guard/scope-guard.mjs`)

> **Specification vs. empirical status:** Split was selected to preserve creative separation between design decisions and execution wiring, not because of a settled latency or token advantage. Reducing `Executor` tool/preset overhead remains ongoing engineering work rather than a settled benchmark win.
