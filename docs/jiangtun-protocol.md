# JIANGTUN v1 观察协议

> **状态：ACTIVE SPEC**
> **仓库归属**：规范化 Rust crate（`jiangtun`）、合成评测适配器（`adapters/ude_synth.py`）与 PyTorch/ONNX 渐进课程训练器已拆分至独立 `jiangtun` Git 仓库，并以 Git submodule 挂载于 `deps/jiangtun`。UDE 侧 `ude-service::perception` 仅保留文档桥接与确定性 QA。
> 适用范围：MCP `perception_observe` 返回格式、L0–L3 状态升级与合成评测基线。
> 关联背景：[perception-mountain-jiangtun.md](方向研究/perception-mountain-jiangtun.md)

## 1. 静态系统提示图例（5 行）

```text
Driver: L=亮度/尺度  C=色度跳出  K=边缘/结构对比  M=时序运动
Zone:   9宫格 TL|TC|TR|ML|MC|MR|BL|BC|BR（可作 id@ZONE 后缀）
Flags:  !HIJ=山脉路径劫持  !CLUT=过度拥挤  !CLIP=裁切/越界  !OCC=遮挡
        !LOWC=低对比  !TINY=过小元素  !EMPTY=空白/缺失  !ASSET=资产异常
Policy: 按 aspects 切片返回，默认不内联图像；仅在 L3 按需解锁原图/ROI。
```

## 2. Aspect 切片表与紧凑示例

| aspect | 职责 | 紧凑 JSON 示例 |
|---|---|---|
| `gaze` | 预测注视顺序、`weight%` 与主驱动因子 | `{"gaze":[["title@TC",62,"L"],["cta@BR",24,"C"]]}` |
| `color` | 显著色度/对比与灰阶关系摘要 | `{"color":{"bg":"#14181E","pop":"#FF3B1F","max_chroma":0.86}}` |
| `hierarchy` | 层级梯队与山脉路径对齐结果 | `{"hierarchy":{"expected":["title","decor"],"match":false}}` |
| `density` | 区域拥挤度与留白比例 | `{"density":{"coverage":0.34,"hotspots":1}}` |
| `qa` | 确定性引擎约束告警（裁切/遮挡/越界） | `{"qa":{"ok":true,"flags":["!HIJ:decor>title"]}}` |
| `motion` | 帧间注意力迁移与时序突出度（v1.5 预留） | `{"motion":{"delta":0.18,"lead":"hero"}}` |

`perception_observe` 默认请求示例：

```json
{
  "scale": 1.0,
  "mode": "l2",
  "aspects": ["gaze", "color", "hierarchy", "density", "qa"],
  "mountain": { "expected_path": ["title", "decor"] }
}
```

## 3. L0–L3 状态规则与逐修订缓存复用

| 级别 | 触发条件 | 返回载荷 | 是否唤醒代理 |
|---|---|---|---|
| **L0** | 同一 `doc_revision` 缓存命中，或无显著感知变化 | 仅返回版本与复用标记 | 否 |
| **L1** | 区域权重/位置出现轻微变化且未改变主次顺序 | 仅追加相对 `base_version` 的结构 `delta` | 可选（低优先级） |
| **L2** | 主注视点变化、山脉路径劫持（`!HIJ`）或首次观察 | 返回按 `aspects` 切片的完整紧凑 JSON | 是 |
| **L3** | 连续冲突、低置信度或显式 `mode: "l3"` 请求 | 附带 `ude://frame/<frame_id>` 及可选 ROI 提示 | 是 |

缓存原则：
- 渲染帧按 `(revision, width, height, scale, format)` 复用；未发生文档修订时直接命中缓存。
- 历史观察保持前缀稳定，优先追加 L1 差量；周期性 L2 快照防止状态漂移。
- 默认 `perception_observe` 不内联 base64 图片，仅 L3 解锁视觉输入。

## 4. 统一联合架构与渐进训练路线

### 核心架构原则：Unified Joint Forward, Sliced Readout

