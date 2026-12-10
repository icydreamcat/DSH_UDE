// Minimal zero-dependency UDE tool-mode HTTP client.
// Start: ude serve --port 43120 --workspace <workspace>
// Run:   node examples/tool-mode-http.mjs
const base = process.env.UDE_HTTP_URL || "http://127.0.0.1:43120";
const session = process.env.UDE_SESSION || "example";

async function rpc(id, name, args = {}) {
  const response = await fetch(`${base}/rpc`, {
    method: "POST",
    headers: { "content-type": "application/json", "x-ude-session": session },
    body: JSON.stringify({
      jsonrpc: "2.0", id, method: "tools/call",
      params: { name, arguments: args },
    }),
  });
  const value = await response.json();
  if (value.error) throw new Error(JSON.stringify(value.error));
  if (value.result?.isError) throw new Error(value.result.content?.[0]?.text || "tool error");
  return JSON.parse(value.result.content[0].text);
}

const health = await (await fetch(`${base}/health`)).json();
console.log("health", health.ok, health.mode);
await rpc(1, "doc_create", { width: 640, height: 360, background: "#101820" });
await rpc(2, "layer_add", { x: 80, y: 80, w: 320, h: 180, fill: "#C83232" });
const summary = await rpc(3, "doc_get", { mode: "summary" });
console.log("layers", summary.summary.layerCount);
