# UDE 工程容器（`.udep`）格式规范 v0.1

[ude-project](../engine/crates/ude-project/src/lib.rs) 使用区段目录索引工程元数据、镜头和素材引用。当前容器的 `format_version` 为 1，区段采用 CBOR 编码。文档数据模型的 [`schema_version = 4`](document.schema.md) 与工程容器的布局、对象模式和编码版本分别管理。

本文同时描述格式约定与扩展设计。区段压缩、FlatBuffers、`.udepkg` 分发等属于扩展方案。第 14 节为实施记录。可调用的工程操作见 [MCP 接口](mcp-tools.md)。

## 1. 数据表示与访问粒度

文档 JSON 便于交换、人工检查和版本比较。工程包含多个镜头时，读取单个镜头并不需要解码全部图层和关键帧。`.udep` 将镜头存入可独立寻址的区段，通过偏移与长度定位内容。

| 操作 | 读取范围 |
|---|---|
| 检查容器版本与目录 | 文件头和区段目录 |
| 枚举镜头与素材 | 元数据、镜头索引与素材索引 |
| 读取单个镜头 | 目标镜头区段及必要的关联信息 |
| 迁移完整工程 | 容器和相对路径所指向的素材文件 |

## 2. 容器与载荷

容器负责定位、完整性校验和版本识别。区段载荷保存具体对象。两者独立版本化，使读取程序可以在解码对象前识别不支持的文件布局或编码。下图包含可选和预留区段，并非所有文件均包含图中的每种记录。

## 3. 文件布局

```text
┌──────────────────────────────┐
│ Header (64 bytes)            │
├──────────────────────────────┤
│ Section: META                │
│ Section: SHOT_INDEX          │
│ Section: SHOT (001)          │
│ Section: SHOT (002)          │
│ ...                          │
│ Section: ASSET_INDEX         │
│ Section: STRING_TABLE        │
│ Section: STYLE_SYSTEM        │
│ Section: PREVIEW             │
│ Section: COMMAND_JOURNAL     │
├──────────────────────────────┤
│ TOC (table of contents)      │
├──────────────────────────────┤
│ Footer: TOC offset + CRC     │
└──────────────────────────────┘
```

`ASSET_INDEX` 保存素材元数据和相对路径，镜头通过 `asset_id` 引用素材。图像、视频、音频和字体文件由工程目录管理。

文件尾部的目录记录区段位置。读取镜头索引时可以跳过镜头载荷，各区段分别计算校验值。区段压缩与预览缓存的实现范围见第 14 节。

## 4. Header

固定 64 字节，小端。

| 字段 | 类型 | 说明 |
|---|---|---|
| magic | 4 bytes | `UDEP` |
| format_version | u16 | 容器格式版本，当前 `1` |
| header_size | u16 | 64 |
| flags | u32 | 压缩/加密/只读等 |
| schema_version | u32 | 工程对象模式版本 |
| generation | u64 | 事务代数，单调递增 |
| toc_offset | u64 | TOC 起始偏移 |
| toc_size | u64 | TOC 字节数 |
| section_count | u32 | section 数量 |
| header_crc32 | u32 | header 自身校验（CRC-32） |
| toc_crc32 | u32 | TOC 校验 |
| encoding | u32 | section payload 编码；1 = CBOR，2 = FlatBuffers（预留） |
| reserved | 8 bytes | 对齐/未来 |

规则：

- `magic` 与 `UDEP` 不匹配时拒绝读取；
- `format_version` 高于支持 → 拒绝并提示升级；
- `encoding` 不在支持列表 → `unsupported section encoding`，不做猜测；
- `schema_version` 高于支持范围 → 拒绝并提示升级；
- `generation` 用于判断哪个版本更新；
- header CRC 失败 → 尝试 `.bak`。

---

## 5. TOC

TOC 是一张固定记录表，不依赖解析 section 内容。

每条记录：

