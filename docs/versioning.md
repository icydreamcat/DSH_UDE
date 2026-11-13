# 版本策略

> 目标：版本号表达发布含义，不表达提交次数。

## 规则

```text
MAJOR.MINOR.PATCH

MAJOR  不兼容的公开协议/文档格式
MINOR  一个可交付的功能里程碑
PATCH  已发布版本的修复，不用于日常提交
```

- 日常提交不改 `Cargo.toml` 版本，不建 tag。
- 构建身份用 `git describe --tags --always --dirty` 或 commit hash，不用 patch 位。
- 只有形成可交付里程碑时才建 tag；一次发布一个 tag。
- `architecture-history.md` 记录每次迭代，但历史条目用日期/commit，不要求每个 commit 一个版本号。
- `current-state.md` 只写当前发布线；未发布改动写“开发中”，不预先占用下一个 patch。

## 0.8 收口

```text
v0.8.462  0.8 线最后一个 tag
下一里程碑 v0.9.0
```

从本文件生效起：

```text
不再创建 v0.8.463 / v0.8.464 ...
下一次 tag 由功能里程碑决定
```

## 构建身份

```bash
git describe --tags --always --dirty
```

二进制/服务信息可以同时带 `version = 0.8.462` 和 `build = <commit>`；
不再用 patch 数字区分每次提交。
