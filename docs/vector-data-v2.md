# Vector Data v2 全局同步清单

> 状态：**CORE/GPU/PROJECT/MCP/EXPORT DONE**  
> 目标：PDF/PS 式矢量层模型——**三个顶层 Layer**（background / subject / lines），每层内部是多个带独立 paint 的矢量形状，不产生子 Layer。  
> 原则：先改 core，再改 renderer，再改工具/项目/导出；禁止只在 `ude-vectorize` 导出器里加字段。

## 1. 为什么必须全局改

当前 `PathSpec`：

```text
一条 path + 一个 fill + 一个 stroke
subpaths 只是几何，共享同一个 paint
```

因此多色只能拆成多个 path Layer：

```text
红线稿当前导出：3 个 Group + 242 个子 path
```

这不是 PS 模型。PS 的 Layer 是容器，内部可以有多个不同颜色的形状；Layer 仍是编辑单位。

## 2. 目标模型（schema v4）

```rust
pub struct PathSpec {
    pub subpaths: Vec<VectorSubpath>,
    pub fill_rule: String,
    pub progress: f32,
    // v1/v2/v3 legacy fields：只用于迁移，不再写新文档
    pub points: Vec<[f32; 2]>,
    pub curves: Vec<[f32; 6]>,
    pub fill: Option<String>,
    pub stroke: String,
    pub width: f32,
    pub width_profile: Vec<f32>,
    pub holes: Vec<Vec<[f32; 2]>>,
    pub closed: bool,
}

pub struct VectorSubpath {
    pub points: Vec<[f32; 2]>,
    pub curves: Vec<[f32; 6]>,
    pub fill: Option<String>,
    pub stroke: Option<String>,
    pub width: f32,
    pub width_profile: Vec<f32>,
}
```

JSON：

```json
{
  "path": {
    "fill_rule": "nonzero",
    "progress": 1.0,
    "subpaths": [
      {
        "points": [[0,0],[1,0],[1,1],[0,1]],
        "curves": [],
        "fill": "#D22B2B",
        "stroke": null,
        "width": 0,
        "width_profile": []
      },
      {
        "points": [[0.2,0.2],[0.8,0.2],[0.8,0.8],[0.2,0.8]],
        "fill": "#111111"
      }
    ]
  }
}
```

三条 Layer：

```text
background = 1 Layer + 1 PathSpec + N subpaths
subject    = 1 Layer + 1 PathSpec + N subpaths
lines      = 1 Layer + 1 PathSpec + N subpaths
```

`layerCount = 3`，没有子 Layer。

## 3. 不变量

```text
1. subpaths 非空时，每个 subpath 有自己的 paint 或显式继承
2. fill/stroke 必须是合法 hex 或 null
3. width_profile 2..=64 个样本，值 (0,8]
4. 每条 subpath 归一化 0..=1
5. 一个 Layer 只能有一个 PathSpec；不产生子 Layer
6. 新文档只写 v4；旧字段仅迁移期读取
7. 非法长度/paint/点数直接 invalid_document，不静默降级
```

## 4. Schema 版本与迁移

当前 `SCHEMA_VERSION = 3`，本变更升到 **4**。

```text
v1/v2 扁平 document → composition 包装（已有）
v3 PathSpec:
  points/curves/fill/stroke/width/holes
  → 生成 subpaths:
    subpaths[0] = points/curves + fill/stroke/width
    subpaths[1..] = 原 subpaths，继承顶层 paint
    holes 作为 subpath，继承顶层 fill（evenodd 挖洞）
  → 写回时只写 v4 subpaths
v4 新文档：只读新结构；没有 legacy fields 也能 validate
```

要求：

```text
旧文档可读
旧文档 round-trip 几何/颜色不丢
新文档不能被 v3 reader 静默读成空
schema_version > 4 拒绝
```

## 5. 全局消费方清单

### A. core（先做）

| 文件 | 位置/职责 | 要改 |
|---|---|---|
| `engine/crates/ude-core/src/document.rs` | `PathSpec` 定义、`validate`、`DocumentCompat`、`SCHEMA_VERSION` | 新增 `VectorSubpath`、v4 迁移、校验、序列化 |
| `engine/crates/ude-core/src/lib.rs` | 导出 `PathSpec` 等 | 导出 `VectorSubpath` |
| `docs/document.schema.md` | PathSpec/schema 文档 | 升 v4、示例、兼容说明 |

### B. GPU / renderer（core 后立刻）

| 文件 | 位置/职责 | 要改 |
|---|---|---|
| `engine/crates/ude-gpu/src/lib.rs` | `path_fill_vertices`、`path_vertices`、stroke 渲染 | 按 subpath paint 分组 tessellate；fill-only outline 线层；不再要求顶层 fill |
| `engine/crates/ude-gpu/tests/render.rs` | 渲染回归 | 多色 subpaths、三层、线宽 profile |

### C. project / service

