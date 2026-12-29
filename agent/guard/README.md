# UDE plan guard (preset-scoped)

[plan-guard.mjs](plan-guard.mjs) applies request checks within the UDE preset. Installing it at Host scope would extend the same policy to every agent in the profile.

It consumes the preset-scope services:

```text
tools
systemPrompt
```

and enforces:

- a locked plan (default `$DSH_PROFILE_DIR/ude-plan.json`) before `mcp__ude__*` mutation/render;
- a minimum batch size before a preview;
- preview/full-resolution budgets;
- a structural checkpoint before final export.

The UDE preset imports this module as a package dependency:

```yaml
- id: ude-plan-guard
  name: '@local/dsh-ude-plan-guard'
  config:
    # planPath: '<explicit plan path>'  # Default: $DSH_PROFILE_DIR/ude-plan.json
    minMutationsBetweenPreviews: 3
    maxPreviews: 8
    maxFullPreviews: 3
```

With a `link:` profile install, DSH 0.4 resolves this package from the linked
preset's checkout. Install the preset's declared dependency before reloading:

```bash
pnpm --dir agent/preset/ude install --ignore-scripts
```

A `file:` bundle installation installs the dependency automatically. A failed
mount appears in the Agent preset roster as
`ude-plan-guard (@local/dsh-ude-plan-guard): never started`.

The following test uses Node.js without a DSH installation.

```bash
node agent/guard/test-plan-guard.mjs
```


## Role/scope guard

[scope-guard.mjs](scope-guard.mjs) enforces per-role boundaries for the Water-Life presets (`block-designer`, `block-executor`, `lead`, `reviewer`, `pm`), including shell denial, sibling `block-*` filesystem isolation, and `maxLayersPerBlock` enforcement.

```bash
node agent/guard/test-scope-guard.mjs
```
