# 失败实验归档（提醒）

> 目的：避免重复走同一条最短路径。详细数据在 `edge-matte.md` / backlog。

| 实验 | 结果 | 教训 |
|---|---|---|
| 固定 8 色调色板 | REJECTED | 颜色被频率淘汰，绿色/肤色丢失 |
| per-edge 点拟合 / `fit_pen` | NEGATIVE | 跟着噪点走，不是双边 |
| 固定 N 样条（12/24） | NEGATIVE | 把离散预算当模型参数 |
| 逐 edge 均衡脊线 | NEGATIVE | face 不闭合、互相穿过 |
| 颜色类独立 evenodd | NEGATIVE | 挖洞/覆盖，无 face ownership |
| face merge / edge collapse | NEGATIVE | 破坏嵌套 loop |
| 梯度 barrier / 反向选边 | NEGATIVE | 选不到 1–2px 细线，补集含大片内部 |
| 单轮廓 balloon 压力 | NEGATIVE | 单侧膨胀，出 blob/尖刺 |
| 全局 iso loop 直接填充 | NEGATIVE | 边界线不是 face 区域 |

## 核心教训

```text
1. 采样只给硬边色块，不做抗锯齿
2. 魔棒负责区域与清理，不负责细线
3. 函数拟合必须双侧约束，不是点拟合
4. 极小边在拟合中吸收，不预先 merge/collapse
5. 先冻结可用视觉基线，再谈函数化
```
