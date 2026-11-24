# MCP 优化：索引常驻、schema 按需、工具粒度路由（方向稿）

> **status: PLANNED / DRAFT（2026-11-19）**
> 本文是方向稿，不是现状；现有实现以 [current-state.md](../current-state.md) 与 `ude-mcp` 源码为准。
> 关联：[token-context-economy.md](token-context-economy.md)（token 成本）、[settings-capability-panel.md](settings-capability-panel.md)（能力声明）、[platform-adaptation.md](platform-adaptation.md)（常驻/插件化）。
> 交接对象：Windows 侧开发会话。落地前先读 §10。
> 原则：**MCP 是协议，不是边界；常驻只放"知道有什么"，细节按需取。**

## 0. 一句话

**把 112 个工具的 schema 从"常驻输入"改为"索引常驻 + schema 按需"；AI 按工具粒度调取（单个/多个），不加载整族；大返回落盘，只给路径与摘要。**

## 1. 问题：协议本身就是最大输入

```text
112 工具 × (name + description + inputSchema) ≈ 30–80 token/个
→ 常驻 3,000–9,000 token，每次请求都带
```

这比"调用的输出"更贵：输出是按需的，协议是**每次请求都付**（缓存命中也要付缓存价，且占模型注意力）。

换 CLI 不能根治：CLI 的命令目录/help 也是输入，只是形态从"常驻 schema"变成"命令索引 + 按需 help"。

## 2. 定位：协议不是边界

```text
MCP = 传输/调用协议，不是工具分组边界
可以：一个 server 暴露全部工具，AI 按工具粒度调取
不必：按族拆 server、加载整族、常驻全部 schema
```

## 3. 方案：三层

```text
L1 索引（常驻，很小）
   工具名 + 一行描述 + 路由地址（addr）
L2 schema（按需）
   选定工具后，再取完整 inputSchema
L3 调用（按工具）
   单个或几个工具直接调；不要求"先加载整族"
```

AI 流程：

```text
tools_index → 选工具（一个/多个）→ tools_schema(名) → 调用
```

## 4. 路由表（索引）结构

```yaml
tools:
  - {name: doc_summary,  group: doc,    brief: "文档摘要",   mode: inline}
  - {name: doc_get,      group: doc,    brief: "读全文档",   mode: file}
  - {name: render_preview, group: render, brief: "渲染预览", mode: file}
  - {name: video_export, group: job,    brief: "导出视频",   mode: async}
```

规则：

- `addr` 预留（local/远程），将来拆 server 或迁移时改路由，AI 无感；
- 索引由工具定义**自动生成**，不手写；
- 索引总量控制（目标 < 2k token）。

## 5. 大返回落盘契约（与索引配套）

```yaml
doc_get:
  {path: "cache/doc/<id>.json", size: 320KB, sha256: "…",
   summary: {layers: 42, revision: 7}}

render_preview:
  {path: "out/frame.png", width: 1920, height: 1080, ms: 34,
   report: "cache/render/<id>.json"}

job:
  {jobId, state, progress, artifact: "out/video.mp4"}
```

高频工具优先改（token 大头）：

```text
1. doc_get / doc_summary
2. render_preview / render_export
3. qa / diagnostics（只返回失败项）
4. job_status（只返回进度摘要）
5. layer_add / effect_add（只返回 revision/changed）
```

## 6. 显式报错反馈（机械闸门）

定位：只做**机械合法性**（可判定的错），不做设计语义校验——图层关系、设计好坏由设计流程自己看图层判断。

### 6.1 两个时机

```text
调用前 preflight（dry-run，0 副作用）：
  一次返回整张任务卡/调用的所有机械问题（issues[]）
  → 相当于编译器一次报全，AI 一次改完

调用后结构化错误：
  { code, field, hint, fix, severity }
  → AI 直接按 fix 改，不用重新推理
```

### 6.2 检查项（机械闸门清单）

| 类 | 检查 |
|---|---|
| 参数 | schema：类型/范围/必填/枚举 |
| 状态 | 文档存在、layer 存在、时间线/选区有效 |
| 依赖 | 先建后改（update 前有 layer）、渲染前有 FrameGraph |
| 能力 | GPU/Vulkan/编码器已就绪、provider 已配置 |
| 交互 | 工具已注册/可触发、插件已挂载（未触发 ≠ 静默失败） |
| 护栏 | 已知会崩的参数组合（黑名单/白名单） |

### 6.3 返回格式

```json
{
  "ok": false,
  "issues": [
    {"severity": "error", "code": "LAYER_NOT_FOUND",
     "field": "layer_id", "message": "layer "x" 不存在",
     "hint": "先 doc_get 取 layer 列表", "fix": "doc_get -> layer_add"},
    {"severity": "warning", "code": "NO_FRAMEGRAPH",
     "field": "scene", "message": "渲染前无 FrameGraph，将用默认", "fix": "design_apply"}
  ]
}
```

