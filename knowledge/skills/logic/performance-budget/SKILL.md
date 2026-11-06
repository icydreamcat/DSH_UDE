# Performance budget

## Hard definitions

```text
canvas preset     1080p (1920×1080) or 4K (3840×2160)
render scale      separate from canvas; Review may cap scale
RT intensity      0..1 blend of ray-traced and raster results
SPP               samples per pixel
CPU cores         worker pool size
GPU               auto / discrete / integrated; report actual adapter
```

## Procedure

1. Set canvas preset from the deliverable, not from the GPU.
2. Use Review budget for structure; Final only after acceptance.
3. Choose RT mode from actual backend availability; off is valid.
4. Tune intensity/SPP within the hard cap; report the cost/quality tradeoff.
5. If a backend/device is unavailable, report it; do not silently render a different
   backend and call it the requested one.

## Anti-patterns

- treating 4K as an RT setting
- treating intensity as light strength
- claiming discrete GPU without checking the adapter
- using Final samples for every exploratory render
