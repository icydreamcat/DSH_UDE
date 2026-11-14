# UDE Master Backlog

> 快照：2026-11-14，开发构建 `0.8.462`（**未发布**）。  
> 当前事实源：[current-state.md](current-state.md) / [architecture.md](architecture.md)。  
> 旧 backlog（v0.8.247、102 个未闭合 ID）已归档：[archive/master-backlog-2026-11-12.md](archive/master-backlog-2026-11-12.md)，不再计现状。  
> 状态：`OPEN` / `PARTIAL` / `BLOCKED` / `DEFERRED` / `PLANNED` / `OUT_OF_SCOPE`。

## 0. 当前冻结

```text
BLD-1  release 构建冻结
       主机 rustc 随机崩溃；保留 tools/bin/ude.exe 上一版可用二进制
       最新源码已提交但未构建；不得声称已交付
       恢复条件：主机稳定 → 构建成功 → A4/4K 回归 → 替换二进制
```

详见 [build-stability.md](build-stability.md)。

## 1. R11 规划（PLANNED）

完整内容见 [roadmap-r11.md](roadmap-r11.md)。

| id | 方向 | 状态 |
|---|---|---|
| R11-1 | 矢量函数化（论文驱动，不搬开源） | PLANNED |
| R11-2 | 内置机械合成 + 外置语音模型 | PLANNED |
| R11-3 | 图形学管线/风格化着色论文与 benchmark | PLANNED |
| R11-4 | 工具模式（无隐式模型决策） | PLANNED |
| R11-5 | 外部依赖自检/一键修复 | PLANNED |

## 2. Active 工程/产品缺口

| id | 缺口 | 状态 | 证据/边界 |
|---|---|---|---|
| E-01 | layer-local 仍只覆盖无 effect/mask 的简单层 | PARTIAL | effect/mask/group/precomp/scene3d 仍整画布 |
| E-02 | scene3d GPU/Vulkan 工具入口未统一 | OPEN | 预览入口走 `CpuScenePort`；GPU/Vulkan 入口待切 |
| E-03 | Material raster/transmission 未接 | PARTIAL | wgpu ray 已采样 MaterialGraph；raster 未接，transmission 未使用 |
| E-04 | Material 生产层 / 编辑器 | PARTIAL | MaterialGraph CPU + material_preview/compare 已有；无 node editor、正式库、HDRI/prefiltered env、alpha/玻璃吸收、mipmap/anisotropy、GPU codegen |
| E-05 | Mask 生产层 | OPEN | 无 mask editor、add/subtract/intersect、track matte、adjustment layer、mask tracking、matte export |
| E-06 | AI image/video provider | OPEN | 无 provider 配置、任务、导入、预算/凭证 |
| E-07 | Recording 独立 UI / loopback | PARTIAL | FFmpeg/recorder 后端与面板开始停止已有；独立进程/系统 loopback/完整 UI 未做 |
| E-08 | Engine residual | OPEN | GPU denoise、native per-frame Vulkan、audio automation、`.udep` hardening、CI |
| V-01 | 矢量函数化原型 | PARTIAL | `ude-vectorize/src/geometric.rs` 已有自研 contour/arc/cubic fit、`fit_closed` 测试；属技术验证，未接冻结生产路径；论文化/泛化未做 |
| D-02 | Live studio / 画布时间线 UI | DEFERRED | 后端 timeline/keyframe/audio/jobs 已有；无 canvas/timeline 面板；产品曾定 Settings-only，但后端确为半成品 |
| D-03 | Panel live 切换 rules/free | PARTIAL | EngineService `design_mode` 可运行态切换；面板只有默认配置，无 live 控件 |
| S-01 | Skill runtime | OPEN | 无 `skill.search/read/compile/categories`、Rust selector/resolver/compiler |
| S-02 | Skill draft triage | OPEN | Factory staging 192 drafts 未 triage；1 published + 7 draft |
| D-01 | Panel skill approval UI | OPEN | 当前 Settings 面板只有配置；无 skill 审批界面 |
| G-01 | 文档去重 | PARTIAL | 历史 gap 文档多份重复；以当前 fact source 为准 |

> E-01/E-02 是渲染结构剩余；E-03/E-04 是材质剩余；E-05 是蒙版产品层。  
> 不能把 112 tools 数量当成这些缺口已完成的证据。

## 3. 明确不在当前范围

```text
live studio UI                     DEFERRED（D-02；后端半成品）
panel live 切换                    PARTIAL（D-03；后端有 design_mode）
node editor / 正式材质库           PARTIAL（E-04；MaterialGraph 已有，编辑器/库没有）
voice 模型权重内置                 OUT_OF_SCOPE（R11-2 外部 provider）
引入开源 vector fit 实现           OUT_OF_SCOPE（V-01 是自研技术验证；R11-1 论文独立实现）
```

> 归档旧清单里的 `A16/D12` 也是 node editor 缺口，不能按“没做”一刀切；
> `E-04` 记录的是“引擎图已有、编辑器/生产层没有”。

## 4. 完成定义

```text
工具入口 + 持久化 + 配置路径 + 测试 + 文档
DONE 必须有可复现证据；PARTIAL 不得写成 DONE
```

## 5. 旧清单说明

归档的 v0.8.247 清单里 102 个未闭合 ID 不再逐项维护。  
如果需要恢复某个旧 ID，必须先按当前代码/测试重新验证，再以新 ID 加入本表。
