"""Layer-scoped category taxonomy for skill review and indexing.

The four skill layers are the top level. Categories only exist *inside* a
layer: `style/editorial` and `technique/typography` are different buckets even
though both end in a design-domain word. Stored ids stay English; the Studio
shows the Chinese labels.
"""

from __future__ import annotations

import copy
import hashlib
import json
import re
from datetime import date
from pathlib import Path
from typing import Any

_SLUG = re.compile(r"[^a-z0-9\-\u4e00-\u9fff]+")

LAYER_ORDER = ["logic", "profile", "style", "technique", "specialty"]

DEFAULT_TAXONOMY: list[dict[str, Any]] = [
    {
        "id": "logic",
        "name": "Logic",
        "nameZh": "逻辑",
        "description": "Universal design logic. Style-specific logic belongs to its style, not here.",
        "categories": [
            {
                "id": "hierarchy",
                "name": "Hierarchy",
                "nameZh": "层级",
                "description": "Reading order and emphasis."
            },
            {
                "id": "contrast",
                "name": "Contrast",
                "nameZh": "对比",
                "description": "Difference in scale, weight, color and space."
            },
            {
                "id": "gestalt",
                "name": "Gestalt",
                "nameZh": "格式塔",
                "description": "Closure, continuity and figure/ground."
            },
            {
                "id": "consistency",
                "name": "Consistency",
                "nameZh": "一致性",
                "description": "Rules applied across a system."
            },
            {
                "id": "psychology",
                "name": "Design psychology",
                "nameZh": "设计心理",
                "description": "Perception, attention, memory and decision load."
            },
            {
                "id": "principles",
                "name": "Design principles",
                "nameZh": "设计原理",
                "description": "General relationships: unity, emphasis, economy, order."
            },
            {
                "id": "aesthetics",
                "name": "Aesthetics",
                "nameZh": "审美",
                "description": "Beauty, taste, elegance, novelty and judgement."
            },
            {
                "id": "process",
                "name": "Process discipline",
                "nameZh": "流程纪律",
                "description": "Plan, batch, checkpoint and verification discipline."
            },
            {
                "id": "other",
                "name": "Other",
                "nameZh": "其他",
                "description": "Unsorted universal logic."
            }
        ]
    },
    {
        "id": "profile",
        "name": "Profile",
        "nameZh": "体裁",
        "description": "Audience, project and channel profiles. Extensible.",
        "categories": [
            {
                "id": "editorial",
                "name": "Editorial",
                "nameZh": "编辑出版",
                "description": "Magazines, books and long-form reading."
            },
            {
                "id": "poster",
                "name": "Poster",
                "nameZh": "海报",
                "description": "Print, exhibition and campaign posters."
            },
            {
                "id": "brand",
                "name": "Brand",
                "nameZh": "品牌",
                "description": "Identity systems and brand language."
            },
            {
                "id": "social",
                "name": "Social",
                "nameZh": "社交",
                "description": "Social posts, carousels and campaign assets."
            },
            {
                "id": "product",
                "name": "Product",
                "nameZh": "产品",
                "description": "Product UI, packaging and launch assets."
            },
            {
                "id": "packaging",
                "name": "Packaging",
                "nameZh": "包装",
                "description": "Packaging systems and shelf presence."
            },
            {
                "id": "web",
                "name": "Web / UI",
                "nameZh": "网页界面",
                "description": "Websites, apps and interface systems."
            },
            {
                "id": "motion",
                "name": "Motion",
                "nameZh": "动态",
                "description": "Motion graphics, video and transitions."
            },
            {
                "id": "environment",
                "name": "Environment",
                "nameZh": "空间环境",
                "description": "Exhibitions, signage and spatial graphics."
            },
            {
                "id": "short-form",
                "name": "Short-form video",
                "nameZh": "短视频",
                "description": "Vertical social video, 6–60 seconds, sound-off and loop-aware."
            },
            {
                "id": "presentation",
                "name": "Presentation / keynote",
                "nameZh": "发布会 / 演讲",
                "description": "Stage, live audience, slides and spoken sequence.",
                "logic": "one claim per slide, stage distance, build and reveal",
                "logicZh": "一页一主张、舞台距离、构建与揭示"
            },
            {
                "id": "title-sequence",
                "name": "Title sequence",
                "nameZh": "片头序列",
                "description": "Film/TV/brand title sequence with typographic and temporal hierarchy."
            },
            {
                "id": "music-video",
                "name": "Music video",
                "nameZh": "音乐视频",
                "description": "Song-driven visual sequence with performance and beat structure."
            },
            {
                "id": "pv",
                "name": "Promotional video",
                "nameZh": "PV / 宣传片",
                "description": "Anime/game promotional video with song structure and impact frames."
            },
            {
                "id": "ui-motion",
                "name": "UI motion",
                "nameZh": "界面动效",
                "description": "Product interface motion for state, feedback and continuity."
            },
            {
                "id": "video-ad",
                "name": "Video ad",
                "nameZh": "视频广告",
                "description": "6/15/30-second ad with hook, offer and CTA across cutdowns."
            },
            {
                "id": "other",
                "name": "Other",
                "nameZh": "其他",
                "description": "Unsorted profile material."
            }
        ]
    },
    {
        "id": "style",
        "name": "Style",
        "nameZh": "风格",
        "description": "Art and design movements. Each style carries its own specific logic.",
        "categories": [
            {
                "id": "constructivism",
                "name": "Constructivism",
                "nameZh": "构成主义",
                "description": "Revolutionary geometric composition.",
                "logic": "diagonal axes, red/black/white, industrial type, photomontage",
                "logicZh": "对角线轴、红黑白、工业字体、照片拼贴"
            },
            {
                "id": "suprematism",
                "name": "Suprematism",
                "nameZh": "至上主义",
                "description": "Pure geometric abstraction.",
                "logic": "floating geometric forms, flat color, white ground, dynamic diagonal",
                "logicZh": "悬浮几何形、平涂色块、白色底、动态对角"
            },
            {
                "id": "de-stijl",
                "name": "De Stijl",
                "nameZh": "风格派",
                "description": "Neoplasticism and orthogonal abstraction.",
                "logic": "orthogonal grid, primary colors, black bars, asymmetry",
                "logicZh": "正交网格、原色、黑色线条、非对称"
            },
            {
                "id": "bauhaus",
                "name": "Bauhaus",
                "nameZh": "包豪斯",
                "description": "Function-first modernist workshop.",
                "logic": "form follows function, geometric primaries, craft + industry, sans-serif",
                "logicZh": "形式追随功能、几何原色、手工艺与工业、无衬线"
            },
            {
                "id": "modernism",
                "name": "Modernism",
                "nameZh": "现代主义",
                "description": "A family of constructed responses to industrial modernity; includes Bauhaus, Constructivism, De Stijl, New Typography, International Typographic Style and global modernisms.",
                "logic": "structure before ornament; grid/asymmetry; geometric abstraction; systematic type; functional colour; photography as evidence; social claim and critique",
                "logicZh": "结构先于装饰；网格/非对称；几何抽象；系统化字体；功能性色彩；摄影作为证据；社会主张与批判"
            },
            {
                "id": "brutalism",
                "name": "Brutalism",
                "nameZh": "粗野主义",
                "description": "Raw, direct and intentionally harsh.",
                "logic": "oversized type, harsh contrast, exposed structure, raw hierarchy",
                "logicZh": "超大字体、强烈对比、暴露结构、原始层级"
            },
            {
                "id": "minimalism",
                "name": "Minimalism",
                "nameZh": "极简主义",
                "description": "Reduction to essential forms.",
                "logic": "whitespace, restrained palette, essential forms, quiet hierarchy",
                "logicZh": "留白、克制色板、基本形、安静层级"
            },
            {
                "id": "postmodernism",
                "name": "Postmodernism",
                "nameZh": "后现代主义",
                "description": "Quotation, irony and mixed references.",
                "logic": "appropriation, irony, mixed styles, decorative excess",
                "logicZh": "挪用、反讽、混合风格、装饰过度"
            },
            {
                "id": "memphis",
                "name": "Memphis",
                "nameZh": "孟菲斯",
                "description": "Playful 1980s geometric design.",
                "logic": "playful geometry, bold patterns, pastel/primary clash, asymmetry",
                "logicZh": "趣味几何、大胆图案、粉彩与原色冲突、非对称"
            },
            {
                "id": "art-deco",
                "name": "Art Deco",
                "nameZh": "装饰艺术",
                "description": "Symmetric ornamental modernism.",
                "logic": "symmetry, stepped forms, metallic accents, ornamental geometry",
                "logicZh": "对称、阶梯形、金属色、装饰几何"
            },
            {
                "id": "pop-art",
                "name": "Pop Art",
                "nameZh": "波普艺术",
                "description": "Mass-culture imagery and repetition.",
                "logic": "mass-culture imagery, flat color, bold outlines, repetition",
                "logicZh": "大众文化图像、平涂色、粗轮廓、重复"
            },
            {
                "id": "y2k",
                "name": "Y2K",
                "nameZh": "千禧风",
                "description": "Early-digital optimism.",
                "logic": "chrome, gloss, tech optimism, pixel/vector mix",
                "logicZh": "镀铬、光泽、技术乐观、像素与矢量混合"
            },
            {
                "id": "vaporwave",
                "name": "Vaporwave",
                "nameZh": "蒸汽波",
                "description": "Retro-digital nostalgia.",
                "logic": "neon gradient, classical bust, grid, retro digital",
                "logicZh": "霓虹渐变、古典雕像、网格、复古数字"
            },
            {
                "id": "maximalism",
                "name": "Maximalism",
                "nameZh": "极繁主义",
                "description": "Dense layering and pattern clash.",
                "logic": "dense layering, pattern clash, saturated color, abundance",
                "logicZh": "密集层叠、图案冲突、高饱和、丰盛"
            },
            {
                "id": "other",
                "name": "Other",
                "nameZh": "其他",
                "description": "Unsorted style material. Add a custom style if needed."
            }
        ]
    },
    {
        "id": "technique",
        "name": "Technique",
        "nameZh": "技法",
        "description": "Concrete production techniques and recipes. Extensible.",
        "categories": [
            {
                "id": "grid",
                "name": "Grid",
                "nameZh": "网格",
                "description": "Constructing and breaking grid systems."
            },
            {
                "id": "typography",
                "name": "Typography",
                "nameZh": "字体",
                "description": "Type size, spacing, pairing and effects."
            },
            {
                "id": "color",
                "name": "Color",
                "nameZh": "色彩",
                "description": "Palette construction and color treatment."
            },
            {
                "id": "texture",
                "name": "Texture",
                "nameZh": "纹理",
                "description": "Grain, halftone and material surfaces."
            },
            {
                "id": "lighting",
                "name": "Lighting",
                "nameZh": "光影",
                "description": "Shadow, glow and light direction."
            },
            {
                "id": "motion",
                "name": "Motion",
                "nameZh": "动效",
                "description": "Timing, keyframes and transitions."
            },
            {
                "id": "image",
                "name": "Image",
                "nameZh": "图像",
                "description": "Composition, crop, fit and image treatment."
            },
            {
                "id": "pattern",
                "name": "Pattern",
                "nameZh": "图案",
                "description": "Repeating motifs and surface patterns."
            },
            {
                "id": "balance",
                "name": "Balance",
                "nameZh": "平衡",
                "description": "Distributing visual weight in a composition."
            },
            {
                "id": "rhythm",
                "name": "Rhythm",
                "nameZh": "节奏",
                "description": "Repetition and interval as pacing."
            },
            {
                "id": "proportion",
                "name": "Proportion",
                "nameZh": "比例",
                "description": "Size and spacing relationships."
            },
            {
                "id": "whitespace",
                "name": "Whitespace",
                "nameZh": "留白",
                "description": "Negative space as structure."
            },
            {
                "id": "composition",
                "name": "Composition",
                "nameZh": "构图",
                "description": "Focal point, path and frame arrangement."
            },
            {
                "id": "alignment",
                "name": "Alignment",
                "nameZh": "对齐",
                "description": "Shared edges and optical alignment."
            },
            {
                "id": "proximity",
                "name": "Proximity",
                "nameZh": "接近",
                "description": "Grouping by distance."
            },
            {
                "id": "repetition",
                "name": "Repetition",
                "nameZh": "重复",
                "description": "Recurring units and motifs."
            },
            {
                "id": "reference",
                "name": "Reference analysis",
                "nameZh": "参考分析",
                "description": "Turning references into buildable specifications."
            },
            {
                "id": "other",
                "name": "Other",
                "nameZh": "其他",
                "description": "Unsorted technique material."
            }
        ]
    },
    {
        "id": "specialty",
        "name": "Specialty",
        "nameZh": "专项",
        "description": "Flat peer specialty packs mounted alongside the four universal design layers.",
        "categories": [
            {"id": "copywriting", "name": "Copywriting", "nameZh": "文案逻辑", "description": ""},
            {"id": "video-ta", "name": "Video / storyboard", "nameZh": "视频与分镜", "description": ""},
            {"id": "audio", "name": "Audio", "nameZh": "音频与声场", "description": ""},
            {"id": "web-interaction", "name": "Web interaction", "nameZh": "现代 Web 交互", "description": ""},
            {"id": "other", "name": "Other", "nameZh": "其他", "description": ""}
        ]
    }
]


