# UDE Settings

Installed into DSH Settings as the `UDE` section. It is configuration-only: no
canvas, timeline, selection inspector, or live recording controls.

## Development

```text
source: agent/plugin/ude-settings
install: plugin_manager install_bundle <absolute path>
```

The Host half declares volatile Config fields; the Client half registers
`settings.section` and writes through `ctx.configForms`. Saves are applied through
the profile config editor and the page asks for a DSH restart.

Local linked installs need `@deepseek-ai/schemastery` available to the Host half.
When installed as a normal package, the dependency in `package.json` provides it.

## Live recording sources

The Host half starts a loopback-only read-only JSON bridge at
`http://127.0.0.1:43117/sources`. The Recording section fetches it on open and
Refresh to list the desktop, current windows, and audio devices. Selected values
are persisted as exact source ids; the recorder service still validates them.

The bridge is a settings-time catalog, not a live preview or a recording control.

## Language

Chinese (`zh`, `zh-CN`, `zh-Hant`) is the default. Other DSH locales fall back to
English until translated; every configuration label has a gray `?` whose tooltip
states the meaning and constraints.
