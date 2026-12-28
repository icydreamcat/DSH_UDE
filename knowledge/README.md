# UDE 知识库

知识包（Skill）将适用条件、设计方法、可选操作步骤和参考资料组织为可检索的单元。运行时从 [index.json](index.json) 加载条目。目录中存在草稿并不意味着它已经发布。

## 分类与标识

[categories.json](categories.json) 定义分类及显示名称。[Skill v2 规范](../docs/skill-v2-architecture.md)区分四类通用知识与独立专项。下表说明分类含义，实际收录范围见索引中的 `status` 和 `path`。

| `layer` | 内容 | 示例 |
|---|---|---|
| `logic` | 通用原理及操作规则 | 视觉分组、编辑前的计划检查 |
| `profile` | 体裁与媒介约束 | 海报的观看距离、信息密度 |
| `style` | 风格特征及适用范围 | 字体、构图、色彩与材质之间的关系 |
| `technique` | 可复现的操作方法 | 图层顺序、混合参数和检验步骤 |
| `specialty` | 跨媒介专项的输入与输出约束 | 文案引用、镜头时序、音频节拍 |

`category` 在所属 `layer` 内解释。清单和索引使用英文标识符，界面可显示中文名称。`references/` 存放目录、来源元数据、测量和必要的短引文，不存放原始图像。

## 知识包结构

| 文件 | 用途 |
|---|---|
| `manifest.yaml` | 标识、适用条件、依赖、冲突与参数 |
| `SKILL.md` | 判断依据、操作步骤及适用范围 |
| `recipe.yaml` | 可执行技法的工具与参数。缺少配方的技法仅供参考。 |
| `references.json` | 来源、作者、许可及证据 |
| `tests/brief.json` | 测试输入与预期结果 |
| `CHANGELOG.md` | 版本记录 |

## 检索与发布

[服务层](../engine/crates/ude-service/src/skills.rs)依次检查显式目录、`UDE_KNOWLEDGE_DIR` 和当前目录及其祖先目录下的 `knowledge/index.json`。`skill_search` 用于检索，`skill_read` 按文件或章节读取内容，`skill_assign` 和 `skill_validate` 处理依赖、冲突和预算。

[Skill Factory](../tools/factory/README.md) 将资料与草稿保存在工作区的 `research/` 目录。常规发布流程包括结构校验、证据核查、人工审核和索引更新。代理不能自行批准发布。系统流程规则需由仓库负责人明确授权，例如 [plan-before-mutate](skills/logic/plan-before-mutate/SKILL.md) 的 `system-policy` 授权。