def slugify_category(value: str) -> str:
    slug = _SLUG.sub("-", value.strip().lower()).strip("-")
    slug = re.sub(r"-{2,}", "-", slug)
    return slug[:64] or "other"


def _default_layers() -> list[dict[str, Any]]:
    return copy.deepcopy(DEFAULT_TAXONOMY)


def _normalise_layers(raw: Any) -> list[dict[str, Any]]:
    """Accept v2 layers, or migrate a legacy flat v1 category list."""
    if isinstance(raw, dict):
        raw = raw.get("layers", [])
    if not isinstance(raw, list) or not raw:
        return _default_layers()

    by_id: dict[str, dict[str, Any]] = {}
    for item in raw:
        if not isinstance(item, dict) or not item.get("id"):
            continue
        categories = []
        for category in item.get("categories", []):
            if not isinstance(category, dict) or not category.get("id"):
                continue
            categories.append(
                {
                    "id": str(category["id"]),
                    "name": str(category.get("name") or category["id"]),
                    "nameZh": str(category.get("nameZh") or category.get("name") or category["id"]),
                    "description": str(category.get("description") or ""),
                    "logic": str(category.get("logic") or ""),
                    "logicZh": str(category.get("logicZh") or ""),
                    **({"custom": True} if category.get("custom") else {}),
                }
            )
        by_id[str(item["id"])] = {
            "id": str(item["id"]),
            "name": str(item.get("name") or item["id"]),
            "nameZh": str(item.get("nameZh") or item.get("name") or item["id"]),
            "description": str(item.get("description") or ""),
            "categories": categories,
        }

    layers: list[dict[str, Any]] = []
    for layer_id in LAYER_ORDER:
        layer = by_id.pop(layer_id, None)
        if layer is None:
            layer = next((item for item in _default_layers() if item["id"] == layer_id), None)
        if layer is not None:
            layers.append(layer)
    layers.extend(by_id.values())
    for layer in layers:
        if not any(category["id"] == "other" for category in layer["categories"]):
            layer["categories"].append({"id": "other", "name": "Other", "nameZh": "其他", "description": ""})
    return layers


