# Repo rules

## Architecture docs

Every architecture/code-boundary change must update BOTH:

1. `docs/architecture.md` — current truth only
2. `docs/architecture-history.md` — what changed and why

Also update `docs/current-state.md` when active status/counts change.
Do not mark an item DONE unless the execution path, tests, and docs agree.

## UDE layering

- MCP is an adapter: protocol, schemas, translation. It must not implement the
  engine executor or own engine resources.
- EngineService/engine owns commands, rendering, exports, jobs and resources.
- Session is engine substrate; do not expose it as an adapter API.
