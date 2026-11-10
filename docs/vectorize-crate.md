# ude-vectorize：独立矢量组件

独立于 MCP / agent / PM / 手绘流程的 raster → 可编辑矢量区域组件。

## 当前能力

```text
输入     PNG/JPEG/WebP
分割     容差 region growing
边界     soft mask → SDF → 0.5 iso-contour(edge-ID marching squares) → RDP
输出     VectorScene JSON
         SVG preview
         每个区域 outer + holes
```

已实现：

```text
objectId / fill / bbox / area
outer path / holes
SDF + 0.5 iso-contour
1px bleed，让相邻区域叠住
单元测试
```

## 命令

构建：

```bash
cargo build --offline -p ude-vectorize
```

测试：

```bash
cargo test --offline -p ude-vectorize
```

运行：

```bash
cargo run --offline -p ude-vectorize -- input.png \
  --out scene.json \
  --svg scene.svg \
  --tolerance 15 \
  --min-area 20 \
  --max-dimension 650
```

## 实测

输入：650×500 围巾 crop

```text
objects   298
paths     312
regions   300
size      650×500
```

输出：

```text
vector-scene.json
vector-scene.svg
```

SVG 可被浏览器渲染，区域是原生 path，不是 raster。

## 库 API

```rust
let scene = ude_vectorize::vectorize(
    path,
    &VectorizeOptions {
        tolerance: 15.0,
        min_area: 20,
        max_objects: 300,
        max_dimension: 650,
        simplify: 1.2,
    },
)?;
```

## 当前限制

```text
没有 gradient/stroke 属性；SDF 轮廓已完成
没有渐变/描边属性
没有 component hierarchy
没有 UDE LayerSpec 适配层
```

这是第一版可测试组件；下一步：

```text
1. soft mask → SDF → 0.5 iso-contour
2. fill / gradient / stroke 属性
3. componentId / parent / z
4. 输出到 UDE VectorScene
```
