# UDE DSH compatibility

## Current target

```text
DSH 0.3.0-rc.1
UDE engine 0.8.462
```

`@local/ude-settings`, `@local/dsh-ude-preset`, and
`@local/dsh-ude-plan-guard` declare:

```json
{ "engines": { "dsh": "^0.3.0-rc.1" } }
```

## MCP configuration

The shared profile row uses only fields supported by the current client:

```text
serverName, transport, command, args, cwd, env,
failOnStartupError, startupTimeoutMs, toolCallTimeoutMs, reconnect
```

`toolLoading` is omitted; the current 0.3 default is `eager`. Add
`toolLoading: on-demand` only if a deployment deliberately wants lazy tool
discovery.

The UDE engine is a standalone stdio MCP server. It supports protocol versions
`2024-11-05`, `2025-06-18`, and `2026-07-28`; the running DSH uses the modern
handshake.

## Settings and guard surface

```text
ctx.locale.bind/register
ctx.slots.inject('settings.section')
ctx.configForms.get
ctx.configForms entry fallback: ude-settings / include:ude-settings
settings.configure
tools.guard
systemPrompt.section / getSectionOrder
```

## Verification

1. Confirm the UDE Settings section opens.
2. `mcp__ude__capabilities` reports engine `0.8.462` and `scene3d` in
   `layers.types`.
3. `mcp__ude__skill_search` resolves root to
   `<repo>/knowledge`.
4. Create a small document, add a layer, render a preview, and delete it.
5. Confirm the plan guard blocks a mutation before a locked plan.