| 字段 | 类型 | 说明 |
|---|---|---|
| section_type | u32 | META / SHOT / ASSET / STRING / ... |
| flags | u16 | 压缩/加密/只读 |
| compression | u8 | none / zstd |
| alignment | u8 | 8/16/64 |
| object_id | u64 | shot id / asset id / 0 |
| offset | u64 | 文件内偏移 |
| size | u64 | 压缩后大小 |
| raw_size | u64 | 解压后大小 |
| crc32 | u32 | 内容校验 |
| reserved | u32 | 对齐 |

打开工程时：

```text
read header
→ validate header
→ read TOC
→ build section map
→ 只加载 META/索引/预览
```

`shot.get(id)`：

```text
TOC 查 object_id
→ 只读该 section
→ 校验 CRC
→ 解压（如有）
→ CBOR 解码（目标 FlatBuffers）
```

不需要读其他 shot。

---

## 6. Section 类型

| 类型 | 内容 | 随机访问 |
|---|---|---|
| `META` | 工程名、画布、fps、作者、时间 | 总是加载 |
| `SHOT_INDEX` | shot id、时间范围、section 引用、依赖 | 总是加载 |
| `SHOT` | 单镜头的 layer tree / keyframes / effects | 按需 |
| `ASSET_INDEX` | asset id、hash、类型、尺寸、相对路径 | 总是加载 |
| `STRING_TABLE` | 去重字符串池 | 按需/分块 |
| `STYLE_SYSTEM` | 色板、字阶、网格、组件 token | 按需 |
| `PREVIEW` | 缩略图/低清帧 | 打开时 |
| `COMMAND_JOURNAL` | 未压缩命令日志/撤销 | 按需 |
| `TOC` | 索引 | 打开时 |

### 6.1 为什么 shot 要独立

- 一个 5 分钟片子有几十个 shot；
- 改一个 shot 不应重写其他 shot；
- 一个 shot 损坏，其他 shot 仍可恢复；
- shot 可以并行解码/预览；
- shot 可以单独 diff/回滚。

### 6.2 为什么需要 STRING_TABLE

layer id、font family、effect type、asset path 会大量重复。
字符串池减少重复，也让 TOC/对象引用更稳定。

---

## 7. 区段载荷编码

当前实现对每个区段独立进行 CBOR 编解码。读取单个镜头仍需解码对应区段。预留的 `encoding = 2` 用于评估 FlatBuffers 对字段访问和内存分配的影响，以下为目标对象结构。

对象图：

```text
Shot
  id
  start_frame / end_frame
  canvas override?
  layers[]
    id
    kind
    geometry
    transform
    timing
    content (union)
    mask
    effects[]
    keyframes[]
  audio_refs[]
```

关键：

- 读取 `Shot` 时只解码这个 shot 的对象图；
- 不把整份工程变成 Rust 结构体；
- layer/keyframe 通过 offset 访问，不逐字符解析；
- 大数组（keyframes）按需遍历。

### 7.1 图层内容类型

拟议的类型定义使用带标签的联合类型表示互斥的图层内容。例如，`RectContent`、`TextContent` 和 `ImageContent` 各自持有所需字段，以便检查类型与内容是否一致。

## 8. 资产与外部文件

镜头通过标识符引用素材。

```text
ASSET_INDEX:
  asset_id
  kind
  content_hash       # sha256:<hex>
  byte_size
  width/height/duration
  stored_path       # 相对 project root
  original_name
  status            # resolved / missing / ambiguous
  license/source?
```

默认情况下，受管理素材位于工程根目录的 `assets/` 下。

### 8.1 工程目录与相对路径

```text
my-project/
  design.udep
  assets/
    images/
    video/
    audio/
    fonts/
    .inbox/
  cache/
  exports/
```

- `design.udep` 是工程容器；
- `assets/` 是自动生成的素材库；
- 将待登记素材放入 `assets/` 或 `assets/.inbox/`；
- 扫描文件并登记内容散列值；
- 迁移时整个 `my-project/` 一起移动，相对路径不变。

路径解析采用以下约定。

```text
project root = design.udep 所在目录
asset path  = 相对 project root 的路径
```

以下绝对路径不可用作存储路径。

