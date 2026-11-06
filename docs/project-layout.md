# 项目布局与工作区规则

> 这是仓库/工作区的**唯一布局说明**。改目录前先改这里，并同步 `docs/architecture.md` §16。

## 1. 命名

| 项 | 值 |
|---|---|
| 中文名 | 通用设计引擎 |
| English | Universal Design Engine |
| 缩写 | **UDE** |
| 本地仓库 | `<repo>`（clone 到任何位置都可以） |
| 远端仓库 | `https://github.com/icydreamcat/DSH_UDE` |
| CLI | `ude` |
| Rust crates | `ude-core` / `ude-gpu` / `ude-encode` / `ude-project` / `ude-service` / `ude-mcp` / `ude-cli` |
| MCP serverName | `ude`（工具 `mcp__ude__*`） |
| License | MIT OR Apache-2.0（见 `LICENSE-MIT` / `LICENSE-APACHE`） |

## 2. 仓库本体：四个主区 + 两个共享区

仓库固定放在工作区的 `repo/`：

```text
<workspace>/repo/
├── engine/      # 引擎核心：Rust workspace
├── agent/       # Agent 本体：DSH preset / policy / MCP 配置
├── knowledge/   # 知识库 + skill 四层 + URL-only references
├── tools/       # 补充工具：Skill Factory / dev scripts / local bin
├── schemas/     # 共享 JSON Schema（source of truth）
├── docs/        # 架构、布局、路线图、ADR
├── examples/    # 小型示例；不放生成产物
└── .github/     # CI（后置）
```

### engine/

```text
engine/
├── Cargo.toml
├── rust-toolchain.toml
├── crates/
│   ├── ude-core/     # document/command/report/error
│   ├── ude-gpu/      # wgpu renderer
│   ├── ude-encode/   # PNG/JPEG/WebP/PSD/ffmpeg
│   ├── ude-mcp/      # MCP server
│   └── ude-cli/      # `ude` binary
└── tests/
```

依赖方向：`ude-cli → ude-mcp → ude-encode → ude-gpu → ude-core`。
`ude-core` 不允许依赖 wgpu、MCP、UI。

### agent/

```text
agent/
├── preset/    # DSH agent composition
├── policy/    # 常驻 design policy / mode
└── mcp/       # dsh-mcp-client 连接配置
```

Agent 只做决策和调用；不做像素计算。

### knowledge/

```text
knowledge/
├── skills/
│   ├── logic/
│   ├── profiles/
│   ├── styles/
│   └── techniques/
├── references/    # URL + 元数据 + 测量 + 短引用；不存版权图片
├── index.json
└── README.md
```

### tools/

```text
tools/
├── factory/   # Python Skill Factory
├── dev/       # 开发脚本
└── bin/       # 本地二进制；gitignore
```

### schemas/

跨语言 schema：document / mcp tools / report / skill / project。
Rust 用 `schemars`，Python 用 `pydantic`；先改 schema 再改实现。

### docs/

架构、布局、路线图、ADR。`docs/architecture.md` 是架构基线；本文件是布局基线。

## 3. 工作区：repo 与 output 分离

```text
<workspace>/                 # 工作区根
├── repo/                    # Git checkout；只放源码/文档/schema
│   ├── engine/
│   ├── agent/
│   ├── knowledge/
│   ├── tools/               # 仓库内脚本/Skill Factory 源码
│   └── .git/
├── output/                  # UDE_WORKSPACE；只放产物
│   ├── projects/
│   │   └── <YYYY-MM-DD-slug>/
│   │       ├── design.udep       # target; current JSON 仍可用
│   │       ├── design.json       # legacy/import
│   │       ├── assets/           # managed external assets; .inbox/
│   │       ├── renders/
│   │       └── notes.md
│   ├── research/            # Factory 抓取/分析/draft
│   ├── cache/               # 可删
│   ├── refs/                # 参考素材
│   └── build/               # 构建产物
├── tools/                   # 配套工具（本机二进制，不提交）
│   └── bin/                 # ude.exe / ffmpeg / ffprobe
├── experiments/             # 独立实验室；不进 repo、不被引擎直接依赖
│   └── <name>/              # 自己的 crate/依赖/运行方式
├── dev/                     # 开发内容（本机配置/笔记/trace）
└── README.md
```

规则：

1. **引擎实际产物只能写工作区**，不得写进仓库。
2. 测试用系统临时目录；测试 fixture 如需落盘，用 `tempfile`，不写仓库。
3. **构建产物不进 repo**：用 `--target-dir <workspace>/output/build/...`；不要在 repo 留 `engine/target`。
   repo 的 `engine/.cargo/config.toml` 已把 `engine/target` 指向 `output/build/engine`。
