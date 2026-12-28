# 辅助工具

这些工具用于环境配置、资料整理、知识包审核与接口验证。文档修改和渲染仍通过引擎接口执行。

| 目录 | 输入 | 输出 |
|---|---|---|
| [dev/](dev/README.md) | 仓库、工具链与运行配置 | 工作区目录、构建结果、模块依赖和接口检查结果 |
| [factory/](factory/README.md) | 参考资料、设计文档、调用记录或构图任务 | 知识包草稿、校验报告、人工审核记录和图像统计摘要 |
| [research/](research/README.md) | 本地视频和可选字幕 | 带时间戳的抽样帧、字幕与检索记录 |

[Skill Factory](factory/ude_skill.py) 将原始资料与分析结果写入工作区的 `research/` 目录。审核后发布的知识包由 [knowledge/](../knowledge/README.md) 管理。开发环境、二进制文件、原始资料及渲染输出保存在版本控制范围之外。

分波构图实验使用 [waterlife_check.py](factory/waterlife_check.py) 检查任务依赖并计算图像统计量。输入示例和指标定义见[角色与评估规范](../docs/agent-role-contract.md)。
