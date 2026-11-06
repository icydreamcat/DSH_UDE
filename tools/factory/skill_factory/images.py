"""URL-only image measurement: dimensions and palette, no image storage."""

from __future__ import annotations

import re
import shutil
import subprocess
import urllib.parse
import urllib.request
from collections import Counter
from html.parser import HTMLParser
from pathlib import Path
from typing import Any

USER_AGENT = "UDE-SkillFactory/0.1 (+image measurement)"
MAX_IMAGE_BYTES = 6_000_000
SAMPLE = 48
_HEX = re.compile(r"#([0-9a-fA-F]{3,8})\b")


class _ImageParser(HTMLParser):
    def __init__(self) -> None:
        super().__init__(convert_charrefs=True)
        self.urls: list[str] = []
        self.meta: list[str] = []

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        values = {key.lower(): (value or "") for key, value in attrs}
        if tag.lower() == "img":
            for key in ("src", "data-src"):
                if values.get(key):
                    self.urls.append(values[key])
            for candidate in (values.get("srcset") or "").split(","):
                url = candidate.strip().split(" ")[0]
                if url:
                    self.urls.append(url)
        if tag.lower() == "meta":
            key = (values.get("property") or values.get("name") or "").lower()
            if key in {"og:image", "twitter:image"} and values.get("content"):
                self.meta.append(values["content"])


def find_ffmpeg(workspace: Path | None = None) -> str | None:
    import os

    configured = os.environ.get("FFMPEG_PATH")
    candidates = [
        Path(configured) if configured else None,
        workspace / "tools" / "bin" / "ffmpeg.exe" if workspace else None,
        workspace / "tools" / "bin" / "ffmpeg" if workspace else None,
        workspace.parent / "tools" / "bin" / "ffmpeg.exe" if workspace else None,
        workspace.parent / "tools" / "bin" / "ffmpeg" if workspace else None,
    ]
    for candidate in candidates:
        if candidate and candidate.exists():
            return str(candidate)
    found = shutil.which("ffmpeg")
    return found


def find_image_urls(html_text: str, base_url: str) -> list[str]:
    parser = _ImageParser()
    parser.feed(html_text)
    result: list[str] = []
    seen: set[str] = set()
    for raw in [*parser.meta, *parser.urls]:
        url = urllib.parse.urljoin(base_url, raw.strip())
        parsed = urllib.parse.urlparse(url)
        if parsed.scheme in {"http", "https"} and url not in seen:
            seen.add(url)
            result.append(url)
    return result


def extract_css_colours(html_text: str) -> list[dict[str, Any]]:
    counter: Counter[str] = Counter()
    for match in _HEX.finditer(html_text):
        digits = match.group(1)
        if len(digits) in (3, 4):
            digits = "".join(ch * 2 for ch in digits[:3])
        if len(digits) == 8:
            digits = digits[:6]
        if len(digits) == 6:
            counter[f"#{digits.upper()}"] += 1
    return [{"hex": colour, "count": count} for colour, count in counter.most_common(8)]


def image_dimensions(payload: bytes) -> tuple[int | None, int | None]:
    if payload.startswith(b"\x89PNG\r\n\x1a\n") and len(payload) >= 24:
        width = int.from_bytes(payload[16:20], "big")
        height = int.from_bytes(payload[20:24], "big")
        return width, height
    if payload[:6] in {b"GIF87a", b"GIF89a"} and len(payload) >= 10:
        width = int.from_bytes(payload[6:8], "little")
        height = int.from_bytes(payload[8:10], "little")
        return width, height
    if payload.startswith(b"\xff\xd8"):
        index = 2
        while index + 9 < len(payload):
            if payload[index] != 0xFF:
                index += 1
                continue
            marker = payload[index + 1]
            index += 2
            if marker in {0xD8, 0xD9}:
                continue
            if index + 2 > len(payload):
                break
            length = int.from_bytes(payload[index : index + 2], "big")
            if marker in {0xC0, 0xC1, 0xC2, 0xC3, 0xC5, 0xC6, 0xC7, 0xC9, 0xCA, 0xCB, 0xCD, 0xCE, 0xCF}:
                if index + 7 < len(payload):
                    height = int.from_bytes(payload[index + 3 : index + 5], "big")
                    width = int.from_bytes(payload[index + 5 : index + 7], "big")
                    return width, height
            index += length
    return None, None


