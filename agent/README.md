# DSH 智能体集成

本目录定义 DSH 客户端如何加载 UDE 预设、限制文档操作并通过 MCP 访问引擎。客户端负责解释任务和选择操作。引擎负责执行命令、管理文档并渲染结果。

## 组件与作用域

| 组件 | 作用域 | 职责 |
|---|---|---|
| [MCP 客户端配置](mcp/README.md) | DSH 宿主 | 启动 `ude mcp --stdio`，向客户端提供 `mcp__ude__*` 工具。 |
| [UDE 预设](preset/README.md) | 智能体会话 | 组合角色说明、工具、知识包目录与计划检查。 |
| [操作策略](policy/README.md) | UDE 预设 | 规定证据标注、参数使用和结果核查方法。 |
| [计划检查](guard/README.md) | UDE 预设 | 在指定文档操作和渲染请求前检查计划、批次与预览次数。 |
| [设置面板](plugin/ude-settings/README.md) | DSH 宿主与客户端 | 管理配置、录制源与本机字体目录。 |
| [会话转发插件](plugin/dsh-relay-bridge/README.md) | Windows 上的 DSH 宿主 | 通过命名管道向活动会话提交请求并查询状态。 |

## 调用方式

`rules` 模式按角色分配任务，`free` 模式由单一会话组织任务，`tool` 模式由外部调用方直接指定工具和参数。引擎的 `planLock` 控制文档操作的前置条件。预设中的计划检查插件独立运行，作用范围限于加载该插件的会话。

[分波构图与角色规范](../docs/agent-role-contract.md)描述一种多智能体实验配置。安装预设只建立客户端环境，角色实例与波次仍需由编排方调度。[知识库](../knowledge/README.md)提供按需检索的知识包，发布由 [Skill Factory](../tools/factory/README.md) 管理。

## 接入验证

按 [DSH 兼容性说明](DSH-COMPATIBILITY.md)核对版本与依赖。在新建的 UDE 会话中调用 `mcp__ude__capabilities`，检查计划未锁定时的写入限制，再使用测试文档验证编辑、预览和保存。无需 DSH 的接口检查见 [HTTP 示例](../examples/README.md)。
