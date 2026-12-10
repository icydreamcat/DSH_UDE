//! Raster tracing and line-art algorithms owned by the engine service.
//!
//! MCP passes protocol arguments and persists artifacts; it must not own these
//! image-processing implementations.

pub mod color_seed;
pub mod lineart;
pub mod pool;
pub mod region_fill;
pub mod soft_edges;
pub mod trace;
