# UDE 工程文件格式（`.udep`）v0.1

> 状态：**规范 v0.1；第一版实现已落地**。第一版 section payload 用 CBOR（二进制、按 section 解码）；FlatBuffers 是下一阶段目标。当前旧的 JSON Document 仍保留。
>
> 目标：参考 PSD/AE 的“工程文件”思路，但不复制它们的私有二进制布局。让工程文件具备：
> 随机访问、分段解码、事务写入、损坏恢复、版本迁移、资产引用、快速预览。
>
> 关键原则：**文件是数据库，不是一段文本；MCP 是操作接口，不是字符串解析器；`.udep` 只存工程索引，不存素材本体。**

---

## 1. 为什么不再用单个 JSON 作为工程文件

JSON 适合：

- 调试；
- 人读；
- 跨语言交换；
- 小文档；
- 版本 diff。

不适合作为大型工程文件的运行时格式：

| 问题 | 后果 |
|---|---|
| 全文解析 | 打开 5 分钟工程要解析所有 shot/layer/keyframe |
| 字符串分配 | 大量临时对象，内存峰值高 |
| 无随机访问 | 改一个镜头也要读整份 |
| 无分段校验 | 一处损坏可能整份打不开 |
| 无事务 | 写到一半崩溃 → 文件损坏 |
| 无对象索引 | 只能靠 id 字符串查找 |
| 无 schema 演进 | 字段变化靠手写迁移 |

所以：

```text
JSON 保留为 import/export/debug 格式
.udep 成为 canonical project format
```

---

## 2. 参考什么，不参考什么

### PSD

值得借鉴：

- 固定 header；
- 分段（image data / layer & mask info）；
- 图层记录有长度和偏移；
- 可以跳过不认识的段。

不借鉴：

- 私有色彩/图层语义；
- 大量历史兼容分支；
- 把“可编辑性”押在 Photoshop 的实现细节上。

### AE 工程

值得借鉴：

- 工程是对象图，不是纯文本；
- 合成/素材/图层有独立记录；
- 打开工程不需要重放所有操作。

不借鉴：

- 不透明、难以外部工具读写；
- 版本之间格式漂移大；
- 损坏恢复能力弱。

### 结论

采用：

```text
自定义容器（header + TOC + sections）
+ 第一版 CBOR section payload；目标 FlatBuffers
```

而不是：

```text
自定义一套从零写的字段编码
```

后者容易在 schema 演进、跨语言、调试上失控。

---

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

**`.udep` 内没有 `ASSET_DATA` section。**
图片、视频、音频、字体的字节**不进入 `.udep`**；文件里只有 `ASSET_INDEX`（元数据 + 相对路径）和 shot 对 `asset_id` 的引用。

设计要点：

- **TOC 放尾部**：写入时可以流式追加 section，最后回填 TOC。
- **打开只读 header + TOC**：不解析 shot 内容。
- **每个 section 独立压缩/校验**。
- **shot 独立 section**：一个镜头损坏不影响其他镜头。
- **preview/thumbnail 独立**：打开工程先显示预览，不等待完整解码。

---

## 4. Header

固定 64 字节，小端。

| 字段 | 类型 | 说明 |
|---|---|---|
| magic | 4 bytes | `UDEP` |
| format_version | u16 | 容器格式版本，当前 `1` |
| header_size | u16 | 64 |
| flags | u32 | 压缩/加密/只读等 |
| schema_version | u32 | 文档 schema 版本 |
| generation | u64 | 事务代数，单调递增 |
| toc_offset | u64 | TOC 起始偏移 |
| toc_size | u64 | TOC 字节数 |
| section_count | u32 | section 数量 |
| header_crc32 | u32 | header 自身校验（CRC-32） |
| toc_crc32 | u32 | TOC 校验 |
| encoding | u32 | section payload 编码；1 = CBOR，2 = FlatBuffers（预留） |
| reserved | 8 bytes | 对齐/未来 |

规则：

- `magic` 不对 → 不是 UDEP；
- `format_version` 高于支持 → 拒绝并提示升级；
- `encoding` 不在支持列表 → `unsupported section encoding`，不做猜测；
- `schema_version` 高于支持 → 拒绝并提示升级；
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

## 7. 对象编码：CBOR（v0）→ FlatBuffers（目标）

第一版实现用 CBOR 编码 section payload：

- 二进制，不是逐字符 JSON；
- 每个 section 独立解码；
- 先证明 TOC/随机访问/事务/恢复；
- 还不是零拷贝。

目标编码是 FlatBuffers：

每个 section 的 payload 用 FlatBuffers 编码：

- 零拷贝读取；
- 不需要逐字段分配；
- 有 schema；
- 支持向后兼容字段；
- Rust/Node/Python 都有实现。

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

### 7.1 Union 而不是 optional 字段堆

Layer content 用 tagged union：

```text
RectContent | EllipseContent | TextContent | ImageContent | VideoContent | GroupContent
```

而不是：

```text
text? image? video? group? ...
```

减少无效组合，减少“kind 和字段不一致”的错误。

---

## 8. 资产与外部文件

资产不直接塞进 shot。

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

Shot 里只引用 `asset_id`。

**硬规则：`.udep` 不含素材本体。**
它不是 zip，不是素材包，不是“把图片 base64 进 JSON”的变体；它只是工程索引/对象容器。素材永远在 project root 的 `assets/` 里。

