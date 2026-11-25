# 构建稳定性

> 当前构建主机存在随机 rustc 崩溃；这不是 UDE 代码的常规编译错误。

## 现象

```text
rustc 1.99.1 + ude-mcp → STATUS_HEAP_CORRUPTION
rustc 1.100.0 + naga   → STATUS_ACCESS_VIOLATION
rustc 1.99.0 + libm    → STATUS_ACCESS_VIOLATION
rustc 1.99.1 + swash   → STATUS_ACCESS_VIOLATION
```

同一轮构建里崩的 crate 不固定；系统日志同时有其他进程的 `0xc0000005/0xc0000409`。
DSH 本身也会崩。

## 已知环境因素

```text
构建主机的软件/硬件环境存在不稳定因素（具体维护状态不写入仓库）
```

这些不是仓库配置能修复的；先处理构建主机。

## 构建约定

```text
工具链固定 1.99.1（rust-toolchain.toml）
不执行 cargo clean，保留已有产物
CARGO_BUILD_JOBS=1
使用 tools/dev/build-release.ps1 自动重试
```

脚本重试只处理随机崩溃，不掩盖真实编译错误；连续多次同一 crate 崩溃时停止并查主机。

## 前台测试卡住（已修复）

```text
编译 --no-run                    3.17s
并行前台 cargo test              中途停住
串行前台 cargo test              42 passed / 13s
RUST_TEST_THREADS=1 前台         42 passed / 13s
```

根因：GPU 测试并行创建 Vulkan 设备，在前台 persistent shell 下会卡住；不是编译量或测试规划。  
修复：`.cargo/config.toml` 默认 `RUST_TEST_THREADS=1`，可用显式环境变量覆盖。

```text
默认前台 cargo test               42 passed / 13s
```

调试测试若遇到 rustc dep-graph ICE（`Option::unwrap()` on `None`）：

```text
CARGO_INCREMENTAL=0 cargo test ...
```

这是 BLD-1 的增量编译路径，不是代码错误。

## 当前可用性

```text
tools/bin/ude.exe   已用重试构建更新（开发构建，未发布）
最新源码            已提交，本次 release 构建成功
```

流程：

```text
1. 构建统一走 tools/dev/build-release.ps1
2. 不 cargo clean；保留已有产物
3. 构建成功 ≠ 发布；仍须 A4/4K 回归
```