7. **实验与引擎隔离**：实验放 `<workspace>/experiments/<name>`，有自己的 Cargo/依赖/运行入口；
   实验完成、结论稳定后，才把最终代码/接口接回 `engine/`。`repo/experiments/` 会被 hygiene 检查拒绝。
8. **产物出口唯一**：引擎生成物只能写 `UDE_WORKSPACE`；构建物只能写 `<workspace>/output/build`；
   实验产物只能写 `<workspace>/experiments/<name>`。不允许 AI 靠“记得搬”来维持边界。
4. `knowledge/references/` 只存 URL/元数据/测量/短引用；不存图片。
5. 项目提升到共享库时“移动”，不复制；一份文件一个家。
6. 项目真相源是工程文件（目标 `design.udep`，当前 `design.json`）；`assets/` 是工程素材库，不从工程文件内嵌；`renders/*.report.json` 是记录，不是输入。

## 3.1 无环境变量时的自动出口

MCP 启动时若没有 `UDE_WORKSPACE`，会从当前目录向上寻找含 `engine/Cargo.toml` 的仓库根，
然后在仓库的**同级**创建 `output/` 和 `output/cache/`。不会写进 `repo/`。

## 3.2 大小口径

源码、运行时、外部工具、实验、产物分开计量，详见 [size-budget.md](size-budget.md)。

```text
repo checkout       4.20 MB
engine runtime      ~21 MB（ude.exe + Vulkan DLL）
ffmpeg              78 MB（外部可选）
old binaries        0（已删）
repo/engine/target  0
```

## 4. 环境变量

| 变量 | 默认 | 作用 |
|---|---|---|
| `UDE_WORKSPACE` | `<workspace>/output` | 产出根 |
| `FFMPEG_PATH` | `<workspace>/tools/bin/ffmpeg.exe` | ffmpeg |
| `FFPROBE_PATH` | `<workspace>/tools/bin/ffprobe.exe` | ffprobe（M4 前补） |
| `UDE_LOG` | `info` | 日志级别 |

示例（写入本机环境，不提交）：

```text
UDE_WORKSPACE=<workspace>/output
FFMPEG_PATH=<workspace>/tools/bin/ffmpeg.exe
```

## 5. 什么不进仓库

- 设计产物：PNG/PSD/MP4/WebM/GIF/报告。
- 项目目录、研究原文、缓存、参考图。
- 二进制：ffmpeg/ffprobe、模型、字体包（除非明确许可）。
- `.venv/`、`node_modules/`、`target/`。
- 密钥/Token/.env。
- 受版权保护的参考图片/视频/字体。

## 6. Git / GitHub

- 单仓库，`main` 为主分支。
- 初始提交：`chore: initialize UDE project layout`。
- 功能分支：`feat/...`、`fix/...`、`docs/...`、`chore/...`。
- 提交信息、卫生检查和“什么不能提交”见 [git-workflow.md](git-workflow.md)。
- 远端（web）：`https://github.com/icydreamcat/DSH_UDE`。
- 推送地址：`git@github.com:icydreamcat/DSH_UDE.git`。
- 首次推送前：在 GitHub 创建**空仓库**（不要勾 README/.gitignore/license），把公钥加到账号，`ssh -T git@github.com` 通过后再 push。
- 如果网络对 `:22` / HTTPS 有限制，可用 SSH over 443（`ssh.github.com:443`）作为通用替代；**具体本机网络、密钥路径、host 配置不提交**。
- 本机特定环境/密钥/代理配置放在工作区（不提交），不要写进仓库文档。

## 7. 与架构文档的关系

- `docs/architecture.md` 管：决策、范围、引擎/skill/factory 细节、风险、checklist。
- 本文件管：目录、工作区、输出边界、命名、Git。
- 冲突时：architecture §1 锁定决策 > 本文件 > 其他。
- 改布局：先改本文件，再在 `docs/architecture.md` §12.2 记一笔，最后动目录。

## 新克隆的路径解析

仓库不保存任何用户的绝对路径。新机器 clone 后运行：

```text
powershell -NoProfile -ExecutionPolicy Bypass -File tools/dev/bootstrap.ps1
```

然后在 DSH 中注册 MCP：

```text
command: <clone>/tools/dev/ude-mcp.cmd
args:    (none)
```

`ude-mcp.cmd` 自动解析：

```text
workspace   = $env:UDE_WORKSPACE
              否则 clone 父目录存在 output/ 时用父目录
              否则用 clone 根目录
ffmpeg      = workspace/tools/bin/ffmpeg.exe -> repo/tools/bin -> 父目录/tools/bin
Vulkan DLL  = workspace/experiments/... -> repo/experiments/...
UDE binary  = repo/engine/target/{release,debug}/ude.exe -> workspace/tools/bin/ude.exe
```

因此不同用户的 clone 路径不需要改仓库文件；只需设置自己的 workspace/assets。
