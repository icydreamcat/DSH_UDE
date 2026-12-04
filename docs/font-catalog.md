# 本机字体目录与 AI 标注

> 状态：PARTIAL。已有 inventory + 分页样张 + CLI/MCP 入口；面板按钮、CJK 覆盖检测、标注导入待做。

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

## 重要限制

当前渲染器会做字形 fallback：字体本身不含中文时，中文样张仍会用别的字体显示。  
因此页面视觉不能单独证明 CJK 覆盖。

下一步必须先做：

```text
font_supports_char(family, '永')
font_supports_char(family, 'A')
```

页面 manifest 增加：

```json
{ "cjkCoverage": "full|partial|none", "latinCoverage": "full|partial|none" }
```

没有覆盖时，样张标记为 `not covered`，不能让 AI 误判。

## 标注 schema（待实现）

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

## 待做

```text
1. CJK/Latin 覆盖检测，写入 manifest
2. font_catalog_import：校验/合并标注
3. 面板按钮：主动配置字体 + 进度
4. 字体表按 usage 查询
5. 总览页（仅展示分布，不用于判断）
```