def _migrate_flat(categories: Any) -> list[dict[str, Any]]:
    """Legacy v1 file: preserve unknown ids under `style`."""
    layers = _default_layers()
    if not isinstance(categories, list):
        return layers
    style = next(layer for layer in layers if layer["id"] == "style")
    known = {category["id"] for layer in layers for category in layer["categories"]}
    for item in categories:
        if not isinstance(item, dict) or not item.get("id") or item["id"] in known:
            continue
        style["categories"].append(
            {
                "id": str(item["id"]),
                "name": str(item.get("name") or item["id"]),
                "nameZh": str(item.get("nameZh") or item.get("name") or item["id"]),
                "description": str(item.get("description") or ""),
                "custom": True,
            }
        )
    return layers


def load_taxonomy(knowledge_root: Path) -> list[dict[str, Any]]:
    path = knowledge_root / "categories.json"
    if path.exists():
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
            raw_layers = data.get("layers") if isinstance(data, dict) else None
            if raw_layers:
                return _normalise_layers(raw_layers)
            if isinstance(data, dict) and isinstance(data.get("categories"), list):
                return _migrate_flat(data["categories"])
        except (OSError, json.JSONDecodeError):
            pass
    return _default_layers()


def load_categories(knowledge_root: Path) -> list[dict[str, str]]:
    """Flat compatibility view: every category carries its owning layer."""
    flat: list[dict[str, str]] = []
    for layer in load_taxonomy(knowledge_root):
        for category in layer["categories"]:
            flat.append(
                {
                    **category,
                    "layer": layer["id"],
                    "layerName": layer["name"],
                    "layerNameZh": layer["nameZh"],
                }
            )
    return flat


