# Skill Factory

Python 侧的自动化研究/提炼流水线：从网页、设计快照或 MCP trace 生成可评审的 skill draft；AI 只做初筛，人做最终分类、批准和发布。

## 流水线

```text
URL / design.json / trace
  → collect（HTML/plain text + provenance）
  → screen（LLM / local command / heuristic）
  → compose（manifest / SKILL / recipe / evidence / test）
  → Review Studio（搜索 / tags / 自定义分类 / approve）
  → publish（人工 gate → knowledge/）
```

## 快速开始

### 抓取 + AI 初筛 + 生成 draft

```bash
python tools/factory/ude_skill.py collect \
  --url https://example.com/article \
  --url https://example.com/reference \
  --id editorial-grid --name "Editorial grid" \
  --layer style --category editorial \
  --brief "quiet cultural journal"
```

- `--design <design.json>` 时才生成可执行 recipe；否则是 reference/style pack。
- `--heuristic` 强制本地规则筛选。
- 正文留在 `<workspace>/research/<id>/sources.jsonl`，不进发布包。

### 人工 Review Studio

```bash
# 不带子命令也会启动 Studio；默认工作区是 <repo>/../output
python tools/factory/ude_skill.py

# 或显式指定
python tools/factory/ude_skill.py studio --workspace <workspace>
# 默认自动打开浏览器；服务器环境加 --no-open，手动打开日志里的 URL
```

打开 `http://127.0.0.1:8765/`：

- 搜索名称 / 标签 / 摘要 / 来源；
- 按 status / category / layer 过滤；
- 查看 AI summary、tags、quality、claims、risks、validation；
- 编辑 tags、category、reviewer、notes；
- 可直接切换大类 layer，分类与发布路径随之更新；
- 在“细分分类”下拉最后一栏“＋ 新增分类…”新增；四层都支持，追加到该层最后并标记 custom；
- 审核人首次填写后持久化到 `<workspace>/config/studio.json`，后续自动填入；首次前默认系统用户；
- tags 显示中文翻译，保存英文 key；tags 是检索关键词，不是分类；
- 批准 / 搁置 / 拒绝；只有 approved 才能发布；
- 发布时 publisher 必须等于 reviewer。

![Review Studio](../../docs/assets/skill-studio.png)

### 从设计 / trace 提炼

```bash
python tools/factory/ude_skill.py distill \
  --design <workspace>/projects/<slug>/design.json \
  --id my-technique --name "My technique" --layer technique \
  --brief <notes.md>

python tools/factory/ude_skill.py distill \
  --trace <workspace>/traces/session.jsonl \
  --id my-trace --layer technique
```

### 校验、真实执行、发布

```bash
python tools/factory/ude_skill.py validate <draft>
python tools/factory/ude_skill.py run <draft> --workspace <workspace>
python tools/factory/ude_skill.py publish <draft> --approved-by "<human>" --confirm
```

## AI provider

默认读取环境变量：

```text
UDE_LLM_PROVIDER=openai
UDE_LLM_BASE_URL=https://api.openai.com/v1
UDE_LLM_API_KEY=...
UDE_LLM_MODEL=gpt-4o-mini
```

或者本地命令：

```text
UDE_LLM_PROVIDER=command
UDE_LLM_COMMAND="my-local-model"
```

命令从 stdin 收 `{"prompt": "..."}`，stdout 返回 JSON。没有配置时使用 heuristic，并在 `ai_review.provider` 标明 `heuristic`，不会伪装成模型输出。

## 翻译缓存

Studio 的正文翻译是**一次生成、按内容 hash 缓存**，切换“原文 / 中文”不会重复调用模型：

```text
UDE_TRANSLATE_PROVIDER=openai
UDE_TRANSLATE_BASE_URL=https://api.openai.com/v1
UDE_TRANSLATE_API_KEY=...
UDE_TRANSLATE_MODEL=gpt-4o-mini

# 或本地命令：stdin {"prompt":...}，stdout JSON
UDE_TRANSLATE_COMMAND="my-translate-command"
```

