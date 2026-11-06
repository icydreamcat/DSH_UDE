# ADR-0004：仓库改名 DSH_UDE

- 状态：Accepted
- 日期：2026-10-20
- 决策者：项目所有者 + UDE agent
- 关联：[ADR-0003](ADR-0003-workspace-layout.md)

## 背景

工作区固定为 `<workspace>`，但远端仓库原名为 `DSH_UDE_Agent`。项目名（UDE）、工作区名（DSH_UDE）和远端名三者不一致，clone、备份、文档链接都容易混。

## 决策

1. GitHub 仓库改名为 **`DSH_UDE`**：
   `https://github.com/icydreamcat/DSH_UDE`
2. 本地 remote：
   `git@github.com:icydreamcat/DSH_UDE.git`
3. 仓库目录仍叫 `repo/`，不把工作区名硬编码成仓库目录名。
4. 旧 URL `DSH_UDE_Agent` 由 GitHub 重定向；文档统一写新名。
5. 项目品牌仍是 **UDE / Universal Design Engine**；`DSH_UDE` 是项目/工作区代号。

## 后果

- 工作区、远端、文档名一致：`DSH_UDE`。
- 已有 clone 需要 `git remote set-url origin git@github.com:icydreamcat/DSH_UDE.git`。
- 旧链接可能仍能重定向，但不再作为正式地址。
