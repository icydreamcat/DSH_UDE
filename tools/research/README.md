# Video sampling and transcript alignment

[video_notes.py](video_notes.py) samples a local video at regular intervals and arranges the frames in timestamped contact sheets. A subtitle file or a local transcription provides the corresponding text. The output supports manual selection of intervals for closer inspection.

## Inputs and sampling

The script requires FFmpeg. Provide its path with `--ffmpeg` or `FFMPEG_PATH` if it is unavailable on `PATH`. The following example samples one frame every eight seconds and uses an existing SRT file.

```bash
python tools/research/video_notes.py \
  --video "tutorial.mp4" --srt "tutorial.srt" \
  --out "$UDE_WORKSPACE/cache/video-notes/tutorial" --interval 8
```

For video without subtitles, `--transcribe` requires `faster-whisper` and access to the selected model weights. The script attempts CUDA with float16 precision and can fall back to CPU inference with int8 quantization.

```bash
python tools/research/video_notes.py \
  --video "tutorial.mp4" --transcribe --model small --language zh \
  --out "$UDE_WORKSPACE/cache/video-notes/tutorial" --interval 8
```

## Interpretation

The output includes numbered contact sheets such as `contact-001.jpg`, notes in `notes.json` and `notes.md`, and transcript files when available. Record the sampling interval and transcript source with any extracted observation.

An operation may occur entirely between sampled frames. Inspect the original segment at full resolution and verify the timestamp, action, and resulting frame before describing a technique in a knowledge package.
