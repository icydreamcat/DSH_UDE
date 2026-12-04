# 本机字体目录与 AI 标注

> 状态：ACTIVE。231 families / 29 页完成自动标注，catalog_ready；面板构建 + Host LLM 独立握手 + 断点续跑 + MCP 查询可用。

## 目标

让 AI 不靠字体名字猜，而是看真实中英文样张，形成一份本机字体表。

```text
扫描系统字体
→ 生成总览 + 可读标注页
→ AI 按页标注
→ 校验后写入本机 catalog
→ 设计工具按用途查字体
```

## 已实现

```text
ude_service::font_catalog::inventory()
ude_service::font_catalog::build()

输出：
  <workspace>/cache/fonts/inventory.json
  page-001.png / page-001.json
  ...

每页 8 个 family，2 列 × 4 行
每格：
  索引 + family
  中文样张
  英文样张
  全角标点
  Bold / Regular 对照
  中英混排短句
```

入口：

```text
ude font-catalog --limit 8
MCP font_catalog_build
MCP font_catalog_page
```

## 覆盖检测

已用 `ttf-parser` 的 character map 检测字体自身是否包含代表性字符：

```text
CJK: 永 / 设 / 计
Latin: A
```

页面 manifest：

```json
{ "cjk_coverage": true, "latin_coverage": true }
```

字体缺少 CJK 时：

```text
页面显示 "CJK not covered"
中文样张不渲染
中英混排句改为纯英文
```

这样 fallback 不会再伪装成“该字体支持中文”。

## 标注导入（已实现）

```text
font_catalog_import
  annotations[]：
    index 必须存在
    family 必须与 inventory 一致
    usage 只能使用固定枚举
    confidence 必须在 0..=1
    status 只能是 annotated / unverified

cjk_coverage / latin_coverage 以 inventory 为准，不接受 LLM 改写
```

```json
{
  "index": 12,
  "family": "Source Han Serif SC",
  "serif": true,
  "cjkCoverage": "full",
  "usage": ["body", "long-text", "print"],
  "personality": ["calm", "editorial"],
  "confidence": 0.82,
  "status": "annotated|unverified"
}
```

规则：

```text
usage 固定枚举：title/subtitle/body/caption/ui/code/display/poster/long-text/print/screen
低置信度必须 unverified
字体文件 hash 变化才重标
不复制字体文件
```

## 网络不稳定时的兜底

```text
单页 5 次指数退避
单页 120s 超时
每页成功即落盘 page-XXX-annotations.json
重跑只补缺失页
失败页写 pipeline.json
```

面板只显示：

```text
自动标注未完成，当前网络可能不稳定
[重试]
```

不生成“复制给 LLM”的 prompt；轻量握手器没有会话，用户无法粘贴给它。  
`font_catalog_lookup` 在 phase 不是 `catalog_ready` 时直接拒绝，半张表不可用。

## 自动标注契约

面板「主动配置字体」不再只生成样张：

```text
POST /fonts/build
→ ude font-catalog（29 页）
→ Host 插件逐页调 ctx.llm.stream
→ 一页一次轻量调用，不创建 Session
→ 解析 annotations
→ ude font-catalog-import
→ pipeline.json: catalog_ready
```

Host 调用只传：

```text
system: 字体标注规则
user: 一张 PNG + slots 表 + JSON schema
```

不传会话历史、项目、设计 brief。  
`font-pipeline.mjs` 直接复用 DSH `llm` / `attachments` 服务，独立握手。

## MCP 查询（agent 入口）

```text
font_catalog_lookup
  默认返回整个 catalog-v1 表
  tags[]    匹配 usage / personality
  usage     单个固定枚举
  serif     boolean
  cjk       boolean
  text      family 子串
  limit     可选
```

返回：

```json
{ "ok": true, "count": 12, "fonts": [ ... ] }
```

实测（完整 catalog）：

```text
默认            231 条
tags:["body"]   103 条
serif:true       65 条
cjk:false       189 条
text:"Alibaba"    1 条
```

这是 agent 发现字体库的入口；面板不提供校验/查询按钮。

## 面板入口

`ude-settings` 新增「字体 → 主动配置字体」：

```text
按钮：生成字体标注页
POST http://127.0.0.1:43117/fonts/build
GET  http://127.0.0.1:43117/fonts/status
```

面板显示：

```text
生成中 / 已生成 / 失败
families / pages
输出目录
```

构建由独立 `ude font-catalog` 子进程完成，不阻塞设置保存。  
DSH 需重启一次以加载新版 client 与 bridge。

## 独立校验子代理（可选/回退）

面板自动路径使用 Host `ctx.llm` 握手，不创建 DSH Session。  
`squads` 的 `font-review` 仅保留为手工/回退通道，见 [font-review-subagent.md](font-review-subagent.md)。

## 待做

```text
1. font_catalog_import：校验/合并标注
3. 面板按钮：主动配置字体 + 进度
4. 字体表按 usage 查询
5. 总览页（仅展示分布，不用于判断）
```
