# 本机字体目录与 AI 标注

> 状态：PARTIAL。已有 inventory + 分页样张 + CJK/Latin 覆盖 + 独立校验子代理 + 标注导入 + 面板构建按钮；usage 查询与面板内校验入口待做。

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

实测：

```text
默认          8 条
tags:["ui"]   3 条
serif:true    1 条
cjk:false     3 条
text:"Arial"  1 条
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

## 独立校验子代理

见 [font-review-subagent.md](font-review-subagent.md)。

```text
preset font-review
只含 persona + tool-fs
不注入 UDE policy/skill/MCP
first message 仅为 packet
返回 JSON 后由导入器校验
```

## 待做

```text
1. font_catalog_import：校验/合并标注
3. 面板按钮：主动配置字体 + 进度
4. 字体表按 usage 查询
5. 总览页（仅展示分布，不用于判断）
```
