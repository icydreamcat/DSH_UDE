# UDE settings for DSH

This plugin registers the UDE section in DSH Settings. It provides configuration, recording controls, and access to the local font catalog. Document editing and timeline rendering remain engine operations.

## Installation and configuration

Install the bundle from `agent/plugin/ude-settings` with `plugin_manager install_bundle <absolute path>`. Linked installations require the Host to resolve `@deepseek-ai/schemastery`. The [package manifest](package.json) declares the dependency and compatible DSH versions.

The [Host module](index.js) declares configuration fields (defaulting `designMode` to `simple` and normalizing legacy `rules` → `simple`, `tool` → `pro` in snapshots) and writes the schema v2 settings snapshot (`<workspace>/cache/ude-settings.json`, including `supervisionMode`, `maxLayersPerBlock`, `concurrency` (`maxParallelWorkers`, `autoSpawnOnDispatch`), `roleRoutes` (with `specialist`), `agentProfiles` (per-role `harness` and optional `model` overrides), and `controlPlane.url`). No `ude.exe` process is launched at DSH boot. `harnessBinaries` may be configured on the `ude serve` side in the same schema v2 file. The [client module](client.js) registers `settings.section` and uses `ctx.configForms` to save profile settings across the three canonical modes (`simple`, `pro`, `free`), lazily start/stop `ude serve`, bidirectionally sync `concurrency`, `roleRoutes`, and `agentProfiles` with the Control Plane, and open UDE Studio (`/studio`). Restart DSH when prompted after saving changes.

## Local services

The Host exposes a loopback bridge at `http://127.0.0.1:43117`. The recorder runs separately on port `43118`, and the Control Plane (`ude serve`) defaults to `http://127.0.0.1:43120`.

| Endpoint | Function |
|---|---|
| `GET /sources` | List desktop, window, and audio sources. The recorder validates the selected identifiers. |
| `GET /control-plane/status` | Probe `GET /health` and `GET /api/settings` on the configured Control Plane URL. |
| `POST /control-plane/ensure` | Lazily spawn `ude serve` if offline (optional `?open=1` passes `--open`), wait for `/health`, sync settings, and return `{ ok, online, started, pid, controlPlaneUrl, studioUrl }`. |
| `POST /control-plane/stop` | Cleanly terminate the bridge-owned `ude serve` child process if running. |
| `POST /control-plane/push` | Forward a `PATCH /api/settings` update using an optional JSON body or the current profile snapshot. |
| `POST /control-plane/pull` | Fetch `GET /api/settings` from the Control Plane and return `{ ok, online, settings }`. |
| `GET /fonts/status` | Read the status of the local font catalog. |
| `POST /fonts/build` | Start a catalog build, optionally with a `limit` query parameter. |
| `/recording/*` | Forward recording requests to the recorder service. |

The `aiAllowed` setting controls whether agents may initiate recording. Its default is `false`. See the [recording documentation](../../../docs/recording.md) and [font catalog](../../../docs/font-catalog.md) for details.
