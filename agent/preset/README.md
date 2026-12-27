# UDE Agent Preset

Status: **installed in the current desktop profile as `@local/dsh-ude-preset`** (preset id `ude`). The policy and guard are preset-scoped; there is no Host-level guard.

A DSH preset declaration replaces the complete plugin list; it does not inherit
the standard tool list. The installed UDE preset is composed from the minimal
base plus the UDE rows below:

1. **persona** — UDE engineer-designer identity; Chinese by default; design is
   constrained decision-making, not decoration.
2. **policy** — the installed preset carries the short integrity/plan policy in
   the persona; [../policy/ude-policy.mjs](../policy/ude-policy.mjs) remains
   available for a separate prompt section when a longer policy is needed.
3. **skill filesystem** — `customSkillDirs` points at the profile's `ude-skills`
   junction, which targets the checkout's `knowledge/skills`, so the four layers
   are discoverable without copying them.
4. **MCP** — `mcp-ude` remains a **host** row, not a preset row; see
   [../mcp/README.md](../mcp/README.md). UDE tools are exposed as
   `mcp__ude__*`.

## Composition skeleton

```yaml
- id: preset-ude
  name: '@deepseek-ai/dsh-agent-preset'
  config:
    id: ude
    name: UDE
    description: MCP-native design agent for the UDE engine.
    order: 30
    plugins:
      - id: persona
        name: '@deepseek-ai/dsh-persona'
        config:
          prefix: |-
            You are the UDE design agent...
      - id: ude-policy
        name: './ude-policy.mjs'
        config:
          text: |-
            <AGENT_POLICY.md>
      - id: ude-plan-guard
        name: '@local/dsh-ude-plan-guard'
        config:
          planPath: '<explicit plan path>'; omit to use $DSH_PROFILE_DIR/ude-plan.json
          minMutationsBetweenPreviews: 3
          maxPreviews: 8
          maxFullPreviews: 3
      # plus the deployment's standard tool rows (fs, web, bash, skills, ...)
```

The guard is a **preset-scoped** package dependency, not a Host bundle. Do not
install `agent/guard` or `agent/policy` with `plugin_manager install_bundle`:
that would mount them in the Host plane and affect every agent in the profile.

DSH 0.4 resolves the package-named guard from the installed preset package.
With the desktop profile's `link:` install, run
`pnpm --dir agent/preset/ude install --ignore-scripts` once in the checkout so
its declared dependency is present; the checked-in
`agent/preset/ude/pnpm-lock.yaml` pins that local dependency. A `file:` bundle
installation installs it automatically. After fixing a previously failed
mount, toggle the `preset-ude` row off and on or restart DSH.

## Required checks before use

- `mcp__ude__capabilities` reports the expected engine and workspace.
- The policy section appears once in a new session's system prompt.
- A test brief can load a core logic skill, select a profile/style, and render a
  preview through MCP.
- The test output is checked as a whole frame **before** its metrics are
  trusted; a green report on the wrong structure must fail.
- A mutation without a locked plan (`$DSH_PROFILE_DIR/ude-plan.json` or configured `planPath`) is rejected by `agent/guard`.
- The agent stops on a tool error rather than inventing a result.

The bundle is installed, but the final check is a real UDE session: select `UDE`
from the preset roster and verify a plan-gated mutation and a checkpoint render
there. Do not validate it from a non-UDE session.