亮度、色度、密度/杂乱度与时序运动在**同一套共享感知主干**内联合前向计算，共同塑造单一注意力场（attention field）。MCP 暴露的各个 aspects（`gaze` / `color` / `hierarchy` / `density` / `motion`）只是该联合表征上的轻量单向量投影/切片读出，而非彼此割裂、孤立训练的子工具。

### 渐进联合课程（Progressive Joint Curriculum）

采用**解冻式联合演化**策略，从有确定真值（known-GT）的简单视觉力学基础向外逐步扩展：

1. **Stage 1 — 灰阶 / Notan 注视力学**：冻结复杂因素，聚焦尺度、亮度对比、空间层级与高频噪声不变性，建立稳固的 Notan 灰阶注意力底座。
2. **Stage 2 — 解冻并注入色度调制**：联合微调主干，学习色度（chroma）如何偏移或劫持 Notan 灰阶注视顺序。
3. **Stage 3 — 注入密度/杂乱度与真实版面**：引入 Imp1k / SALICON 与 UDE 多元素合成版面，在强化注视场的同时，联合校准准确的 `color` / `hierarchy` / `density` 切片读出。
4. **Stage 4 — 注入时序运动调制**：接入轻量 ConvGRU 时序模块，在 DHF1K 与 UDE 运动劫持（motion-hijack）片段上联合训练，补齐 `motion` aspect 与动态镜头注意力迁移预测。

> 经典确定性基线 `classical-v0`（CPU 全局背景对比 + 对立色 + 结构张量显著性 + 确定性 QA）持续作为协议闭环、缓存命中与合成评测的参照锚点。

### 可选 ONNX Runtime 后端（`jiangtun-onnx-v1`）

`ude-service` 通过 `jiangtun` 的可选 `onnx` feature 启用动态 ONNX Runtime C API v17 推理后端（零新增 crates.io 依赖），并在 `Session::perception_backend()` 中按会话**惰性加载一次**（避免每帧/每次观察重复加载）：

- 模型自动发现顺序：`UDE_JIANGTUN_ONNX` 环境变量 → `<workspace>/models/jiangtun/jiangtun-v1.onnx`。
- 运行时动态库发现：`ORT_DYLIB_PATH` 环境变量及常见平台默认路径（Windows `onnxruntime.dll` / Unix `libonnxruntime.so`）。
- 回退行为：若模型或动态库缺失、或初始化失败，自动且无声地回退到 `classical-v0`（`ClassicalPerceptionBackend`），不阻断会话与渲染流程。

## 5. 合成评测命令（输出到外部目录）

```powershell
# 仅生成 specs.json，不启动引擎
python tools/research/jiangtun_synth.py --dry-run --out <external-out-dir> --count 18

# 连接 ude mcp --stdio 执行渲染、观察与评测
python tools/research/jiangtun_synth.py --ude <path-to-ude-exe> --out <external-out-dir> --count 36 --seed 42
```

> 生成的图片、`specs.json`、`dataset.jsonl` 和 `eval_summary.json` 必须写入仓库外目录，禁止提交到仓库。

## 6. 复杂多层分组与烘焙底板桥接约定（2026-12-28）

- **分组主体紧包络提取（`ude-service::perception`）**：面向水生命多层工程，`observe_document` 会按顶层可见主体分组（`Group`）递归汇总非满幅可见子层的紧包络 `bbox` 并保留组语义 ID（如 `haruka-hero`、`title-lockup`），自动剔除纯背景组，避免 `regions / scanpath / horizons` 为空。
- **Pass-B 烘焙满幅底板 9 宫格空间回退（`jiangtun`）**：当文档中存在占画幅 `>= 92%` 的满幅烘焙图像层（`is_media == true`）时，引擎不再把整张底图误算为 `100%` 权重单一区域（消除假阳性 `!HIJ`），而是保留未压平前景叠加层的真实 ID，并对未被覆盖的 9 宫格空间自动合成 `zone:TL..BR` 热点参与 `gaze` 与 `1s/3s/7s horizons` 排序。
- **沙箱隔离**：所有涉及 `perception_observe` 的 A/B 对照测试须在独立文件系统沙箱 + 零历史会话 + 独立 `ude.exe mcp --stdio` 子进程中执行（详见 [agent-role-contract.md](agent-role-contract.md) §7）。
