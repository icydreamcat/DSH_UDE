# Rules mode pipeline

> Hard pipeline. This skill governs agent behavior inside it; it does not enforce it.

## Hard gate

- `designMode=rules` and `planLock=on` until `manifest_accepted`.
- Document mutations before acceptance are rejected by the tool.
- Subagents produce artifacts only; the main producing agent is the only writer/accepter.
- Every transition records revision, actor and artifact hash.

## Sequence

1. **Brief** — produce `ProjectBrief`: goal, audience, constraints, deliverables, references, budget.
2. **Skills** — route to `requirements-skill-routing`; produce `SkillAssignment[]`.
3. **Global** — produce `GlobalArchitecture`: canvas, sections, hierarchy, regions, tokens, asset plan.
4. **Regions** — produce `RegionDesign` for every declared region; no orphan region.
5. **Merge** — build `DesignManifest`; validate IDs, containment, z-order, token inheritance, coverage; compute deterministic hash.
6. **Accept** — main producing agent accepts a specific manifest version/hash.
7. **Execute** — only now may the main agent mutate; one batch, checkpoints from plan-before-mutate.
8. **Review/Final** — explicit review stage, then final.

## Hierarchical design

Do not design the whole artifact in one pass. The hard sequence is:

```text
global frame → per-region detail → merged manifest
```

A region is a node with bounds, tokens, assets, children and QA. A child may
override tokens only where allowed; overflow must be declared. Region revisions
replace only that subtree; unchanged accepted siblings keep their hash.

## Failure language

```text
blocked: manifest not accepted — no mutation
blocked: region missing — <region id>
blocked: invalid tree — <node id / reason>
checked: global + regions + merged manifest
next: accept version/hash or revise one region
```

## Anti-patterns

- asking one agent to design the whole canvas in one shot
- accepting a manifest without region coverage
- subagent writing layers
- silently changing global tokens after acceptance
- re-merging all regions when one region changed
