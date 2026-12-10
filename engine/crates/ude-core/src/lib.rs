//! UDE core: document model, colours and errors. No GPU, MCP or UI dependencies.

pub mod blend;
pub mod color;
pub mod document;
pub mod effect;
pub mod error;
pub mod filter;
pub mod mask;
pub mod render_plan;

pub use blend::BlendMode;
pub use color::{hex_to_linear_rgba, hex_to_srgb_rgba, parse_hex, srgb_to_linear};
pub use document::{
    Asset, AudioKeyframe, AudioTrack, Canvas, Composition, Document, Duration, Easing, ImageFit,
    ImageSpec, Keyframe, Layer, LayerKind, LayerSpec, LayerTiming, MAX_CANVAS, MAX_LAYERS, Meta,
    ParticleSpec, PathSpec, RectSpec, SCHEMA_VERSION, VectorSubpath, TextAlign, TextRun, TextSpec, Transform,
    VideoSpec,
};
pub use effect::{BevelStyle, EffectEntry, GradientSpec, LayerEffect, PatternKind, StrokePosition};
pub use error::{Result, UdeError};
pub use filter::{CanvasFilter, FilterEntry};
pub use mask::MaskSpec;
pub use render_plan::{RenderPass, RenderPassKind, RenderPlan, RenderPlanner};
