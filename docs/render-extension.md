# Render 扩展与原生数据接口

> 当前实现：`ude-gpu` 的 `AssetSource` + `FrameExtension`。  
> 目标：pass 不自己读 workspace；新功能通过扩展点插入，而不是改主循环。

## 1. AssetSource（原生数据桥）

```rust
pub trait AssetSource {
    fn image(&self, src: &str) -> Result<RgbaImage>;
    fn video_frame(&self, src: &str, frame: u32, fps: &str) -> Result<RgbaImage>;
}
```

默认实现：

```rust
WorkspaceAssets::new(base_dir)
```

注入：

```rust
renderer.set_asset_source(Box::new(my_assets));
```

当前 image/video pass 已经从 `image::open` / ffmpeg 直读改为 `AssetSource`。

仍未迁：

```text
text raster  仍由 GpuRenderer 内部 TextEngine
scene3d      仍由 GpuRenderer 内部 Scene3d/ScenePort 调用
```

这两类下一步也必须走同一个 native context，不能在 pass 里再开旁路。

## 2. FrameExtension（管线插入点）

```rust
pub trait FrameExtension: Send + Sync {
    fn id(&self) -> &str;
    fn record(&self, ctx: &mut ExtensionContext<'_>)
        -> Result<Option<wgpu::Texture>>;
}
```

注册：

```rust
renderer.add_extension(Box::new(StylizePass::new()));
```

执行位置：

```text
FrameGraph:
  Layer → Effect → Mask → Blend → CanvasFilter
  → FrameExtension[]
  → Readback
```

`ExtensionContext` 提供：

```text
device / queue / encoder
document / width / height / scale
当前 final texture view
keep_texture()  —— 中间纹理保活到 submit
```

返回 `Some(texture)` 会替换最终纹理；`None` 表示保持输入。

## 3. 边界

已成立：

```text
扩展点真的执行（extension_tests）
readback 前运行
可返回新 final texture
```

未成立：

```text
per-layer 插入点（当前是 post-frame）
扩展 pass 进入 FrameGraph 资源图
extension 的输入/输出 schema 校验
text/scene3d 的 AssetSource 化
```

因此这还不是“所有新功能零改主循环”，但已经有了第一个真实插入点。