```text
<drive>:\absolute\path\assets\a.png
/absolute/path/assets/a.png
```

### 8.2 素材定位与重新关联

受管理素材采用相对于工程根目录的路径。整体迁移时应保持目录结构。若路径失效，可使用文件名与内容散列值查找候选项。出现多个候选项时，需明确记录最终关联的文件。

### 8.3 打开时的解析顺序

```text
1. 读 ASSET_INDEX
2. 对每个 asset：project_root / stored_path
3. 存在且 hash 匹配 → resolved
4. 不存在：
   a. 在 assets/ 内按 content_hash 搜
   b. 找到唯一 → 自动 relink
   c. 按原文件名搜，唯一 → 自动 relink（hash 可再确认）
   d. 多个候选 → ambiguous，交给用户选
   e. 找不到 → missing，工程以 degraded 模式打开
5. 渲染/导出前：missing 资产阻塞正式导出，不只是警告
```

缺失素材时应报告对应的引用，允许继续检查其他镜头。正式导出前需确认素材状态。

### 8.4 素材登记流程

将素材放入 `assets/` 或 `assets/.inbox/` 后，可调用 `project_assets_scan` 检查登记结果。受管理素材的目标目录按媒体类型划分。遇到同名文件时，应保留已有文件并区分新文件名，例如 `a.png` 和 `a (2).png`。

外部链接方案使用 `external` 标识未纳入素材库的文件。此类文件需要单独迁移。实际路径限制与调用参数见[MCP 工具说明](mcp-tools.md)。

### 8.5 素材操作设计（伪代码）

```text
project.assets.scan(project_id)
  → 扫描 assets/.inbox + assets/ 新文件

project.assets.list(project_id)
  → 已登记资产 + status

project.assets.missing(project_id)
  → missing/ambiguous 列表

project.assets.relink(project_id, asset_id, relative_path)
  → 手动重链

project.assets.import(project_id, source_path)
  → 复制到素材库并登记

project.assets.verify(project_id)
  → hash/size/尺寸校验
```

### 8.6 安全

- `stored_path` 必须是相对路径；
- 拒绝 `..`、绝对路径、盘符、UNC；
- canonicalize 后必须仍在 project root 内；
- 不跟随指向工程外的 symlink；
- 解压/导入限制文件大小和类型；
- hash 不匹配时不能静默替换，必须报告。

### 8.7 迁移规则

```text
移动整个 my-project/          → 相对路径仍有效，hash 校验通过
只移动 design.udep            → assets 缺失，进入 degraded/relink
从旧工程导入                  → 复制素材到新 assets/，重写 asset_id
```

### 8.8 单文件分发方案（`.udepkg`）

拟议的归档格式将容器与素材目录一并封装，独立于现有 `.udep` 容器。

```text
my-project.udepkg
  ├── design.udep
  └── assets/...
```

## 9. 事务与恢复

### 9.1 写入

```text
open project (read-only)
→ clone affected shot section / journal
→ write new section(s) to temp file
→ fsync
→ write new TOC + footer
→ fsync
→ atomic rename
→ keep previous generation as .bak
```

绝不原地覆盖。

### 9.2 Generation

每次 commit：

```text
generation += 1
```

Header/footer 记录当前 generation。
恢复时选择：

```text
最高 generation 且 CRC 通过的版本
```

### 9.3 Command journal

未提交的编辑：

```text
COMMAND_JOURNAL:
  add_shot
  patch_layer
  set_keyframe
  bind_asset
  ...
```

作用：

- 撤销/重做；
- 崩溃恢复；
- 审计“谁改了什么”；
- 不必每次改一个字段就重写整个 shot。

提交后可以压缩 journal / 合并进 shot section。

### 9.4 损坏处理

- 每个 section 独立 CRC；
- TOC 独立 CRC；
- header/footer 双份；
- 坏一个 shot：其他 shot 仍能打开；
- 坏 TOC：尝试 footer 备份；
- 坏 header：尝试备份 header；
- 区段解压失败时，标识受影响的区段并报告错误，其他区段应保持可读。

