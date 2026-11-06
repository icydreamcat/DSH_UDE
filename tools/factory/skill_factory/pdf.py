"""PDF text extraction with an optional pypdf fast path and a stdlib fallback."""

from __future__ import annotations

import io
import re
import zlib
from typing import Any

MAX_STREAMS = 80
MAX_TEXT = 24_000


def _decode_pdf_string(raw: bytes) -> str:
    if raw.startswith(b"\xfe\xff"):
        return raw[2:].decode("utf-16-be", errors="replace")
    try:
        return raw.decode("utf-8")
    except UnicodeDecodeError:
        return raw.decode("latin-1", errors="replace")


def _unescape_pdf_string(value: str) -> str:
    out = bytearray()
    index = 0
    while index < len(value):
        char = value[index]
        if char != "\\":
            out.extend(char.encode("latin-1", errors="replace"))
            index += 1
            continue
        index += 1
        if index >= len(value):
            break
        escape = value[index]
        mapping = {"n": 10, "r": 13, "t": 9, "b": 8, "f": 12}
        if escape in mapping:
            out.append(mapping[escape])
            index += 1
        elif escape in "()\\":
            out.extend(escape.encode("latin-1"))
            index += 1
        elif escape in "\r\n":
            index += 2 if value[index : index + 2] == "\r\n" else 1
        elif escape.isdigit():
            digits = ""
            while index < len(value) and value[index].isdigit() and len(digits) < 3:
                digits += value[index]
                index += 1
            out.append(int(digits, 8) & 0xFF)
        else:
            out.extend(escape.encode("latin-1", errors="replace"))
            index += 1
    return _decode_pdf_string(bytes(out))


def _hex_string(value: str) -> str:
    cleaned = re.sub(r"\s+", "", value)
    if len(cleaned) % 2:
        cleaned += "0"
    try:
        raw = bytes.fromhex(cleaned)
    except ValueError:
        return ""
    return _decode_pdf_string(raw)


def _content_text(content: bytes) -> str:
    text = content.decode("latin-1", errors="replace")
    pieces: list[str] = []
    token = re.compile(r"\((?:\\.|[^\\()])*\)|<[0-9A-Fa-f\s]+>|T\*|Td|TD|ET|BT", re.DOTALL)
    for match in token.finditer(text):
        item = match.group(0)
        if item.startswith("("):
            value = _unescape_pdf_string(item[1:-1])
            if value:
                pieces.append(value)
        elif item.startswith("<"):
            value = _hex_string(item[1:-1])
            if value:
                pieces.append(value)
        elif item in {"Td", "TD", "T*", "ET"}:
            pieces.append("\n")
    return "".join(pieces)


def _extract_with_pypdf(payload: bytes) -> str:
    try:
        from pypdf import PdfReader  # type: ignore
    except ImportError:
        return ""
    try:
        reader = PdfReader(io.BytesIO(payload))
        pages = [(page.extract_text() or "") for page in reader.pages[:20]]
        return "\n".join(pages)
    except Exception:
        return ""


def _stdlib_pdf_text(payload: bytes) -> str:
    chunks: list[str] = []
    stream = re.compile(rb"stream\r?\n(.*?)\r?\nendstream", re.DOTALL)
    for index, match in enumerate(stream.finditer(payload)):
        if index >= MAX_STREAMS:
            break
        header = payload[max(0, match.start() - 400) : match.start()]
        data = match.group(1)
        if b"/FlateDecode" in header:
            try:
                data = zlib.decompress(data)
            except zlib.error:
                continue
        text = _content_text(data)
        if text.strip():
            chunks.append(text)
    return "\n".join(chunks)


def extract_pdf_text(payload: bytes) -> dict[str, Any]:
    if not payload.startswith(b"%PDF") and b"%PDF" not in payload[:1024]:
        return {"ok": False, "text": "", "method": "none", "error": "not a PDF"}
    fast = _extract_with_pypdf(payload)
    if fast.strip():
        return {"ok": True, "text": fast[:MAX_TEXT], "method": "pypdf"}
    fallback = _stdlib_pdf_text(payload)
    fallback = re.sub(r"[ \t]+", " ", fallback)
    fallback = re.sub(r"\n{3,}", "\n\n", fallback).strip()
    if fallback:
        return {"ok": True, "text": fallback[:MAX_TEXT], "method": "stdlib"}
    return {"ok": False, "text": "", "method": "none", "error": "no extractable text (scanned PDF or unsupported font encoding)"}
