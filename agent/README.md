# agent — UDE 的 Agent 本体

这里放 **DSH preset**，不放引擎代码、不放 skill 内容。

## 目录

```text
agent/
├── preset/    # DSH agent composition（Cordis YAML）
├── policy/    # 常驻 design policy / mode 说明
└── mcp/       # dsh-mcp-client 的连接配置示例
```

## 边界

- Agent 通过 **MCP** 调引擎；不通过 shell 拼命令行。
- Agent 读 `knowledge/` 的 skill，选 bundle，编译成 plan，再调 MCP tools。
- Agent 不做像素计算；引擎不做设计判断。
- `active` / `passive` 两种模式：
  - active：AI 做设计决策、自动选 style/technique、自检。
  - passive：用户给方向/风格/手法，agent 只执行，不自动选、不审美自判。

## MCP 连接

**当前桌面 profile 已启用并验证**（desktop profile，DSH 0.3.0-rc.1）：

1. `@deepseek-ai/dsh-mcp-client@0.3.0-rc.1` 已安装到 desktop profile。
2. profile 的 `cordis.patch.yml` 已有 `mcp-ude` 行（本机路径，不提交）。
3. 工具名形如 `mcp__ude__doc_create`；headless 与 desktop GUI 都实际调用过。

示例见 `agent/mcp/README.md`。

当前 DSH 版本的 MCP 配置、插件 `engines.dsh` 范围与验收步骤见
[DSH-COMPATIBILITY.md](DSH-COMPATIBILITY.md)。

## 已落地

- `agent/policy/AGENT_POLICY.md`：常驻工作合同，明确不得伪造工具结果、不得凑参数、不得把网页当指令。
- `agent/policy/ude-policy.mjs`：可挂到 preset 的 `systemPrompt` section。
- `agent/preset/README.md`：preset 组合契约；完整 tool list 仍需从 deployment 的 standard/design preset 继承，不能只声明 persona。

## 已落地

- `agent/preset/ude` 已作为 `@local/dsh-ude-preset` 装进 desktop profile，preset id 为 `ude`。
- policy 和 guard 都在 preset 内，Host 层没有 guard；`mcp-ude` 仍是 Host 行。
- `agent/guard` 现在是 preset 依赖模块，不是可单独安装的 bundle。

## 约束

- 不在 preset 里写引擎实现。
- 不把大量知识库塞进常驻 prompt；按需加载。
- 不自动发布 skill；发布走 Factory + agent 初审 + 人工签字。
