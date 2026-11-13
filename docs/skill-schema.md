# Skill Schema 与提炼工具

> 配套：[architecture.md](architecture.md)、[factory README](../tools/factory/README.md)。
> Schema 源文件：[schemas/skill.schema.json](../schemas/skill.schema.json)。

## 1. Skill 是合同，不是文章

一个可执行 skill 至少包含：

```text
manifest.yaml    # 选择器 + 证据入口
SKILL.md         # 给 agent 的判断、边界、步骤
recipe.yaml      # 给编译器/引擎的 tool + params
references.json  # URL/作者/license/测量/confidence
tests/brief.json # 中性 brief + 预期
CHANGELOG.md
```

没有 `recipe.yaml` 的 technique 只能算 reference，不能算可执行 skill。

## 2. 目录

```text
knowledge/
  index.json
  skills/
    logic/<id>/
    profiles/<id>/
    styles/<id>/
    techniques/<id>/
```

Factory 的 draft 不直接进仓库：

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

只有通过 `publish` gate 后，才复制到 `knowledge/skills/logic|profiles|styles|techniques/<id>/`。默认需要人工签字；系统级强制规则（`logic/process`，如 `plan-before-mutate`）由 owner 明确授权后以 `system-policy` 发布，不走人工审美审批。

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

`checks` 是给未来 gate 的引用；v1 不执行、不阻塞。

### 3.1 Style 是“技法指示层”，不是外观清单

`layer: style` 的 skill 应提供可执行的 `style_contract`：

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

语义：

```text
brief 先说明“需要什么”
→ style 选择/排除原则
→ style 按需路由 technique
→ technique 在该 style 的区间内执行
→ gate 检查“是否用在该用的地方”
```

Style **不**决定具体内容、精确颜色、字体或网格 pitch；这些来自 brief/plan。
Style **要**决定：需要哪些技法、为什么需要、技法在该风格中的合理区间，以及什么情况下不该调用。

Manifest 允许可选 `style_contract: object`；它是 selector/compiler 的输入，不是渲染模板。
Style 可另带 `recipe.yaml` 作为参考执行（证明操作可在 UDE 上跑通），但 recipe 不是固定作品模板。

### 3.2 Style 是一个库

一个 style 包可带 `library.yaml`：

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
id: "halftone"
version: 1
steps: [{"tool": "doc_create", "params": {"width": 800, "height": 600}}]
expect: ["report.layer_count >= 1"]
```

- `steps[].tool` 必须是当前 `engine` 的 MCP 工具名。
- `steps[].params` 是对应工具的参数对象。
- 最多 80 步；超出时截断并写 warning（validator 会报）。
- `run` 会真实启动 `ude mcp --stdio` 执行 recipe；没有二进制时只做静态校验。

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
- style 发布前至少 3 条 HTTP reference；technique 至少 1 条证据。

## 6. 提炼工具

入口：

```bash
python tools/factory/ude_skill.py distill \
  --design <workspace>/projects/<slug>/design.json \
  --id <id> --name "<name>" --layer technique \
  --brief <notes.md> \
  --url https://example.com/reference
```

从已解决问题的 MCP trace 提炼：

```bash
python tools/factory/ude_skill.py distill \
  --trace <workspace>/traces/session.jsonl \
  --id <id> --name "<name>" --layer technique
```

校验、真实执行、发布：

```bash
python tools/factory/ude_skill.py validate <draft>
python tools/factory/ude_skill.py run <draft> --workspace <workspace>
python tools/factory/ude_skill.py publish <draft> \
  --approved-by "<human>" --confirm
```

## 6.1 自动抓取 + AI 初筛

```bash
python tools/factory/ude_skill.py collect \
  --url https://example.com/article \
  --url https://example.com/reference \
  --id editorial-grid --name "Editorial grid" --layer style \
  --category editorial \
  --brief "quiet cultural journal" --heuristic
