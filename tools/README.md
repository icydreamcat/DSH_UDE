# tools — 补充工具

这里放**不属于引擎核心、也不属于 agent preset** 的工具。

```text
tools/
├── factory/   # Skill Factory：Python 研究/分析/起草/验证流水线
├── dev/       # 开发脚本：环境检查、fixture、批量任务
└── bin/       # 本地二进制（gitignore）
```

## 规则

- 二进制不进仓库；`tools/bin/*` 已 gitignore。
- Factory 的抓取原文、分析中间件、draft 写入 `UDE_WORKSPACE/research/`，不提交。
- 发布到 `knowledge/` 的只有小型文本（manifest/SKILL/recipe/references/tests）。
- 不在 tools 里重实现引擎逻辑；需要引擎能力时调 MCP 或 CLI。
- Python 用独立 venv；不把 `.venv` 提交。

## 当前

Factory v1.2 已实现 URL/PDF collect、AI/heuristic 初筛、图片 palette 测量、TF-IDF 去重、Review Studio、自定义分类、`distill` / `validate` / `run` / `publish`。入口 [`factory/ude_skill.py`](factory/ude_skill.py)，契约见 [`docs/skill-schema.md`](../docs/skill-schema.md)。
