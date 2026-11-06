# engine — UDE 引擎核心

Rust workspace。引擎只认识文档、图层、效果、时间和像素；不认识 skill、风格、品牌或“海报”。

## Crates

| crate | 职责 | 依赖方向 |
|---|---|---|
| `ude-core` | Document / Composition / Layer / 颜色 / blend / keyframe / 错误 | 最底层 |
| `ude-gpu` | wgpu 设备、逐层合成、effects/filters、group/precomp pass | → core |
| `ude-encode` | PNG / JPEG / WebP / PSD 编码 | → core |
| `ude-mcp` | MCP server：tools / resources / jobs / stdio | → core, gpu, encode |
| `ude-cli` | `ude` 二进制；MCP 与 render-frame worker 入口 | → mcp |

依赖只能向下，不允许 `ude-core` 依赖 wgpu/egui/MCP。

## 构建

```bash
cd engine
cargo build --release --target-dir "$UDE_WORKSPACE/build/repo-target"
cargo test --target-dir "$UDE_WORKSPACE/build/repo-target"
cargo clippy --all-targets --target-dir "$UDE_WORKSPACE/build/repo-target" -- -D warnings
```

GPU / video 验收测试需要 GPU 和 ffmpeg：

```bash
cargo test -p ude-gpu --test render -- --ignored
cargo test -p ude-mcp -- --ignored
```

MCP 端到端 smoke：

```bash
cd ..
node tools/dev/mcp-smoke.mjs
```

## 约束

- **无 UI**：UI 是外部客户端。
- **无设计规则**：规则在 `knowledge/` 和 agent 层。
- **无插件 ABI**：效果/工具编译期注册。
- **不写仓库内产物**：设计输出写入 `UDE_WORKSPACE`；构建产物写到工作区 `output/build/`；测试用系统临时目录。
- 引擎不做审美判断，不读 skill；skill 由外部编译成命令。

## 渲染路径

```text
静态:  Document@frame0 ──► GpuRenderer ──► image/PSD
动态:  Document ──► evaluate(frame) ──► Document@frame ──► GpuRenderer ──► frame cache ──► ffmpeg
```

两条路径共用 Document、图层、effects/filters、transform/mask 和同一个 `GpuRenderer`；区别只在调度与时间求值。

详细能力与契约见 [docs/architecture.md](../docs/architecture.md)、[docs/document.schema.md](../docs/document.schema.md)、[docs/mcp-tools.md](../docs/mcp-tools.md)。
