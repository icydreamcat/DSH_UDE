#!/usr/bin/env python3
"""Layer-by-layer A/B for ude-vectorize.

Fixed source and fixed upstream parameters; each variant changes one switch.
"""
import argparse
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image
import numpy as np


BASE = [
    "--hierarchical", "mosaic",
    "--underlay",
    "--good-min-area", "30",
    "--merge-diff", "30",
    "--max-objects", "1200",
    "--min-area", "4",
    "--max-dimension", "650",
    "--simplify", "0.6",
    "--bleed", "1",
    "--frontend", "hierarchical",
]

VARIANTS = {
    "baseline": [],
    "L1-L3 tree": ["--frontend", "tree"],
    "L4-L5 stacked": ["--hierarchical", "stacked"],
    "L6 legacy fit": ["--legacy-fit"],
    "L7 evenodd": ["--evenodd"],
    "F8 edges": ["--edges", "--min-stroke-support", "0.1"],
    "P0 guided": ["--smooth", "guided"],
    "P1 no merge": ["--merge-diff=-1"],
    "P1 gradient merge": ["--gradient-merge"],
    "P2 boundary lines": ["--boundary-lines"],
    "P3 no underlay": ["--no-underlay"],
}


def override(args, extra):
    result = list(args)
    boolean = {"--edges", "--legacy-fit", "--evenodd", "--boundary-lines", "--underlay", "--no-underlay"}
    i = 0
    while i < len(extra):
        token = extra[i]
        if token == "--no-underlay":
            if "--underlay" in result:
                result.remove("--underlay")
            result.append(token)
            i += 1
            continue
        if token.startswith("--") and "=" in token:
            flag = token.split("=", 1)[0]
            while flag in result:
                index = result.index(flag)
                result.pop(index)
                if index < len(result) and not result[index].startswith("--"):
                    result.pop(index)
            result.append(token)
            i += 1
            continue
        if token in boolean:
            result.append(token)
            i += 1
            continue
        if i + 1 < len(extra):
            flag = token
            value = extra[i + 1]
            while flag in result:
                index = result.index(flag)
                result.pop(index)
                if index < len(result) and not result[index].startswith("--"):
                    result.pop(index)
            result.extend([flag, value])
            i += 2
            continue
        result.append(token)
        i += 1
    return result


def render(edge, svg, png, width, height):
    subprocess.run([
        edge, "--headless", "--disable-gpu",
        f"--screenshot={png}", f"--window-size={width},{height}",
        Path(svg).resolve().as_uri(),
    ], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def psnr(source, rendered):
    a = np.asarray(Image.open(source).convert("RGB"), dtype=np.float32)
    b = np.asarray(Image.open(rendered).convert("RGB").resize((a.shape[1], a.shape[0])), dtype=np.float32)
    mse = ((a - b) ** 2).mean()
    return 10 * np.log10(255 * 255 / max(mse, 1e-9))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--binary", required=True)
    ap.add_argument("--source", required=True)
    ap.add_argument("--out-dir", required=True)
    ap.add_argument("--edge", required=True)
    ap.add_argument("--width", type=int, default=650)
    ap.add_argument("--height", type=int, default=500)
    args = ap.parse_args()
    out = Path(args.out_dir)
    out.mkdir(parents=True, exist_ok=True)

    rows = []
    for name, extra in VARIANTS.items():
        scene = out / (name.replace(" ", "-").replace("/", "-") + ".json")
        svg = out / (name.replace(" ", "-").replace("/", "-") + ".svg")
        png = out / (name.replace(" ", "-").replace("/", "-") + ".png")
        cmd = [args.binary, args.source, "--out", str(scene), "--svg", str(svg)] + override(BASE, extra)
        result = subprocess.run(cmd, text=True, capture_output=True)
        if result.returncode != 0:
            print(f"{name}: FAILED {result.stderr.strip()[:200]}")
            continue
        data = json.loads(scene.read_text(encoding="utf-8"))
        render(args.edge, svg, png, args.width, args.height)
        m = data["metrics"]
        rows.append({
            "variant": name,
            "objects": m["objects"],
            "paths": m["paths"],
            "layers": m["layers"],
            "coverage": m["coverage"],
            "uncovered": m["uncovered"],
            "psnr": round(psnr(args.source, png), 2),
        })

    print("| variant | objects | paths | layers | coverage | uncovered | PSNR |")
    print("|---|---:|---:|---:|---:|---:|---:|")
    for row in rows:
        print(f"| {row['variant']} | {row['objects']} | {row['paths']} | {row['layers']} | {row['coverage']} | {row['uncovered']} | {row['psnr']} |")


if __name__ == "__main__":
    main()
