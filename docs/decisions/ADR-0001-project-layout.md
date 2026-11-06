# ADR-0001：单仓库 + 四区布局 + 外置工作区

- 状态：Accepted（pending license/visibility）
- 日期：2026-10-19
- 决策者：项目所有者 + UDE agent

## 背景

项目需要一个独立仓库，包含引擎、Agent、知识库/skill、补充工具四类内容；同时引擎实际产出（项目、渲染、缓存）不能污染仓库。仓库要上传 GitHub，远端命名为 `DSH_UDE_Agent`。

## 决策

1. **单仓库**：`https://github.com/icydreamcat/DSH_UDE_Agent`。
2. **本地仓库**：`<repo>`（可 clone 到任意位置）。
3. **四个主区**：
   - `engine/`：Rust workspace（core/gpu/encode/mcp/cli）。
   - `agent/`：DSH preset/policy/MCP 配置。
   - `knowledge/`：skill 四层 + URL-only references。
   - `tools/`：Skill Factory、开发脚本、本地 bin（gitignore）。
4. **两个共享区**：`schemas/`（跨语言 schema）、`docs/`（架构/布局/ADR）。
5. **工作区外置**：默认 `<workspace>`，由 `UDE_WORKSPACE` 覆盖；所有设计产出/研究/缓存写这里。
6. **命名**：中文“通用设计引擎”，English “Universal Design Engine”，缩写 UDE；CLI `ude`；crate 前缀 `ude-`。
7. **输出边界**：引擎不写仓库；`engine/target/` 视为构建产物并 gitignore；测试用系统临时目录。

## 后果

- 仓库保持干净，clone 后不需要清理产物。
- 项目路径/工作区路径可分离；换机器只需设 `UDE_WORKSPACE`。
- 四个区域可以独立演进；共享 schema 防止 Rust/Python 分叉。
- GitHub 上传需要仓库存在 + SSH 凭据；网络/凭据问题不影响本地开发，推送可后置。

## 未决

- 仓库可见性（public/private）。
- License 已定：MIT OR Apache-2.0，见 [ADR-0002](ADR-0002-license.md)。
- GitHub 推送：需在 GitHub 创建空仓库并配置 SSH key；具体本机网络、密钥路径、host 配置不提交，放在工作区（不提交）。