---

## 10. 工程操作接口

MCP 以路径和对象标识符作为输入。以下为实际工具名。前文以点号分隔的名称表示设计操作，不能直接用于 `tools/call`。

| 操作 | 工具 |
|---|---|
| 创建与读取 | `project_create`、`project_open`、`project_index`、`project_shot` |
| 镜头与元数据修改 | `project_shot_patch`、`project_shot_add`、`project_shot_remove`、`project_shot_reorder`、`project_meta_patch` |
| 素材管理 | `project_assets_scan`、`project_assets_verify`、`project_assets_relink` |
| 文档与工程转换 | `project_checkout`、`project_save`、`project_import_json`、`project_export_json` |
| 预览与维护 | `project_preview`、`project_undo`、`project_commit` |

`project_shot_patch` 可以提交更新后的镜头区段。`project_commit` 用于整理有效区段并更新目录。精确恢复文档与按镜头计划生成预览可能使用不同数据，核对编辑状态时应检查原始文档快照。

## 11. 版本与兼容

Header 里有三个版本轴：

```text
format_version   容器布局版本
schema_version   对象 schema 版本
encoding         section payload 编码版本
```

编码契约：

```text
encoding = 1   CBOR（当前 v1，已冻结）
encoding = 2   FlatBuffers（预留）
```

规则：

- 容器只加 section 类型，不改已有 header 布局；
- schema 只加可选字段，不重用字段号；
- encoding 1 的 payload 布局不再破坏性修改；FlatBuffers 走 encoding 2；
- 新 reader 同时读 encoding 1/2；旧 reader 遇到 2 明确拒绝，不猜测；
- 读旧 schema → migrate；读新 schema → 拒绝并提示升级；
- 迁移骨架已实现：v0 schema 在 open 时补 `asset_root`，下一次 commit 写回 schema 1；
- 仍有 golden fixtures 覆盖 v0→v1、legacy header CRC、future schema/encoding、损坏/截断；
- 未知 section → 跳过，不报错；
- 迁移必须可测试，且有 golden fixtures。

### 11.1 字段兼容与未知区段

读取程序按以下方式区分数据。

```text
固定核心（META / SHOT_INDEX / ASSET_INDEX / PREVIEW）
  → typed struct
  → 未知字段进 extensions: Map<String, Value>
  → read → modify → write 不丢字段

shot payload
  → 通用 Value（CBOR map/array）
  → 未知字段原样保留
  → compiler 只读自己认识的字段

未知 section
  → open 不解析
  → patch/compact 保留 TOC entry 和原始字节
  → 不静默删除
```

规则：

- 新增**可选字段**：reader 默认值 + extensions 保留；v1 可读；
- 新增**必填字段/语义变化**：`schema_version` 增加；旧 reader 拒绝，新 reader migrate；
- 新增**新 section 类型**：旧 reader 跳过但 compact 保留；新 reader 才解析；
- 新增**新编码**：`encoding` 增加；旧 reader 明确拒绝，不猜。

兼容性取决于变更类型。

```text
扩展字段 / 新 section → 可以，保留并忽略
新 schema 语义         → 需要版本升级 + migration
新 encoding            → 需要 reader 分支（例如 encoding=2 FlatBuffers）
```

遇到不支持的版本时，读取程序应保留原始文件并说明升级要求。以下为错误消息示例。

```text
project schema 2 is newer than this UDE supports (1).
Update UDE (a schema migration may be required). The file was not modified.
```

```text
section encoding 2 is not supported by this UDE (supports CBOR encoding 1).
Update UDE to open this project; do not edit the file. The file was not modified.
```

并且**版本不兼容时不允许回退 `.bak`**：否则旧 reader 可能把新工程“恢复”成旧快照。

---

## 12. 安全与限制

打开不可信工程时必须：

- 校验所有 offset/size 在文件内；
- 校验 section 数量/数组长度上限；
- 解压有最大输出限制，防 zip bomb；
- 路径必须是相对 project root；
- 不执行嵌入脚本/表达式；
- CRC 失败不直接 panic；
- 单个 shot 失败不拖垮整个 project。