也可以写到本机工作区（不提交）：

```text
<workspace>/config/translation.json
{
  "provider": "openai",
  "base_url": "https://api.deepseek.com",
  "model": "deepseek-chat",
  "api_key": "..."
}
```

环境变量优先于文件。不配置时只做标签词典翻译；正文保留原文并提示未翻译。缓存文件是 package 内的 `translations.zh.json`，原字段不改。

## 入库后合并

已发布 skill 会按 `(layer, category)` 分组扫描；相似度高时生成新的 merge draft，旧 skill 不直接删除：

```bash
# 只扫描，不写入
python tools/factory/ude_skill.py consolidate --threshold 0.8

# 对报告里的第 0 组生成 merge draft
python tools/factory/ude_skill.py consolidate --apply --group 0

# 可指定新 id / 输出目录
python tools/factory/ude_skill.py consolidate --apply --group 0 --id modernism-merged --force
```

- 只扫描 `knowledge/skills` 下 `status: published` 的包；
- 同层同 category 才合并；
- 生成 `merge.json` 记录来源、分数、canonical；
- 新 draft 仍需 Studio 人工审核/发布；
- 发布 merge draft 时，`merge.json` 里的来源自动标 `deprecated` + `supersededBy`；
- 可执行 skill 默认不自动合并，CLI 需要显式 `--allow-executable`，避免改变 recipe 行为。

## 四层分类

`knowledge/categories.json` 是 v2 树：四个层各自拥有细分分类。

```json
{"schemaVersion": 2, "layers": [
  {"id": "style", "name": "Style", "nameZh": "风格", "categories": [
    {"id": "constructivism", "name": "Constructivism", "nameZh": "构成主义",
     "logicZh": "对角线轴、红黑白、工业字体"},
    {"id": "modernism", "name": "Modernism", "nameZh": "现代主义",
     "logicZh": "数学网格、中性无衬线"}
  ]}
]}
```

- 分类只属于一个层；`manifest.category` 存英文 id。
- `logic` 层只放全局通用逻辑；具体风格（构成主义/现代主义/国际主义等谱系…）放 `style`，并带该风格独有的 `logic`/`logicZh`。
- UI 显示中文，保存仍是英文。
- 物理发布路径：`knowledge/skills/logic|profiles|styles|techniques/<id>/`。
- 同一 id 可出现在不同层（`logic/other`、`style/other`），互不冲突。
- `profile` / `style` 理论上不封顶；Studio 可在当前层新建分类，自定义英文 id。
- 自定义分类建议提供英文 `id`；只给中文名时自动生成 `custom-<hash>`，显示名仍是中文。

## 产物

```text
draft/
  manifest.yaml SKILL.md recipe.yaml
  references.json tests/brief.json
  ai_review.json review.json dedupe.json
  analysis.json claims.jsonl sources.jsonl
  validation.json review.md CHANGELOG.md
```

`manifest.yaml` / `recipe.yaml` 使用 JSON flow values 的 YAML 子集，不依赖 PyYAML。

## 测试

```bash
python -m unittest discover -s tools/factory/tests -v
```

17 个测试：HTML/PDF 抽取、图片测量、heuristic/command AI、compose/validation、dedupe、翻译缓存、入库合并、Review API、层级切换、自定义分类、review/publish gate、真实 recipe 执行。

## 当前边界

- collect 支持 HTML/plain text 和基础 PDF（stdlib；安装 pypdf 时优先）；视频仍记为 `unsupported_*`。
- 图片只做 48×48 采样后的 palette/brightness/contrast，不保存原图；不做构图识别。
- dedupe 是 TF-IDF/cosine 近似查重，不是 embedding；人工仍需判断合并。
- `skill.search/read/compile` Rust runtime 仍是下一阶段。
- Review Studio 只绑定 localhost，无多用户/权限系统。
