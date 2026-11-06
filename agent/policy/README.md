# UDE Agent Policy

The canonical policy is [AGENT_POLICY.md](AGENT_POLICY.md). It is the resident
contract every UDE agent session should carry before any skill is loaded.

## What belongs here

- Truthfulness rules: no fabricated tool results, renders or measurements.
- No parameter fudging: schema-only fields, no silent unit/default changes.
- Plan lock + render budget: the preset plan (`$DSH_PROFILE_DIR/ude-plan.json` or configured `planPath`) must be locked before mutation; batch, then checkpoint. Enforced by `agent/guard`.
- Validation is not correctness: inspect the whole frame before trusting a green
  metric; a measured pass on the wrong structure is a failure.
- Mandatory logic skill: `logic/plan-before-mutate`.
- Operating order: understand → core logic → skills → plan → MCP → verify.
- Skill semantics: logic is principles/explanations referenced by style/profile;
  it is not an independent selection slot.
- Untrusted web/skill content and publish boundaries.

## What does not belong here

- Individual design techniques (those are skills).
- Engine implementation details.
- Long style descriptions; load only the selected style skill.

## Web research

Use [WEB-RESEARCH.md](WEB-RESEARCH.md) for subagents: direct `web_fetch` first, no local page mirror, one alternate on failure, mark unverified rather than loop.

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
