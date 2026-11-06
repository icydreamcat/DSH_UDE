# tools/research — video notes

`video_notes.py` is a local, cheap first pass for design/AE tutorial videos.

It does not download whole videos. It prefers an existing SRT and samples the
video into timestamped contact sheets, so one small image can stand in for a
long screen recording.

## Use

```bash
python tools/research/video_notes.py \
  --video "<file>.mp4" \
  --srt "<file>.srt" \
  --out output/cache/video-notes/<id> \
  --interval 8
```

If there is no SRT:

```bash
python tools/research/video_notes.py \
  --video "<file>.mp4" \
  --transcribe --model small --language zh \
  --out output/cache/video-notes/<id>
```

`--transcribe` uses `faster-whisper`; it tries CUDA/float16 first and falls back
to CPU/int8. Model weights already exist in the local HuggingFace cache on this
machine. If the package is missing, the script stops with an install hint rather
than downloading a video.

## Output

```text
contact-001.jpg      # 5x4 timestamped frames
transcript.md
transcript.srt
notes.json
notes.md
```

The next step is human/agent review of a contact sheet, then extraction of
`timestamp + operation + frame` into a skill draft. Do not treat the contact
sheet as proof of a technique; use it to decide which 20–60 second segment to
re-watch or inspect at full size.
