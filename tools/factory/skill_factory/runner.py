"""Execute a generated recipe against the UDE MCP server."""

from __future__ import annotations

import json
import os
import queue
import subprocess
import tempfile
import threading
from pathlib import Path
from typing import Any

from .yaml_lite import loads_flow_map

PROTOCOL = "2026-07-28"


class McpError(RuntimeError):
    pass


def find_binary(repo_root: Path) -> Path | None:
    import os

    configured = os.environ.get("UDE_BIN")
    candidates = [
        Path(configured) if configured else None,
        repo_root / "engine" / "target" / "release" / "ude.exe",
        repo_root / "engine" / "target" / "debug" / "ude.exe",
        repo_root / "engine" / "target" / "release" / "ude",
        repo_root / "engine" / "target" / "debug" / "ude",
    ]
    for candidate in candidates:
        if candidate and candidate.exists():
            return candidate
    return None


class Mcp:
    def __init__(self, binary: Path, workspace: Path) -> None:
        self.binary = binary
        self.workspace = workspace
        self.process: subprocess.Popen[str] | None = None
        self.lines: queue.Queue[str | None] = queue.Queue()
        self.next_id = 1

    def __enter__(self) -> "Mcp":
        self.process = subprocess.Popen(
            [str(self.binary), "mcp", "--stdio"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            text=True,
            encoding="utf-8",
            env={**os.environ, "UDE_WORKSPACE": str(self.workspace)},
        )
        assert self.process.stdout is not None
        threading.Thread(target=self._read, daemon=True).start()
        self.call(
            "initialize",
            {
                "protocolVersion": PROTOCOL,
                "capabilities": {},
                "clientInfo": {"name": "ude-skill-factory", "version": "0.1.0"},
            },
        )
        self.notify("notifications/initialized")
        return self

    def __exit__(self, *_exc: object) -> None:
        if self.process and self.process.poll() is None:
            self.process.terminate()
            try:
                self.process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self.process.kill()
                self.process.wait(timeout=5)
        if self.process:
            for stream in (self.process.stdin, self.process.stdout):
                if stream is not None:
                    stream.close()

    def _read(self) -> None:
        assert self.process and self.process.stdout
        for line in self.process.stdout:
            self.lines.put(line)
        self.lines.put(None)

    def _write(self, payload: dict[str, Any]) -> None:
        assert self.process and self.process.stdin
        self.process.stdin.write(json.dumps(payload, ensure_ascii=False) + "\n")
        self.process.stdin.flush()

    def notify(self, method: str, params: dict[str, Any] | None = None) -> None:
        self._write({"jsonrpc": "2.0", "method": method, "params": params or {}})

    def call(self, method: str, params: dict[str, Any] | None = None, timeout: float = 120.0) -> Any:
        request_id = self.next_id
        self.next_id += 1
        self._write({"jsonrpc": "2.0", "id": request_id, "method": method, "params": params or {}})
        while True:
            try:
                line = self.lines.get(timeout=timeout)
            except queue.Empty as error:
                raise McpError(f"{method} timed out") from error
            if line is None:
                raise McpError(f"{method}: engine exited")
            message = json.loads(line)
            if message.get("id") != request_id:
                continue
            if "error" in message:
                error = message["error"]
                raise McpError(f"{method}: {error.get('code')}: {error.get('message')}")
            return message.get("result")

    def tool(self, name: str, arguments: dict[str, Any]) -> dict[str, Any]:
        result = self.call("tools/call", {"name": name, "arguments": arguments})
        if result.get("isError"):
            text = next((item.get("text") for item in result.get("content", []) if item.get("type") == "text"), "")
            raise McpError(f"{name}: {text}")
        text = next((item.get("text") for item in result.get("content", []) if item.get("type") == "text"), None)
        if text is None:
            raise McpError(f"{name}: no JSON text result")
        return json.loads(text)


def run_recipe(
    package: Path,
    *,
    repo_root: Path,
    binary: Path | None = None,
    workspace: Path | None = None,
) -> dict[str, Any]:
    recipe_path = package / "recipe.yaml"
    if not recipe_path.exists():
        raise ValueError("recipe.yaml is missing")
    recipe = loads_flow_map(recipe_path.read_text(encoding="utf-8"))
    executable = binary or find_binary(repo_root)
    if executable is None:
        raise ValueError("no ude binary; build engine or set UDE_BIN")
    temporary = tempfile.TemporaryDirectory() if workspace is None else None
    work = workspace or Path(temporary.name)
    try:
        results = []
        render = None
        with Mcp(executable, work) as client:
            for index, step in enumerate(recipe["steps"]):
                name = step["tool"]
                arguments = step.get("params") or {}
                response = client.tool(name, arguments)
                results.append({"index": index, "tool": name, "ok": True})
                if name == "render_preview":
                    render = response
        return {
            "ok": True,
            "steps": len(results),
            "workspace": str(work),
            "render": render,
            "results": results,
        }
    finally:
        if temporary is not None:
            temporary.cleanup()
