"""One-time, cached Chinese translation for human review.

The source fields stay English. A translation is cached beside the package and
keyed by a content hash, so the Studio can switch original/Chinese without
paying for the same text twice. If no translation provider is configured, only
tag labels are filled from the local glossary.
"""

from __future__ import annotations

import hashlib
import json
import os
import shlex
import subprocess
import urllib.error
import urllib.request
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

from .tags import tag_labels


class TranslationError(RuntimeError):
    pass


def _now() -> str:
    return datetime.now(timezone.utc).isoformat(timespec="seconds")


def _config(config_path: Path | None = None) -> dict[str, str]:
    persisted: dict[str, Any] = {}
    if config_path and config_path.exists():
        try:
            value = json.loads(config_path.read_text(encoding="utf-8"))
            if isinstance(value, dict):
                persisted = value
        except (OSError, json.JSONDecodeError):
            persisted = {}

    def pick(env_name: str, file_name: str, fallback: str = "") -> str:
        env_value = os.environ.get(env_name)
        if env_value:
            return env_value
        file_value = persisted.get(file_name)
        return str(file_value) if file_value else fallback

    return {
        "provider": pick("UDE_TRANSLATE_PROVIDER", "provider")
        or os.environ.get("UDE_LLM_PROVIDER", ""),
        "base_url": pick("UDE_TRANSLATE_BASE_URL", "base_url")
        or os.environ.get("UDE_LLM_BASE_URL", "")
        or "https://api.openai.com/v1",
        "api_key": pick("UDE_TRANSLATE_API_KEY", "api_key")
        or os.environ.get("UDE_LLM_API_KEY", ""),
        "model": pick("UDE_TRANSLATE_MODEL", "model")
        or os.environ.get("UDE_LLM_MODEL", "")
        or "gpt-4o-mini",
        "command": pick("UDE_TRANSLATE_COMMAND", "command")
        or os.environ.get("UDE_LLM_COMMAND", ""),
        "timeout": pick("UDE_TRANSLATE_TIMEOUT", "timeout")
        or os.environ.get("UDE_LLM_TIMEOUT", "")
        or "60",
    }


def _payload(manifest: dict[str, Any], ai: dict[str, Any]) -> dict[str, Any]:
    tags = [str(tag) for tag in (manifest.get("tags") or ai.get("tags") or [])]
    claims = [
        str(item.get("claim") or "")
        for item in (ai.get("claims") or [])
        if isinstance(item, dict) and item.get("claim")
    ]
    return {
        "summary": str(manifest.get("summary") or ai.get("summary") or ""),
        "thesis": str(manifest.get("thesis") or ai.get("thesis") or ""),
        "claims": claims,
        "tags": tags,
    }


def _hash(payload: dict[str, Any]) -> str:
    encoded = json.dumps(payload, ensure_ascii=False, sort_keys=True).encode("utf-8")
    return hashlib.sha256(encoded).hexdigest()


def _prompt(payload: dict[str, Any]) -> str:
    data = json.dumps(payload, ensure_ascii=False)
    return (
        "Translate the following design-skill review fields from English to Simplified Chinese. "
        "Return only a JSON object with keys summary, thesis, claims (array of strings in the same order). "
        "Keep proper nouns, tool names, URLs, IDs and numbers unchanged. Do not add facts. "
        f"Input: {data}"
    )


def _parse_json(text: str) -> dict[str, Any]:
    stripped = text.strip()
    if stripped.startswith("```"):
        stripped = stripped.strip("`")
        if stripped.startswith("json"):
            stripped = stripped[4:].strip()
    try:
        value = json.loads(stripped)
    except json.JSONDecodeError as error:
        start = stripped.find("{")
        end = stripped.rfind("}")
        if start < 0 or end <= start:
            raise TranslationError(f"translation provider returned non-JSON: {text[:200]}") from error
        try:
            value = json.loads(stripped[start : end + 1])
        except json.JSONDecodeError as nested:
            raise TranslationError(f"translation provider returned invalid JSON: {text[:200]}") from nested
    if not isinstance(value, dict):
        raise TranslationError("translation provider returned a non-object")
    return value


