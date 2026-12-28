# JIANGTUN v1 视觉观察协议

`perception_observe` 以文档、渲染帧和可选的预期注视路径为输入，返回选定维度的结构化观察结果。`gaze` 描述模型估计的显著性与顺序，`mountain.expected_path` 是调用方指定的预期顺序。两者的一致性衡量预测与设计目标的符合程度，不能据此推断真实用户的注视行为。

[服务层](../engine/crates/ude-service/src/perception.rs)提取文档信息并执行规则检查。[MCP 适配器](../engine/crates/ude-mcp/src/tools/perception.rs)处理请求与响应。感知后端和合成评估工具由 [JIANGTUN 子模块](../deps/jiangtun)提供。

## 1. 观察请求

`aspects` 接受单个名称或名称数组，默认只返回 `gaze`。`scale` 默认值为 0.5，取值限制在 0.1 至 1.0 之间。提供 `frame_id` 时直接读取缓存帧。`mountain` 缺省时，服务读取文档扩展 `ude.mountain` 中的预期顺序。

下例请求 L2 快照的五个维度。`title` 和 `decor` 为示例文档中的图层标识符。

```json
{
  "scale": 1.0,
  "mode": "l2",
  "aspects": ["gaze", "color", "hierarchy", "density", "qa"],
  "mountain": { "expected_path": ["title", "decor"] }
}
```

## 2. 响应字段

公共字段包括观察版本 `v`、观察级别 `lvl`、是否建议继续处理 `wake` 和诊断标记 `flags`。下表列出各维度的响应片段，示例数值仅用于说明数据结构。

| 维度 | 含义 | 响应片段 |
| --- | --- | --- |
| `gaze` | 预测顺序、区域权重百分数与主导因素 | `{"gaze":[["title",62,"L"],["decor",38,"C"]]}` |
| `color` | 色温类别、饱和度、主色与对比关系 | `{"color":{"temp":"warm","sat":72,"dom":[["#FF3311",60]],"pop":["decor"],"clash":[]}}` |
| `hierarchy` | 权重层级及分离程度 | `{"hierarchy":{"tiers":[["title"],["decor"]],"sep":61,"flat":[]}}` |
| `density` | 信息密度、拥挤程度与空间分布 | `{"density":{"info":34,"clutter":18,"crowded":[],"quiet":["BL","BR"]}}` |
| `qa` | 文档质量检查结果 | `{"qa":{"ok":true,"criticalCount":0,"flags":[]}}` |
| `motion` | 运动诊断。缺少时序信息时返回静态帧标记 | `{"motion":{"status":"static_frame","segs":[]}}` |
| `horizons` | 1 秒、3 秒、7 秒的区域排序和权重。示例表示后端未提供此项 | `{"horizons":{"status":"unavailable"}}` |

经典后端以 `L`、`C`、`K` 分别表示亮度、色度与结构对比。热点标识符可带 `@ZONE` 后缀，九宫格从上至下依次为 `TL/TC/TR`、`ML/MC/MR`、`BL/BC/BR`。`mtn` 单独记录预测与预期顺序的匹配结果。

顶层 `flags` 合并感知标记与文档质量标记。`!HIJ` 表示预测首位与预期首位不一致，`!CLUT` 表示区域拥挤。`qa.flags` 只包含质量检查产生的标记，如 `!CLIP`（裁切或严重越界）、`!OCC`（遮挡）、`!LOWC`（低对比度）、`!TINY`（文字过小）、`!EMPTY`（图层几何为空）和 `!ASSET`（资源缺失）。

## 3. 观察级别与缓存

[会话服务](../engine/crates/ude-service/src/command.rs)在 `auto` 模式下优先比较文档修订号与预期顺序的哈希值。两者均匹配最近的观察记录时，服务复用原版本并返回 L0。其余请求按下表从上到下判定，写入新的观察版本。表中 `gaze` 的格式适用于请求该维度且 `debug=false` 的情况。