| 文件 | 位置/职责 | 要改 |
|---|---|---|
| `engine/crates/ude-project/src/lib.rs` | `.udep` Document 持久化 | schema v4 读写、旧项目迁移、`schema_version` 检查 |
| `engine/crates/ude-service/src/lib.rs` | 文档会话/保存/加载 | 走 core 校验，不复制 PathSpec 逻辑 |
| `docs/project-format.md` | 项目格式 | v4 版本、迁移、拒绝 >4 |

### D. MCP 工具与 schema

| 文件 | 位置/职责 | 要改 |
|---|---|---|
| `engine/crates/ude-mcp/src/lib.rs` | `layer_update`、`path_add`、PathSpec 构造、工具 JSON schema | 支持 subpaths paint；参数校验；层数仍为 3 |
| `engine/crates/ude-mcp/src/trace.rs` | trace 生成 PathSpec | 输出 v4 subpaths |
| `engine/crates/ude-mcp/src/region_fill.rs` | 区域填充生成 PathSpec | 输出 v4 subpaths/paint |
| `engine/crates/ude-mcp/src/color_seed.rs` | 颜色种子 | 输出 v4 |
| `engine/crates/ude-mcp/src/lineart.rs` | 线稿 | 线 outline 作为 fill subpath |
| `engine/crates/ude-mcp/src/pool.rs` | PathSpec 使用 | 同步字段 |

### E. 矢量化导出

| 文件 | 位置/职责 | 要改 |
|---|---|---|
| `engine/crates/ude-vectorize/src/ude_export.rs` | VectorScene → UDE | 只输出 3 个 Layer，每层 1 PathSpec + N subpaths，禁止子 Layer |
| `engine/crates/ude-vectorize/src/lib.rs` | `to_svg` | SVG 仍按 group 输出；SVG import 若存在需同步（当前仓库未发现 SVG→Document importer，需确认） |
| `engine/crates/ude-vectorize/src/main.rs` | CLI | `--ude-out` 语义不变，输出 v4 |

### F. 测试与文档

| 文件 | 要改 |
|---|---|
| `engine/crates/ude-core/src/document.rs` tests | v3→v4 迁移、round-trip、validate |
| `engine/crates/ude-gpu/tests/render.rs` | 多色 subpath 渲染 |
| `engine/crates/ude-mcp` tests | 工具 schema、层数=3、无子层 |
| `engine/crates/ude-project` tests | 保存/加载 v4 |
| `docs/document.schema.md` | v4 |
| `docs/project-format.md` | v4 |
| `docs/reference-trace.md` | compound path 新模型 |
| `docs/vectorize-crate.md` | 三层导出 |
| `docs/vectorize-checklist.md` | 验收状态 |

## 6. 同步顺序（不可跳）

```text
1. ude-core：模型 + 迁移 + validate + 单测
2. ude-gpu：按 subpath paint 渲染 + render tests
3. ude-project / ude-service：持久化与校验
4. ude-mcp：工具 schema + trace/region/lineart 构造
5. ude-vectorize：三层导出
6. SVG 导入/导出链路确认
7. 文档 + 全量测试
```

任何一步没绿，不进入下一步。

## 7. 验收矩阵

```text
[ ] v3 PathSpec 读入 → v4 subpaths（迁移代码已有，显式测试未补）
[x] v4 .udep round-trip（ude-vectorize + ude-project 测试）
[ ] schema_version 5 被拒绝（旧测试覆盖，需补 v4 专项）
[x] 三层文档 layerCount=3，无 children
[x] background/subject 多色 subpaths GPU 正确
[x] lines outline fill 渲染（UDE Vulkan/PSD）
[x] project 保存/加载 v4 一致
[ ] layer_update 只改整层（v4 专项未跑）
[ ] MCP path_add/layer_update 参数兼容（旧测试通过，新 subpath 参数未覆盖）
[x] SVG 输出仍正常
[x] 核心/GPU/vectorize/project/MCP 旧测试通过
[ ] SVG importer（仓库未发现 importer，待确认）
```

## 8. 明确禁止

```text
只在 ude_export 里加 subpath_fills
保留两套 PathSpec 模型
让 GPU 继续只读顶层 fill
把 242 个子 Layer 说成三层
静默丢弃旧文档颜色/几何
```

## 9. 回滚

```text
core 与 GPU 同分支提交；schema v4 读写开关先保留 v3 fallback
任一验收失败：回退该分支，不发布 v4 文档
```

## 10. 当前状态

```text
[x] 全局清单
[x] core schema v4（VectorSubpath + 迁移 + validate）
[x] GPU subpath paint（按 authored 顺序 tessellate，避免颜色组互相覆盖）
[x] project/service（v4 读写，旧项目测试通过）
[x] MCP 构造器（trace/region_fill 适配）
[x] vectorize 三层导出（严格 3 Layer，无 children；.udep 1.1MB）
[ ] SVG importer 同步（仓库未发现 importer，待确认）
[x] UDE project_checkout + Vulkan render（fromSnapshot=true, layers=3）
[x] PSD 三层导出（PIL 解析层名/bbox）
```

**在 core/GPU 完成前，不修改 `ude_export` 的三层实现。**
