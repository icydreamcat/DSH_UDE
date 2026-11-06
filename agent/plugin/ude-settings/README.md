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
