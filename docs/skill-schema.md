# 知识包数据模式与校验方法

> 配套：[architecture.md](architecture.md)、[factory README](../tools/factory/README.md)。
> Schema 源文件：[schemas/skill.schema.json](../schemas/skill.schema.json)。

## 1. 知识包组成

可执行知识包的文件分工如下。

```text
manifest.yaml    # 选择器 + 证据入口
SKILL.md         # 智能体使用的判断依据、适用范围和操作步骤
recipe.yaml      # 工具名称及参数
references.json  # URL/作者/license/测量/confidence
tests/brief.json # 测试任务与预期结果
CHANGELOG.md
```

未提供 `recipe.yaml` 的技法包仅供参考。

## 2. 目录

```text
knowledge/
  index.json
  skills/
    logic/<id>/
    profiles/<id>/
    styles/<id>/
    techniques/<id>/
  specialties/<id>/
```

待审草稿保存在运行工作区。

```text
<UDE_WORKSPACE>/research/<slug>/draft/
  manifest.yaml recipe.yaml SKILL.md
  references.json tests/brief.json
  ai_review.json review.json dedupe.json
  analysis.json claims.jsonl sources.jsonl
  validation.json review.md CHANGELOG.md
```

`review.json` 是人工审核状态；`ai_review.json` 是初筛结果。`review.json` 的 status：
`pending | approved | rejected | hold | published`。

![UDE Skill Studio](assets/skill-studio.png)

常规知识包经人工批准后发布到 `knowledge/`。系统级流程规则须由仓库负责人明确授权，并以 `system-policy` 记录。

## 3. Manifest

```yaml
id: "modernism"
layer: "style"           # logic | profile | style | technique
category: "modernism"     # 必须属于该 layer 的分类
name: "Modernism"
version: "0.1.0"
status: "draft"          # draft | agent-reviewed | human-approved | published | deprecated
thesis: "…"
when: ["poster", "editorial"]
when_not: ["ornate", "grunge"]
requires: ["text", "image", "effects"]
conflicts: []
logic: []                # 引用的 logic 原理 id；style/profile/technique 可填
always: false            # true 表示 core_logic；流程守则/常驻原理使用
parameters: {}            # 具体项目值放 plan，不把模板写进 skill
checks: ["…"]
references_file: "references.json"
tags: ["poster"]
source: {"kind": "design", "design_sha256": "…"}
```

`checks` 列出预期检查项，v1 仅保存这些引用。

### 3.1 风格与技法之间的关系

`layer: style` 的知识包通过 `style_contract` 描述选择规则。以下示例展示逻辑结构，使用 `yaml_lite` 时需将嵌套对象写为单行 JSON 值。

```yaml
style_contract:
  start_from: ["artefact", "audience", "content", "reading_order", "constraints"]
  principles: ["structure before ornament", "construct from relations"]
  routes:
    - need: "structure"
      skill: "grid-system"
      range: "8-12 columns typical; asymmetry composed"
    - need: "type"
      skill: "typography-and-scale"
      range: "3-5 levels; ratio 1.2-1.333"
  boundaries: ["do not preload every technique", "do not decide exact colours"]
  gates: ["need stated before style", "each technique inside the range or deviation justified"]
```

风格包给出技法选择依据、适用区间及排除条件。具体内容、色值、字体与网格尺寸来自任务要求和设计计划。可选的 `style_contract` 供分配过程读取。随包提供的 `recipe.yaml` 用于验证操作的可执行性。

### 3.2 风格库的组织方式

风格包可使用 `library.yaml` 定义章节与条目。

```yaml
schemaVersion: 1
id: modernism
name: Modernism
status: draft
requiredSections: ["Start with the need", "Technique routing", "Operation cards"]
entries:
  - {id: principles, section: "The instruction", kind: principle, status: accepted}
  - {id: routing, section: "Technique routing", kind: technique-routing, status: accepted}
```

- `SKILL.md` 是编译后的可读版本；`library.yaml` 记录库结构。
- 新素材先归入现有库的 section，不默认新建 style skill。
- Studio 做库级检查：缺失 section、重复 section、重复条目、同一 `need` 的冲突 route。
- 库未整理（`organized: false`）时，不应整体批准。

## 4. Recipe

```yaml
id: "rectangle-example"
version: 1
steps: [{"tool":"doc_create","params":{"width":800,"height":600}},{"tool":"layer_add","params":{"x":80,"y":120,"w":640,"h":220,"fill":"#20241C"}},{"tool":"render_preview","params":{"scale":0.5}}]
expect: ["report.layer_count == 1"]
```

- `steps[].tool` 必须是当前 `engine` 的 MCP 工具名。
- `steps[].params` 是对应工具的参数对象。
- 最多 80 步；超出时截断并写 warning（validator 会报）。
- `run` 启动 `ude mcp --stdio` 执行配方。找不到引擎时将报告错误。只需静态校验时使用 `validate`。

## 5. References

```json
{
  "url": "https://example.com/article",
  "title": "…",
  "author": "…",
  "license": "public | CC0 | CC-BY | unknown",
  "retrieved_at": "2026-10-20",
  "source_type": "primary | secondary | tutorial | unknown",
  "confidence": "high | medium | low",
  "measurements": {},
  "notes": "…"
}
```

- 只存 URL + 元数据 + 测量 + 短引用；不存版权图片。
- `design://sha256/<hash>` 和 `trace://sha256/<hash>` 是本地来源标识，不是公开 URL。
- 风格和技法的证据要求见第 7 节。

## 6. 资料提取与审核

[Skill Factory 使用说明](../tools/factory/README.md)列出从网页、设计文档和调用记录生成草稿的命令，以及分类管理、翻译缓存和相似条目合并方法。资料提取、结构检查、配方执行和人工审核分别产生独立记录。

## 7. 校验与发布

`validate` 检查：

1. `schemas/skill.schema.json` 的 manifest/recipe/reference/test/ai-review/review/dedupe 结构；
2. recipe 工具名是否存在于 `docs/mcp-tools.md`；
3. `SKILL.md` 去除首尾空白后至少 120 个字符。全文上限为 v1 的 12,000 个字符或 v2 的 24,000 个字符。v2 还需检查必填章节。
4. 技法包至少一条证据。常规风格包发布前至少三条 HTTP 引用。`curated-v2` 存在参考条目但 HTTP 引用不足三条时，校验器给出警告。
5. reference license/retrieved_at/confidence 结构；
6. `knowledge/index.json` 重复 id 提示。

发布时须指定 `--approved-by` 和 `--confirm`。校验错误会阻止发布。代理不得独立批准常规知识包，系统级规则仅在负责人明确授权后使用 `--approved-by system-policy`，仍需 `--confirm`。

发布程序将状态设为 `published`，更新索引和变更记录。索引中的 `layer`、`category`、`summary`、`when`、`requires`、`logic`、`always`、`tags` 和 `tokenEstimate` 用于摘要检索与候选分配。

## 8. 运行时与证据范围

图像抽样只度量颜色和亮度等统计量。TF-IDF 余弦相似度用于筛选候选重复项。构图评价和合并决定需要人工复核。初筛方法记录在 `ai_review.provider`，其中 `heuristic` 表示使用本地规则。

[服务层](../engine/crates/ude-service/src/skills.rs)提供 `skill_search`、`skill_read`、`skill_assign` 和 `skill_validate` 所需的检索、读取和分配逻辑。实际条目以[知识库索引](../knowledge/index.json)为准。完整的体裁路由与角色分工见 [Skill v2 规范](skill-v2-architecture.md)。
