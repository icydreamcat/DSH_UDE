# Vector Feature（冻结基线）

状态：**FROZEN**，2026-11-13。  
定位：区域/色块矢量化，不是函数级矢量。

## 固定流程

```text
原图
→ 4× nearest 超采样
→ adaptive 256 色上限（不硬拆）
→ magic wand 区域优化
→ 区域 median 扁平
→ 可选 median 去噪 + Lanczos 缩回
```

## CLI

```bash
# 冻结矢量化：4× / 256 / wand / median
cargo run -p ude-pipeline --bin ude-flatten -- in.png out.png 4 20 256

# 独立魔棒
cargo run -p ude-pipeline --bin ude-wand -- in.png 0 0 20 mask.png
```

## 适用范围

```text
平涂/色块/二次元
区域完整
颜色保留
复杂图可用（天空略软）
```

## 不包含

```text
函数级边界
连续渐变
极细线保护
```

## 后续

函数化列为 **future**，见 `experiments-archive.md` 的教训；不再回改本基线。
