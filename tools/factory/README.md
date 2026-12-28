# Skill Factory 知识包制备与审核

Skill Factory 从网页、设计文档或 MCP 调用记录中提取候选方法。初筛阶段使用模型或本地规则，输出的摘要和风险提示供审核人核查。发布前分别检查资料来源、数据结构与操作的可复现性。

## 处理阶段

| 操作 | 结果 |
|---|---|
| `collect`、`screen` | 提取文本和来源元数据，记录初筛方法及判断依据。 |
| `distill` | 从设计文档或调用记录生成知识包草稿。 |
| `validate`、`run` | 分别检查文件结构与配方执行结果。 |
| `studio`、`publish` | 保存人工评审意见，将批准的条目发布至知识库。 |

以下命令从仓库根目录执行。使用外部构建目录时将 `UDE_BIN` 指向编译所得的 `ude` 可执行文件。`--workspace` 可以显式指定运行工作区。尖括号表示需要替换的路径或标识，示例 URL 也需替换为实际资料来源。

## 快速开始

### 资料采集与初筛

```bash
python tools/factory/ude_skill.py collect \
  --url https://example.com/article \
  --url https://example.com/reference \
  --id editorial-grid --name "Editorial grid" \
  --layer style --category editorial \
  --brief "quiet cultural journal"
```

- 使用 `--design <design.json>` 时才生成可执行配方；其他输入用于生成参考或风格材料。
- `--heuristic` 指定使用本地规则筛选。
- 原始正文保存在 `<workspace>/research/<id>/sources.jsonl`，不随知识包发布。

### 人工审核界面（Review Studio）

```bash
# 省略子命令时启动 Studio。为保证路径一致，建议显式指定工作区。
python tools/factory/ude_skill.py

# 或显式指定
python tools/factory/ude_skill.py studio --workspace <workspace>
# 默认自动打开浏览器；服务器环境加 --no-open，手动打开日志里的 URL
```

Review Studio 默认地址为 `http://127.0.0.1:8765/`。审核人可按名称、标签、摘要和来源检索条目，按审核状态、分类及知识类型筛选，再根据初筛摘要、证据、风险和校验报告填写意见。

变更知识类型会同时更新可选分类与发布路径。可在分类列表中新增自定义条目。标签用于检索，界面显示中文，存储时使用英文标识符。审核人姓名首次填写后保存在 `<workspace>/config/studio.json`。审核结果可以是批准、搁置或拒绝。只有 `approved` 状态的条目允许发布，发布人必须与审核人一致。

![Review Studio](../../docs/assets/skill-studio.png)

### 从设计文档或调用记录提取方法

```bash
python tools/factory/ude_skill.py distill \
  --design <workspace>/projects/<slug>/design.json \
  --id my-technique --name "My technique" --layer technique \
  --brief <notes.md>

python tools/factory/ude_skill.py distill \
  --trace <workspace>/traces/session.jsonl \
  --id my-trace --layer technique
```

### 结构校验、配方执行与发布

```bash
python tools/factory/ude_skill.py validate <draft>
python tools/factory/ude_skill.py run <draft> --workspace <workspace>
python tools/factory/ude_skill.py publish <draft> --approved-by "<human>" --confirm
```

## 初筛服务配置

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

命令从 stdin 收 `{"prompt": "..."}`，stdout 返回 JSON。未配置服务时使用本地规则，并将 `ai_review.provider` 设为 `heuristic`。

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

## 相似条目的识别与合并

`consolidate` 按 `(layer, category)` 对已发布知识包分组，先计算相似度，再根据指定组生成合并草稿。

```bash
# 只扫描，不写入
python tools/factory/ude_skill.py consolidate --threshold 0.8

# 对报告里的第 0 组生成合并草稿
python tools/factory/ude_skill.py consolidate --apply --group 0

# 可指定新 id / 输出目录
python tools/factory/ude_skill.py consolidate --apply --group 0 --id modernism-merged --force
```

扫描范围限于 `knowledge/skills` 下状态为 `published` 的条目。`merge.json` 记录来源、相似度和代表条目。合并草稿需重新审核。发布后，来源条目标记为 `deprecated`，并通过 `supersededBy` 指向新包。包含可执行配方的条目需显式指定 `--allow-executable` 才能参与合并。

## 通用知识分类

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
- Studio 支持为 `profile` 与 `style` 新建分类并指定英文标识符。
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

测试覆盖文本提取、图像统计、初筛、草稿生成、校验、相似度筛选、翻译缓存、分类维护、人工审批及配方执行。涉及实际渲染的测试依赖引擎可执行文件。图像摘要测试使用 Pillow。`test_valid_brief_and_copy` 在隔离可选依赖的条件下验证标准库解析路径。安装 PyYAML 后，`test_valid_brief_and_copy_with_pyyaml` 还会验证 `yaml.safe_load` 路径。

## 方法限制

- 文本提取支持 HTML、纯文本和基础 PDF。安装 `pypdf` 时优先使用该库。视频资料可先用[视频抽样工具](../research/README.md)定位片段。
- 图像分析在 48 × 48 采样结果上统计颜色、亮度和对比度，无法独立判定构图质量。
- 候选重复项依据 TF-IDF 向量的余弦相似度生成。合并前需核对方法的适用条件、证据及参数差异。
- Review Studio 默认监听本机回环地址，未提供多用户权限管理。
- 知识包检索和分配由 [Rust 服务层](../../engine/crates/ude-service/src/skills.rs)处理。包格式与校验规则见[知识包数据模式](../../docs/skill-schema.md)。
