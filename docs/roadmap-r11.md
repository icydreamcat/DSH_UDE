# R11 规划：函数化、音频、图形学与工具模式

> 状态：**PLANNED**，2026-11-14。  
> 本文件只写规划，不代表已实现；当前架构以 [architecture.md](architecture.md) 为准。  
> 构建状态：曾因主机不稳定冻结；2026-11-14 已恢复 release 构建，见 [build-stability.md](build-stability.md)。

## 0. 构建状态（历史冻结已解除）

```text
BUILD-1  主机曾随机崩溃；release 构建一度冻结
         后经单线程重试构建成功，tools/bin/ude.exe 已替换
         当前仍属开发构建，未发布
```

冻结期间代码、测试设计、论文调研继续；现在构建已恢复，但仍不得把未做回归的版本说成已交付。

## 1. 总原则

```text
1. 以论文为一等输入，不以开源实现为起点
2. 每个算法先写数学/约束，再写代码
3. 每项先定义评价集和失败边界，再做实现
4. 新能力必须经 EngineService，不绕过文档/事务边界
5. 先做可验证的窄版本，再扩风格/模型
```

论文工作流：

```text
paper matrix
  → 选择可实现的数学表示
  → 独立实现（不复制开源代码）
  → golden set / benchmark
  → 与现有冻结基线对照
  → 通过后再接工具/面板
```

## 2. R11-1 矢量函数化

### 目标

把矢量轮廓/区域从“离散点 + 折线”提升为**可求值、可微分、可压缩**的函数表示；用于平滑、重采样、风格化和跨分辨率一致性。

### 不做什么

```text
不替换已冻结的矢量化生产路径
不直接搬开源 vector fit / curve fit 代码
不先做 UI
```

### 论文候选族

```text
Bézier / B-spline / NURBS 拟合与简化
带约束的分段多项式拟合
RBF / 隐式曲面 / SDF 表示
可微分曲线/区域表示
感知误差与曲率自适应采样
```

具体论文在调研阶段填入 `docs/research/vector-function-papers.md`，每条包含：

```text
问题、表示、目标函数、约束、复杂度、数值稳定性、可 GPU 化程度、评价指标
```

### 里程碑

```text
R11-1a  paper matrix + 选定 1 个主表示
R11-1b  数学规格 + CPU reference（无 UI）
R11-1c  golden set：轮廓/圆角/细线/高曲率/重叠区域
R11-1d  与冻结 vector 输出对照：误差、点数、渲染一致性
R11-1e  GPU/服务接入评估（只评估，不默认接生产）
```

## 3. R11-2 音频合成

### 分层

```text
内置机械合成
  oscillator / noise / FM / subtractive / wavetable
  ADSR、滤波、失真、延迟、混响
  pattern / step / envelope 事件图
  确定性渲染，可离线导出

外部语音模型
  TTS 不内置大模型
  通过 provider 接口调用用户自装模型/CLI
  与 ffmpeg 同级：工具路径、版本、能力探测、失败可见
```

### 语音 provider 约束

```text
不下载/捆绑模型
不把模型权重写进仓库
推荐列表只写名称、许可、安装方式、能力/语言
provider 必须可 dry-run 和返回明确错误
音频结果走统一 assets/jobs 管线
```

### 里程碑

```text
R11-2a  AudioGraph schema + 离线渲染契约
R11-2b  内置 subtractive/FM 合成器 + ADSR/filter
R11-2c  step/pattern 事件与 deterministic seed
R11-2d  voice provider ABI + 推荐清单 + 一个本地 CLI 适配器
R11-2e  MCP/CLI 工具 + 测试音频 golden set
```

## 4. R11-3 图形学管线与风格化着色

### 问题

当前渲染管线是按需求逐步长出来的；面对复杂风格化着色器，缺少**管线上下限、pass 预算、性能/质量边界**的论文依据。

### 研究方向

```text
实时渲染管线分层与 pass 依赖
NPR / 风格化着色
后处理与分辨率/采样预算
延迟/前向/混合管线的适用边界
MSAA / TAA / 超分与清晰度
GPU 内存带宽与 transient 资源上限
```

每篇论文必须落成：

```text
约束（能不能进当前 FrameRecorder）
成本模型（pass/带宽/显存）
质量指标（结构、边缘、噪声、时域稳定）
失败条件（何时必须回退）
```

### 里程碑

```text
R11-3a  建立 render-paper matrix 与 benchmark harness
R11-3b  定义管线上下限：pass 数、transient 预算、分辨率档
R11-3c  1 个风格化 shader 的端到端参考实现
R11-3d  与现有 A4/4K 基线对照，形成选型报告
```

## 5. R11-4 工具模式

> 状态：**PARTIAL**。最小模式标记/直调已落地；完整 manifest、HTTP/SDK、外部集成测试仍待做。

### 定位

第三种运行模式：**工具模式（tool）**。

```text
rules  本地多角色设计流水线
free   单模型会话按需装配
tool   不主动唤起大模型；给外部软件/AI 直接调用
```

工具模式不是“没有工具”，而是：

```text
无隐式 agent 决策
调用方显式传 operation / args
EngineService 仍持有文档、事务、权限
返回结构化 receipt / 错误，不返回“建议”
```

### 接口

```text
MCP tools        已有 mcp__ude__* 作为基础
CLI              单次命令 / 脚本
HTTP/JSON-RPC    可选，给其他软件集成
```

### 必须定义

```text
session handle / 无状态调用
capability manifest + schema version
权限与写入边界
长任务 job id / 取消 / 恢复
错误码与幂等性
不触发模型调用的保证
```

### 里程碑

```text
R11-4a  DONE：designMode 增加 tool；tool 强制 planLock=false；面板选项
R11-4b  DONE：capability manifest（ude://tool-manifest）+ CLI `ude tool-manifest`
R11-4c  TODO：无状态/有状态两种调用契约
R11-4d  DONE：tools/dev/tool-mode-smoke.mjs（stdio、无 agent、无 manifest、2026-07-28）
R11-4e  TODO：文档与示例 SDK
```

### 开放问题

```text
tool 模式是否复用 rules 的 planLock？
外部调用是否需要显式 project/session 归属？
HTTP 是否首版就做，还是先 MCP+CLI？
```

## 6. 优先级与依赖

```text
P0  R11-4 tool mode 语义/接口（不改渲染）
P1  R11-1 论文矩阵 + CPU reference
P1  R11-2 内置合成器骨架
P2  R11-3 图形学论文矩阵与 benchmark
```

依赖：

```text
R11-1 依赖现有 vector golden set，不依赖新 UI
R11-2 依赖 assets/jobs/audio timeline 现有骨架
R11-3 依赖 FrameRecorder/纹理池稳定后再做管线扩展
R11-4 与 rules/free 共用 EngineService，不复制一套状态
```

## 7. 完成定义

任何一项只有同时满足以下条件才算 DONE：

```text
论文/数学依据可追溯
独立实现，不复制开源代码
测试集 + 失败边界
工具入口 + 文档
不破坏冻结基线
有可复现产物
```