### 8.1 工程目录，而不是“一个孤零零的文件”

`.udep` 不是脱离素材单独存在的：
它有一个 **project root**，素材库由工程自动生成。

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
- 用户把文件丢进 `assets/` 或 `assets/.inbox/`；
- 引擎扫描、登记、计算 hash；
- 迁移时整个 `my-project/` 一起移动，相对路径不变。

这意味着：

```text
project root = design.udep 所在目录
asset path  = 相对 project root 的路径
```

绝不写：

```text
<drive>:\absolute\path\assets\a.png
/absolute/path/assets/a.png
```

### 8.2 为什么不是 PS 那种“打开时找路径”

PS 的模型是：

```text
文档 + 任意位置的链接文件
→ 文件移动/改名
→ 打开时弹窗让你重新定位
```

UDE 的模型是：

```text
工程 + 工程内素材库
→ 素材默认被纳入 assets/
→ 路径相对 project root
→ 迁移整个工程仍然有效
```

差别：

| | PS 链接 | UDE 素材库 |
|---|---|---|
| 路径 | 可能是绝对/任意相对 | 强制相对 project root |
| 素材位置 | 用户任意放 | 工程生成 `assets/` |
| 迁移 | 容易断链 | 整个工程一起迁移 |
| 缺文件 | 弹窗逐个找 | 自动按 hash/文件名重链，歧义才问 |
| 去重 | 无 | content hash |
| 渲染前 | 可能到导出才发现 | 打开/预检即报告 |

这不是“不要 relink”，而是：

```text
默认不需要 relink
只有真的缺文件/歧义时才 relink
```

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

关键：**缺素材不应该让整个工程打不开**。
工程可以打开，缺失的 asset 显示占位/错误，其他 shot 仍可编辑。

### 8.4 用户操作

用户不需要理解 asset id、hash、section。

只需要：

```text
把文件丢进 assets/.inbox/
→ project.assets.scan()
→ 引擎复制/登记到 assets/images|video|audio
→ 返回登记结果
```

如果文件重名：

```text
a.png
a (2).png
```

不覆盖已有文件。

如果用户想引用工程外的大文件：

```text
linked asset
```

允许，但标记为 `external`，迁移时提示“此素材不会随工程移动”。
默认仍是 **managed asset**（复制进 `assets/`），保证可迁移。

### 8.5 MCP 接口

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

原则：

```text
工程和素材库是一个整体
不是“工程文件 + 一堆碰巧还在原处的链接”
```

### 8.8 单文件分发：`.udepkg`，不是 `.udep`

如果确实需要“一个文件发给别人”：

```text
my-project.udepkg
  ├── design.udep
  └── assets/...
```

`.udepkg` 是**分发归档**，可以 zip/tar；
`.udep` 本身仍然不含素材本体。

两者不要混：

```text
.udep   工程索引/对象容器（无素材字节）
.udepkg 分发包（工程 + 素材，可选）
```

---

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
- 解压失败：只标记该 section，不崩整个项目。

---

## 10. MCP 接口：对象级，不是文件级

MCP 不暴露“读文件字节”，只暴露工程操作：

```text
project.open(path)
  → project_id, summary, generation

project.index(project_id)
  → shots[], assets[], styles[]

shot.get(project_id, shot_id)
  → typed shot summary

shot.patch(project_id, shot_id, ops[], expected_revision)
  → diff, warnings

asset.bind(project_id, slot, asset_id)
  → validation

project.preview(project_id, shot_id, frame)
  → low-res image resource

project.commit(project_id)
  → new generation, new file

project.export_json(project_id)
  → debug/interchange only
```

关键：

- `shot.get` 只返回该 shot 的 typed summary，不返回整份文件；
- `shot.patch` 是事务性的，带 `expected_revision`；
- `project.preview` 返回 resource，不返回大 JSON/base64；
- `project.commit` 才落盘；
- 文件是 opaque 的，调用方不需要知道二进制布局。

---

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
encoding = 2   FlatBuffers（预留；不是现在半途切换）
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

### 11.1 不是“每个字段硬解码”

工程里的数据分两类：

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

所以“新增功能还能不能解码”取决于变更类型：

```text
扩展字段 / 新 section → 可以，保留并忽略
新 schema 语义         → 需要版本升级 + migration
新 encoding            → 需要 reader 分支（例如 encoding=2 FlatBuffers）
```

不是所有未来功能都能被旧 reader 自动理解；但**不会被静默破坏**。

旧 reader 遇到新工程时，必须给出可执行的错误，而不是只报“invalid”：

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

## 15. 非目标

- 不做通用压缩包格式；
- 不做通用数据库；
- 不做脚本/插件容器；
- 不做 PSD/AE 二进制兼容；
- **不把素材本体写入 `.udep`**；需要单文件分发时用独立的 `.udepkg` 归档，而不是把字节塞进工程文件；
- 不为了“二进制”而牺牲可检查性：必须提供 `export_json` 和 TOC dump。

---

## 16. 一句话

**工程文件应该是“可随机访问的对象容器”，不是“一整段等待解析的 JSON”。**

MCP 负责用对象 id 和操作指令精确访问它；
文件格式负责分段、索引、校验、事务和恢复；
JSON 只负责调试和交换。

三者分工清楚，5 分钟工程才不会变成一台一碰就崩的文本解析器。
