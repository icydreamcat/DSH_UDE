# Plan before mutate

> status: `published` · layer: `logic` · category: `process` · executable: `False`

## Thesis

A design agent must lock the structural plan before mutating and render only at explicit checkpoints.

## Rule

No document mutation before a locked plan. No full-resolution render after every edit. Plan once, batch the build, then verify at checkpoints.

## Plan artifact

The plan is a project/shot plan, not a fixed canvas template. Write it in the same shape the UDE design verbs consume:

```json
{
  "intent": "what the piece must accomplish",
  "format": {"width": 0, "height": 0, "frames": 0, "fps": "30/1"},
  "shots": [
    {
      "id": "shot-1",
      "start_frame": 0,
      "end_frame": 0,
      "background": "#...",
      "elements": []
    }
  ],
  "systems": {
    "grid": {},
    "type": {},
    "color": {}
  },
  "assets": [],
  "checkpoints": ["structure", "detail"],
  "acceptance": ["one focal point", "reading order", "no overflow"]
}
```

The numbers and shot count come from the brief, not from a template. The plan is a contract, not a wish list; change it explicitly when the direction changes.

## Batch build

1. Validate the plan against the available design verbs, document limits and assets.
2. Execute the mutation sequence as a batch without previews between individual edits.
3. Stop on a tool error; do not invent a fallback.
4. Save/autosave is not a render.

## Checkpoints

### C1 Structure

Use one low-resolution preview (`scale` 0.25–0.5) only after the batch is built.

Ask:

- Is this the requested artifact?
- Is the content actually present?
- Is the focal point unique?
- Does the reading order match the plan?
- Are the large relationships and layers correct?

Then read the report: canvas, layer count, bounds, overflow, missing assets.

Metrics do not overrule a visible structural failure.

### C2 Detail

Only after C1 passes, use one full-resolution preview for typography, colour, edges and small text.

### Local fixes

If only a local parameter is wrong, change it and re-render the smallest useful region or thumbnail. Return to C1 only when the structure changes.

## Failure language

```text
blocked: plan missing or not locked — write the project/shot plan
blocked: structural checkpoint failed — <visible mismatch>
checked: plan / batch / C1
not checked: full-resolution detail
next: revise plan and batch, then one C1 render
```

## Anti-patterns

- mutate → render → look → mutate (one edit at a time)
- full-resolution render after every small change
- a green report on the wrong object
- accepting metrics as proof of correctness
- changing the plan silently during execution
- reusing a previous project's plan as a universal template
