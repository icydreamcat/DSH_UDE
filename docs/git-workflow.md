# Git 工作流与仓库卫生规范

> 目标：仓库只放**源码、文档、schema、小型示例**；不放本机信息、不放生成数据、不放二进制。
> 布局边界见 [project-layout.md](project-layout.md)；架构决策见 [architecture.md](architecture.md)。

## 1. 分支

- `main`：稳定主线，始终可构建。
- 功能分支：`feat/<short-name>`。
- 修复：`fix/<short-name>`。
- 文档/布局：`docs/<short-name>`。
- 杂务/工具：`chore/<short-name>`。
- 分支短命；合并后删除。个人项目不强制 PR，但合并前必须过 §5 清单。

## 2. 提交信息

使用 Conventional Commits 风格：

```text
<type>(<scope>): <summary>

<body: 改了什么、为什么、代价>
```

`type`：`feat` / `fix` / `docs` / `refactor` / `test` / `chore` / `perf`。
`scope` 例：`engine`、`agent`、`knowledge`、`tools`、`docs`、`repo`。

要求：

- summary 一行说清结果，不写“update files”。
- body 解释**为什么**，以及被否掉的方案（如果有）。
- 一个提交只做一件事；大改拆开。
- 不把本机路径、用户名、token 写进提交信息。
- 设备来源标注：安卓 Pad 上的提交在信息末尾自动附 `[AndroidPad]`（本地 `prepare-commit-msg` hook，不随仓库同步）；桌面提交可自行附 `[桌面]` 区分。该标注只表示提交来源，不写主机名或用户名。

## 3. 什么绝对不能提交

| 类别 | 例子 | 去哪 |
|---|---|---|
| 本机绝对路径 | `<drive>:\...`、`<drive>:/...`、`/c/<user>/...`、`App Data` | 用 `<repo>` / `<workspace>` 占位符 |
| 本机身份 | Windows 用户名、主机名、机器名、桌面路径 | 不写；需要时用 `<user>` |
| 密钥/凭据 | PAT、SSH 私钥、`.env`、cookie、token | 本机密钥库；`.gitignore` |
| 生成产物 | PNG/PSD/MP4/WebM/GIF/报告/日志 | `UDE_WORKSPACE` |
| 项目数据 | `design.json`、项目 assets、renders | `UDE_WORKSPACE/projects/` |
| Factory 证据 | 抓取原文、截图、分析中间件、draft | `UDE_WORKSPACE/research/` |
| 依赖/构建 | `target/`、`.venv/`、`node_modules/` | gitignore |
| 二进制 | ffmpeg/ffprobe、模型、字体包 | `UDE_WORKSPACE/tools/bin/` 或本机 |
| 版权素材 | 参考图/视频/商业字体/品牌资产 | 只存 URL + 测量 + 短引用 |
| 会话记录 | 聊天记录、agent transcript、个人数据 | 不提交 |

## 4. 本机信息规则

- 文档和配置里**不写绝对路径**；用 `<repo>`、`<workspace>`、`$UDE_WORKSPACE`、`%USERPROFILE%` 等占位符。
- 不写“本机已装/本机路径/本机网络”的具体值；本机配置放在工作区（不提交）。
- GitHub URL、公开用户名、公开仓库名可以写；本机 Windows 用户名、主机名不可以。
- 示例命令用相对路径或环境变量；不要用 `cd <drive>:/...`。
- 如果某段说明必须依赖本机路径，把它放到 `UDE_WORKSPACE` 的本地笔记里，不放进仓库。

## 5. 生成数据规则

1. 引擎实际产物只能写 `UDE_WORKSPACE`（见 `project-layout.md`）。
2. 测试用系统临时目录；不要把测试产物写进仓库。
3. `engine/target/` 是构建产物，不是设计产物；gitignore。
4. `examples/` 只放小型、可读、可复现的示例；单文件建议 < 1 MiB。
5. 大图/视频/PSD/报告一律不提交；用链接或工作区路径说明。
6. `knowledge/references/` 只存 URL/元数据/测量/短引用，不存图片。
7. 发布 skill 时只提交 manifest/SKILL/recipe/references/tests 等小文本。

## 6. 提交前检查

```bash
git status
git diff --cached
git ls-files
```

再跑仓库卫生检查（需要 PowerShell 7）：

```powershell
pwsh tools/dev/check-repo-hygiene.ps1
# 没有 pwsh 时（Windows PowerShell 5.1）：
powershell -NoProfile -ExecutionPolicy Bypass -File tools/dev/check-repo-hygiene.ps1
```

它会检查：

- tracked 文件里的绝对 Windows 路径、`/c/<user>/`、`App Data`、主机名模式；
- token/私钥模式；
- 单文件大小超过阈值（默认 1 MiB）；
- 被禁止的媒体/二进制扩展名；
- `.env`、`target/`、`.venv/`、`node_modules/` 是否被误提交。

检查失败时按提示修；不要用 `--no-verify` 绕过。CI 也会跑同一脚本。

## 7. 历史卫生

- **不要提交密钥/Token**。一旦提交，视为泄露：立刻吊销/轮换，再清历史。
- 新仓库首次推送前，若历史里有本机路径/凭据，先重写历史（orphan/squash），不要带着旧提交推。
- 已经推送的历史不要随意 force-push；如果必须，先说明影响。
- 大文件不进历史；需要时用链接/工作区，不要 `git add` 后删。

## 8. License / 可见性

- License：**MIT OR Apache-2.0**；文本见 `LICENSE-MIT` / `LICENSE-APACHE`，决策见 ADR-0002。
- 仓库可见性 TBD；公开前必须：检查第三方素材许可、跑卫生检查、确认版权行。
- 第三方代码/素材只在许可允许时引入，并记录来源/许可。

## 9. 远端

- Web：`https://github.com/icydreamcat/DSH_UDE`
- Push：`git@github.com:icydreamcat/DSH_UDE.git`
- 首次推送前：GitHub 上空仓库已创建、SSH 公钥已加入账号、`ssh -T git@github.com` 通过。
- 网络/密钥的具体本机配置不要写进仓库；放在工作区本地笔记。
