#!/usr/bin/env python3
"""Assign short stable codes per layer and emit a compact route map."""
from __future__ import annotations
import argparse, json, re, sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent))
from skill_factory.yaml_lite import loads_flow_map, dumps_flow_map  # noqa: E402

PREFIX={"logic":"L","profile":"P","style":"S","technique":"T"}
WIDTH={"logic":2,"profile":2,"style":2,"technique":3}

def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--workspace", default="output")
    ap.add_argument("--write-manifests", action="store_true")
    args=ap.parse_args()
    ws=Path(args.workspace).resolve(); research=ws/"research"
    registry_path=research/"_skill_codes.json"
    registry=json.loads(registry_path.read_text(encoding="utf-8")) if registry_path.exists() else {"schema":1,"codes":{}}
    used={v["code"] for v in registry["codes"].values() if v.get("code")}
    packages=[]
    for p in sorted(research.glob("*/draft")):
        mp=p/"manifest.yaml"
        if not mp.exists(): continue
        m=loads_flow_map(mp.read_text(encoding="utf-8"))
        packages.append((p,m))
    # assign missing in stable sorted order
    for layer in ["logic","profile","style","technique"]:
        nodes=[(p,m) for p,m in packages if m.get("layer")==layer]
        nodes.sort(key=lambda x: str(x[1].get("id")))
        n=1
        for p,m in nodes:
            sid=m.get("id"); code=m.get("code") or registry["codes"].get(sid,{}).get("code")
            if not code:
                while True:
                    candidate=f"{PREFIX[layer]}{n:0{WIDTH[layer]}d}"; n+=1
                    if candidate not in used: break
                code=candidate
            used.add(code)
            registry["codes"][sid]={"code":code,"layer":layer,"path":str(p.parent.relative_to(ws))}
            if m.get("code")!=code:
                m["code"]=code
                if args.write_manifests: p.joinpath("manifest.yaml").write_text(dumps_flow_map(m),encoding="utf-8")
    # style variants
    sv=research/"_style_variants.json"; svs=[]
    if sv.exists():
        data=json.loads(sv.read_text(encoding="utf-8"))
        for i,v in enumerate(data.get("variants",[]),1):
            base=registry["codes"].get(v.get("variant_of"),{}).get("code")
            code=f"{base}.{i:02d}" if base else f"SV{i:03d}"
            v["code"]=code; svs.append({**v,"code":code})
        sv.write_text(json.dumps(data,ensure_ascii=False,indent=2)+"\n",encoding="utf-8")
    # technique variants
    tv=[]
    for p,m in packages:
        vp=p/"variants.yaml"
        if not vp.exists(): continue
        data=loads_flow_map(vp.read_text(encoding="utf-8")); base=registry["codes"].get(m.get("id"),{}).get("code")
        for i,v in enumerate(data.get("variants",[]),1):
            code=f"{base}.{i:02d}" if base else f"TV{i:03d}"
            tv.append({"code":code,"base":m.get("id"),**v})
    registry_path.write_text(json.dumps(registry,ensure_ascii=False,indent=2)+"\n",encoding="utf-8")
    # compact routes
    routes=[]
    for p,m in packages:
        sid=m.get("id"); code=m.get("code")
        targets=[]
        c=m.get("style_contract") or {}
        for r in c.get("routes",[]):
            t=r.get("skill") if isinstance(r,dict) else None
            if t: targets.append(t)
        for t in m.get("technique_routes",[]) or []: targets.append(t)
        if targets:
            routes.append({"from":code,"id":sid,"layer":m.get("layer"),"to":[{"code":registry["codes"].get(t,{}).get("code"),"id":t} for t in dict.fromkeys(targets)]})
    modules=[]
    module_path=research/"_style_modules.json"
    if module_path.exists():
        modules=json.loads(module_path.read_text(encoding="utf-8")).get("modules",[])
    module_edges=[]
    for p,m in packages:
        if m.get("layer")=="style" and m.get("module_routes"):
            module_edges.append({"from":m.get("code"),"id":m.get("id"),"to":m.get("module_routes")})
    source_variants=[]
    tvpath=research/"_technique_variants.json"
    if tvpath.exists():
        for v in json.loads(tvpath.read_text(encoding="utf-8")).get("variants",[]):
            source_variants.append({"from":registry["codes"].get(v.get("id"),{}).get("code"),"id":v.get("id"),"to":registry["codes"].get(v.get("variant_of"),{}).get("code"),"target":v.get("variant_of"),"kind":v.get("kind")})
    out={"schema":1,"codes":registry["codes"],"style_variants":svs,"technique_variants":tv,"source_variants":source_variants,"routes":routes,"modules":modules,"module_edges":module_edges}
    (ws/"reference-analysis"/"route-map.json").write_text(json.dumps(out,ensure_ascii=False,indent=2)+"\n",encoding="utf-8")
    lines=["# Short route map","","Codes are stable; new skills get the next number.",""]
    for layer in ["style","profile","technique","logic"]:
        nodes=[(m.get("code"),m.get("id")) for p,m in packages if m.get("layer")==layer]
        lines += [f"## {layer}","", " | ".join(f"`{c}` {i}" for c,i in nodes),""]
    if modules:
        lines += ["## Modules","", " | ".join(f"`{m['code']}` {m['id']}" for m in modules),""]
        lines += ["## Module edges",""]
        for e in module_edges:
            lines.append(f"- `{e['from']}` {e['id']} → {', '.join(f'`{x}`' for x in e['to'])}")
        lines += ["## Edges",""]
    for r in routes:
        to=", ".join(f"`{x['code']}`" for x in r["to"] if x["code"])
        lines.append(f"- `{r['from']}` {r['id']} → {to}")
    (ws/"reference-analysis"/"route-map.md").write_text("\n".join(lines)+"\n",encoding="utf-8")
    print(f"codes {len(registry['codes'])} style_variants {len(svs)} technique_variants {len(tv)} edges {len(routes)}")

if __name__=="__main__": main()
