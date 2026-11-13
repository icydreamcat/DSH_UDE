# 构建稳定性

> 当前主机存在随机 rustc 崩溃；这不是 UDE 代码的常规编译错误。

## 现象

```text
rustc 1.99.1 + ude-mcp → STATUS_HEAP_CORRUPTION
rustc 1.100.0 + naga   → STATUS_ACCESS_VIOLATION
rustc 1.99.0 + libm    → STATUS_ACCESS_VIOLATION
rustc 1.99.1 + swash   → STATUS_ACCESS_VIOLATION
```

同一轮构建里崩的 crate 不固定；系统日志同时有其他进程的 `0xc0000005/0xc0000409`，
DSH 本身也会崩。

## 已知环境因素

```text
Windows 当前版本不稳定
构建主机硬件环境不稳定
构建主机环境不稳定（维护细节不写入仓库）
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

## 当前可用性

```text
tools/bin/ude.exe   保留上一版可运行二进制
最新源码            已提交，但未成功构建 release
```

恢复稳定后：

```text
1. 重新跑 tools/dev/build-release.ps1
2. 成功且 A4 回归通过后，再替换 tools/bin/ude.exe
3. 不把“未构建成功”的代码当成已交付
```
