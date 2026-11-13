# Selection / Mask 架构（Adobe-informed）

> **硬规则（每次实验前先读）**
>
> 禁止写死 `N` / `tolerance` / `min_area` / `max_delta` / `sigma`
> 作为模型参数。所有尺度、阈值、控制点数必须由局部证据动态推导：
> 两侧 coverage 误差、局部噪声/方差、边界支持度、区域尺度。
>
> 采样已干净时，两个色域的 interface 由双侧约束求唯一解；
> 不允许用全局常数或手调预算替代它。
>
> 实验纪律：冻结基线，只改一个动态机制；禁止单图/单指标结论。


> 参考 Adobe 的分层思想，不复制 UI。核心：选区是对象，蒙版是引用，效果是非破坏节点。

## Adobe 做对的三件事

```text
1. Selection 是独立对象
   不是一次性的阈值结果

2. Pixel / Vector 双表示
   alpha 通道 + 矢量蒙版可以互相生成

3. 非破坏链路
   Select → Mask → Adjust/Effect → Composite
   参数持久化，可回改
```

Select Subject / Select and Mask 只是这个架构上的入口，不是架构本身。

## UDE 目标结构

```text
Document
├─ Source (image/video)
├─ Selection
│   ├─ alpha plane
│   ├─ confidence plane
│   ├─ vector boundary (cached)
│   └─ provenance (ai/user/algorithm)
├─ Mask
│   └─ reference selection + feather/invert/opacity
├─ Effect stack
│   └─ non-destructive, references mask
└─ Composite
```

### Selection

```rust
struct Selection {
    id: SelectionId,
    source: AssetId,
    alpha: AlphaPlane,
    confidence: AlphaPlane,
    vector: Option<VectorBoundary>,
    provenance: Provenance,
    revision: u64,
}
```

- `alpha` 是权威几何/透明度。
- `vector` 是缓存/可编辑视图，不是第二真相。
- `confidence` 低的地方不能当硬边。

### Mask

```rust
struct Mask {
    selection: SelectionId,
    feather: f32,
    invert: bool,
    opacity: f32,
}
```

Mask 不复制 alpha；引用 Selection。  
改选区，所有引用它的效果自动失效/重算。

### VectorBoundary

```rust
struct VectorBoundary {
    loops: Vec<Contour>,
    shared_segments: Vec<BoundarySegment>,
    confidence: Vec<f32>,
    revision: u64,
}
```

共享 segment 只拟合一次，相邻 face 复用。

## 服务 API

```text
matte.select(source, hint, mode) -> Selection
matte.refine(selection, RefineSpec) -> Selection
matte.vectorize(selection, FitPolicy) -> VectorBoundary
matte.rasterize(boundary, size) -> AlphaPlane
```

`RefineSpec` 用语义参数：

```text
smoothness
feather
decontaminate
edge_shift
confidence_floor
```

不是 `threshold=37`。

`FitPolicy`：

```text
error_budget_px
corner_policy
primitive_policy
min_feature_px
```

误差预算按输出尺寸/置信度计算，不由用户传魔法容差。

## 非破坏执行

```text
source
→ Selection (revision)
→ Mask reference
→ Effect
→ Composite
```

每一层带 revision；下游缓存按 revision 失效。  
Selection 改了，Mask/Effect/Composite 自动重算，不需要重建文档。

## AI 的位置

```text
AI：给初始 alpha / trimap / 语义提示
确定性 matte：把边界做准
用户：改语义参数
```

AI 不直接写最终 path；它只产生 Selection 的初稿。

## 禁止回到机械取值

```text
不要 fit_epsilon 0.5 / 0.8 当主控制
不要 palette 16/24/64 当质量旋钮
不要全图 blur 当降噪
不要每个工具各写一套边缘阈值
```

这些应该是 Policy 的内部推导结果，不是用户/Agent 的接口。

## 当前进度

```text
S1 Selection/AlphaPlane      DONE（ude-matte::selection）
S2 MatteService              DONE（select/refine 最小版）
S3 vectorize 消费 Selection  MISSING
   独立 matte→contour 全流程已验证（合成圆）
S4 Mask 引用 Selection       MISSING
S5 AI 工具操作 SelectionId    MISSING
S6 旧逻辑 fallback           MISSING
```

## 迁移顺序

```text
S1 Selection/AlphaPlane 类型 + 测试
S2 MatteService（EdgeField/AlphaMatte）
S3 ude-vectorize 消费 Selection，不再自己定边界
S4 Mask 引用 Selection
S5 AI 工具只操作 SelectionId
S6 旧 mask/path 逻辑降为 fallback
```

在 S3 完成前，现有 vectorize 默认输出不变。