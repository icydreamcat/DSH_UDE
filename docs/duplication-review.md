# 重复块研判

> 重复只是信号，不是提取理由。只提取跨模块、语义相同的纯前置。

## 当前基线

```text
scope=prod, window=6
before: redundant 1287 / unique 859 / windows 2146
after:  redundant 1155 / unique 829 / windows 2000
```

## Top 块分类

### 1. RenderPassColorAttachment

```text
content.rs 18x
view/depth_slice/resolve_target/ops 字段完全相同
```

属性：跨模块的 wgpu 前置，不携带模块语义。  
处理：提取 `color_attachment()`，content.rs 共迁移 18 处，重复减少 74。

### 2. 固定 bind group 布局（已提取）

```text
glass_layout: texture + sampler + uniform      6x
blend_layout: texture + texture + sampler + buffer  2x
```

属性：layout 固定、binding 顺序固定，属于模块内共享前置。  
处理：提取 `glass_bind_group` / `blend_bind_group`，重复减少 47。

### 3. RenderPassDescriptor

```text
label 不同：ude-group-pass / ude-solid-pass / ude-particle-pass
attachment 不同：单纹理 / MSAA resolve
```

属性：与具体 pass 绑定，提取会引入 label/attachment 分支。  
处理：不提取。

### 4. 其他 BindGroupDescriptor

```text
layout 不同：glass_layout / content_layout / ...
资源数量与 binding 不同
```

属性：与模块 pipeline layout 绑定。  
处理：不提取。

### 5. RenderPipelineDescriptor

```text
shader module / entry point / vertex layout 不同
```

属性：与模块 shader 绑定。  
处理：不提取。

## 判定规则

```text
可提取：
  - 跨模块使用
  - 字段默认值完全一致
  - 不携带模块 label / layout / shader 语义
  - 生命周期由调用方提供

不提取：
  - 只服务于单模块
  - 差异是 label、layout、shader、资源绑定
  - 提取后需要传大量配置或分支
```