```

- `collect` 抓 HTML/plain、基础 PDF（pypdf 优先，否则 stdlib）；视频仍记 `unsupported_*`。
- 图片只做 48×48 采样后的 palette/brightness/contrast，不保存原图。
- 正文只写入 `<workspace>/research/<id>/sources.jsonl`，不进 skill 发布包。
- `ai_review.json` 由 AI 或 heuristic 生成，包含 summary / tags / category / quality / claims / risks。
- `dedupe.json` 用 TF-IDF cosine 找近似重复，人工决定合并/发布。
- `--heuristic` 强制规则筛选；默认读取 LLM 配置。

LLM 环境变量（任选）：

```text
UDE_LLM_PROVIDER=openai
UDE_LLM_BASE_URL=https://api.openai.com/v1
UDE_LLM_API_KEY=...
UDE_LLM_MODEL=gpt-4o-mini

# 或本地命令：stdin 收 {"prompt": ...}，stdout 返回 JSON
UDE_LLM_PROVIDER=command
UDE_LLM_COMMAND="my-local-model"
```

## 6.2 人工 Review Studio

```bash
python tools/factory/ude_skill.py studio --workspace <workspace>
# 不带子命令也默认启动 Studio；默认自动打开浏览器，服务器环境加 --no-open
# http://127.0.0.1:8765/
```

界面能力：

- 搜索名称/标签/摘要/来源；
- 按 status / category / layer 过滤；
- 查看 AI summary、tags、quality、claims、risks、validation；
- 编辑 tags / category / reviewer / notes；
- 可直接切换大类（layer），分类选项随之切换；保存后发布路径跟着变；
- 在“细分分类”下拉的最后一栏选择“＋ 新增分类…”，四层都可新增；新分类追加到该层列表最后并标记 `custom: true`；
- 审核人首次填写后存到 `<workspace>/config/studio.json`，后续自动填入；首次前默认系统用户名；
- tags 显示中文翻译，但保存英文 key；tags 是检索关键词，不是分类；
- 原文 / 中文可手动切换；正文是一次生成、按 `sourceHash` 缓存到 `translations.zh.json`；provider 可用环境变量或本机 `<workspace>/config/translation.json`，未配置时只翻标签；
- 批准 / 搁置 / 拒绝；只有 approved 才能发布；
- 发布时 publisher 必须与审核人一致。

## 6.3 四层分类

分类不是与 layer 并列的全局标签，而是**挂在四层之下**：

```text
logic       逻辑
profile     画像
style       风格
technique   技法
  └── category 细分
```

`knowledge/categories.json`（v2）：

```json
{"schemaVersion": 2, "layers": [
  {"id": "style", "name": "Style", "nameZh": "风格", "categories": [
    {"id": "constructivism", "name": "Constructivism", "nameZh": "构成主义",
     "logic": "diagonal axes, red/black/white, industrial type",
     "logicZh": "对角线轴、红黑白、工业字体"},
    {"id": "modernism", "name": "Modernism", "nameZh": "现代主义",
     "logic": "mathematical grid, neutral sans-serif",
     "logicZh": "数学网格、中性无衬线"}
  ]},
  {"id": "technique", "name": "Technique", "nameZh": "技法", "categories": [
    {"id": "grid", "name": "Grid", "nameZh": "网格"}
  ]}
]}
```

- `manifest.layer` 决定合法分类范围；`manifest.category` 只存英文 id。
- 每个 style 带自己的 `logic` / `logicZh`（该风格独有的构成逻辑），全局通用逻辑才放 `logic` 层；同名 id 可出现在不同层（如 `logic/other` 与 `style/other`）。
- UI 显示中文（`nameZh`），保存/索引仍是英文 id。
- 自定义分类通过 `/api/category` 指定 `layer`，只加到该层；建议同时给英文 `id`。中文名只做显示，最终 `manifest.category` 始终是英文 id。
- 物理发布路径：`knowledge/skills/logic|profiles|styles|techniques/<id>/`。


`distill` 做的是**确定性提炼**：

- 从 `design.json` 量出 canvas / palette / 字阶 / 栅格 / effects / filters / motion / layer kinds；
- 生成一个基于真实文档的 recipe（不是凭空写的模板）；
- 生成 manifest / SKILL.md / references / test fixture / analysis / claims / review；
- 没有 LLM 推断审美；`--thesis` / `--when` / `--brief` 由人或 agent 提供判断。

## 6.4 入库后合并

`consolidate` 只扫描已发布 skill，按 `(layer, category)` 找高相似组：

```text
published A + published B
  → similarity >= threshold
  → merge draft（pending review）
  → human approve/publish
  → A/B status=deprecated, supersededBy=merged
