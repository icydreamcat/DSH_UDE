# JIANGTUN v1 视觉观察协议

`perception_observe` 以文档、渲染帧和可选的预期注视路径为输入，返回选定维度的结构化观察结果。`gaze` 描述模型估计的显著性与顺序，`mountain.expected_path` 是调用方指定的预期顺序。两者的一致性衡量预测与设计目标的符合程度，不能据此推断真实用户的注视行为。

[服务层](../engine/crates/ude-service/src/perception.rs)提取文档信息并执行规则检查。[MCP 适配器](../engine/crates/ude-mcp/src/tools/perception.rs)处理请求与响应。感知后端和合成评估工具由 [JIANGTUN 子模块](../deps/jiangtun)提供。

## 1. 观察标识

```text
Driver: L=亮度/尺度  C=色度对比  K=边缘/结构对比  M=时序运动
Zone:   9宫格 TL|TC|TR|ML|MC|MR|BL|BC|BR（可作 id@ZONE 后缀）
Flags:  !HIJ=预测路径偏离预期  !CLUT=过度拥挤  !CLIP=裁切/越界  !OCC=遮挡
        !LOWC=低对比  !TINY=过小元素  !EMPTY=空白/缺失  !ASSET=资产异常
Policy: 按 aspects 切片返回，默认不内联图像；L3 或 debug=true 时提供帧与可选区域引用。
```

## 2. 观察维度与响应片段示例

| aspect | 职责 | 紧凑 JSON 示例 |
|---|---|---|
| `gaze` | 预测注视顺序、`weight%` 与主驱动因子 | `{"gaze":[["title@TC",62,"L"],["cta@BR",24,"C"]]}` |
| `color` | 显著色度/对比与灰阶关系摘要 | `{"color":{"bg":"#14181E","pop":"#FF3B1F","max_chroma":0.86}}` |
| `hierarchy` | 层级与预期路径的匹配结果 | `{"hierarchy":{"expected":["title","decor"],"match":false}}` |
| `density` | 区域拥挤度与留白比例 | `{"density":{"coverage":0.34,"hotspots":1}}` |
| `qa` | 确定性引擎约束告警（裁切/遮挡/越界） | `{"qa":{"ok":true,"flags":["!HIJ:decor>title"]}}` |
| `motion` | 帧间注意力迁移与时序突出度（v1.5 预留） | `{"motion":{"delta":0.18,"lead":"hero"}}` |

下例显式请求 L2 级别的五个维度。省略 `mode` 时使用 `auto`，省略 `scale` 时使用 0.5。

```json
{
  "scale": 1.0,
  "mode": "l2",
  "aspects": ["gaze", "color", "hierarchy", "density", "qa"],
  "mountain": { "expected_path": ["title", "decor"] }
}
```

## 3. L0–L3 状态规则与逐修订缓存复用

| 级别 | 触发条件 | 返回载荷 | 建议通知调用方 |
|---|---|---|---|
| **L0** | 同一 `doc_revision` 缓存命中，或无显著感知变化 | 仅返回版本与复用标记 | 否 |
| **L1** | 区域权重/位置出现轻微变化且未改变主次顺序 | 仅追加相对 `base_version` 的结构 `delta` | 可选（低优先级） |
| **L2** | 主注视点变化、预测路径偏离预期（`!HIJ`）或首次观察 | 返回按 `aspects` 切片的完整紧凑 JSON | 是 |
| **L3** | 连续冲突、低置信度或显式 `mode: "l3"` 请求 | 附带 `ude://frame/<frame_id>` 及可选 ROI 提示 | 是 |

缓存原则：
- 渲染帧按 `(revision, width, height, scale, format)` 复用；命中条件还取决于对应帧是否仍在缓存中。
- 历史观察保持前缀稳定，优先追加 L1 差量；周期性 L2 快照防止状态漂移。
- `perception_observe` 不内联图像。在 L3 或 `debug=true` 时，响应包含 `frameId` 和 `ude://frame/{id}` 引用，可附 `?roi=x,y,w,h`。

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
