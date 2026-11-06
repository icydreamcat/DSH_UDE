# UDE Recorder

> Status: first slice implemented inside the MCP host process (not yet a separate
> process). Windows/FFmpeg display recording, four MCP tools, stop/finalize tested.
> Standalone process, panel indicator, asset registry and system loopback pending.

## 1. Product boundary

```text
Target: UDE Recorder is its own process/service.
Current slice: RecorderService lives in the MCP host process.
Panel will control the same service.
AI calls it through MCP tools.
It is not coupled to RenderGraph.
```

It records:

```text
source: display or selected window
audio:  none / microphone / system loopback / mic+system
video:  h264 / h265 / vp9 / prores
fps, bitrate, output folder
```

It must be visible while recording: red dot, elapsed time, source, audio meter.
No silent/background recording, including AI-triggered sessions.

## 2. Process shape

```text
Panel / AI tool
   → RecorderService (local IPC/HTTP)
   → platform capture backend
   → encoder/muxer
   → output file
   → asset registry
```

- RecorderService owns source enumeration, one active recording, leases, status.
- Panel and AI use the same service; no second recorder implementation.
- One active recording by default; concurrent recordings are explicit and rare.

## 3. Backends

### Windows first

```text
display capture   DXGI Desktop Duplication / FFmpeg ddagrab
window capture    window handle capture / FFmpeg gdigrab fallback
microphone        WASAPI / dshow
system audio      WASAPI loopback
encode            FFmpeg libx264/libx265/libvpx-vp9/prores_ks
```

- Prefer hardware encode when available; fall back to software.
- Window capture must track the selected window and report if it closes.
- System audio is loopback, not "stereo mix" requiring user setup.

### Optional OBS adapter

If OBS is installed, an OBS WebSocket adapter may be added later. OBS is **not** a
dependency; the built-in recorder must work without it.

### Other platforms

macOS ScreenCaptureKit/AVFoundation, Linux PipeWire/FFmpeg later. Do not fake
support in the panel.

## 4. AI tools

```text
recording_sources   list displays/windows/audio devices
recording_start     source, audio, fps, codec, bitrate, outputDir
recording_status    id, elapsed, dropped frames, file size, path
recording_stop      stop and finalize; returns recording_id/path
```

Rules:

- start requires explicit source + audio choice; no defaults that capture everything.
- start returns a `recording_id`; all later calls use it.
- status is cheap and can be polled.
- stop is idempotent.
- AI cannot delete recordings; deletion is a separate explicit user action.
- tool calls show the same recording indicator as panel actions.

## 5. Output and assets

```text
<outputDir>/recording-<timestamp>-<id>.<ext>
```

- On stop: finalize container, fsync, probe duration/size, add to asset registry.
- Asset metadata: source (display/window), audio source, codec, bitrate, fps,
  duration, resolution, license/source note.
- Optional: import as video layer; never auto-insert without an operation.
- Partial/corrupt recordings are reported, not silently indexed.

## 6.1 AI permission gate

AI recording is disabled by default. `recording_start` returns
`recording_permission_required` unless one of these is set:

```text
<workspace>/cache/recording-policy.json  { "aiAllowed": true }
UDE_RECORDING_AI_ALLOWED=1
```

The policy is observable at `ude://recording-policy`.

The panel will write this policy; until then it is a local admin/file setting. This
is a hard gate, not a skill instruction.

## 6. Permissions / privacy

```text
explicit user start (panel or AI)
visible indicator + elapsed timer
selected window/display only
audio source explicit
stop always available
no hidden capture after stop
```

- AI tool permission is a host policy; a model cannot record without the recorder
  service accepting an allowed request.
- Recordings may contain sensitive content; panel shows output path and source.

## 6.2 Settings source catalog

Settings → UDE → Recording reads a live snapshot from the settings Host bridge:

```text
http://127.0.0.1:43117/sources
  displays: [{ id: "desktop", name: "Entire desktop" }]
  windows:  [{ id: "window:<title>", name: "<title>" }]
  audio:    [{ id: "<dshow name>", name: "<device>" }]
```

- The page refreshes on open and via Refresh.
- `recordingSource` stores `desktop` or `window:<exact title>`.
- `recordingAudio` stores an actual device name or `none`.
- The bridge is loopback-only and read-only.
- Window titles/audio devices are snapshots; save and restart after selecting.

## 7.1 Implemented first slice

```text
RecorderService                       DONE (in-process)
recording_sources                     DONE
recording_start                       DONE (desktop; window:<title>)
recording_status                      DONE
Settings start/stop/timer             DONE
ude-recorder.exe (no console)         DONE
ude://recording resource              DONE
ude://recording-policy resource       DONE
AI permission gate                    DONE (policy file/env, default deny)
recording_stop                        DONE
h264/h265/vp9/prores                  DONE (FFmpeg mapping)
fps/bitrate/outputDir                 DONE
desktop 3s smoke                      DONE (file finalized)
```

Pending:

```text
separate recorder process` `ude recorder serve`
panel red dot/timer
AI permission gate
system loopback audio
window tracking/close handling
asset registry ingestion
audio meter / A-V sync diagnostics
```

## 8. Acceptance

```text
display + window recording both produce playable files
mic and system audio can be selected and are in sync
codec/bitrate/fps/folder are honored
red dot/timer visible during recording
AI start/status/stop works through MCP
no recording process survives stop/crash invisibly
output appears in asset registry with metadata
```

## 9. Non-goals

```text
OBS as a required dependency
always-on background recording
recording without visible consent
engine render pipeline ownership of capture
```