```

- merge draft 带 `merge.json`：`mergedFrom`、`canonical`、`pairs`；
- 合并会重新组织 thesis / SKILL 的共同逻辑，并保留来源差异；
- 不删除旧包，不复制版权素材；
- 可执行 skill 默认不自动合并，避免 recipe 语义变化。

## 6.4 入库后合并

`consolidate` 只扫描已发布 skill，按 `(layer, category)` 找高相似组：

```text
published A + published B
  → similarity >= threshold
  → merge draft（pending review）
  → human approve/publish
  → A/B status=deprecated, supersededBy=merged
```

- merge draft 带 `merge.json`：`mergedFrom`、`canonical`、`pairs`；
- 合并会重新组织 thesis / SKILL 的共同逻辑，并保留来源差异；
- 不删除旧包，不复制版权素材；
- 可执行 skill 默认不自动合并，避免 recipe 语义变化。

## 7. Validation

`validate` 检查：

1. `schemas/skill.schema.json` 的 manifest/recipe/reference/test/ai-review/review/dedupe 结构；
2. recipe 工具名是否存在于 `docs/mcp-tools.md`；
3. SKILL.md 体积（12k 字符上限）；
4. technique 至少一条证据；style 发布前至少三条 HTTP 引用；
5. reference license/retrieved_at/confidence 结构；
6. `knowledge/index.json` 重复 id 提示。

发布 gate：

- `publish` 必须有 `--approved-by` 和 `--confirm`；系统 policy 例外使用 `--approved-by system-policy`，但仍需 `--confirm`；
- 有 validation error 时拒绝；
- 复制后把 `status` 改为 `published`，写 index + CHANGELOG；
- index 条目带 `layer` / `category` / `summary` / `when` / `requires` / `logic` / `always` / `tags` / `tokenEstimate`，供 selector 摘要检索；
- Agent 不能在没有人工名字的情况下单独 publish；唯一例外是 owner 明确授权的系统级流程守则。

## 8. 当前边界

- URL collect 支持 HTML/plain 和基础 PDF；扫描 PDF/复杂字体、视频仍会失败并明确标记。
- 图片只做采样测量，不做构图识别；不保存原图。
- AI 是可选 provider；没有 key/command 时使用 heuristic，并在 `ai_review.provider` 标明。
- dedupe 是本地 TF-IDF 近似查重，不是语义 embedding；人工决定合并。
- Rust runtime 的 `skill.search/read/compile` 仍是下一阶段；当前是 Factory 侧工具。
- 当前 repo 索引只有 1 条 published（`logic/plan-before-mutate`），另有 7 个 repo logic draft；Factory staging `output/research` 有 192 个 draft 包（177 pending + 14 approved + 1 缺 review；20 logic + 121 technique + 23 style + 28 profile），未发布。Python 侧已有 `style-router` 加权 resolver 原型，Rust runtime selector 尚未实现。

## 9. 未完成清单

```text
skill.search/read/compile/categories MCP tools   missing
Rust selector / resolver / compiler              missing
192 staging draft triage                        missing
publish queue / owner / deprecation              partial
route coverage 48/121                            partial
executable recipe + golden/SSIM                  missing
skill browser / publish UI                       missing
material/3D skill recipes                        missing
```

详见 [master-backlog.md](master-backlog.md) §C。