# Compatibility name used by tests and AI prompts.
DEFAULT_CATEGORIES: list[dict[str, str]] = [
    {
        **category,
        "layer": layer["id"],
        "layerName": layer["name"],
        "layerNameZh": layer["nameZh"],
    }
    for layer in DEFAULT_TAXONOMY
    for category in layer["categories"]
]


def _save(knowledge_root: Path, layers: list[dict[str, Any]]) -> None:
    path = knowledge_root / "categories.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(
        json.dumps(
            {"schemaVersion": 2, "updatedAt": date.today().isoformat(), "layers": layers},
            ensure_ascii=False,
            indent=2,
        )
        + "\n",
        encoding="utf-8",
    )


def add_category(
    knowledge_root: Path,
    *,
    layer: str = "style",
    name: str,
    identifier: str = "",
    description: str = "",
    color: str = "",
    name_zh: str = "",
) -> dict[str, Any]:
    name = name.strip()
    if not name:
        raise ValueError("category name is empty")
    layer = layer if layer in LAYER_ORDER else "style"
    layers = load_taxonomy(knowledge_root)
    target = next((item for item in layers if item["id"] == layer), None)
    if target is None:
        raise ValueError(f"unknown layer {layer!r}")
    raw_identifier = identifier.strip()
    if raw_identifier:
        identifier = slugify_category(raw_identifier)
    elif re.search(r"[a-z0-9]", name.lower()):
        identifier = slugify_category(name)
    else:
        # Chinese-only label: keep the display label but store a stable
        # ASCII id, so manifests/indexes stay English.
        identifier = f"custom-{hashlib.sha1(name.encode('utf-8')).hexdigest()[:8]}"
    existing = next((item for item in target["categories"] if item["id"] == identifier), None)
    if existing:
        return {"ok": True, "exists": True, "category": {**existing, "layer": layer}}
    category = {
        "id": identifier,
        "name": name,
        "nameZh": name_zh.strip() or name,
        "description": description.strip(),
        "color": color.strip(),
        "logic": "",
        "logicZh": "",
        "custom": True,
    }
    target["categories"].append(category)
    _save(knowledge_root, layers)
    return {"ok": True, "exists": False, "category": {**category, "layer": layer}}


def ensure_category(
    knowledge_root: Path,
    layer: str,
    identifier: str,
    fallback: str = "other",
) -> str:
    layer = layer if layer in LAYER_ORDER else "style"
    layers = load_taxonomy(knowledge_root)
    target = next((item for item in layers if item["id"] == layer), None)
    if target is None:
        return fallback
    ids = {item["id"] for item in target["categories"]}
    return identifier if identifier in ids else fallback


def category_label(
    knowledge_root: Path,
    layer: str,
    identifier: str,
    *,
    chinese: bool = True,
) -> str:
    for category in load_categories(knowledge_root):
        if category["layer"] == layer and category["id"] == identifier:
            return category.get("nameZh" if chinese else "name") or category["id"]
    return identifier


def layer_label(layer: str, *, chinese: bool = True) -> str:
    for item in DEFAULT_TAXONOMY:
        if item["id"] == layer:
            return item.get("nameZh" if chinese else "name") or layer
    return layer
