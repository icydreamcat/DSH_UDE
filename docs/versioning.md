# 版本与 Git 策略

> Git 是开发版本管理；`commit` / `push` 不是发布。
> 只有人类明确决定发布时，才产生发布版本。

## 两条线

```text
开发线（git）
  commit / branch / push
  可用 commit hash 或临时 dev 标记定位
  不要求版本号、不产生 release

发布线（release）
  人类明确决定
  版本号 + 发布 tag + release notes
  vX.Y.Z
```

## 开发线

- 日常提交可以随时 `push`，这是同步开发，不是发布。
- 日常提交不 bump `Cargo.toml`，不创建发布 tag。
- 需要定位构建时用：

```bash
git describe --always --dirty
git rev-parse --short HEAD
```

- 如果要给开发检查点做标记，只能用明确的开发标签，例如：

```text
dev-20261114-7c1ce22
```

且必须说明“不是发布”。

## 发布线

发布必须由人类明确确认。发布时才：

```text
1. 确定 MAJOR.MINOR.PATCH
2. bump Cargo.toml
3. 写 release notes
4. 创建 vX.Y.Z tag
5. 通知用户
```

版本语义：

```text
MAJOR  不兼容的公开协议/文档格式
MINOR  一个可交付功能里程碑
PATCH  已发布版本的修复
```

没有发布决定时，不预先占版本号，不把 patch 当提交计数器。

## 现有 0.8 标签

`v0.8.432` … `v0.8.462` 是**开发检查点标签**，不是正式发布。
保留它们作为历史定位；不追认成 release，也不继续按这个方式递增。

## 构建身份

二进制/服务信息可以带：

```text
version = 0.8.462     当前开发构建号（不是发布）
build   = <commit>    git 身份
release = none         未发布
```

发布后再把 `release` 标成对应 `vX.Y.Z`。
