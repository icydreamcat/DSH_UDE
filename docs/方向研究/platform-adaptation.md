# 平台适配：三端打包、功能迁移与测试策略（方向稿）

> **status: PLANNED / DRAFT（2026-11-19）**
> 本文是方向稿，不是现状；当前实现以 [current-state.md](../current-state.md) 与 [architecture.md](../architecture.md) 为准。
> 关联：[engine-kernel-boundary.md](engine-kernel-boundary.md)（双管线/后端）、[settings-capability-panel.md](settings-capability-panel.md)（能力探测）、[audio-direction.md](audio-direction.md)（VST3/音频平台差异）。
> 交接对象：Windows 侧开发会话。落地前先读 §10。

## 0. 一句话

**核心只写 Rust/wgpu，三端差异收敛到"适配层 + 平台包"；功能换后端不重写，只做适配验证；分发走插件化（npm 包带各平台二进制），不做进程内驱动。**

## 1. 目标与边界

```text
目标：Windows / Linux / macOS 三端可用；功能迁移不重写；
      分发随 DSH 插件走；用户无感安装。
不做：进程内（napi/wasm）直接驱动核心；虚拟 Mac 测试；
      一次性支持所有发行版/旧硬件。
```

## 2. 分层：核心 / 适配层 / 平台包

```text
核心（零平台代码）
  Scene IR / Document / FrameGraph / 渲染算法 / 效果 / 矢量 / 音频 / 生成
  → 只依赖 Rust + wgpu 抽象

适配层（三处差异，可测试）
  1. 队列/同步：多队列（Vulkan/DX12） vs 单队列（Metal）
  2. 内存：UMA（Apple） vs 分离显存（Vulkan/DX12）
  3. 特性/格式：capability 探测 → 降级（ray query/格式/时间戳）

平台包（外围，不碰核心）
  构建脚本（PowerShell / bash）
  外部工具（ffmpeg/编码器）
  系统接口（打开/分享/剪贴板，如有）
  打包/签名（exe / AppImage / .app）
```

## 3. 三端差异清单

| 项 | Windows | Linux | macOS |
|---|---|---|---|
| 渲染后端 | DX12/Vulkan | Vulkan | **Metal** |
| 队列 | 多队列 | 多队列 | **单队列**（编码并行） |
| 内存 | 分离 | 分离 | **UMA** |
| 光追 | 软件；硬件待定 | 软件；硬件待定 | **仅软件**（无 ray query） |
| 编码器 | NVENC/QSV/AMF | VAAPI/NVENC | VideoToolbox |
| ffmpeg | 内置 exe | 系统/内置 | brew/内置 |
| 字体 | 系统目录 | fontconfig | CoreText |
| 脚本 | PowerShell | bash | bash/zsh |
| 打包 | exe | AppImage/deb | .app + 签名/公证 |
| VST3（音频） | COM | .so | bundle |

## 4. 功能迁移边界

| 类别 | 例子 | 迁移方式 |
|---|---|---|
| **零改动** | 2D/文本/效果/3D raster/矢量/文档/CLI/MCP/音频/生成 | 换执行器即可 |
| **适配** | 队列/同步、UMA 内存、特性降级、硬件编码器 | 适配层几十到几百行 |
| **可能重写** | 平台特定扩展/优化、硬件光追 | 单独评估，不承诺 |

原则：**功能不直接调用后端 API（全走 wgpu）；缺特性用 capability 声明 + 替代路径。**

## 5. 三端测试策略

| 阶段 | 方式 | 验证 |
|---|---|---|
| 构建/逻辑 | GitHub Actions macOS runner + Linux 本地 | 编译、单测、CLI、capabilities |
| 渲染 | 云 Mac（阶段性）/ 真机 | 2D/文本/效果渲染 + benchmark |
| 发布 | 真机 + Apple 账号 | 打包/签名/公证 |

约束：**虚拟 Mac 不用于渲染验证**（EULA + GPU 不可靠）；未验证能力标 `unverified`。

## 6. 迁移顺序

```text
1. Windows：现有基线（先稳定）
2. Linux：构建/CLI/MCP 已验证；补渲染后端（Vulkan）验证
3. macOS：按规范先做抽象 + capability + CI 构建；借设备后验证 Metal 渲染
4. 三端打包：CI 矩阵产出二进制；插件安装器按平台选择
```

## 7. 分发：插件化（三端二进制）

```text
npm 插件包
├── bin/win32-x64/ude-mcp.exe
├── bin/linux-x64/ude-mcp
├── bin/darwin-arm64/ude-mcp
└── installer（选平台/校验/启动 MCP）
```

- 插件以 MCP stdio 驱动核心（不用 napi/wasm）；
- 安装器校验 hash/版本，失败回滚；
- DSH 迁移平台时，插件带对应二进制。

## 8. 理由

| 设计 | 理由 |
|---|---|
| 核心零平台代码 | 功能换后端不重写 |
| 适配层只三处 | 队列/内存/特性是真正的差异 |
| capability 驱动降级 | 缺特性不假装支持 |
| 插件化分发 | 随 DSH 迁移，用户无感 |
| CI 先行 | 没有 Mac 也能验证构建/逻辑 |
| 虚拟 Mac 不测渲染 | 法律 + GPU 不可靠 |

## 9. 风险

1. **wgpu 抽象泄漏**：某后端缺特性 → capability 降级；
2. **Metal 限制**：单队列/无 ray query → 性能与效果降级；
3. **签名/公证**：macOS 分发门槛；
4. **驱动差异**：Linux 驱动/CI 环境（lavapipe）；
5. **三端 CI 维护**：矩阵成本；
6. **外围工具**：ffmpeg/编码器版本差异。

## 10. 交接任务（Windows 开发会话）

### 10.1 必读

1. 本文档 §2–§7；
2. [engine-kernel-boundary.md](engine-kernel-boundary.md) §7（双管线/后端）；
3. [settings-capability-panel.md](settings-capability-panel.md)（探测/能力声明）；
4. `docs/current-state.md`（构建与渲染现状）。

### 10.2 实现顺序与验收

| 步骤 | 做什么 | 验收 |
|---|---|---|
| 1 | 核心平台无关检查（无后端特定代码/路径） | grep 无平台 API；PathBuf |
| 2 | 适配层（队列/内存/特性）接口化 | 三端同一接口 |
| 3 | capability 探测 + 降级 | 缺特性可见、可降级 |
| 4 | Linux 渲染验证（Vulkan） | 一帧 + benchmark |
| 5 | macOS CI 构建 | Actions 通过 |
| 6 | macOS 真机渲染验证 | 2D/文本/效果 + benchmark |
| 7 | 三端打包 + 插件分发改动 | 安装器可启动 |

### 10.3 不做（out of scope）

- 不做进程内驱动（napi/wasm）；
- 不用虚拟 Mac 测渲染；
- 不承诺旧硬件/所有发行版；
- 不在第一版做 VST3 跨平台。

### 10.4 交接边界

- 本文是方向稿，落地需独立需求单；
- 依赖双管线/能力面板/音频方向；
- 迁移顺序与测试阶段按 §5–§6 执行。

## 11. 待确认问题

1. 适配层的接口边界（哪些进核心、哪些进平台包）；
2. Linux 渲染验证用 lavapipe 还是真 GPU；
3. macOS 签名/公证的账号与流程；
4. 三端 CI 的 runner 预算；
5. 硬件光追是否列入三端支持范围（当前仅软件）。
