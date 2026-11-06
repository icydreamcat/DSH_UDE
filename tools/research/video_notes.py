"""Video → timestamped contact sheets + transcript notes.

Cheap default: use an existing SRT, sample the video sparsely, and produce a
small set of contact sheets. No full-video model call.

Examples:
    python tools/research/video_notes.py \
      --video "<path>/tutorial.mp4" \
      --srt "<path>/tutorial.srt" \
      --out output/cache/video-notes/tutorial

    # no SRT: local faster-whisper (GPU if available, CPU fallback)
    python tools/research/video_notes.py --video talk.mp4 --transcribe --out ...
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path


def find_ffmpeg(explicit: str | None) -> str:
    candidates = []
    if explicit:
        candidates.append(explicit)
    if os.environ.get("FFMPEG_PATH"):
        candidates.append(os.environ["FFMPEG_PATH"])
    candidates.append(shutil.which("ffmpeg") or "")
    here = Path(__file__).resolve()
    for base in (here.parents[1], here.parents[2], here.parents[3]):
        candidates.append(str(base / "tools" / "bin" / "ffmpeg.exe"))
        candidates.append(str(base / "tools" / "bin" / "ffmpeg"))
    for candidate in candidates:
        if candidate and Path(candidate).is_file():
            return candidate
    raise SystemExit("ffmpeg not found; pass --ffmpeg or set FFMPEG_PATH")


def duration_seconds(ffmpeg: str, video: Path) -> float:
    proc = subprocess.run(
        [ffmpeg, "-hide_banner", "-i", str(video)],
        capture_output=True, text=True, errors="replace",
    )
    match = re.search(r"Duration:\s*(\d+):(\d+):(\d+(?:\.\d+)?)", proc.stderr)
    if not match:
        return 0.0
    hours, minutes, seconds = match.groups()
    return int(hours) * 3600 + int(minutes) * 60 + float(seconds)


def timestamp(seconds: float) -> str:
    total = max(0, int(round(seconds)))
    return f"{total // 3600:02d}:{(total % 3600) // 60:02d}:{total % 60:02d}"


def make_contact_sheets(
    ffmpeg: str,
    video: Path,
    out_dir: Path,
    interval: float,
    columns: int,
    rows: int,
    max_sheets: int,
) -> list[Path]:
    out_dir.mkdir(parents=True, exist_ok=True)
    pattern = out_dir / "contact-%03d.jpg"
    vf = (
        f"fps=1/{interval},scale=320:-1,"
        "drawtext=text='%{pts\\:hms}':x=6:y=6:fontsize=14:"
        "fontcolor=white:box=1:boxcolor=black@0.65,"
        f"tile={columns}x{rows}"
    )
    cmd = [ffmpeg, "-y", "-hide_banner", "-loglevel", "error", "-i", str(video), "-vf", vf]
    if max_sheets > 0:
        cmd += ["-frames:v", str(max_sheets)]
    cmd.append(str(pattern))
    subprocess.run(cmd, check=True)
    return sorted(out_dir.glob("contact-*.jpg"))


def parse_srt(path: Path) -> list[dict]:
    text = path.read_text(encoding="utf-8-sig", errors="replace").replace("\r\n", "\n")
    entries = []
    for block in re.split(r"\n\s*\n", text.strip()):
        lines = [line.strip() for line in block.splitlines() if line.strip()]
        if len(lines) < 2:
            continue
        time_line = next((line for line in lines if "-->" in line), "")
        if not time_line:
            continue
        match = re.match(
            r"(\d{1,2}:\d{2}:\d{2}[,.]\d{1,3})\s*-->\s*(\d{1,2}:\d{2}:\d{2}[,.]\d{1,3})",
            time_line,
        )
        if not match:
            continue
        start, end = match.groups()
        text_lines = [line for line in lines if "-->" not in line and not line.isdigit()]
        entries.append({
            "start": start.replace(",", "."),
            "end": end.replace(",", "."),
            "text": re.sub(r"<[^>]+>", "", " ".join(text_lines)).strip(),
        })
    return entries


def srt_timestamp(seconds: float) -> str:
    milliseconds = int(round(seconds * 1000))
    hours, rest = divmod(milliseconds, 3600_000)
    minutes, rest = divmod(rest, 60_000)
    secs, millis = divmod(rest, 1000)
    return f"{hours:02d}:{minutes:02d}:{secs:02d},{millis:03d}"


def transcribe_with_whisper(
    ffmpeg: str,
    video: Path,
    out_dir: Path,
    model_size: str,
    language: str | None,
) -> list[dict]:
    try:
        from faster_whisper import WhisperModel
    except Exception as exc:  # noqa: BLE001
        raise SystemExit(
            "faster-whisper is not installed. Install it, or pass --srt.\n"
            f"Import error: {exc}"
        ) from exc

    wav = out_dir / "audio-16k.wav"
    subprocess.run(
        [ffmpeg, "-y", "-hide_banner", "-loglevel", "error", "-i", str(video),
         "-vn", "-ac", "1", "-ar", "16000", "-c:a", "pcm_s16le", str(wav)],
        check=True,
    )

    # Try CUDA first; fall back to CPU if the runtime cannot initialize it.
    attempts = [("cuda", "float16"), ("cpu", "int8")]
    last_error = None
    for device, compute_type in attempts:
        try:
            model = WhisperModel(model_size, device=device, compute_type=compute_type)
            segments, info = model.transcribe(
                str(wav), language=language, beam_size=5,
                vad_filter=False, condition_on_previous_text=False,
            )
            entries = []
            for segment in segments:
                entries.append({
                    "start": srt_timestamp(segment.start).replace(",", "."),
                    "end": srt_timestamp(segment.end).replace(",", "."),
                    "text": segment.text.strip(),
                })
            (out_dir / "asr-meta.json").write_text(
                json.dumps({
                    "model": model_size,
                    "device": device,
                    "compute_type": compute_type,
                    "language": getattr(info, "language", None),
                    "language_probability": round(float(getattr(info, "language_probability", 0.0)), 3),
                }, ensure_ascii=False, indent=2) + "\n",
                encoding="utf-8",
            )
            return entries
        except Exception as exc:  # noqa: BLE001
            last_error = exc
    raise SystemExit(f"Whisper failed: {last_error}")


def write_srt(entries: list[dict], path: Path) -> None:
    blocks = []
    for index, entry in enumerate(entries, 1):
        start = entry["start"].replace(".", ",")
        end = entry["end"].replace(".", ",")
        blocks.append(f"{index}\n{start} --> {end}\n{entry['text']}\n")
    path.write_text("\n".join(blocks), encoding="utf-8")


def main() -> int:
    parser = argparse.ArgumentParser(description="Cheap video notes: SRT + timestamped contact sheets.")
    parser.add_argument("--video", required=True, help="local video file")
    parser.add_argument("--srt", help="existing SRT; preferred over ASR")
    parser.add_argument("--transcribe", action="store_true", help="run faster-whisper when no SRT")
    parser.add_argument("--model", default="small", help="Whisper model size (default: small)")
    parser.add_argument("--language", default=None, help="force language, e.g. zh or en")
    parser.add_argument("--out", required=True, help="output directory")
    parser.add_argument("--interval", type=float, default=8.0, help="seconds between sampled frames")
    parser.add_argument("--columns", type=int, default=5)
    parser.add_argument("--rows", type=int, default=4)
    parser.add_argument("--max-sheets", type=int, default=0, help="0 = all sheets")
    parser.add_argument("--ffmpeg", default=None)
    args = parser.parse_args()

    video = Path(args.video).expanduser().resolve()
    if not video.is_file():
        raise SystemExit(f"video not found: {video}")
    out_dir = Path(args.out).expanduser().resolve()
    out_dir.mkdir(parents=True, exist_ok=True)
    ffmpeg = find_ffmpeg(args.ffmpeg)
    duration = duration_seconds(ffmpeg, video)

    entries: list[dict] = []
    if args.srt:
        entries = parse_srt(Path(args.srt).expanduser().resolve())
    elif args.transcribe:
        entries = transcribe_with_whisper(ffmpeg, video, out_dir, args.model, args.language)

    if entries:
        write_srt(entries, out_dir / "transcript.srt")
        transcript_md = "\n".join(f"[{e['start']} -> {e['end']}] {e['text']}" for e in entries)
        (out_dir / "transcript.md").write_text(transcript_md + "\n", encoding="utf-8")

    sheets = make_contact_sheets(
        ffmpeg, video, out_dir, args.interval, args.columns, args.rows, args.max_sheets
    )
    meta = {
        "video": str(video),
        "duration_seconds": round(duration, 3),
        "duration": timestamp(duration),
        "interval_seconds": args.interval,
        "columns": args.columns,
        "rows": args.rows,
        "sheets": [path.as_posix() for path in sheets],
        "transcript_segments": len(entries),
        "transcript_source": "srt" if args.srt else ("whisper" if args.transcribe else "none"),
    }
    (out_dir / "notes.json").write_text(json.dumps(meta, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

    lines = [
        f"# Video notes: {video.name}",
        "",
        f"- duration: {timestamp(duration)}",
        f"- sample interval: {args.interval:g}s",
        f"- contact sheets: {len(sheets)}",
        f"- transcript: {meta['transcript_source']} ({len(entries)} segments)",
        "",
        "## Contact sheets",
        "",
    ]
    lines += [f"- ![{path.name}]({path.as_posix()})" for path in sheets]
    lines += ["", "## Transcript", ""]
    lines += [f"- `{e['start']}` {e['text']}" for e in entries[:200]]
    (out_dir / "notes.md").write_text("\n".join(lines) + "\n", encoding="utf-8")

    print(json.dumps(meta, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