---

## 13. 和 JSON 的关系

保留 JSON 作为：

- 调试视图；
- 跨工具交换；
- 迁移输入；
- 测试 golden；
- 人工检查。

不把 JSON 作为：

- 运行时打开格式；
- 每次编辑的传输格式；
- 5 分钟工程的唯一存储。

推荐：

```text
.udep        canonical project
.json        export/import/debug
.png/.mp4    rendered output
.cache/      derived data
```

---

## 14. 实施顺序

### Phase 0：规范与 fixtures（已完成）

- 定 header/TOC/section schema；
- 写 `.udep` 规范；
- 生成最小 fixture（1 shot / 2 layers / 1 asset）；
- 写损坏/截断/版本测试；`tests/fixtures/` + `tests/compat.rs` 已落地。

### Phase 1：只读（第一版已完成）

- `project.open`；
- `project.index`；
- `shot.get`；
- 与 JSON Document 渲染结果对比。

### Phase 2：写入与恢复（基本完成）

- 原子 commit：temp + fsync + rename + `.bak` 已做；
- generation；
- journal：追加式 journal + before/after 快照，支持 one-step undo；
- backup/recover：`.bak` 已保留，`open_recovering` 自动恢复已实现；
- compaction：`project_commit` 已实现。

### Phase 3：MCP（基本完成）

- `project_create/open/index/shot/assets_scan` 已做；
- `project_shot_patch` / `project_assets_relink` / `project_commit` / `project_preview` / `project_export_json/import_json` 已做；
- 不返回整份文档；
- 错误带 section/shot 路径。

### Phase 4：迁移（部分完成）

- JSON → UDEP：`project_import_json`；
- UDEP → JSON（调试）：`project_export_json`；
- schema 迁移；
- 旧版本兼容。

### Phase 5：性能

- mmap；
- 按需解压；
- shot 并行解码；
- preview 先行；
- 大工程基准。

### 14.6 当前实现差距（v0.1 快照）

已经跑通：

```text
header / TOC / section / CRC
shot 随机读取
shot patch
asset scan / relink / auto relink
journal / commit / compact
preview metadata
JSON export / import
```

还没完成，按风险排序：

| 优先级 | 缺口 | 后果 |
|---|---|---|
| P0 | 文件锁 / expectedGeneration（按用户决定不做） | 开源场景接受并发写风险 |
| P1 | journal 只有 one-step undo，没有 crash replay | 崩溃后不能从 journal 全量恢复 |
| P1 | Document snapshot 与 plan preview 可能不一致 | checkout 精确，preview 可能少效果/组 |
| P1 | FlatBuffers encoding=2 | 仍是 CBOR；但 v1 契约已冻结，不阻塞 |
| P1 | section 压缩、mmap、按需解压 | 大工程仍整段读/解 |
| P1 | schema migration 只有 v0→v1 骨架 | 后续 schema 还需逐版本迁移 + fixture |
| P1 | `.udepkg` 分发归档 | 还没有单文件分发闭环 |
| P2 | STYLE_SYSTEM / STRING_TABLE 的读写 API | section 类型预留，未实现 |
| P2 | preview cache 消费 | 每次 preview 都重新编译渲染 |

结论：

```text
现在可以增量完善，但还不是“冻结 v1 后不再动”的状态
P0 工程闭环已打通（checkout/save）
FlatBuffers 属于 encoding=2，不应回头改 encoding=1
文件锁按开源场景决定不做
```

---

## 15. 适用范围

`.udep` 面向 UDE 工程对象的分段存储和随机访问。它不承担通用压缩归档、数据库、脚本执行或第三方工程格式兼容功能。调试与跨工具交换可使用 JSON 导出，检查容器布局时可读取区段目录。

## 16. 数据恢复条件

恢复工程时需分别验证容器完整性、对象版本及外部素材。成功解析文件头和目录只能说明容器可以读取。若素材缺失或字体环境发生变化，仍需核对渲染结果。