规则：

- `severity`：error（拒绝执行）/ warning（可执行，提示）/ info；
- issue 按严重度排序，error 在前；
- 整块可复制，AI 直接当"报错框"用。

### 6.4 边界

```text
做：参数/状态/依赖/能力/交互/护栏（可机械判定）
不做：图层关系是否合理、设计是否达到预期、节奏/风格（语义层）
```

语义层留给设计流程：预览、自检、用户审。闸门只保证"机械层面不摔跤"。

### 6.5 与现有能力检测/失败项的关系

```text
已有：能力检测（"已完成的能力"表）、失败项
本节：把它们做成显式反馈——调用前 preflight、调用后结构化错误
```

## 7. 可选增强（按需启用）

| 增强 | 何时用 | 成本 |
|---|---|---|
| 常驻 daemon（ude serve） | 高频使用、多会话 | 一次初始化，连接零成本 |
| 角色裁剪（tool surface） | 多代理角色 | 需要角色→工具映射（已有雏形） |
| 多 server 拆分 | 隔离/并行/版本并存 | 进程/生命周期管理 |

**不默认做多 server**：单 server + 索引 + 按需 schema 已能覆盖大多数场景。

## 8. 与现有体系映射

| 现有 | 方案 |
|---|---|
| `tool_in_toolset`（工具集概念） | 索引分组依据 |
| `capabilities`（能力声明） | 索引来源之一 |
| DSH `mcp-client` | 单连接；索引/按需 schema 由 server 提供 |
| 常驻 daemon（方向） | 连接零成本的前提 |
| 落盘/资产（已有） | 大返回落盘 |
| `token-context-economy` | 同一原则（索引常驻、正文按需） |

## 9. 理由

| 设计 | 理由 |
|---|---|
| 索引常驻 + schema 按需 | 协议是最大常驻输入；只保留"知道有什么" |
| 工具粒度路由 | MCP 是协议不是边界；AI 按需取单工具 |
| 大返回落盘 | 输出不默认进上下文 |
| 自动生成索引 | 手写会漂移；与工具定义同步 |
| 单 server 优先 | 多 server 的隔离/并行收益暂不抵管理成本 |
| addr 预留 | 未来拆/远程不改 AI 侧 |

## 10. 舍弃方案

| 方案 | 理由 |
|---|---|
| 按族硬拆 server（默认） | 管理成本高；AI 仍要"知道族" |
| 全量 schema 常驻 | 协议成本最大，且随工具数线性增长 |
| CLI 替代 MCP | 只是换形态，命令索引也是输入；且丢 schema 校验 |
| 手工维护索引 | 与实现不同步 |
| 默认多 server | 未到隔离/并行需求时过度设计 |

## 11. 交接任务（Windows 开发会话）

### 11.1 必读

1. 本文档 §3–§6；
2. `engine/crates/ude-mcp/src/lib.rs`（工具定义/toolset）；
3. [token-context-economy.md](token-context-economy.md)（token 计量原则）；
4. DSH `mcp-client` 配置（`cordis.patch.yml`）。

### 11.2 实现顺序与验收

| 步骤 | 做什么 | 验收 |
|---|---|---|
| 1 | 自动生成 tools_index（名+一行+group） | 索引 < 2k token；与工具定义同步 |
| 2 | tools_schema(名) 按需返回 | 单工具 schema 可独立取 |
| 3 | 高频 5 工具的落盘/摘要改造 | 返回路径+摘要，不返回全量 |
| 4 | qa/diagnostics 只返回失败项 | 通过时返回最小结构 |
| 5 | job_status 摘要化 | 不返回全量日志 |
| 6 | （可选）角色裁剪 | 角色只看到子集 |

### 11.3 不做（out of scope）

- 不默认拆多 server；
- 不手工维护索引；
- 不用 CLI 替代 MCP（可共存）；
- 不在第一版做角色裁剪（先索引+按需）。

### 11.4 交接边界

- 本文是方向稿，落地需独立需求单；
- 依赖 MCP 客户端的"按需 schema"能力（或用 tools_schema 工具自行实现）；
- 与常驻 daemon 方向配合时收益最大。

## 12. 待确认问题

1. DSH 的 MCP 客户端是否支持"工具定义分页/按需"？（不支持则用 tools_schema 工具）
2. 索引的 group 划分（doc/render/design/asset/job）？
3. 落盘目录与 TTL（cache/doc、out/、jobs/）？
4. 角色裁剪是否进第一版？
5. 常驻 daemon 与单 server 的合并方式？
