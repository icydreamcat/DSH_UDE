"""Dependency-free URL collector for the UDE skill factory.

HTML pages are reduced to a title, metadata and readable paragraphs. The
extracted text stays in the workspace research directory; skill references keep
URL and measurements only.
"""

from __future__ import annotations

import hashlib
import html
import json
import re
import time
import urllib.error
import urllib.parse
import urllib.request
from datetime import date
from html.parser import HTMLParser
from pathlib import Path
from typing import Any

from .images import (
    aggregate_palette,
    collect_measurements,
    extract_css_colours,
    find_ffmpeg,
    find_image_urls,
    summary as image_summary,
)
from .pdf import extract_pdf_text

USER_AGENT = "UDE-SkillFactory/0.1 (+local research; contact: workspace owner)"
MAX_BYTES = 2_000_000
MAX_TEXT = 24_000
_SKIP = {"script", "style", "noscript", "svg", "iframe", "form", "button"}
_BLOCKS = {"p", "h1", "h2", "h3", "h4", "h5", "h6", "li", "blockquote", "figcaption"}
_CHARSET = re.compile(r"charset=([a-zA-Z0-9._-]+)")


class _Extractor(HTMLParser):
    def __init__(self) -> None:
        super().__init__(convert_charrefs=True)
        self.title = ""
        self.meta: dict[str, str] = {}
        self.blocks: list[str] = []
        self.main_blocks: list[str] = []
        self._skip = 0
        self._in_title = False
        self._in_main = 0
        self._current: list[str] = []
        self._current_main = False

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        tag = tag.lower()
        attributes = {key.lower(): (value or "") for key, value in attrs}
        if tag == "title":
            self._in_title = True
        if tag in ("article", "main"):
            self._in_main += 1
        if tag in _SKIP:
            self._skip += 1
        if tag in _BLOCKS:
            self._flush()
            self._current_main = self._in_main > 0
        if tag == "meta":
            key = (attributes.get("name") or attributes.get("property") or "").lower()
            content = attributes.get("content") or ""
            if key and content:
                self.meta[key] = content
        if tag == "link" and "canonical" in attributes.get("rel", "").lower():
            self.meta["canonical"] = attributes.get("href", "")

    def handle_endtag(self, tag: str) -> None:
        tag = tag.lower()
        if tag == "title":
            self._in_title = False
        if tag in _BLOCKS:
            self._flush()
        if tag in ("article", "main") and self._in_main > 0:
            self._in_main -= 1
        if tag in _SKIP and self._skip > 0:
            self._skip -= 1

    def handle_data(self, data: str) -> None:
        if self._in_title:
            self.title += data
        if self._skip or not data.strip():
            return
        self._current.append(data)

    def _flush(self) -> None:
        if not self._current:
            return
        text = _clean(" ".join(self._current))
        self._current = []
        if len(text) < 20:
            return
        self.blocks.append(text)
        if self._current_main:
            self.main_blocks.append(text)

    def close(self) -> None:
        self._flush()
        super().close()


def _clean(text: str) -> str:
    text = html.unescape(text)
    return re.sub(r"\s+", " ", text).strip()


def _charset(content_type: str, payload: bytes) -> str:
    match = _CHARSET.search(content_type)
    if match:
        return match.group(1)
    head = payload[:2048].decode("ascii", errors="ignore")
    match = re.search(r"charset=[\"']?([a-zA-Z0-9._-]+)", head, re.IGNORECASE)
    return match.group(1) if match else "utf-8"


def extract_html(raw: bytes, content_type: str, url: str) -> dict[str, Any]:
    charset = _charset(content_type, raw)
    try:
        text = raw.decode(charset, errors="replace")
    except LookupError:
        text = raw.decode("utf-8", errors="replace")
    parser = _Extractor()
    parser.feed(text)
    parser.close()
    blocks = parser.main_blocks if len(" ".join(parser.main_blocks)) > 300 else parser.blocks
    body = _clean("\n\n".join(blocks))
    if not body:
        body = _clean(re.sub(r"<[^>]+>", " ", text))
    title = _clean(parser.title) or parser.meta.get("og:title", "") or url
    author = parser.meta.get("author") or parser.meta.get("article:author") or ""
    description = parser.meta.get("description") or parser.meta.get("og:description") or ""
    canonical = urllib.parse.urljoin(url, parser.meta.get("canonical") or url)
    return {
        "title": title,
        "author": _clean(author),
        "description": _clean(description),
        "canonical": canonical,
        "text": body[:MAX_TEXT],
    }


