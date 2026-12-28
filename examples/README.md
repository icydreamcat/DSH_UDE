# 本地 HTTP 接口示例

[tool-mode-http.mjs](tool-mode-http.mjs) 使用 Node.js 的 `fetch` 调用本地 JSON-RPC 服务。示例验证同一会话中的文档状态，运行时无需模型服务或 DSH。

## 运行条件

按[构建说明](../README.zh-CN.md#构建与运行)设置 `$ude` 和 `UDE_WORKSPACE`。在仓库根目录启动服务。

```powershell
& $ude serve --port 43120 --workspace $env:UDE_WORKSPACE
```

在第二个终端从仓库根目录执行客户端。下方给出预期输出。

```powershell
node examples/tool-mode-http.mjs
```

```text
health true tool
layers 1
```

## 检查步骤

1. `GET /health` 返回 `ok=true` 和 `mode="tool"`。
2. 客户端向 `POST /rpc` 发送 `tools/call` 请求。`doc_create` 创建 640 × 360 像素的文档，背景色为 `#101820`。
3. `layer_add` 在左上角坐标 (80, 80) 处添加 320 × 180 像素的矩形，填充色为 `#C83232`。
4. `doc_get` 使用 `mode="summary"` 读取 `summary.layerCount`，预期值为 1。

`UDE_HTTP_URL` 默认是 `http://127.0.0.1:43120`。`UDE_SESSION` 默认是 `example`，经 `X-UDE-Session` 请求头传递。同一会话再次执行 `doc_create` 会替换当前文档。请为示例使用独立会话。

此例不保存工程，也不验证图像内容。图像输出验证见[单帧渲染与重复测量](../engine/README.md#单帧渲染与重复测量)。
