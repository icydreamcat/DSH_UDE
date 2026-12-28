# Document rendering and measurement

A document render consists of frame evaluation, planning, execution, and readback. Encoding and file transfer occur after the renderer produces an RGBA buffer. A client request, a frame, a rendering pass, and a GPU queue submission are distinct units of work.

## Request boundaries

| Entry point | Semantics |
|---|---|
| `render_preview` | Renders a review frame or retrieves a cached preview. An optional overlay identifies layers. |
| `render_export` | Produces an image or layered PSD. Synchronous image export uses the requested scale. PSD requires a scale of 1. |
| `scene3d_layer_add` | Inserts an editable scene layer for evaluation during document rendering. |
| `scene3d_add` and `scene3d_vulkan_add` | Insert rasterized scene snapshots. Subsequent document rendering uses the resulting image. |
| `scene3d_preview` | Requests a scene preview from a selected backend. |
| `material_compare` | Evaluates a material using multiple backends. Each result represents a separate rendering operation. |

The [service layer](engine-service.md) manages the document and rendering resources. The [MCP adapter](../engine/crates/ude-mcp/src/tools/render.rs) translates tool arguments and prepares responses.

## Batch semantics

In a session with an editable document, the following `engine_batch` arguments add a rectangle and request one subsequent preview.

```json
{
  "atomic": true,
  "operations": [
    {
      "name": "layer_add",
      "arguments": { "x": 80, "y": 80, "w": 320, "h": 180, "fill": "#C83232" }
    }
  ],
  "render": { "scale": 0.5, "inline_image": false }
}
```

The adapter processes `operations` in order. If all succeed, the optional `render` field triggers one `render_preview` call. An operation that already requests rendering incurs its own work. A failure in the subsequent preview sets `ok=false` after the edits have been applied. Inspect `results` and `revision` before repeating the batch.

## Frame execution

1. Evaluate the document at the selected frame when a time sample is required.
2. Construct a [RenderPlan](../engine/crates/ude-core/src/render_plan.rs) on the CPU. The plan specifies layer order and the indices of effects and filters.
3. Derive a [FrameGraph](../engine/crates/ude-gpu/src/frame_graph.rs) with pass inputs, outputs, and backend assignments.
4. Record content, effect, mask, blend, and canvas filter commands. Read back intermediate pixels when CPU processing requires them.
5. Read back the final result. Image export encodes the buffer. Layered PSD export also renders individual layers.

A GPU-only frame can use one submission when resources permit. CPU passes and memory limits may require additional submissions. Compare the recorded `submit_count` across configurations. A single MCP request alone establishes no bound on GPU submissions.

## Render stages

[RenderRequest::effective_scale](../engine/crates/ude-service/src/lib.rs) defines the scale used by the renderer.

| Stage | Effective scale | Interpretation |
|---|---|---|
| `Review` | `min(requested_scale, 0.5)` | Inspect composition, visibility, and overlap. |
| `Final` | `requested_scale` | Evaluate the requested output resolution. A scale of 1 corresponds to the document size. |

The in-process video worker in [render.rs](../engine/crates/ude-mcp/src/tools/render.rs) requests `Review`. The isolated `render-frame` worker follows a separate execution path. Record the worker mode and inspect actual frame dimensions when comparing video output. A requested resolution alone does not establish the resolution of intermediate frames.

## Performance measurements

The [benchmark implementation](../engine/crates/ude-service/src/benchmark.rs) invokes `render_document` repeatedly on one document with `RenderStage::Final`. It measures each call after service initialization, including the first render. The CLI prints the number of repetitions, total time, mean, 95th percentile, minimum, and maximum in milliseconds. The Rust report also records the maximum texture allocation estimate and maximum submission count across iterations.

Report the input document, asset versions, GPU, driver, backend, scale, sample count, and cache conditions. Measure orchestration latency, timeline evaluation, encoding, and file transfer separately when investigating end-to-end performance. See the [reproduction commands](../engine/README.md#单帧渲染与重复测量).
