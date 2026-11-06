# Recording operator

## Hard service

Use the MCP tools that wrap RecorderService:

```text
recording_sources
recording_start
recording_status
recording_stop
```

The service owns the child process, source validation, one active recording, and
finalization. Do not spawn your own screen capture.

## Procedure

1. List sources; choose a display or an exact window title.
2. Choose audio: none or an explicit dshow device. System loopback may be unavailable;
   report that instead of silently recording silence.
3. Start with source/audio/fps/codec/bitrate/outputDir.
4. Tell the user recording is active (the panel must show red dot/timer).
5. Poll status only when useful; do not busy-loop.
6. Stop explicitly; verify `ok`, `exit`, bytes and path.
7. Add the output to assets/provenance before using it in a deliverable.

## Boundaries

- No hidden/background recording.
- No default "record everything".
- No deletion of recordings without explicit user action.
- No claim that system audio works if the device list has no loopback source.

## Failure language

```text
blocked: no ffmpeg backend
blocked: source/window not available
blocked: audio device not available
checked: explicit source + visible recording
next: stop and verify the finalized file
```
