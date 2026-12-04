# 字体校验子代理（回退通道）

> 面板自动路径使用 Host `ctx.llm` 独立握手；本文件保留 squad 回退方式。

## Preset

安装包：

```text
@local/dsh-font-review-preset
D:/DSH_UDE/repo/agent/preset/font-review
```

preset id：

```text
font-review
```

只包含：

```text
persona（字体标注规则）
tool-fs（读取图片）
```

明确不包含：

```text
UDE policy
UDE skills
mcp-ude
plan guard
项目/会话上下文
```

persona 只说明：

```text
只读 image + slots
cjk_coverage=false 不得声称支持中文
不确定标 unverified
只返回 schema JSON
```

## Packet

```bash
node tools/dev/font-review-packet.mjs 1 <catalog-dir>
```

输出：

```text
page-001-review-packet.json
  image
  rules
  schema
  slots[index, family, cjk_coverage, latin_coverage]
```

## 机械调用

通过 squad 成员 preset `font-review` 调用，first message 只放 packet：

```text
squads_run_member
  member.preset = font-review
  firstMessage = packet JSON
```

不传主会话历史、不传文档、不传设计 brief。

## 实际验证

session：

```text
session-4c4637da-64e3-441e-92f6-b4f0fac02188
```

子代理：

```text
读取 D:/DSH_UDE/output/cache/fonts-test4/page-001.png
返回 8 条 annotations
最终 assistant text 是纯 JSON
```

导入：

```bash
ude font-catalog-import \
  --file output/cache/fonts-test4/page-001-annotations.json \
  --output output/cache/fonts-test4
```

结果：

```text
accepted 8
rejected 0
catalog cache/fonts-test4/catalog-v1.json
```

## 边界

```text
子代理只做视觉判断
导入器负责结构校验/枚举/置信度/覆盖字段
CJK/Latin 覆盖以 inventory 为准，子代理不能改写
主代理不得替子代理填写 annotations
```