def _openai(prompt: str, config: dict[str, str]) -> tuple[dict[str, Any], str]:
    url = config["base_url"].rstrip("/") + "/chat/completions"
    body = json.dumps(
        {
            "model": config["model"],
            "temperature": 0,
            "messages": [
                {
                    "role": "system",
                    "content": "You are a precise Chinese translation layer. Preserve meaning; never invent.",
                },
                {"role": "user", "content": prompt},
            ],
        },
        ensure_ascii=False,
    ).encode("utf-8")
    headers = {"Content-Type": "application/json"}
    if config["api_key"]:
        headers["Authorization"] = f"Bearer {config['api_key']}"
    request = urllib.request.Request(url, data=body, headers=headers, method="POST")
    try:
        with urllib.request.urlopen(request, timeout=float(config["timeout"])) as response:
            data = json.loads(response.read().decode("utf-8"))
    except (OSError, urllib.error.URLError, json.JSONDecodeError) as error:
        raise TranslationError(f"translation request failed: {error}") from error
    try:
        text = data["choices"][0]["message"]["content"]
    except (KeyError, IndexError, TypeError) as error:
        raise TranslationError(f"translation response has no message: {str(data)[:200]}") from error
    return _parse_json(str(text)), config["model"]


def _command(prompt: str, config: dict[str, str]) -> tuple[dict[str, Any], str]:
    args = shlex.split(config["command"])
    if not args:
        raise TranslationError("translation command is empty")
    completed = subprocess.run(
        args,
        input=json.dumps({"prompt": prompt}, ensure_ascii=False).encode("utf-8"),
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        timeout=float(config["timeout"]),
        check=False,
    )
    if completed.returncode != 0:
        raise TranslationError(
            f"translation command failed ({completed.returncode}): {completed.stderr.decode(errors='replace')[:300]}"
        )
    return _parse_json(completed.stdout.decode("utf-8")), "command"


def _normalise(value: dict[str, Any], payload: dict[str, Any], provider: str, model: str) -> dict[str, Any]:
    claims = value.get("claims")
    translated_claims = (
        [str(item) for item in claims]
        if isinstance(claims, list) and len(claims) == len(payload["claims"])
        else []
    )
    summary = str(value.get("summary") or "").strip()
    thesis = str(value.get("thesis") or "").strip()
    if not summary and not thesis and not translated_claims:
        raise TranslationError("translation provider returned no usable fields")
    return {
        "schemaVersion": 1,
        "sourceHash": _hash(payload),
        "provider": provider,
        "model": model,
        "translatedAt": _now(),
        "zh": {
            "summary": summary,
            "thesis": thesis,
            "claims": translated_claims,
            "tagLabels": tag_labels(payload["tags"]),
        },
    }


def translate_package(
    package: Path,
    *,
    force: bool = False,
    config_path: Path | None = None,
) -> dict[str, Any]:
    """Translate visible review fields once and cache them beside the package."""
    from .yaml_lite import loads_flow_map

    manifest_path = package / "manifest.yaml"
    if not manifest_path.exists():
        raise TranslationError("package has no manifest.yaml")
    manifest = loads_flow_map(manifest_path.read_text(encoding="utf-8"))
    ai_path = package / "ai_review.json"
    ai = json.loads(ai_path.read_text(encoding="utf-8")) if ai_path.exists() else {}
    payload = _payload(manifest, ai)
    cache_path = package / "translations.zh.json"
    if cache_path.exists() and not force:
        try:
            cached = json.loads(cache_path.read_text(encoding="utf-8"))
            if cached.get("sourceHash") == _hash(payload):
                return {"ok": True, "cached": True, "translation": cached, "warning": ""}
        except (OSError, json.JSONDecodeError):
            pass

    config = _config(config_path)
    warning = ""
    try:
        if config["command"]:
            value, model = _command(_prompt(payload), config)
            provider = "command"
        elif config["api_key"] or config["provider"] == "openai":
            value, model = _openai(_prompt(payload), config)
            provider = "openai"
        else:
            raise TranslationError("no translation provider configured")
        translation = _normalise(value, payload, provider, model)
    except (TranslationError, OSError, subprocess.SubprocessError) as error:
        warning = str(error)
        translation = {
            "schemaVersion": 1,
            "sourceHash": _hash(payload),
            "provider": "dictionary",
            "model": "",
            "translatedAt": _now(),
            "zh": {
                "summary": "",
                "thesis": "",
                "claims": [],
                "tagLabels": tag_labels(payload["tags"]),
            },
        }
    cache_path.write_text(json.dumps(translation, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return {"ok": True, "cached": False, "translation": translation, "warning": warning}


def translation_status(package: Path, translation: dict[str, Any] | None) -> str:
    if not translation:
        return "missing"
    try:
        from .yaml_lite import loads_flow_map

        manifest = loads_flow_map((package / "manifest.yaml").read_text(encoding="utf-8"))
        ai_path = package / "ai_review.json"
        ai = json.loads(ai_path.read_text(encoding="utf-8")) if ai_path.exists() else {}
        return "fresh" if translation.get("sourceHash") == _hash(_payload(manifest, ai)) else "stale"
    except (OSError, ValueError, json.JSONDecodeError):
        return "stale"