def fetch_url(url: str, *, timeout: float = 20.0, max_bytes: int = MAX_BYTES) -> dict[str, Any]:
    parsed = urllib.parse.urlparse(url)
    if parsed.scheme not in {"http", "https"}:
        raise ValueError(f"unsupported URL scheme: {url}")
    request = urllib.request.Request(
        url,
        headers={"User-Agent": USER_AGENT, "Accept": "text/html,application/xhtml+xml,text/plain"},
    )
    try:
        with urllib.request.urlopen(request, timeout=timeout) as response:
            payload = response.read(max_bytes + 1)
            if len(payload) > max_bytes:
                payload = payload[:max_bytes]
            content_type = response.headers.get("Content-Type", "")
            final_url = response.geturl()
            status = getattr(response, "status", 200)
    except urllib.error.HTTPError as error:
        return {
            "url": url,
            "status": "http_error",
            "httpStatus": error.code,
            "error": str(error),
            "retrievedAt": date.today().isoformat(),
        }
    except (urllib.error.URLError, TimeoutError, OSError) as error:
        return {
            "url": url,
            "status": "error",
            "error": str(error),
            "retrievedAt": date.today().isoformat(),
        }
    if "application/pdf" in content_type.lower() or payload.startswith(b"%PDF"):
        pdf = extract_pdf_text(payload)
        if not pdf.get("ok"):
            return {
                "url": url,
                "status": "unsupported_pdf",
                "error": pdf.get("error", "PDF text extraction failed"),
                "contentType": content_type,
                "retrievedAt": date.today().isoformat(),
            }
        digest = hashlib.sha256(pdf["text"].encode("utf-8")).hexdigest()
        return {
            "url": final_url,
            "requestedUrl": url,
            "status": "ok",
            "httpStatus": status,
            "contentType": content_type,
            "title": Path(urllib.parse.urlparse(final_url).path).stem or final_url,
            "author": "",
            "description": "PDF text extraction",
            "canonical": final_url,
            "retrievedAt": date.today().isoformat(),
            "license": "unknown",
            "sourceType": "unknown",
            "confidence": "high" if len(pdf["text"]) >= 1200 else "medium",
            "text": pdf["text"][:MAX_TEXT],
            "textHash": digest,
            "characters": len(pdf["text"]),
            "pdfMethod": pdf.get("method"),
            "imageUrls": [],
            "cssColours": [],
        }
    if "text/html" in content_type.lower() or payload.lstrip().startswith(b"<"):
        extracted = extract_html(payload, content_type, final_url)
    elif "text/plain" in content_type.lower() or content_type == "":
        extracted = {
            "title": final_url,
            "author": "",
            "description": "",
            "canonical": final_url,
            "text": payload.decode("utf-8", errors="replace")[:MAX_TEXT],
        }
    else:
        return {
            "url": url,
            "status": "unsupported_type",
            "error": f"unsupported content type {content_type}",
            "retrievedAt": date.today().isoformat(),
        }
    image_urls: list[str] = []
    css_colours: list[dict[str, Any]] = []
    if "text/html" in content_type.lower() or payload.lstrip().startswith(b"<"):
        try:
            html_text = payload.decode(_charset(content_type, payload), errors="replace")
        except LookupError:
            html_text = payload.decode("utf-8", errors="replace")
        image_urls = find_image_urls(html_text, final_url)
        css_colours = extract_css_colours(html_text)
    digest = hashlib.sha256(extracted["text"].encode("utf-8")).hexdigest()
    return {
        "url": final_url,
        "requestedUrl": url,
        "status": "ok",
        "httpStatus": status,
        "contentType": content_type,
        "title": extracted["title"],
        "author": extracted["author"],
        "description": extracted["description"],
        "canonical": extracted["canonical"],
        "retrievedAt": date.today().isoformat(),
        "license": "unknown",
        "sourceType": "unknown",
        "confidence": "high" if len(extracted["text"]) >= 1200 else "medium",
        "text": extracted["text"],
        "textHash": digest,
        "characters": len(extracted["text"]),
        "imageUrls": image_urls,
        "cssColours": css_colours,
    }


def collect_urls(
    urls: list[str],
    *,
    out_dir: Path,
    timeout: float = 20.0,
    delay: float = 1.0,
) -> dict[str, Any]:
    out_dir.mkdir(parents=True, exist_ok=True)
    sources: list[dict[str, Any]] = []
    for index, url in enumerate(urls):
        source = fetch_url(url.strip(), timeout=timeout)
        sources.append(source)
        if index < len(urls) - 1 and delay > 0:
            time.sleep(delay)
    ffmpeg = find_ffmpeg(out_dir.parent.parent)
    measured = 0
    for source in sources:
        if source.get("status") != "ok":
            continue
        image_urls = list(source.get("imageUrls") or [])
        remaining = max(0, 8 - measured)
        images = collect_measurements(image_urls, ffmpeg=ffmpeg, limit=min(4, remaining)) if image_urls else []
        measured += len([item for item in images if item.get("status") == "ok"])
        source["images"] = images
        source["imageSummary"] = image_summary(images)
        source["palette"] = aggregate_palette(images, source.get("cssColours") or [])
    path = out_dir / "sources.jsonl"
    path.write_text(
        "".join(json.dumps(item, ensure_ascii=False) + "\n" for item in sources),
        encoding="utf-8",
    )
    excerpt = out_dir / "sources.md"
    lines = ["# Collected sources", ""]
    for source in sources:
        lines.append(f"## {source.get('title') or source['url']}")
        lines.append("")
        lines.append(f"- URL: {source['url']}")
        lines.append(f"- Status: {source.get('status')}")
        if source.get("author"):
            lines.append(f"- Author: {source['author']}")
        lines.append(f"- Retrieved: {source.get('retrievedAt')}")
        palette = source.get("palette") or []
        if palette:
            lines.append("- Palette: " + ", ".join(f"{item['hex']} ({item['share']})" for item in palette[:6]))
        images = source.get("imageSummary") or {}
        if images.get("count"):
            lines.append(f"- Images measured: {images['count']}")
        lines.append("")
        if source.get("text"):
            lines.append(source["text"][:2000])
            lines.append("")
    excerpt.write_text("\n".join(lines), encoding="utf-8")
    return {
        "ok": any(source.get("status") == "ok" for source in sources),
        "sources": sources,
        "path": str(out_dir),
        "okCount": sum(1 for source in sources if source.get("status") == "ok"),
    }


def load_sources(path: Path) -> list[dict[str, Any]]:
    if path.is_dir():
        path = path / "sources.jsonl"
    if not path.exists():
        raise ValueError(f"sources not found: {path}")
    records = []
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if not line.strip():
            continue
        try:
            record = json.loads(line)
        except json.JSONDecodeError as error:
            raise ValueError(f"sources line {number}: {error}") from error
        if isinstance(record, dict):
            records.append(record)
    return records
