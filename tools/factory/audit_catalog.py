#!/usr/bin/env python3
"""Full catalog audit: structure, routes, variants, aliases and runtime readiness."""
from __future__ import annotations
import argparse, json, re, sys
from collections import Counter, defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from skill_factory.yaml_lite import loads_flow_map  # noqa: E402

LAYERS = {"logic", "profile", "style", "technique"}
LEVELS = {"native", "approximated", "blocked"}
SECTIONS = {
    "technique": [["## Thesis"], ["## Look", "## Rule"], ["## Operation", "## Procedure"], ["## UDE tool flow"], ["## Checks"]],
    "style": [["## Thesis"], ["## Visual grammar"], ["## Process"], ["## Misuses", "## Misreadings"], ["## Checks"]],
    "profile": [["## Thesis"], ["## Summary"], ["## Checks"]],
    "logic": [["## Thesis"], ["## Rule"]],
}

def main() -> int:
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--workspace", default="output")
    ap.add_argument("--out", default="reference-analysis/catalog-audit.json")
    args=ap.parse_args()
    workspace=Path(args.workspace).resolve(); research=workspace/"research"
    errors=[]; warnings=[]; skills={}; duplicates=[]; near=[]
    for package in sorted(research.glob("*/draft")):
        mp=package/"manifest.yaml"
        if not mp.exists(): continue
        try: m=loads_flow_map(mp.read_text(encoding="utf-8"))
        except ValueError as e: errors.append(f"{package.parent.name}: manifest {e}"); continue
        sid=m.get("id"); layer=m.get("layer")
        if sid in skills: duplicates.append(sid)
        skills[sid]={"id":sid,"layer":layer,"category":m.get("category"),"name":m.get("name"),
                     "path":str(package.relative_to(workspace)),"executable":bool(m.get("executable")),
                     "implementation":m.get("implementation") or {}, "variant_of":m.get("variant_of"), "routes":[]}
        if layer not in LAYERS: errors.append(f"{sid}: invalid layer {layer!r}")
        skill_path=package/"SKILL.md"
        if not skill_path.exists(): errors.append(f"{sid}: missing SKILL.md"); continue
        text=skill_path.read_text(encoding="utf-8")
        for group in SECTIONS.get(layer,[]):
            if not any(section in text for section in group):
                warnings.append(f"{sid}: missing section {' / '.join(group)}")
        recipe=package/"recipe.yaml"
        if layer=="technique":
            imp=m.get("implementation") or {}
            if not recipe.exists() and imp.get("level") != "blocked":
                errors.append(f"{sid}: technique missing recipe")
            if imp.get("level") not in LEVELS: errors.append(f"{sid}: invalid implementation level")
            if imp.get("level")=="approximated":
                missing=imp.get("missing") or []
                if not missing: errors.append(f"{sid}: approximated with no missing capability")
                elif any("approximation" in str(x).lower() or "some behaviour" in str(x).lower() for x in missing):
                    warnings.append(f"{sid}: generic missing string")
        c=m.get("style_contract") or {}
        for route in c.get("routes",[]):
            target=route.get("skill") if isinstance(route,dict) else None
            if target: skills[sid]["routes"].append(target)
        for target in m.get("technique_routes",[]) or []:
            if target: skills[sid]["routes"].append(target)

    # route targets
    for sid,node in skills.items():
        if node.get("variant_of") and node["variant_of"] not in skills:
            errors.append(f"{sid}: variant_of missing {node['variant_of']}")
        for target in node["routes"]:
            if target not in skills: errors.append(f"{sid}: route target missing {target}")
            elif skills[target]["layer"]!="technique": warnings.append(f"{sid}: route target {target} is {skills[target]['layer']}")
    # variants
    style_variants=[]
    svp=research/"_style_variants.json"
    if svp.exists():
        data=json.loads(svp.read_text(encoding="utf-8")); seen=set()
        for v in data.get("variants",[]):
            vid=v.get("id"); base=v.get("variant_of")
            if vid in seen: errors.append(f"style variant duplicate {vid}")
            seen.add(vid); style_variants.append(vid)
            if base not in skills: errors.append(f"style variant {vid}: base missing {base}")
        # duplicate targets for same source
        bysource=Counter(v.get("source") for v in data.get("variants",[]))
        for source,count in bysource.items():
            if source and count>1: warnings.append(f"source {source}: {count} style variants")
    # aliases
    apath=research/"_aliases.json"; aliases={}
    if apath.exists():
        aliases=json.loads(apath.read_text(encoding="utf-8")).get("aliases",{})
        for alias,canonical in aliases.items():
            if canonical not in skills: errors.append(f"alias {alias}: missing {canonical}")
            if alias in skills: errors.append(f"alias {alias}: still top-level")
    # duplicate names normalized
    names=Counter(re.sub(r"[^a-z0-9]+","",(s.get("name") or "").lower()) for s in skills.values())
    for name,count in names.items():
        if name and count>1: near.append({"name":name,"count":count})
    layers=Counter(s["layer"] for s in skills.values())
    report={"ok":not errors,"counts":{"skills":len(skills),**layers,"style_variants":len(style_variants),"aliases":len(aliases)},
            "errors":errors,"warnings":warnings,"duplicates":duplicates,"duplicate_names":near,
            "skills":list(skills.values()),"style_variants":style_variants,"aliases":aliases}
    out=workspace/args.out; out.parent.mkdir(parents=True,exist_ok=True)
    out.write_text(json.dumps(report,ensure_ascii=False,indent=2)+"\n",encoding="utf-8")
    print(f"skills {len(skills)} {dict(layers)} style_variants {len(style_variants)} aliases {len(aliases)}")
    print(f"errors {len(errors)} warnings {len(warnings)} duplicates {len(duplicates)} duplicate_names {len(near)}")
    for e in errors[:20]: print("ERROR",e)
    for w in warnings[:20]: print("WARN",w)
    return 0 if not errors else 1
if __name__=="__main__": raise SystemExit(main())
