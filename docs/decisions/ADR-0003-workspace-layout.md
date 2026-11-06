# ADR-0003：工作区内 repo/output 分离

- 状态：Accepted
- 日期：2026-10-20
- 决策者：项目所有者 + UDE agent
- 取代：[ADR-0001](ADR-0001-project-layout.md) 的“工作区外置”部分

## 背景

仓库和实际产出如果放在工作区外，路径分散、备份/迁移容易漏；如果直接混在一个目录，产物会污染 Git 工作树，源码也可能被当成产物流转。

## 决策

```text
<workspace>/                 # 工作区根
├── repo/                    # Git checkout；只放源码/文档/schema
├── output/                  # UDE_WORKSPACE；只放 projects/research/cache/...
├── tools/bin/               # ude.exe / ffmpeg
└── dev/                     # 本机配置/笔记/trace
```

1. **repo 与 output 是工作区的两个兄弟目录**，不互为子目录。
2. `UDE_WORKSPACE` 指向 `<workspace>/output`。
3. `repo/` 不写生成产物；构建使用 `--target-dir <workspace>/output/build/...`，不在 repo 留 `engine/target`。
4. `output/` 不写源码；不放 Git 工作树。
5. 本机 DSH MCP 配置指向 `<workspace>/tools/bin/ude.exe`，环境变量 `UDE_WORKSPACE=<workspace>/output`，`FFMPEG_PATH=<workspace>/tools/bin/ffmpeg.exe`。
6. 文档用 `<workspace>/repo` / `<workspace>/output` 占位，不写本机绝对路径。

## 后果

- 一个工作区备份即可同时带走代码与产出，但两者仍然边界清晰。
- 换机器时只需把 `<workspace>` 放到新位置，设置 `UDE_WORKSPACE`，重新构建 ude 到 `tools/bin/`。
- CI/其他 checkout 仍可使用任意临时工作区；代码不依赖本机布局。
- 旧仓库路径与旧输出根路径不再使用；本机配置需要迁移。

## 迁移

1. 把仓库移动到 `<workspace>/repo`。
2. 把 `projects/research/cache/refs/build` 移动到 `<workspace>/output/`，二进制移动到 `<workspace>/tools/bin/`。
3. 重新构建 `ude.exe` 到 `<workspace>/output/build/...`，复制到 `<workspace>/tools/bin/`。
4. 更新 DSH MCP 配置的 `command` 与 `UDE_WORKSPACE`。
