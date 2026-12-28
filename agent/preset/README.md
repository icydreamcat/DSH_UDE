# UDE agent preset for DSH

The [preset declaration](ude/cordis.patch.yml) registers `@local/dsh-ude-preset` under the identifier `ude`. It specifies the complete plugin list for the preset. The Host runs the [MCP client](../mcp/README.md), and the preset loads the policy and plan guard.

## Components

1. The persona defines the working language, evidence requirements, and order of operations.
2. The short operating policy is included in the persona. The [policy module](../policy/ude-policy.mjs) can supply a separate prompt section when required.
3. `customSkillDirs` resolves the profile's `ude-skills` directory. A local junction can point to `knowledge/skills` in the checkout.
4. The [plan guard](../guard/README.md) checks the configured plan and preview limits for UDE operations. Installing it at Host scope would affect other presets.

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
          # planPath: '<explicit plan path>'  # Default: $DSH_PROFILE_DIR/ude-plan.json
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
- A test brief can load a published logic package and render a preview through MCP. Verify profile and style selection when those packages are available in the configured index.
- The test output is checked as a whole frame **before** its metrics are
  trusted; a report with no errors cannot establish structural correctness.
- A mutation without a locked plan (`$DSH_PROFILE_DIR/ude-plan.json` or configured `planPath`) is rejected by `agent/guard`.
- The agent reports tool errors and distinguishes failed operations from completed ones.

Run these checks in a new UDE session. A successful call from a different preset cannot establish whether the UDE plan guard was loaded.
