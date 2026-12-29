# UDE settings for DSH

This plugin registers the UDE section in DSH Settings. It provides configuration, recording controls, and access to the local font catalog. Document editing and timeline rendering remain engine operations.

## Installation and configuration

Install the bundle from `agent/plugin/ude-settings` with `plugin_manager install_bundle <absolute path>`. Linked installations require the Host to resolve `@deepseek-ai/schemastery`. The [package manifest](package.json) declares the dependency and compatible DSH versions.

The [Host module](index.js) declares configuration fields and writes the schema v2 settings snapshot (`<workspace>/cache/ude-settings.json`, including `supervisionMode`, `maxLayersPerBlock`, `roleRoutes`, and `controlPlane.url`). The [client module](client.js) registers `settings.section` and uses `ctx.configForms` to save profile settings, sync with the `ude serve` Control Plane, and link to UDE Studio (`/studio`). Restart DSH when prompted after saving changes.

## Local services

The Host exposes a loopback bridge at `http://127.0.0.1:43117`. The recorder runs separately on port `43118`, and the Control Plane (`ude serve`) defaults to `http://127.0.0.1:43120`.

| Endpoint | Function |
|---|---|
| `GET /sources` | List desktop, window, and audio sources. The recorder validates the selected identifiers. |
| `GET /control-plane/status` | Probe `GET /health` and `GET /api/settings` on the configured Control Plane URL. |
| `POST /control-plane/push` | Forward a `PATCH /api/settings` update using an optional JSON body or the current profile snapshot. |
| `POST /control-plane/pull` | Fetch `GET /api/settings` from the Control Plane and return `{ ok, online, settings }`. |
| `GET /fonts/status` | Read the status of the local font catalog. |
| `POST /fonts/build` | Start a catalog build, optionally with a `limit` query parameter. |
| `/recording/*` | Forward recording requests to the recorder service. |

The `aiAllowed` setting controls whether agents may initiate recording. Its default is `false`. See the [recording documentation](../../../docs/recording.md) and [font catalog](../../../docs/font-catalog.md) for details.
