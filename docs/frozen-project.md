# 全项目冻结基线

状态：**ACTIVE**，2026-11-13。  
变更规则见 [ADR-0005](decisions/ADR-0005-frozen-baseline.md)。

这份清单回答三个问题：

1. 哪些东西已经算“做好了”；
2. 哪些文档是事实源；
3. 后续修改碰到冻结项时，必须提供什么理由。

## 1. 文档权威顺序

冲突时按以下顺序取事实：

```text
1. ADR（docs/decisions/）              决策与边界
2. docs/architecture.md               当前架构契约
3. docs/architecture-history.md       历史架构（不作现状）
4. docs/hard-workflows.md             硬流程/状态机
5. docs/render-pipeline.md            CPU 规划 / GPU 执行目标
6. docs/current-state.md              当前状态（可被修正）
7. docs/master-backlog.md             工作项状态
8. 历史归档（architecture-history、experiments-archive、旧 changelog）只作证据，不作现状
```

规则：

- 现状描述必须能被代码、测试或实际产物复现。
- 同一事实只允许一个主文档；其他文档只引用，不另写一套结论。
- `current-state` 与安装事实冲突时，以 `plugin_manager`/实际运行为准，并修文档。

## 2. 冻结项

### DOC

| id | 冻结结论 |
|---|---|
| DOC-1 | `docs/vector-feature.md` 是矢量化语义的唯一说明；生产入口是 `ude-service::vector` |
| DOC-2 | `docs/hard-workflows.md` 是 rules/planLock/manifest 的硬流程事实源；skills 只写判断，不写强制 |
| DOC-3 | `docs/render-pipeline.md` 的 CPU planner → FrameGraph → GPU executor 是目标契约，不是现状 |
| DOC-4 | `docs/dsh-plugin-panel.md` 是 UDE 面板的唯一规格；面板只做 Settings 配置，不做 live studio |
| DOC-5 | 已完成的结论必须带证据（测试/实测/产物）；没有证据不写 DONE |

### SKILL

| id | 冻结结论 |
|---|---|
| SK-1 | `knowledge/skills/logic/` 下 8 个包通过 `ude_skill.py validate`；发布状态以 `knowledge/index.json` 为准 |
| SK-2 | repo 发布：`plan-before-mutate` + 7 draft；Factory staging `output/research` 有 192 draft，未发布，不计入索引 |
| SK-3 | skill 的 `status` 必须与 manifest/index 一致；SKILL.md 不得单独写相反状态 |
| SK-4 | skill 不能声称能执行硬门；硬门只在 tools/engine |

### WORKFLOW

| id | 冻结结论 |
|---|---|
| WF-1 | `designMode=rules` 的硬状态机、planLock、manifest accept 由 tools/engine 执行 |
| WF-2 | `planLock=off` 是显式直调模式；不是“没有流程”，而是不强制 manifest 交接 |
| WF-3 | 主代理是唯一 writer/accepter；子代理只返回已校验 artifact |
| WF-4 | `execution_recipe` 只能执行 approved planId；工具白名单/预算属于硬门 |
| WF-5 | `tool` 模式是外部直调：不产生隐式模型决策，强制 `planLock=off`；完整 manifest/HTTP 入口仍属 R11-4 |

### PANEL

| id | 冻结结论 |
|---|---|
| PN-1 | `agent/plugin/ude-settings` 是 Settings → UDE 配置页；v0.1 已安装 |
| PN-2 | 面板不持有运行中项目状态；mode/planLock 由 EngineService 持有 |
| PN-3 | 面板不新增 engine 插件 ABI；引擎调用仍走 `mcp__ude__*` |
| PN-4 | 保存配置后需要重启；没有画布/viewport/timeline 操作 |

### ENGINE

引擎侧冻结项见 [ADR-0005](decisions/ADR-0005-frozen-baseline.md)，摘要：

```text
FZ-1 矢量化生产路径
FZ-2 pipeline/vectorize 仅技术验证
FZ-3 ude-service 唯一边界
FZ-4 wand/sample 归 ude-matte
FZ-5 CPU plan 先于 GPU 资源
FZ-6 GPU effect/filter submit=1
FZ-7 GPU-only 一帧一次 submit
```

## 3. 本次核查发现并修正

| 冲突 | 事实 | 处理 |
|---|---|---|
| `plan-before-mutate` manifest/index = published，SKILL.md = draft | index 与 manifest 一致，SKILL 旧 | SKILL 改为 published |
| `current-state` 写面板“未实现” | `plugin_manager` 显示 `@local/ude-settings` 0.1.0 installed/enabled；同文件上方也写已安装 | 改为“v0.1 已安装，仅配置页；live studio 未实现” |
| `current-state` 写 7 个 skill 草稿 | repo 内 8 个 logic 包，1 published | 改为 8 包状态 |
| `current-state` 写 192 draft | repo 内无 192 证据 | 标为无证据，不再作为结论 |
| Plan/free 描述与面板规格混淆 | panel 只存默认值；运行中状态在 EngineService | 明确边界 |
| CPU filter 原为 post-readback 列表 | 与 pass 顺序冲突 | 改为显式 readback→CPU→upload pass |
| pending 队列在 GpuRenderer | 不是 frame-local | 迁入 FrameExecutor |
| 3D CPU/Vulkan 调用形状不同 | 后端各自为政 | 新增 ScenePort；wgpu 待接 |

## 4. 未冻结 / 欠账

```text
RenderGraph / FrameGraph 类型合一
3D 的 wgpu 后端接入 ScenePort
job 运行中恢复
EngineService handler 的 &mut Session 收口
```

这些不能被写成 DONE；新增功能不得绕过上述边界。

## 5. 变更检查

任何触及冻结项的改动，提交说明必须包含：

```text
Freeze-Impact:
  - Frozen: DOC-x / SK-x / WF-x / PN-x / FZ-x
  - Why:
  - Evidence:
  - Rollback:
```

没有这一段，视为破坏基线。
