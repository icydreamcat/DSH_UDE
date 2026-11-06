# knowledge — 知识库与 Skill

知识库和 skill 在同一个区域，避免“规范、案例、风格、操作”散落。

## 四层 skill

| 层 | 放什么 | 来源 |
|---|---|---|
| `skills/logic/` | 原理/解释/常驻守则：层级、对比、格式塔、认知负荷、一致性、流程纪律 | 人工 curation |
| `skills/profiles/` | 体裁/格式约束（海报、KV、封面、deck、社媒、PV…） | 规范 + 人工 |
| `skills/styles/` | 视觉语言：参考、色板、字体、材质、构图语法、动效语法 | 网页研究 + 人工 |
| `skills/techniques/` | 具体做法：平衡、节奏、比例、留白、构图、色彩/字体 craft、网点、浮雕… | 教程/拆解 + 引擎复现 |

`references/` 只放 **URL + 元数据 + 测量 + 短引用**，不存版权图片。

## 分类树

分类挂在四层之下，不是与层并列的全局标签：

```text
logic       逻辑
profile     画像
style       风格
technique   技法
  └── category 细分（英文 id）
```

`logic` 只放原理/解释/常驻守则（层级、对比、格式塔、认知负荷、一致性、流程纪律）；操作性方法（平衡、节奏、比例、留白、构图、color/type craft）放 `technique`。具体风格放 `style`，每个风格在分类里带自己的 `logic` / `logicZh`（例如构成主义的对角线轴与红黑白）。`categories.json` v2 存中文显示名和英文 id；UI 显示中文，manifest / index 只存英文 id。`profile` / `style` 可无限新增。

当前分类：logic 9 / profile 16 / style 16 / technique 18。

## 当前库状态

```text
published: 1
  logic/plan-before-mutate      # 强制流程守则（系统 policy，无需人工审批）

approved (not published): 1
  logic/design-principles

pending: 69
  logic: 15                     # 基础原理/心理/审美 + 旧引擎迁移
  technique: 33                 # 操作手法 + 旧引擎迁移 + 网络研究 + GDT 视频
  style: 15                     # 2 旧试验 + 5 网络研究 + 8 Bilibili 风格
  profile: 6                    # 短视频/片头/MV/PV/UI 动效/视频广告
```

69 个 pending + 1 个 approved 仍在 Review Studio；selector / compiler 尚未实现，所以它们还不会被 runtime 选中。

## Skill 不是文章

每个 skill 至少包含：

```text
manifest.yaml   # 选择器：when / requires / conflicts / logic / always / parameters
SKILL.md        # 给 agent 的判断与步骤（短）
recipe.yaml     # 给编译器/引擎的 tool + params（technique 必需）
references.json # URL/author/license/measurements/confidence
tests/          # 中性 brief + 预期测量
CHANGELOG.md    # 版本
```

没有 `recipe.yaml` 的 technique 只能算 reference，不能算可执行 skill。

Factory 入口：`python tools/factory/ude_skill.py distill ...`；契约见 [docs/skill-schema.md](../docs/skill-schema.md)。

## 发布流程

```text
Factory draft
  → agent 初审（schema/证据/能力/渲染/反抄袭）
  → 人工签字
  → published
```

Agent 不能单独发布。唯一例外是系统级强制规则（当前为 `logic/plan-before-mutate`）：由仓库 owner 明确授权，以 `system-policy` 记录发布，不走人工审美审批。草稿与抓取原文放在 `UDE_WORKSPACE/research/`，不提交。

## 索引

`index.json` 是所有已发布 skill 的摘要索引；agent 先读摘要，按需读全文。
