# 共享数据模式

本目录包含两份采用 JSON Schema 2020-12 的数据定义。它们分别约束知识包和风格选择结果。

| 文件 | 校验对象 | 示例约束 |
|---|---|---|
| [skill.schema.json](skill.schema.json) | 知识包清单、操作配方和参考资料 | 清单声明标识符、类别、版本、适用条件、依赖和检查项。 |
| [style-decision.schema.json](style-decision.schema.json) | 风格选择结果 | `styles` 含 1 至 4 个条目。每项指定标识符和权重，权重取值为 (0, 1]。 |

[Skill Factory](../tools/factory/README.md) 还检查工具名称、参数和资料来源。结构校验只能确定输入是否满足相应规则。配方能否执行、结果是否符合设计要求，需要分别验证。

其他数据类型由各自的实现定义。文档序列化见 [Document v4](../docs/document.schema.md)，工程容器见 [.udep](../docs/project-format.md)，MCP 工具参数见 [Rust 工具定义](../engine/crates/ude-mcp/src/schemas.rs)。

修改共享字段时应同步更新相应的校验器和示例。跨文件引用使用路径或 `$ref`。不兼容的修改需要明确版本及迁移方式。
