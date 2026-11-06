# UDE plan guard (preset-scoped)

`plan-guard.mjs` is a **preset plugin**, not a Host bundle. It must be mounted in
the UDE agent preset only; installing it at Host level would apply its policy to
every agent in the profile.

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

Add this row to the UDE preset's `plugins` list:

```yaml
- id: ude-plan-guard
  name: './plan-guard.mjs'
  config:
    planPath: '<explicit plan path>'; omit to use $DSH_PROFILE_DIR/ude-plan.json
    minMutationsBetweenPreviews: 3
    maxPreviews: 8
    maxFullPreviews: 3
```

Relative plugin paths in a preset are resolved against the installed preset
directory; the installation step must copy or rewrite this module like the
other local preset plugins.

Test without installing anything:

```bash
node agent/guard/test-plan-guard.mjs
```