| 级别 | 判定条件 | `gaze` 及相关字段 | `wake` |
| --- | --- | --- | --- |
| L3 | 显式 `l3`，或自动模式下存在严重质量问题，或自动模式下预测首位不匹配且顺序相关系数为负 | 完整区域行，另附帧引用与可选区域引用 | `true` |
| L2 | 首次观察、显式 `l2`、累计 5 次 L1，或前次区域数非零且增删总数超过前次区域数的一半 | 完整区域行 | `true` |
| L0 | 自动模式下，无达到阈值的权重变化，无区域增删，预测顺序和对齐结果均未变 | `"same"`，仍可读取其他请求维度 | `false` |
| L1 | 其余情况，包括未触发 L2 的显式 `l1` 请求 | 当前标识符序列、基准版本 `b` 与权重变化 `d`（百分点） | `true` |

区域权重之差保留四位小数，绝对值至少为 0.015 时计入差量。单独出现 `!HIJ` 不足以判定顺序反转。

渲染帧缓存与观察缓存分别维护。预览帧标识由修订号、画布尺寸、缩放比例和格式构成。观察缓存键不包含 `scale` 或 `frame_id`，因此在同一修订上比较不同分辨率或不同帧时，应显式请求 `l2` 重新计算。

`perception_observe` 不内联图像。L3 或 `debug=true` 时，MCP 适配器添加 `frameId` 和 `observe` 数组，包含 `ude://frame/{id}` 以及可选的 `?roi=x,y,w,h` 像素区域引用。调试模式还会返回 `debugSnapshot` 和所请求的完整区域行。

## 4. 后端选择与方法范围

服务层按会话初始化并缓存感知后端。`UDE_JIANGTUN_ONNX` 可指定模型文件。若未找到该文件，加载器依次检查工作区和上一级目录中的 `models/jiangtun/jiangtun-v1.onnx`。动态库可通过 `ORT_DYLIB_PATH` 指定。模型或运行库无法加载时，服务使用 `classical-v0`。实验报告应注明实际使用的后端、模型版本与输入分辨率。

`classical-v0` 根据背景对比、对立色与结构信息计算显著性。可选 ONNX 后端提供模型推理。`qa` 中的文档约束检查可独立于模型解释。

### 联合训练方案

以下研究方案采用共享表征，按维度读取结果。具体模型的训练进度无法从协议字段推断。

1. 在灰阶合成样本上分别控制尺度、明暗对比、层级及高频干扰。
2. 引入色度差异，考察彩色条件与灰阶条件下预测排序的变化。
3. 加入多元素版面与密度变化，分别评估颜色、层级和拥挤度。候选数据包含 Imp1k、SALICON 与 UDE 合成样本。
4. 研究使用 ConvGRU 建模连续帧，并在 DHF1K 与合成运动片段上评估预测随时间的变化。

合成样本的目标顺序由生成规则指定。它能检验模型对受控变量的响应，不能替代人工标注或参与者实验。

## 5. 合成评估

在仓库根目录执行以下命令。`$ude` 与 `UDE_WORKSPACE` 的设置见[构建说明](../README.zh-CN.md#构建与运行)。首次调用只生成样本说明，第二次调用启动引擎、渲染样本并收集观察结果。

```powershell
python deps/jiangtun/adapters/ude_synth.py --dry-run --out "$env:UDE_WORKSPACE/specs" --count 18
python deps/jiangtun/adapters/ude_synth.py --ude $ude --out "$env:UDE_WORKSPACE/eval" --count 36 --seed 42
```

记录子模块提交、种子、样本数及运行配置。图像、`specs.json`、`dataset.jsonl` 与 `eval_summary.json` 保存在外部工作区。

## 6. 区域识别与解释限制

- **图层组。** 服务层递归计算可见子层的外接框并保留组标识符。排除覆盖画幅的背景后，可将多层主体作为单个区域观察。
- **已合成的背景图。** 对覆盖画幅至少 92% 的媒体图层，区域分析可保留独立前景的标识符，并用九宫格区域（`zone:TL` 至 `zone:BR`）表示背景位置。区域标识不能还原合成前的对象身份。
- **实验隔离。** 各组使用独立目录、无历史会话和独立引擎进程。审计要求见[分波构图规范第 7 节](agent-role-contract.md)。
