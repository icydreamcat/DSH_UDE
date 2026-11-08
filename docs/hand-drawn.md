# 手绘流程 / Hand-drawn pipeline

This is the PM-facing name for the trace pipeline. It is not a hand-drawn filter.
It reconstructs the *process* of drawing, so each stage can be reviewed and
refined instead of judging one noisy output.

## 工序

```text
1. 起草  trace_anchor
         机械 anchor，一条线一个图层
         允许噪、允许断，只负责空间关系

2. 勾线  trace_refine
         模型按 strokeId 删除/替换/合并
         输出连续、语义正确的 line art

3. 上色  reference_trace / base families
         铺色在勾线下面
         线稿作为区域边界

4. 验收  PM art direction
         看整体 + 关键 crop
         accepted / rejected + rollback
```

## 为什么叫手绘

Hand-drawn quality comes from staged craft:

```text
草图可以脏
勾线必须准
上色服从线稿
最后由艺术总监看整体
```

One-shot tracing cannot reach that ceiling because there is no stage where the
model can correct meaning or continuity.

## PM arrangement

```text
fast        reference-to-vector; no hand-drawn line stage
line        起草 + 勾线 (line art only)
handdrawn   起草 + 勾线 + 上色 + acceptance
full        alias kept for compatibility
```

PM picks the mode by deliverable:

```text
只需要色块/矢量        fast
需要干净线稿            line
需要完整手绘质感        handdrawn
```

The PM does not approve every stroke. The executor owns stroke-level refinement;
the PM owns mode choice and final acceptance.

## Quality ceiling

The ceiling is high because each stage is independently correctable:

```text
anchor fixes location
refine fixes meaning/continuity
color fixes material/light
PM fixes direction
```

No single model call is asked to do all four.
