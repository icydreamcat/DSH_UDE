# schemas — 跨语言共享 schema

这里是 **source of truth**：Rust engine、agent、Python factory 都按同一份 schema 校验。

计划中的文件：

```text
schemas/
├── document.schema.json    # Document/Composition/Layer/Effect/Keyframe
├── mcp-tools.schema.json   # MCP 工具参数/返回（或由 Rust 生成）
├── report.schema.json      # render.report
├── skill.schema.json       # manifest/SKILL/recipe/references/tests
└── project.schema.json     # 工作区项目元数据
```

## 规则

- 先改 schema，再改实现。
- schema 版本化；字段只增不删（或 major bump）。
- Rust 用 `schemars` 生成/校验；Python 用自带的轻量 validator 读取（stdlib-only）。
- 不把 schema 复制到多处；需要引用时用文件路径/`$ref`。

## 当前

已落地 `skill.schema.json`（2026-10-20）。`document.schema.json` / `report.schema.json` / `mcp-tools.schema.json` 仍是欠账，已记入 [docs/gap-audit.md](../docs/gap-audit.md)。
