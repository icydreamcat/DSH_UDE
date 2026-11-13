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

## 模块归属

```text
ude-service::vector        生产入口（CLI 只调用这里）
ude-matte::sample          4x/调色板量化
ude-matte::wand_multi      多标签区域
ude-matte::magic_wand      单次连续选择
ude-pipeline               技术验证；仅 re-export 上述原语
```

生产 service 不依赖 `ude-pipeline`。

## CLI

```bash
# 冻结矢量化：4× / 256 / wand / median
ude vector-flatten --input in.png --output out.png --scale 4 --tolerance 20 --colors 256

# 独立魔棒
ude wand --input in.png --output mask.png --x 0 --y 0 --tolerance 20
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
