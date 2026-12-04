# Session 字段可见性研判

> 封装不是为了统一格式，而是为了守住不变式和写入顺序。纯独立 bool 可以直写。

## 决策表

| 字段 | 类型 | 决策 | 原因 |
|---|---|---|---|
| `plan_lock` | bool | setter | 与 `architecture_required` 派生对 |
| `architecture_required` | bool | getter only | 由 plan_lock 派生 |
| `manifest_accepted` | bool | 封装写入 | 与 accepted_revision/hash/manifest 耦合 |
| `manifest_accepted_revision` | u64 | 封装写入 | 同一接受事务 |
| `manifest_hash` | String | 封装写入 | 由 manifest 内容计算 |
| `recipe_active` | bool | 作用域 guard | 异常路径必须复位 |
| `revision` | u64 | getter + bump | 与 undo/doc 提交绑定 |
| `doc` | Document | 命令写入 | 必须与 history/revision 同事务 |
| `undo` / `redo` | Vec | 服务内部 | 只能由 commit/undo 维护 |
| `frames` / cache | HashMap | 服务内部 | 生命周期与渲染器绑定 |
| `workspace` | Path | 受控 setter | 影响相对路径解析 |
| `renderer` / `vulkan` / `recorder` | resource | 生命周期 setter | 创建/销毁有顺序 |
| `selection` | Value | setter | 写入选区时同步 revision |
| `design_mode` | String | 受控 setter | 切换模式要清 manifest 接受态 |

## 允许直接赋值的条件

```text
1. 纯独立 bool / enum，没有伴生字段
2. 只有一个写入口
3. 不需要和 revision、history、manifest、资源生命周期同步
4. 失败/异常不会留下半状态
```

当前 `Session` 里的 bool 都不完全满足：  
`plan_lock` 有派生字段，`manifest_accepted` 有耦合组，`recipe_active` 需要异常复位。

## 本轮落地

```text
plan_lock + architecture_required
  → set_plan_lock()
  → getter 只读

manifest_hash / manifest_accepted / manifest_accepted_revision
  → getter
  → set_manifest_acceptance(accepted, revision)
  → clear_manifest_acceptance()
  → 接受与撤销成对更新
```

## 第二批落地

```text
selection → getter/setter
design_mode → getter/setter
design_plan / design_concept → getter/setter
execution_recipe → getter/setter
recipe_active → getter/setter
```

## 后续

```text
manifest 接受态：accept_manifest() / clear_manifest_acceptance()
recipe_active：RecipeGuard / 作用域入口
设计模式切换：set_design_mode() 统一清接受态
```