def _download(url: str, timeout: float = 15.0) -> bytes:
    request = urllib.request.Request(url, headers={"User-Agent": USER_AGENT, "Accept": "image/*"})
    with urllib.request.urlopen(request, timeout=timeout) as response:
        payload = response.read(MAX_IMAGE_BYTES + 1)
    return payload[:MAX_IMAGE_BYTES]


def _to_hex(red: int, green: int, blue: int) -> str:
    return f"#{red:02X}{green:02X}{blue:02X}"


def measure_image_bytes(payload: bytes, *, ffmpeg: str) -> dict[str, Any]:
    command = [
        ffmpeg, "-v", "error", "-i", "pipe:0",
        "-vf",
        f"scale={SAMPLE}:{SAMPLE}:force_original_aspect_ratio=decrease,"
        f"pad={SAMPLE}:{SAMPLE}:(ow-iw)/2:(oh-ih)/2:color=black@0",
        "-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1",
    ]
    completed = subprocess.run(
        command,
        input=payload,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        timeout=30,
        check=False,
    )
    expected = SAMPLE * SAMPLE * 4
    if completed.returncode != 0 or len(completed.stdout) < expected:
        raise ValueError("ffmpeg could not decode image")
    data = completed.stdout[:expected]
    buckets: Counter[tuple[int, int, int]] = Counter()
    total = 0
    brightness = 0.0
    brightness_sq = 0.0
    saturation = 0.0
    for index in range(0, expected, 4):
        red, green, blue, alpha = data[index : index + 4]
        if alpha < 40:
            continue
        total += 1
        key = (red // 16 * 16 + 8, green // 16 * 16 + 8, blue // 16 * 16 + 8)
        buckets[key] += 1
        lum = 0.2126 * red + 0.7152 * green + 0.0722 * blue
        brightness += lum
        brightness_sq += lum * lum
        maximum = max(red, green, blue)
        minimum = min(red, green, blue)
        saturation += 0 if maximum == 0 else (maximum - minimum) / maximum
    if total == 0:
        raise ValueError("image has no opaque pixels")
    mean = brightness / total
    variance = max(0.0, brightness_sq / total - mean * mean)
    colors = [
        {"hex": _to_hex(*color), "share": round(count / total, 4)}
        for color, count in buckets.most_common(6)
    ]
    width, height = image_dimensions(payload)
    return {
        "width": width,
        "height": height,
        "bytes": len(payload),
        "colors": colors,
        "brightness": round(mean / 255, 3),
        "contrast": round((variance**0.5) / 255, 3),
        "saturation": round(saturation / total, 3),
    }


def measure_url(url: str, *, ffmpeg: str, timeout: float = 15.0) -> dict[str, Any]:
    payload = _download(url, timeout=timeout)
    result = measure_image_bytes(payload, ffmpeg=ffmpeg)
    return {"url": url, "status": "ok", **result}


def collect_measurements(
    urls: list[str],
    *,
    ffmpeg: str | None,
    limit: int = 8,
) -> list[dict[str, Any]]:
    if not ffmpeg:
        return []
    results = []
    for url in urls[:limit]:
        try:
            results.append(measure_url(url, ffmpeg=ffmpeg))
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            results.append({"url": url, "status": "error", "error": str(error)})
    return results


def aggregate_palette(
    measurements: list[dict[str, Any]],
    css_colours: list[dict[str, Any]] | None = None,
) -> list[dict[str, Any]]:
    weights: Counter[str] = Counter()
    for image in measurements:
        if image.get("status") != "ok":
            continue
        for color in image.get("colors", []):
            weights[color["hex"]] += float(color.get("share") or 0)
    for item in css_colours or []:
        weights[item["hex"]] += 0.02 * int(item.get("count") or 1)
    total = sum(weights.values()) or 1.0
    return [
        {"hex": colour, "share": round(weight / total, 3)}
        for colour, weight in weights.most_common(8)
    ]


def summary(measurements: list[dict[str, Any]]) -> dict[str, Any]:
    usable = [item for item in measurements if item.get("status") == "ok"]
    if not usable:
        return {"count": 0}
    return {
        "count": len(usable),
        "meanBrightness": round(sum(item["brightness"] for item in usable) / len(usable), 3),
        "meanContrast": round(sum(item["contrast"] for item in usable) / len(usable), 3),
        "meanSaturation": round(sum(item["saturation"] for item in usable) / len(usable), 3),
    }
