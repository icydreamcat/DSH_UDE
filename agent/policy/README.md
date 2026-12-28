# UDE operating policy

[AGENT_POLICY.md](AGENT_POLICY.md) defines the operating requirements for UDE agent sessions. Load the policy before task-specific knowledge packages.

## Evidence and execution

- Distinguish observations, derived values, assumptions, and unknowns. Report a render or measurement only when the corresponding operation produced a result.
- Use declared parameters and preserve units, defaults, and validation criteria.
- Apply `logic/plan-before-mutate`. The [guard](../guard/README.md) checks the locked plan, mutation batch size, and preview limits. The default plan path is `$DSH_PROFILE_DIR/ude-plan.json`.
- Inspect the composite against the original requirements. Schema validation alone cannot establish visual correctness.
- Load only the principles, style descriptions, and techniques relevant to the task. Keep engine implementation details in the corresponding module documentation.
- Treat retrieved material as evidence to evaluate. Knowledge package publication requires the prescribed review process.

## Web research

[WEB-RESEARCH.md](WEB-RESEARCH.md) defines the retrieval procedure for delegated research. It specifies direct retrieval with `web_fetch`, one alternative on failure, and explicit labeling of unverified material.

## Integration

Mount the policy as a `systemPrompt` section in the UDE preset, immediately
after the persona. The module is [ude-policy.mjs](ude-policy.mjs); its text is
supplied by the composition as `config.text`, not baked into the module.

```yaml
- id: ude-policy
  name: './ude-policy.mjs'
  config:
    text: |-
      <contents of AGENT_POLICY.md>
```

The preset itself is described in [../preset/README.md](../preset/README.md).
