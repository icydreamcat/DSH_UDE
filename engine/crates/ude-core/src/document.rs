//! Document model v3: one composition, layer masks, scoped effects/filters.
//!
//! v1/v2 flat documents still deserialize: their `canvas/layers/filters` are
//! wrapped into a single `Composition`, and legacy effects/filters become plain
//! stack entries with no scope.

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Deserializer, Serialize};

use crate::blend::BlendMode;
use crate::color::parse_hex;
use crate::effect::{EffectEntry, LayerEffect};
use crate::error::{Result, UdeError};
use crate::filter::FilterEntry;
use crate::mask::MaskSpec;

/// Maximum canvas side accepted by M3.
pub const MAX_CANVAS: u32 = 8192;

/// Maximum number of layers accepted by M3.
pub const MAX_LAYERS: usize = 500;

/// Current document schema version.
pub const SCHEMA_VERSION: u32 = 4;

/// A UDE document: metadata, one composition, assets and extension fields.
#[derive(Debug, Clone, Serialize)]
pub struct Document {
    pub schema_version: u32,
    #[serde(default)]
    pub meta: Meta,
    pub composition: Composition,
    #[serde(default)]
    pub precomps: BTreeMap<String, Composition>,
    #[serde(default)]
    pub assets: Vec<Asset>,
    #[serde(default)]
    pub extensions: BTreeMap<String, serde_json::Value>,
}

impl<'de> Deserialize<'de> for Document {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        Ok(DocumentCompat::deserialize(deserializer)?.into())
    }
}

/// Non-render metadata.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Meta {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

/// The single v1 composition.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Composition {
    pub id: String,
    pub name: String,
    pub canvas: Canvas,
    #[serde(default)]
    pub duration: Duration,
    pub layers: Vec<Layer>,
    #[serde(default)]
    pub filters: Vec<FilterEntry>,
    #[serde(default)]
    pub filter_keyframes: BTreeMap<String, Vec<Keyframe>>,
    /// Legacy single-track field; new documents use `audio_tracks`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio: Option<AudioTrack>,
    #[serde(default)]
    pub audio_tracks: Vec<AudioTrack>,
}

/// Integer frame count + rational fps string (for example `30/1`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Duration {
    #[serde(default = "default_frames")]
    pub frames: u32,
    #[serde(default = "default_fps")]
    pub fps: String,
}

impl Default for Duration {
    fn default() -> Self {
        Self {
            frames: 1,
            fps: "30/1".to_string(),
        }
    }
}

/// An asset referenced by relative path, with a hash for integrity checks.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Asset {
    pub id: String,
    pub kind: String,
    pub relative_path: String,
    #[serde(default)]
    pub hash: String,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
}

/// Canvas dimensions and background colour (hex sRGB).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Canvas {
    pub width: u32,
    pub height: u32,
    pub background: String,
}

/// What a layer draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LayerKind {
    #[default]
    Rect,
    Ellipse,
    Text,
    Image,
    Video,
    Particle,
    Path,
    Scene3d,
    Group,
    Precomp,
}

/// Horizontal alignment for a text layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

/// How an image is fitted into its layer box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ImageFit {
    #[default]
    Cover,
    Contain,
    Stretch,
}

/// One styled byte range inside a text layer. Ranges are byte offsets into
/// `TextSpec.text`; the base style fills every gap.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TextRun {
    pub start: usize,
    pub end: usize,
    #[serde(default)]
    pub font: Option<String>,
    #[serde(default)]
    pub size: Option<f32>,
    #[serde(default)]
    pub weight: Option<u16>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub italic: Option<bool>,
}

impl TextRun {
    fn validate(&self, text: &str) -> Result<()> {
        if self.start >= self.end || self.end > text.len() {
            return Err(UdeError::InvalidDocument(format!(
                "text run range {}..{} is outside 0..{}",
                self.start,
                self.end,
                text.len()
            )));
        }
        if !text.is_char_boundary(self.start) || !text.is_char_boundary(self.end) {
            return Err(UdeError::InvalidDocument(
                "text run range must be on UTF-8 character boundaries".to_string(),
            ));
        }
        if let Some(font) = &self.font {
            if font.trim().is_empty() {
                return Err(UdeError::InvalidDocument(
                    "text run font is empty".to_string(),
                ));
            }
        }
        if let Some(size) = self.size {
            if !size.is_finite() || size <= 0.0 {
                return Err(UdeError::InvalidDocument(
                    "text run size must be positive".to_string(),
                ));
            }
        }
        if let Some(weight) = self.weight {
            if !(100..=900).contains(&weight) {
                return Err(UdeError::InvalidDocument(
                    "text run weight must be in 100..=900".to_string(),
                ));
            }
        }
        if let Some(color) = &self.color {
            parse_hex(color)?;
        }
        Ok(())
    }
}

/// Text content and its type settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TextSpec {
    pub text: String,
    pub size: f32,
    pub font: String,
    #[serde(default = "default_weight")]
    pub weight: u16,
    pub color: String,
    #[serde(default)]
    pub italic: bool,
    /// Stack glyphs top-to-bottom and columns right-to-left.
    #[serde(default)]
    pub vertical: bool,
    #[serde(default)]
    pub align: TextAlign,
    /// Multiplier of `size`; `1.2` means 120% line height.
    #[serde(default = "default_line_height")]
    pub line_height: f32,
    /// Optional styled byte ranges; empty = one base style.
    #[serde(default)]
    pub runs: Vec<TextRun>,
}

/// Image content. `src` is relative to the render base directory.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageSpec {
    pub src: String,
    #[serde(default)]
    pub fit: ImageFit,
}

/// Video content; the renderer extracts a source frame on demand.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoSpec {
    pub src: String,
    #[serde(default)]
    pub fit: ImageFit,
    /// Source frame offset inside the video.
    #[serde(default)]
    pub start_frame: u32,
    /// Optional source fps as rational; defaults to composition fps.
    #[serde(default)]
    pub fps: Option<String>,
}

/// A deterministic, shader-batched particle field.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParticleSpec {
    #[serde(default = "default_particle_count")]
    pub count: u32,
    #[serde(default = "default_particle_seed")]
    pub seed: u64,
    #[serde(default = "default_particle_colors")]
    pub colors: Vec<String>,
    #[serde(default = "default_particle_size_min")]
    pub size_min: f32,
    #[serde(default = "default_particle_size_max")]
    pub size_max: f32,
    #[serde(default)]
    pub speed_x: f32,
    #[serde(default)]
    pub speed_y: f32,
    #[serde(default = "default_particle_jitter")]
    pub speed_jitter: f32,
    #[serde(default = "default_particle_alpha_min")]
    pub alpha_min: f32,
    #[serde(default = "default_particle_alpha_max")]
    pub alpha_max: f32,
    #[serde(default = "default_true")]
    pub wrap: bool,
}

impl ParticleSpec {
    pub fn validate(&self) -> Result<()> {
        if self.count == 0 || self.count > 200_000 {
            return Err(UdeError::InvalidDocument(
                "particle count must be in 1..=200000".to_string(),
            ));
        }
        if self.colors.is_empty() || self.colors.len() > 8 {
            return Err(UdeError::InvalidDocument(
                "particle colors must contain 1..=8 colours".to_string(),
            ));
        }
        for color in &self.colors {
            parse_hex(color)?;
        }
        for value in [
            self.size_min,
            self.size_max,
            self.speed_x,
            self.speed_y,
            self.speed_jitter,
            self.alpha_min,
            self.alpha_max,
        ] {
            if !value.is_finite() {
                return Err(UdeError::InvalidDocument(
                    "particle values must be finite".to_string(),
                ));
            }
        }
        if self.size_min <= 0.0 || self.size_max < self.size_min || self.size_max > 256.0 {
            return Err(UdeError::InvalidDocument(
                "particle size must satisfy 0 < min <= max <= 256".to_string(),
            ));
        }
        if self.speed_jitter < 0.0 || self.speed_jitter > 4.0 {
            return Err(UdeError::InvalidDocument(
                "particle speed_jitter must be in [0, 4]".to_string(),
            ));
        }
        if self.alpha_min < 0.0 || self.alpha_max > 1.0 || self.alpha_max < self.alpha_min {
            return Err(UdeError::InvalidDocument(
                "particle alpha must satisfy 0 <= min <= max <= 1".to_string(),
            ));
        }
        Ok(())
    }
}

fn default_true() -> bool {
    true
}

fn default_particle_count() -> u32 {
    1000
}
fn default_particle_seed() -> u64 {
    7
}
fn default_particle_colors() -> Vec<String> {
    vec!["#FFFFFF".to_string()]
}
fn default_particle_size_min() -> f32 {
    1.0
}
fn default_particle_size_max() -> f32 {
    4.0
}
fn default_particle_jitter() -> f32 {
    0.25
}
fn default_particle_alpha_min() -> f32 {
    0.25
}
fn default_particle_alpha_max() -> f32 {
    1.0
}

/// One painted contour of a compound path.
#[derive(Debug, Clone, Serialize)]
pub struct VectorSubpath {
    pub points: Vec<[f32; 2]>,
    #[serde(default)]
    pub curves: Vec<[f32; 6]>,
    #[serde(default)]
    pub fill: Option<String>,
    #[serde(default)]
    pub stroke: Option<String>,
    #[serde(default)]
    pub width: f32,
    #[serde(default)]
    pub width_profile: Vec<f32>,
}

impl Default for VectorSubpath {
    fn default() -> Self {
        Self { points: Vec::new(), curves: Vec::new(), fill: None, stroke: None, width: 0.0, width_profile: Vec::new() }
    }
}

impl<'de> Deserialize<'de> for VectorSubpath {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where D: Deserializer<'de> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Legacy(Vec<[f32; 2]>),
            Object {
                #[serde(default)] points: Vec<[f32; 2]>,
                #[serde(default)] curves: Vec<[f32; 6]>,
                #[serde(default)] fill: Option<String>,
                #[serde(default)] stroke: Option<String>,
                #[serde(default)] width: f32,
                #[serde(default)] width_profile: Vec<f32>,
            },
        }
        match Raw::deserialize(deserializer)? {
            Raw::Legacy(points) => Ok(Self { points, ..Default::default() }),
            Raw::Object { points, curves, fill, stroke, width, width_profile } => Ok(Self { points, curves, fill, stroke, width, width_profile }),
        }
    }
}

/// A polyline stroke with a progress reveal.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PathSpec {
    /// Normalized points in the layer box, 0..=1.
    pub points: Vec<[f32; 2]>,
    /// Painted subpaths for compound paths.  Legacy array entries deserialize
    /// into fill-less VectorSubpath and inherit the top-level paint.
    #[serde(default)]
    pub subpaths: Vec<VectorSubpath>,
    /// Optional closed fill colour; none = stroke only.
    #[serde(default)]
    pub fill: Option<String>,
    /// Optional holes, normalized 0..=1, used with fill.
    #[serde(default)]
    pub holes: Vec<Vec<[f32; 2]>>,
    /// "evenodd" (default) or "nonzero".
    #[serde(default = "default_fill_rule")]
    pub fill_rule: String,
    pub stroke: String,
    #[serde(default = "default_path_width")]
    pub width: f32,
    #[serde(default)]
    pub closed: bool,
    #[serde(default = "default_path_progress")]
    pub progress: f32,
    /// Optional cubic curves [c1x,c1y,c2x,c2y,x,y], starting at points[0].
    #[serde(default)]
    pub curves: Vec<[f32; 6]>,
    /// Optional multipliers sampled along the stroke; default is constant width.
    #[serde(default)]
    pub width_profile: Vec<f32>,
    /// Optional on/off dash lengths in document pixels.
    #[serde(default)]
    pub dash: Vec<f32>,
}

impl PathSpec {
    pub fn validate(&self) -> Result<()> {
        if self.points.len() < 1 || self.points.len() > 4096 {
            return Err(UdeError::InvalidDocument(
                "path needs 1..=4096 points".to_string(),
            ));
        }
        if self.curves.is_empty() && self.points.len() < 2 {
            return Err(UdeError::InvalidDocument(
                "polyline path needs at least 2 points".to_string(),
            ));
        }
        if self.curves.len() > 1024 {
            return Err(UdeError::InvalidDocument(
                "path supports at most 1024 curves".to_string(),
            ));
        }
        for curve in &self.curves {
            for value in curve {
                if !value.is_finite() || !(0.0..=1.0).contains(value) {
                    return Err(UdeError::InvalidDocument(
                        "path curves must be normalized 0..=1".to_string(),
                    ));
                }
            }
        }
        if !self.width_profile.is_empty() {
            if self.width_profile.len() < 2 || self.width_profile.len() > 64 {
                return Err(UdeError::InvalidDocument(
                    "path width_profile needs 2..=64 samples".to_string(),
                ));
            }
            for value in &self.width_profile {
                if !value.is_finite() || *value <= 0.0 || *value > 8.0 {
                    return Err(UdeError::InvalidDocument(
                        "path width_profile values must be in (0, 8]".to_string(),
                    ));
                }
            }
        }
        if !self.dash.is_empty() {
            if self.dash.len() < 2 || self.dash.len() > 32 || self.dash.len() % 2 != 0 {
                return Err(UdeError::InvalidDocument(
                    "path dash needs an even 2..=32 on/off pattern".to_string(),
                ));
            }
            for value in &self.dash {
                if !value.is_finite() || *value <= 0.0 {
                    return Err(UdeError::InvalidDocument(
                        "path dash values must be positive".to_string(),
                    ));
                }
            }
        }
        if let Some(fill) = &self.fill {
            crate::color::parse_hex(fill)?;
        }
        if self.fill_rule != "evenodd" && self.fill_rule != "nonzero" {
            return Err(UdeError::InvalidDocument(
                "path fill_rule must be evenodd or nonzero".to_string(),
            ));
        }
        for subpath in &self.subpaths {
            if subpath.points.len() < 3 || subpath.points.len() > 4096 {
                return Err(UdeError::InvalidDocument(
                    "path subpath needs 3..=4096 points".to_string(),
                ));
            }
            for point in &subpath.points {
                if !point[0].is_finite() || !point[1].is_finite() || !(0.0..=1.0).contains(&point[0]) || !(0.0..=1.0).contains(&point[1]) {
                    return Err(UdeError::InvalidDocument("path subpath points must be normalized 0..=1".to_string()));
                }
            }
            if subpath.curves.len() > 1024 {
                return Err(UdeError::InvalidDocument("path subpath supports at most 1024 curves".to_string()));
            }
            if let Some(fill) = &subpath.fill { parse_hex(fill)?; }
            if let Some(stroke) = &subpath.stroke { parse_hex(stroke)?; }
            if !subpath.width_profile.is_empty() {
                if subpath.width_profile.len() < 2 || subpath.width_profile.len() > 64 {
                    return Err(UdeError::InvalidDocument("subpath width_profile needs 2..=64 samples".to_string()));
                }
                for value in &subpath.width_profile {
                    if !value.is_finite() || *value <= 0.0 || *value > 8.0 {
                        return Err(UdeError::InvalidDocument("subpath width_profile values must be in (0, 8]".to_string()));
                    }
                }
            }
        }
        for hole in &self.holes {
            if hole.len() < 3 || hole.len() > 4096 {
                return Err(UdeError::InvalidDocument(
                    "path holes need 3..=4096 points".to_string(),
                ));
            }
            for point in hole {
                if !point[0].is_finite()
                    || !point[1].is_finite()
                    || !(0.0..=1.0).contains(&point[0])
                    || !(0.0..=1.0).contains(&point[1])
                {
                    return Err(UdeError::InvalidDocument(
                        "path hole points must be normalized 0..=1".to_string(),
                    ));
                }
            }
        }
        for point in &self.points {
            if !point[0].is_finite() || !point[1].is_finite() {
                return Err(UdeError::InvalidDocument(
                    "path points must be finite".to_string(),
                ));
            }
            if !(0.0..=1.0).contains(&point[0]) || !(0.0..=1.0).contains(&point[1]) {
                return Err(UdeError::InvalidDocument(
                    "path points must be normalized to 0..=1".to_string(),
                ));
            }
        }
        parse_hex(&self.stroke)?;
        if !self.width.is_finite() || self.width < 0.0 || self.width > 256.0 {
            return Err(UdeError::InvalidDocument(
                "path width must be in [0, 256]; 0 is fill-only".to_string(),
            ));
        }
        if !self.progress.is_finite() || !(0.0..=1.0).contains(&self.progress) {
            return Err(UdeError::InvalidDocument(
                "path progress must be in [0, 1]".to_string(),
            ));
        }
        Ok(())
    }
}

fn default_fill_rule() -> String {
    "evenodd".to_string()
}

fn default_path_width() -> f32 {
    2.0
}
fn default_path_progress() -> f32 {
    1.0
}

/// Layer transform applied around its anchor. `x/y/w/h` stay the layout box.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Transform {
    #[serde(default = "default_scale")]
    pub scale_x: f32,
    #[serde(default = "default_scale")]
    pub scale_y: f32,
    /// Degrees, clockwise in screen space.
    #[serde(default)]
    pub rotation: f32,
    /// Shear in degrees along X; positive slants the top to the right.
    #[serde(default)]
    pub skew_x: f32,
    /// Shear in degrees along Y.
    #[serde(default)]
    pub skew_y: f32,
    /// Normalized projective X term; 0 = orthographic.
    #[serde(default)]
    pub perspective_x: f32,
    /// Normalized projective Y term; 0 = orthographic.
    #[serde(default)]
    pub perspective_y: f32,
    #[serde(default = "default_anchor")]
    pub anchor_x: f32,
    #[serde(default = "default_anchor")]
    pub anchor_y: f32,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            scale_x: 1.0,
            scale_y: 1.0,
            rotation: 0.0,
            skew_x: 0.0,
            skew_y: 0.0,
            perspective_x: 0.0,
            perspective_y: 0.0,
            anchor_x: 0.5,
            anchor_y: 0.5,
        }
    }
}

impl Transform {
    pub fn validate(&self) -> Result<()> {
        if !self.scale_x.is_finite()
            || !self.scale_y.is_finite()
            || !self.rotation.is_finite()
            || !self.skew_x.is_finite()
            || !self.skew_y.is_finite()
            || !self.perspective_x.is_finite()
            || !self.perspective_y.is_finite()
            || !self.anchor_x.is_finite()
            || !self.anchor_y.is_finite()
        {
            return Err(UdeError::InvalidDocument(
                "transform values must be finite".to_string(),
            ));
        }
        if self.scale_x <= 0.0 || self.scale_y <= 0.0 {
            return Err(UdeError::InvalidDocument(
                "transform scale must be positive".to_string(),
            ));
        }
        if self.skew_x.abs() > 85.0 || self.skew_y.abs() > 85.0 {
            return Err(UdeError::InvalidDocument(
                "transform skew must be within ±85 degrees".to_string(),
            ));
        }
        if !(0.0..=1.0).contains(&self.anchor_x) || !(0.0..=1.0).contains(&self.anchor_y) {
            return Err(UdeError::InvalidDocument(
                "transform anchor must be in [0, 1]".to_string(),
            ));
        }
        Ok(())
    }
}

/// Easing for one keyframe segment.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Easing {
    #[default]
    Linear,
    Hold,
    EaseIn,
    EaseOut,
    EaseInOut,
    Bezier([f32; 4]),
}

/// One numeric property keyframe. `frame` is an integer frame index.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Keyframe {
    pub frame: u32,
    pub value: f32,
    #[serde(default)]
    pub easing: Easing,
}

/// Layer visibility window in the composition timeline. `end_frame` is exclusive.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LayerTiming {
    #[serde(default)]
    pub start_frame: u32,
    #[serde(default)]
    pub end_frame: Option<u32>,
}

impl LayerTiming {
    pub fn end_or(&self, duration: u32) -> u32 {
        self.end_frame.unwrap_or(duration).min(duration)
    }

    pub fn active_at(&self, frame: u32, duration: u32) -> bool {
        frame >= self.start_frame && frame < self.end_or(duration)
    }

    pub fn validate(&self, duration: u32) -> Result<()> {
        let end = self.end_or(duration);
        if self.start_frame >= end {
            return Err(UdeError::InvalidDocument(format!(
                "layer timing start {} must be < end {end}",
                self.start_frame
            )));
        }
        if end > duration {
            return Err(UdeError::InvalidDocument(format!(
                "layer timing end {end} exceeds duration {duration}"
            )));
        }
        Ok(())
    }
}

/// Optional audio track, muxed by ffmpeg at export time.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioTrack {
    #[serde(default)]
    pub id: String,
    pub src: String,
    #[serde(default)]
    pub offset_frames: i64,
    #[serde(default = "default_volume")]
    pub volume: f32,
    /// Reserved for audio gain automation; ffmpeg export uses the static volume.
    #[serde(default)]
    pub envelope: Vec<AudioKeyframe>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioKeyframe {
    pub frame: u32,
    pub gain: f32,
}

fn default_volume() -> f32 {
    1.0
}

fn validate_audio_track(track: &AudioTrack) -> Result<()> {
    if track.src.trim().is_empty() {
        return Err(UdeError::InvalidDocument("audio src is empty".to_string()));
    }
    if !track.volume.is_finite() || !(0.0..=2.0).contains(&track.volume) {
        return Err(UdeError::InvalidDocument(
            "audio volume must be in [0, 2]".to_string(),
        ));
    }
    let mut last_frame = 0;
    for keyframe in &track.envelope {
        if keyframe.frame < last_frame {
            return Err(UdeError::InvalidDocument(
                "audio envelope frames must be sorted".to_string(),
            ));
        }
        if !keyframe.gain.is_finite() || !(0.0..=2.0).contains(&keyframe.gain) {
            return Err(UdeError::InvalidDocument(
                "audio envelope gain must be in [0, 2]".to_string(),
            ));
        }
        last_frame = keyframe.frame;
    }
    Ok(())
}

/// One keyed mask snapshot. Points of the same shape are linearly interpolated.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaskKeyframe {
    pub frame: u32,
    pub mask: MaskSpec,
}

/// A layer: common geometry plus one content description.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Layer {
    pub id: String,
    pub name: String,
    #[serde(default = "default_visible")]
    pub visible: bool,
    #[serde(default)]
    pub kind: LayerKind,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    #[serde(default)]
    pub corner_radius: f32,
    #[serde(default)]
    pub fill: Option<String>,
    #[serde(default = "default_opacity")]
    pub opacity: f32,
    #[serde(default)]
    pub blend: BlendMode,
    #[serde(default)]
    pub transform: Transform,
    #[serde(default)]
    pub timing: LayerTiming,
    #[serde(default)]
    pub text: Option<TextSpec>,
    #[serde(default)]
    pub image: Option<ImageSpec>,
    #[serde(default)]
    pub video: Option<VideoSpec>,
    #[serde(default)]
    pub particle: Option<ParticleSpec>,
    #[serde(default)]
    pub path: Option<PathSpec>,
    #[serde(default)]
    pub scene3d: Option<ude_scene3d::Scene3d>,
    #[serde(default)]
    pub material: Option<ude_scene3d::MaterialSpec>,
    #[serde(default)]
    pub material_graph: Option<ude_scene3d::MaterialGraph>,
    #[serde(default)]
    pub mask: Option<MaskSpec>,
    #[serde(default)]
    pub mask_keys: Vec<MaskKeyframe>,
    #[serde(default)]
    pub effects: Vec<EffectEntry>,
    #[serde(default)]
    pub keyframes: BTreeMap<String, Vec<Keyframe>>,
    #[serde(default)]
    pub children: Vec<Layer>,
    #[serde(default)]
    pub precomp_id: Option<String>,
    #[serde(skip)]
    pub evaluated_frame: u32,
}

/// Parameters for adding a layer.
#[derive(Debug, Clone)]
pub struct LayerSpec {
    pub id: Option<String>,
    pub name: Option<String>,
    pub kind: LayerKind,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub corner_radius: f32,
    pub fill: Option<String>,
    pub opacity: f32,
    pub blend: BlendMode,
    pub transform: Transform,
    pub timing: LayerTiming,
    pub text: Option<TextSpec>,
    pub image: Option<ImageSpec>,
    pub video: Option<VideoSpec>,
    pub particle: Option<ParticleSpec>,
    pub path: Option<PathSpec>,
    pub scene3d: Option<ude_scene3d::Scene3d>,
    pub material: Option<ude_scene3d::MaterialSpec>,
    pub material_graph: Option<ude_scene3d::MaterialGraph>,
    pub mask: Option<MaskSpec>,
    pub mask_keys: Vec<MaskKeyframe>,
    pub effects: Vec<EffectEntry>,
    pub keyframes: BTreeMap<String, Vec<Keyframe>>,
    pub children: Vec<Layer>,
    pub precomp_id: Option<String>,
}

impl LayerSpec {
    pub fn new(kind: LayerKind, x: f32, y: f32, w: f32, h: f32) -> Self {
        Self {
            id: None,
            name: None,
            kind,
            x,
            y,
            w,
            h,
            corner_radius: 0.0,
            fill: None,
            opacity: 1.0,
            blend: BlendMode::Normal,
            transform: Transform::default(),
            timing: LayerTiming::default(),
            text: None,
            image: None,
            video: None,
            particle: None,
            path: None,
            scene3d: None,
            material: None,
            material_graph: None,
            mask: None,
            mask_keys: Vec::new(),
            effects: Vec::new(),
            keyframes: BTreeMap::new(),
            children: Vec::new(),
            precomp_id: None,
        }
    }
}

/// Parameters for adding a rectangle layer (M1 compatibility).
#[derive(Debug, Clone)]
pub struct RectSpec {
    pub id: Option<String>,
    pub name: Option<String>,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub corner_radius: f32,
    pub fill: String,
}

impl RectSpec {
    pub fn new(x: f32, y: f32, w: f32, h: f32, fill: impl Into<String>) -> Self {
        Self {
            id: None,
            name: None,
            x,
            y,
            w,
            h,
            corner_radius: 0.0,
            fill: fill.into(),
        }
    }
}

impl Document {
    /// Create an empty document. Validates canvas and background immediately.
    pub fn new(width: u32, height: u32, background: impl Into<String>) -> Result<Self> {
        let doc = Self {
            schema_version: SCHEMA_VERSION,
            meta: Meta::default(),
            composition: Composition {
                id: "comp-1".to_string(),
                name: "Untitled".to_string(),
                canvas: Canvas {
                    width,
                    height,
                    background: background.into(),
                },
                duration: Duration::default(),
                layers: Vec::new(),
                filters: Vec::new(),
                filter_keyframes: BTreeMap::new(),
                audio: None,
                audio_tracks: Vec::new(),
            },
            precomps: BTreeMap::new(),
            assets: Vec::new(),
            extensions: BTreeMap::new(),
        };
        doc.validate()?;
        Ok(doc)
    }

    pub fn canvas(&self) -> &Canvas {
        &self.composition.canvas
    }

    pub fn layers(&self) -> &[Layer] {
        &self.composition.layers
    }

    pub fn layers_mut(&mut self) -> &mut Vec<Layer> {
        &mut self.composition.layers
    }

    /// All layers, depth-first, including group members.
    pub fn flatten_layers(&self) -> Vec<&Layer> {
        let mut out = Vec::new();
        collect_layers(&self.composition.layers, &mut out);
        out
    }

    /// Visible non-group layers in z-order; a hidden group hides its children.
    pub fn renderable_layers(&self) -> Vec<&Layer> {
        let mut out = Vec::new();
        collect_renderable(&self.composition.layers, &mut out);
        out
    }

    pub fn group_layers(
        &mut self,
        layer_ids: &[String],
        id: Option<String>,
        name: Option<String>,
    ) -> Result<&Layer> {
        if layer_ids.is_empty() {
            return Err(UdeError::InvalidDocument(
                "group needs at least one layer".to_string(),
            ));
        }
        let mut indices = Vec::new();
        for layer_id in layer_ids {
            let index = self
                .composition
                .layers
                .iter()
                .position(|layer| &layer.id == layer_id)
                .ok_or_else(|| {
                    UdeError::InvalidDocument(format!("unknown top-level layer id \"{layer_id}\""))
                })?;
            indices.push(index);
        }
        indices.sort_unstable();
        indices.dedup();
        let insert_at = indices[0];
        let mut children = Vec::new();
        for index in indices.iter().rev() {
            children.push(self.composition.layers.remove(*index));
        }
        children.reverse();
        let group_id = id.unwrap_or_else(|| format!("group-{}", self.composition.layers.len() + 1));
        if self
            .composition
            .layers
            .iter()
            .any(|layer| layer.id == group_id)
        {
            return Err(UdeError::InvalidDocument(format!(
                "duplicate layer id \"{group_id}\""
            )));
        }
        let group = Layer {
            id: group_id.clone(),
            name: name.unwrap_or_else(|| group_id.clone()),
            visible: true,
            kind: LayerKind::Group,
            x: 0.0,
            y: 0.0,
            w: self.composition.canvas.width as f32,
            h: self.composition.canvas.height as f32,
            corner_radius: 0.0,
            fill: None,
            opacity: 1.0,
            blend: BlendMode::Normal,
            transform: Transform::default(),
            timing: LayerTiming::default(),
            text: None,
            image: None,
            video: None,
            particle: None,
            path: None,
            scene3d: None,
            material: None,
            material_graph: None,
            mask: None,
            mask_keys: Vec::new(),
            effects: Vec::new(),
            keyframes: BTreeMap::new(),
            children,
            precomp_id: None,
            evaluated_frame: 0,
        };
        let insert_at = insert_at.min(self.composition.layers.len());
        self.composition.layers.insert(insert_at, group);
        Ok(&self.composition.layers[insert_at])
    }

    pub fn ungroup(&mut self, group_id: &str) -> Result<usize> {
        let index = self
            .composition
            .layers
            .iter()
            .position(|layer| layer.id == group_id && layer.kind == LayerKind::Group)
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown group id \"{group_id}\"")))?;
        let group = self.composition.layers.remove(index);
        let count = group.children.len();
        for (offset, child) in group.children.into_iter().enumerate() {
            self.composition.layers.insert(index + offset, child);
        }
        Ok(count)
    }

    /// Convert a top-level group into a precomp composition + precomp layer.
    pub fn precomp_from_group(&mut self, group_id: &str) -> Result<&Layer> {
        let index = self
            .composition
            .layers
            .iter()
            .position(|layer| layer.id == group_id && layer.kind == LayerKind::Group)
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown group id \"{group_id}\"")))?;
        let group = self.composition.layers[index].clone();
        let composition = Composition {
            id: group.id.clone(),
            name: group.name.clone(),
            canvas: self.composition.canvas.clone(),
            duration: self.composition.duration.clone(),
            layers: group.children.clone(),
            filters: Vec::new(),
            filter_keyframes: BTreeMap::new(),
            audio: None,
            audio_tracks: Vec::new(),
        };
        self.precomps.insert(group.id.clone(), composition);
        let mut layer = group;
        layer.kind = LayerKind::Precomp;
        layer.children.clear();
        layer.precomp_id = Some(layer.id.clone());
        self.composition.layers[index] = layer;
        Ok(&self.composition.layers[index])
    }

    /// Convert a precomp layer back to an editable group.
    pub fn group_from_precomp(&mut self, layer_id: &str) -> Result<usize> {
        let index = self
            .composition
            .layers
            .iter()
            .position(|layer| layer.id == layer_id && layer.kind == LayerKind::Precomp)
            .ok_or_else(|| {
                UdeError::InvalidDocument(format!("unknown precomp layer \"{layer_id}\""))
            })?;
        let precomp_id = self.composition.layers[index]
            .precomp_id
            .clone()
            .ok_or_else(|| UdeError::InvalidDocument("precomp layer has no id".to_string()))?;
        let composition = self.precomps.remove(&precomp_id).ok_or_else(|| {
            UdeError::InvalidDocument(format!("unknown precomp \"{precomp_id}\""))
        })?;
        let count = composition.layers.len();
        let layer = &mut self.composition.layers[index];
        layer.kind = LayerKind::Group;
        layer.children = composition.layers;
        layer.precomp_id = None;
        Ok(count)
    }

    pub fn filters(&self) -> &[FilterEntry] {
        &self.composition.filters
    }

    pub fn filters_mut(&mut self) -> &mut Vec<FilterEntry> {
        &mut self.composition.filters
    }

    /// Assign stable ids to legacy effect/filter entries. Safe to call repeatedly.
    pub fn ensure_ids(&mut self) {
        for layer in &mut self.composition.layers {
            for (index, effect) in layer.effects.iter_mut().enumerate() {
                let fallback = format!("fx-{}-{}", layer.id, index + 1);
                effect.ensure_id(&fallback);
            }
        }
        for (index, filter) in self.composition.filters.iter_mut().enumerate() {
            filter.ensure_id(&format!("filter-{}", index + 1));
        }
    }

    /// Add a layer and make sure its effect ids are stable.
    pub fn next_effect_id(&self, layer_id: &str) -> String {
        let layer = self
            .composition
            .layers
            .iter()
            .find(|layer| layer.id == layer_id);
        let mut index = 1;
        loop {
            let candidate = format!("fx-{layer_id}-{index}");
            let exists = layer
                .map(|layer| {
                    layer
                        .effects
                        .iter()
                        .any(|effect| effect.id() == Some(candidate.as_str()))
                })
                .unwrap_or(false);
            if !exists {
                return candidate;
            }
            index += 1;
        }
    }

    pub fn next_filter_id(&self) -> String {
        let mut index = 1;
        loop {
            let candidate = format!("filter-{index}");
            if !self
                .composition
                .filters
                .iter()
                .any(|filter| filter.id() == Some(candidate.as_str()))
            {
                return candidate;
            }
            index += 1;
        }
    }

    pub fn delete_layer(&mut self, layer_id: &str) -> Result<Layer> {
        let index = self
            .composition
            .layers
            .iter()
            .position(|layer| layer.id == layer_id)
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
        Ok(self.composition.layers.remove(index))
    }

    pub fn reorder_layer(&mut self, layer_id: &str, index: usize) -> Result<()> {
        let current = self
            .composition
            .layers
            .iter()
            .position(|layer| layer.id == layer_id)
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
        let target = index.min(self.composition.layers.len().saturating_sub(1));
        let layer = self.composition.layers.remove(current);
        self.composition.layers.insert(target, layer);
        Ok(())
    }

    pub fn duplicate_layer(&mut self, layer_id: &str, new_id: Option<String>) -> Result<&Layer> {
        let source = self
            .composition
            .layers
            .iter()
            .find(|layer| layer.id == layer_id)
            .cloned()
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
        let new_id = new_id.unwrap_or_else(|| format!("{layer_id}-copy"));
        if self
            .composition
            .layers
            .iter()
            .any(|layer| layer.id == new_id)
        {
            return Err(UdeError::InvalidDocument(format!(
                "duplicate layer id \"{new_id}\""
            )));
        }
        let mut copy = source;
        copy.id = new_id.clone();
        copy.name = format!("{} copy", copy.name);
        self.composition.layers.push(copy);
        Ok(self.composition.layers.last().expect("just pushed"))
    }

    /// Add a rectangle layer (M1 compatibility wrapper).
    pub fn add_rect(&mut self, spec: RectSpec) -> Result<&Layer> {
        let mut layer = LayerSpec::new(LayerKind::Rect, spec.x, spec.y, spec.w, spec.h);
        layer.id = spec.id;
        layer.name = spec.name;
        layer.corner_radius = spec.corner_radius;
        layer.fill = Some(spec.fill);
        self.add_layer(layer)
    }

    /// Add any M3 layer kind. IDs must be unique.
    pub fn add_layer(&mut self, spec: LayerSpec) -> Result<&Layer> {
        if self.composition.layers.len() >= MAX_LAYERS {
            return Err(UdeError::InvalidDocument(format!(
                "layer limit is {MAX_LAYERS}"
            )));
        }

        let id = spec
            .id
            .unwrap_or_else(|| format!("layer-{}", self.composition.layers.len() + 1));
        if id.trim().is_empty() {
            return Err(UdeError::InvalidDocument("layer id is empty".to_string()));
        }
        if self.composition.layers.iter().any(|layer| layer.id == id) {
            return Err(UdeError::InvalidDocument(format!(
                "duplicate layer id \"{id}\""
            )));
        }
        if !spec.x.is_finite() || !spec.y.is_finite() || !spec.w.is_finite() || !spec.h.is_finite()
        {
            return Err(UdeError::InvalidDocument(
                "layer coordinates must be finite".to_string(),
            ));
        }
        if spec.w <= 0.0 || spec.h <= 0.0 {
            return Err(UdeError::InvalidDocument(
                "layer width and height must be positive".to_string(),
            ));
        }
        if !spec.corner_radius.is_finite() || spec.corner_radius < 0.0 {
            return Err(UdeError::InvalidDocument(
                "layer corner_radius must be finite and >= 0".to_string(),
            ));
        }
        if !spec.opacity.is_finite() || !(0.0..=1.0).contains(&spec.opacity) {
            return Err(UdeError::InvalidDocument(format!(
                "layer opacity must be in [0, 1], got {}",
                spec.opacity
            )));
        }
        spec.transform.validate()?;

        validate_content(
            spec.kind,
            spec.fill.as_deref(),
            spec.text.as_ref(),
            spec.image.as_ref(),
            spec.video.as_ref(),
            spec.particle.as_ref(),
            spec.path.as_ref(),
            spec.scene3d.as_ref(),
        )?;
        if let Some(mask) = &spec.mask {
            mask.validate()?;
        }
        for effect in &spec.effects {
            effect.validate()?;
        }

        let material = spec.material;
        let fill = material
            .as_ref()
            .and_then(|material| material.base_color.clone())
            .or(spec.fill);
        let opacity = material
            .as_ref()
            .map(|material| material.opacity.clamp(0.0, 1.0))
            .unwrap_or(spec.opacity);
        let mut effects = spec.effects;
        for (index, effect) in effects.iter_mut().enumerate() {
            effect.ensure_id(&format!("fx-{id}-{}", index + 1));
        }
        let layer = Layer {
            name: spec.name.unwrap_or_else(|| id.clone()),
            id,
            visible: true,
            kind: spec.kind,
            x: spec.x,
            y: spec.y,
            w: spec.w,
            h: spec.h,
            corner_radius: spec.corner_radius,
            fill,
            opacity,
            blend: spec.blend,
            transform: spec.transform,
            timing: spec.timing,
            text: spec.text,
            image: spec.image,
            video: spec.video,
            particle: spec.particle,
            path: spec.path,
            scene3d: spec.scene3d,
            material,
            material_graph: spec.material_graph,
            mask: spec.mask,
            mask_keys: spec.mask_keys,
            effects,
            keyframes: spec.keyframes,
            children: spec.children,
            precomp_id: spec.precomp_id,
            evaluated_frame: 0,
        };
        self.composition.layers.push(layer);
        Ok(self.composition.layers.last().expect("just pushed"))
    }

    /// Append one layer effect. Validates the entry before mutating the layer.
    pub fn add_effect(&mut self, layer_id: &str, effect: EffectEntry) -> Result<&Layer> {
        effect.validate()?;
        let mut effect = effect;
        if effect.id().is_none() {
            let id = self.next_effect_id(layer_id);
            effect.ensure_id(&id);
        }
        let layer = self
            .composition
            .layers
            .iter_mut()
            .find(|layer| layer.id == layer_id)
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
        layer.effects.push(effect);
        Ok(layer)
    }

    /// Append one canvas filter. Validates before mutating the document.
    pub fn add_filter(&mut self, filter: FilterEntry) -> Result<()> {
        filter.validate()?;
        let mut filter = filter;
        if filter.id().is_none() {
            let id = self.next_filter_id();
            filter.ensure_id(&id);
        }
        self.composition.filters.push(filter);
        Ok(())
    }

    /// Set or clear one layer's mask.
    pub fn set_mask(&mut self, layer_id: &str, mask: Option<MaskSpec>) -> Result<&Layer> {
        if let Some(mask) = &mask {
            mask.validate()?;
        }
        let layer = self
            .composition
            .layers
            .iter_mut()
            .find(|layer| layer.id == layer_id)
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
        layer.mask = mask;
        Ok(layer)
    }

    /// Upsert a keyed mask snapshot on one layer.
    pub fn set_mask_keyframe(
        &mut self,
        layer_id: &str,
        frame: u32,
        mask: MaskSpec,
    ) -> Result<&Layer> {
        mask.validate()?;
        if frame >= self.composition.duration.frames {
            return Err(UdeError::InvalidDocument(format!(
                "mask keyframe frame {frame} is outside duration {}",
                self.composition.duration.frames
            )));
        }
        let layer = self
            .composition
            .layers
            .iter_mut()
            .find(|layer| layer.id == layer_id)
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
        match layer
            .mask_keys
            .binary_search_by_key(&frame, |item| item.frame)
        {
            Ok(index) => layer.mask_keys[index].mask = mask,
            Err(index) => layer.mask_keys.insert(index, MaskKeyframe { frame, mask }),
        }
        Ok(layer)
    }

    /// Reflow a text-split group with a new character advance. Only top-level groups.
    pub fn reflow_text_group(&mut self, group_id: &str, advance: f32) -> Result<usize> {
        if !advance.is_finite() || advance <= 0.0 {
            return Err(UdeError::InvalidDocument(
                "advance must be positive".to_string(),
            ));
        }
        let group = self
            .composition
            .layers
            .iter_mut()
            .find(|layer| layer.id == group_id && layer.kind == LayerKind::Group)
            .ok_or_else(|| {
                UdeError::InvalidDocument(format!("unknown text group \"{group_id}\""))
            })?;
        let mut x = None;
        let mut y = 0.0;
        let mut line_step = 0.0;
        let mut count = 0;
        for child in &mut group.children {
            let Some(text) = child.text.as_ref() else {
                continue;
            };
            if line_step <= 0.0 {
                line_step = text.size * text.line_height;
            }
            if x.is_none() {
                x = Some(child.x);
                y = child.y;
            }
            if text.text.chars().count() > 1 {
                child.x = x.unwrap();
                child.y = y;
                y += line_step;
                count += 1;
            } else {
                child.x = x.unwrap();
                child.y = y;
                x = Some(x.unwrap() + advance);
                count += 1;
            }
        }
        Ok(count)
    }

    /// Set one layer's transform.
    pub fn set_transform(&mut self, layer_id: &str, transform: Transform) -> Result<&Layer> {
        transform.validate()?;
        let layer = self
            .composition
            .layers
            .iter_mut()
            .find(|layer| layer.id == layer_id)
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
        layer.transform = transform;
        Ok(layer)
    }

    /// Set one layer's in/out timing.
    pub fn set_layer_timing(&mut self, layer_id: &str, timing: LayerTiming) -> Result<&Layer> {
        timing.validate(self.composition.duration.frames)?;
        let layer = self
            .composition
            .layers
            .iter_mut()
            .find(|layer| layer.id == layer_id)
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
        layer.timing = timing;
        Ok(layer)
    }

    pub fn set_audio(&mut self, audio: Option<AudioTrack>) -> Result<()> {
        self.composition.audio_tracks.clear();
        self.composition.audio = None;
        if let Some(audio) = audio {
            self.add_audio_track(audio)?;
        }
        Ok(())
    }

    pub fn add_audio_track(&mut self, audio: AudioTrack) -> Result<&AudioTrack> {
        validate_audio_track(&audio)?;
        let mut audio = audio;
        if audio.id.trim().is_empty() {
            let mut index = self.composition.audio_tracks.len() + 1;
            loop {
                let candidate = format!("audio-{index}");
                if !self
                    .composition
                    .audio_tracks
                    .iter()
                    .any(|track| track.id == candidate)
                {
                    audio.id = candidate;
                    break;
                }
                index += 1;
            }
        }
        if self
            .composition
            .audio_tracks
            .iter()
            .any(|track| track.id == audio.id)
        {
            return Err(UdeError::InvalidDocument(format!(
                "duplicate audio id \"{}\"",
                audio.id
            )));
        }
        self.composition.audio_tracks.push(audio);
        Ok(self.composition.audio_tracks.last().expect("just pushed"))
    }

    pub fn update_audio_track(
        &mut self,
        id: &str,
        src: Option<String>,
        offset_frames: Option<i64>,
        volume: Option<f32>,
    ) -> Result<&AudioTrack> {
        let track = self
            .composition
            .audio_tracks
            .iter_mut()
            .find(|track| track.id == id)
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown audio id \"{id}\"")))?;
        if let Some(src) = src {
            track.src = src;
        }
        if let Some(offset) = offset_frames {
            track.offset_frames = offset;
        }
        if let Some(volume) = volume {
            track.volume = volume;
        }
        validate_audio_track(track)?;
        Ok(track)
    }

    pub fn remove_audio_track(&mut self, id: &str) -> Result<AudioTrack> {
        let index = self
            .composition
            .audio_tracks
            .iter()
            .position(|track| track.id == id)
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown audio id \"{id}\"")))?;
        Ok(self.composition.audio_tracks.remove(index))
    }

    pub fn all_audio_tracks(&self) -> Vec<&AudioTrack> {
        let mut tracks: Vec<&AudioTrack> = self.composition.audio.iter().collect();
        tracks.extend(self.composition.audio_tracks.iter());
        tracks
    }

    /// Set or replace one numeric keyframe. Frames must be inside the duration.
    fn validate_filter_property(&self, property: &str) -> Result<()> {
        validate_property(property)?;
        let Some((filter_id, field)) = parse_filter_property(property) else {
            return Ok(());
        };
        let entry = self
            .composition
            .filters
            .iter()
            .find(|entry| entry.id() == Some(filter_id))
            .ok_or_else(|| {
                UdeError::InvalidDocument(format!("unknown filter id \"{filter_id}\""))
            })?;
        let json = serde_json::to_value(entry.filter())?;
        if !json.get(field).is_some_and(serde_json::Value::is_number) {
            return Err(UdeError::InvalidDocument(format!(
                "filter \"{filter_id}\" field \"{field}\" is not numeric"
            )));
        }
        Ok(())
    }

    pub fn set_filter_keyframe(&mut self, property: &str, keyframe: Keyframe) -> Result<()> {
        self.validate_filter_property(property)?;
        if keyframe.frame >= self.composition.duration.frames {
            return Err(UdeError::InvalidDocument(format!(
                "keyframe frame {} is outside duration {}",
                keyframe.frame, self.composition.duration.frames
            )));
        }
        if !keyframe.value.is_finite() {
            return Err(UdeError::InvalidDocument(
                "keyframe value must be finite".to_string(),
            ));
        }
        let track = self
            .composition
            .filter_keyframes
            .entry(property.to_string())
            .or_default();
        match track.binary_search_by_key(&keyframe.frame, |item| item.frame) {
            Ok(index) => track[index] = keyframe,
            Err(index) => track.insert(index, keyframe),
        }
        Ok(())
    }

    pub fn remove_filter_keyframe(&mut self, property: &str, frame: u32) -> Result<()> {
        let track = self
            .composition
            .filter_keyframes
            .get_mut(property)
            .ok_or_else(|| {
                UdeError::InvalidDocument(format!("no keyframes for property \"{property}\""))
            })?;
        let index = track
            .iter()
            .position(|keyframe| keyframe.frame == frame)
            .ok_or_else(|| UdeError::InvalidDocument(format!("no keyframe at frame {frame}")))?;
        track.remove(index);
        if track.is_empty() {
            self.composition.filter_keyframes.remove(property);
        }
        Ok(())
    }

    fn validate_keyframe_property(&self, layer_id: &str, property: &str) -> Result<()> {
        validate_property(property)?;
        let Some((effect_id, field)) = parse_effect_property(property) else {
            return Ok(());
        };
        let layer = self
            .composition
            .layers
            .iter()
            .find(|layer| layer.id == layer_id)
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
        let entry = layer
            .effects
            .iter()
            .find(|entry| entry.id() == Some(effect_id))
            .ok_or_else(|| {
                UdeError::InvalidDocument(format!("unknown effect id \"{effect_id}\""))
            })?;
        let json = serde_json::to_value(entry.effect())?;
        if !json.get(field).is_some_and(serde_json::Value::is_number) {
            return Err(UdeError::InvalidDocument(format!(
                "effect \"{effect_id}\" field \"{field}\" is not numeric"
            )));
        }
        Ok(())
    }

    pub fn set_keyframe(
        &mut self,
        layer_id: &str,
        property: &str,
        keyframe: Keyframe,
    ) -> Result<()> {
        self.validate_keyframe_property(layer_id, property)?;
        if keyframe.frame >= self.composition.duration.frames {
            return Err(UdeError::InvalidDocument(format!(
                "keyframe frame {} is outside duration {}",
                keyframe.frame, self.composition.duration.frames
            )));
        }
        if !keyframe.value.is_finite() {
            return Err(UdeError::InvalidDocument(
                "keyframe value must be finite".to_string(),
            ));
        }
        let layer = self
            .composition
            .layers
            .iter_mut()
            .find(|layer| layer.id == layer_id)
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
        let track = layer.keyframes.entry(property.to_string()).or_default();
        match track.binary_search_by_key(&keyframe.frame, |item| item.frame) {
            Ok(index) => track[index] = keyframe,
            Err(index) => track.insert(index, keyframe),
        }
        Ok(())
    }

    pub fn remove_keyframe(&mut self, layer_id: &str, property: &str, frame: u32) -> Result<()> {
        let layer = self
            .composition
            .layers
            .iter_mut()
            .find(|layer| layer.id == layer_id)
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
        let track = layer.keyframes.get_mut(property).ok_or_else(|| {
            UdeError::InvalidDocument(format!("no keyframes for property \"{property}\""))
        })?;
        let index = track
            .iter()
            .position(|keyframe| keyframe.frame == frame)
            .ok_or_else(|| UdeError::InvalidDocument(format!("no keyframe at frame {frame}")))?;
        track.remove(index);
        if track.is_empty() {
            layer.keyframes.remove(property);
        }
        Ok(())
    }

    pub fn set_duration(&mut self, frames: u32, fps: Option<String>) -> Result<()> {
        if frames == 0 {
            return Err(UdeError::InvalidDocument(
                "duration frames must be >= 1".to_string(),
            ));
        }
        if let Some(fps) = &fps {
            parse_fps(fps)?;
        }
        let previous = self.composition.duration.clone();
        self.composition.duration.frames = frames;
        if let Some(fps) = fps {
            self.composition.duration.fps = fps;
        }
        for layer in self.flatten_layers() {
            for (property, track) in &layer.keyframes {
                if let Err(error) = validate_track(property, track, frames) {
                    self.composition.duration = previous;
                    return Err(error);
                }
            }
            if let Err(error) = layer.timing.validate(frames) {
                self.composition.duration = previous;
                return Err(error);
            }
        }
        for (property, track) in &self.composition.filter_keyframes {
            if let Err(error) = validate_track(property, track, frames) {
                self.composition.duration = previous;
                return Err(error);
            }
        }
        Ok(())
    }

    /// Evaluate all keyframed numeric properties at a frame.
    pub fn evaluate(&self, frame: u32) -> Result<Document> {
        if frame >= self.composition.duration.frames {
            return Err(UdeError::InvalidDocument(format!(
                "frame {frame} is outside duration {}",
                self.composition.duration.frames
            )));
        }
        let mut doc = self.clone();
        let duration = doc.composition.duration.frames;
        evaluate_layer_list(&mut doc.composition.layers, frame, duration)?;
        let filter_values: Vec<(String, f32)> = doc
            .composition
            .filter_keyframes
            .iter()
            .filter_map(|(property, track)| {
                if track.is_empty() {
                    None
                } else {
                    Some((property.clone(), sample_track(track, frame)))
                }
            })
            .collect();
        for (property, value) in filter_values {
            apply_filter_value(&mut doc.composition.filters, &property, value)?;
        }
        Ok(doc)
    }

    /// Validate the whole document. Cheap enough for every render.
    pub fn validate(&self) -> Result<()> {
        if self.schema_version == 0 || self.schema_version > SCHEMA_VERSION {
            return Err(UdeError::InvalidDocument(format!(
                "unsupported schema_version {} (max {SCHEMA_VERSION})",
                self.schema_version
            )));
        }
        let canvas = &self.composition.canvas;
        if canvas.width == 0 || canvas.height == 0 {
            return Err(UdeError::InvalidDocument(
                "canvas width and height must be positive".to_string(),
            ));
        }
        if canvas.width > MAX_CANVAS || canvas.height > MAX_CANVAS {
            return Err(UdeError::InvalidDocument(format!(
                "canvas exceeds {MAX_CANVAS}x{MAX_CANVAS}"
            )));
        }
        parse_hex(&canvas.background)?;
        if self.composition.duration.frames == 0 {
            return Err(UdeError::InvalidDocument(
                "duration frames must be >= 1".to_string(),
            ));
        }
        parse_fps(&self.composition.duration.fps)?;
        if self.composition.layers.len() > MAX_LAYERS {
            return Err(UdeError::InvalidDocument(format!(
                "layer limit is {MAX_LAYERS}"
            )));
        }
        for filter in &self.composition.filters {
            filter.validate()?;
        }
        for (property, track) in &self.composition.filter_keyframes {
            validate_track(property, track, self.composition.duration.frames)?;
            self.validate_filter_property(property)?;
        }
        for audio in self.all_audio_tracks() {
            validate_audio_track(audio)?;
        }

        let mut seen = HashSet::new();
        for layer in self.flatten_layers() {
            if layer.id.trim().is_empty() {
                return Err(UdeError::InvalidDocument("layer id is empty".to_string()));
            }
            if !seen.insert(layer.id.as_str()) {
                return Err(UdeError::InvalidDocument(format!(
                    "duplicate layer id \"{}\"",
                    layer.id
                )));
            }
            if !layer.x.is_finite()
                || !layer.y.is_finite()
                || !layer.w.is_finite()
                || !layer.h.is_finite()
            {
                return Err(UdeError::InvalidDocument(format!(
                    "layer \"{}\" has non-finite geometry",
                    layer.id
                )));
            }
            if layer.w <= 0.0 || layer.h <= 0.0 {
                return Err(UdeError::InvalidDocument(format!(
                    "layer \"{}\" has non-positive size",
                    layer.id
                )));
            }
            if !layer.opacity.is_finite() || !(0.0..=1.0).contains(&layer.opacity) {
                return Err(UdeError::InvalidDocument(format!(
                    "layer \"{}\" opacity must be in [0, 1]",
                    layer.id
                )));
            }
            layer.transform.validate().map_err(|error| {
                UdeError::InvalidDocument(format!("layer \"{}\": {error}", layer.id))
            })?;
            if layer.kind != LayerKind::Group && !layer.children.is_empty() {
                return Err(UdeError::InvalidDocument(format!(
                    "layer \"{}\" carries children but is not a group",
                    layer.id
                )));
            }
            if layer.kind == LayerKind::Precomp {
                let precomp_id = layer.precomp_id.as_deref().ok_or_else(|| {
                    UdeError::InvalidDocument(format!(
                        "precomp layer \"{}\" has no precomp_id",
                        layer.id
                    ))
                })?;
                if !self.precomps.contains_key(precomp_id) {
                    return Err(UdeError::InvalidDocument(format!(
                        "unknown precomp \"{precomp_id}\""
                    )));
                }
            }
            layer
                .timing
                .validate(self.composition.duration.frames)
                .map_err(|error| {
                    UdeError::InvalidDocument(format!("layer \"{}\": {error}", layer.id))
                })?;
            validate_content(
                layer.kind,
                layer.fill.as_deref(),
                layer.text.as_ref(),
                layer.image.as_ref(),
                layer.video.as_ref(),
                layer.particle.as_ref(),
                layer.path.as_ref(),
                layer.scene3d.as_ref(),
            )
            .map_err(|error| {
                UdeError::InvalidDocument(format!("layer \"{}\": {error}", layer.id))
            })?;
            if let Some(mask) = &layer.mask {
                mask.validate().map_err(|error| {
                    UdeError::InvalidDocument(format!("layer \"{}\": {error}", layer.id))
                })?;
            }
            let mut last_mask_frame = None;
            for key in &layer.mask_keys {
                if key.frame >= self.composition.duration.frames {
                    return Err(UdeError::InvalidDocument(format!(
                        "layer \"{}\" mask keyframe {} is outside duration {}",
                        layer.id, key.frame, self.composition.duration.frames
                    )));
                }
                if last_mask_frame.is_some_and(|frame| key.frame <= frame) {
                    return Err(UdeError::InvalidDocument(format!(
                        "layer \"{}\" mask keyframes must be sorted and unique",
                        layer.id
                    )));
                }
                key.mask.validate().map_err(|error| {
                    UdeError::InvalidDocument(format!("layer \"{}\": {error}", layer.id))
                })?;
                last_mask_frame = Some(key.frame);
            }
            for effect in &layer.effects {
                effect.validate().map_err(|error| {
                    UdeError::InvalidDocument(format!("layer \"{}\": {error}", layer.id))
                })?;
            }
            for (property, track) in &layer.keyframes {
                validate_track(property, track, self.composition.duration.frames).map_err(
                    |error| UdeError::InvalidDocument(format!("layer \"{}\": {error}", layer.id)),
                )?;
                self.validate_keyframe_property(&layer.id, property)
                    .map_err(|error| {
                        UdeError::InvalidDocument(format!("layer \"{}\": {error}", layer.id))
                    })?;
            }
        }
        Ok(())
    }

    /// Serialise as pretty JSON.
    pub fn to_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }
}

fn parse_effect_property(property: &str) -> Option<(&str, &str)> {
    let rest = property.strip_prefix("effects.")?;
    let (id, field) = rest.rsplit_once('.')?;
    if id.is_empty() || field.is_empty() {
        None
    } else {
        Some((id, field))
    }
}

fn apply_effect_value(layer: &mut Layer, property: &str, value: f32) -> Result<()> {
    let Some((id, field)) = parse_effect_property(property) else {
        return Ok(());
    };
    let entry = layer
        .effects
        .iter_mut()
        .find(|entry| entry.id() == Some(id))
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown effect id \"{id}\"")))?;
    let mut json = serde_json::to_value(entry.effect())?;
    let slot = json
        .get_mut(field)
        .ok_or_else(|| UdeError::InvalidDocument(format!("effect has no field \"{field}\"")))?;
    if !slot.is_number() {
        return Err(UdeError::InvalidDocument(format!(
            "effect field \"{field}\" is not numeric"
        )));
    }
    *slot = serde_json::json!(value);
    let next: LayerEffect = serde_json::from_value(json)
        .map_err(|error| UdeError::InvalidDocument(format!("invalid effect: {error}")))?;
    next.validate()?;
    entry.set_effect(next);
    Ok(())
}

fn parse_filter_property(property: &str) -> Option<(&str, &str)> {
    let rest = property.strip_prefix("filters.")?;
    let (id, field) = rest.rsplit_once('.')?;
    if id.is_empty() || field.is_empty() {
        None
    } else {
        Some((id, field))
    }
}

fn apply_filter_value(filters: &mut [FilterEntry], property: &str, value: f32) -> Result<()> {
    let Some((id, field)) = parse_filter_property(property) else {
        return Ok(());
    };
    let entry = filters
        .iter_mut()
        .find(|entry| entry.id() == Some(id))
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown filter id \"{id}\"")))?;
    let mut json = serde_json::to_value(entry.filter())?;
    let slot = json
        .get_mut(field)
        .ok_or_else(|| UdeError::InvalidDocument(format!("filter has no field \"{field}\"")))?;
    if !slot.is_number() {
        return Err(UdeError::InvalidDocument(format!(
            "filter field \"{field}\" is not numeric"
        )));
    }
    *slot = serde_json::json!(value);
    let next: crate::filter::CanvasFilter = serde_json::from_value(json)
        .map_err(|error| UdeError::InvalidDocument(format!("invalid filter: {error}")))?;
    next.validate()?;
    entry.set_filter(next);
    Ok(())
}

fn validate_property(property: &str) -> Result<()> {
    const ALLOWED: [&str; 9] = [
        "x",
        "y",
        "w",
        "h",
        "opacity",
        "rotation",
        "scale_x",
        "scale_y",
        "path_progress",
    ];
    if ALLOWED.contains(&property)
        || parse_effect_property(property).is_some()
        || parse_filter_property(property).is_some()
    {
        Ok(())
    } else {
        Err(UdeError::InvalidDocument(format!(
            "unsupported keyframe property \"{property}\""
        )))
    }
}

fn collect_layers<'a>(layers: &'a [Layer], out: &mut Vec<&'a Layer>) {
    for layer in layers {
        out.push(layer);
        if !layer.children.is_empty() {
            collect_layers(&layer.children, out);
        }
    }
}

fn collect_renderable<'a>(layers: &'a [Layer], out: &mut Vec<&'a Layer>) {
    for layer in layers {
        if layer.visible {
            out.push(layer);
        }
    }
}

fn evaluate_layer_list(layers: &mut [Layer], frame: u32, duration: u32) -> Result<()> {
    for layer in layers {
        if !layer.timing.active_at(frame, duration) {
            layer.visible = false;
            continue;
        }
        layer.evaluated_frame = frame.saturating_sub(layer.timing.start_frame);
        let values: Vec<(String, f32)> = layer
            .keyframes
            .iter()
            .filter_map(|(property, track)| {
                if track.is_empty() {
                    None
                } else {
                    Some((property.clone(), sample_track(track, frame)))
                }
            })
            .collect();
        for (property, value) in values {
            match property.as_str() {
                "x" => layer.x = value,
                "y" => layer.y = value,
                "w" => layer.w = value,
                "h" => layer.h = value,
                "opacity" => layer.opacity = value.clamp(0.0, 1.0),
                "rotation" => layer.transform.rotation = value,
                "scale_x" => layer.transform.scale_x = value,
                "scale_y" => layer.transform.scale_y = value,
                "path_progress" => {
                    if let Some(path) = layer.path.as_mut() {
                        path.progress = value.clamp(0.0, 1.0);
                    }
                }
                path if path.starts_with("effects.") => {
                    apply_effect_value(layer, path, value).map_err(|error| {
                        UdeError::InvalidDocument(format!("layer \"{}\": {error}", layer.id))
                    })?;
                }
                _ => {}
            }
        }
        if !layer.mask_keys.is_empty() {
            layer.mask = Some(sample_mask(&layer.mask_keys, frame));
        }
        evaluate_layer_list(&mut layer.children, frame, duration)?;
    }
    Ok(())
}

fn sample_mask(keys: &[MaskKeyframe], frame: u32) -> MaskSpec {
    let previous = keys.iter().rev().find(|key| key.frame <= frame);
    let next = keys.iter().find(|key| key.frame > frame);
    let Some(previous) = previous else {
        return keys.first().expect("mask keys not empty").mask.clone();
    };
    let Some(next) = next else {
        return previous.mask.clone();
    };
    let span = (next.frame - previous.frame) as f32;
    let t = if span > 0.0 {
        (frame - previous.frame) as f32 / span
    } else {
        0.0
    };
    interpolate_mask(&previous.mask, &next.mask, t)
}

fn interpolate_mask(a: &MaskSpec, b: &MaskSpec, t: f32) -> MaskSpec {
    match (a, b) {
        (
            MaskSpec::Path {
                points: pa,
                feather: fa,
                invert: ia,
                opacity: oa,
            },
            MaskSpec::Path {
                points: pb,
                feather: fb,
                invert: ib,
                opacity: ob,
            },
        ) if pa.len() == pb.len() => MaskSpec::Path {
            points: pa
                .iter()
                .zip(pb)
                .map(|(x, y)| [x[0] + (y[0] - x[0]) * t, x[1] + (y[1] - x[1]) * t])
                .collect(),
            feather: fa + (fb - fa) * t,
            invert: if t < 0.5 { *ia } else { *ib },
            opacity: oa + (ob - oa) * t,
        },
        (
            MaskSpec::Rect {
                x: ax,
                y: ay,
                w: aw,
                h: ah,
                corner_radius: ar,
                feather: af,
                invert: ai,
                opacity: ao,
            },
            MaskSpec::Rect {
                x: bx,
                y: by,
                w: bw,
                h: bh,
                corner_radius: br,
                feather: bf,
                invert: bi,
                opacity: bo,
            },
        ) => MaskSpec::Rect {
            x: ax + (bx - ax) * t,
            y: ay + (by - ay) * t,
            w: aw + (bw - aw) * t,
            h: ah + (bh - ah) * t,
            corner_radius: ar + (br - ar) * t,
            feather: af + (bf - af) * t,
            invert: if t < 0.5 { *ai } else { *bi },
            opacity: ao + (bo - ao) * t,
        },
        (
            MaskSpec::Ellipse {
                x: ax,
                y: ay,
                w: aw,
                h: ah,
                feather: af,
                invert: ai,
                opacity: ao,
            },
            MaskSpec::Ellipse {
                x: bx,
                y: by,
                w: bw,
                h: bh,
                feather: bf,
                invert: bi,
                opacity: bo,
            },
        ) => MaskSpec::Ellipse {
            x: ax + (bx - ax) * t,
            y: ay + (by - ay) * t,
            w: aw + (bw - aw) * t,
            h: ah + (bh - ah) * t,
            feather: af + (bf - af) * t,
            invert: if t < 0.5 { *ai } else { *bi },
            opacity: ao + (bo - ao) * t,
        },
        _ => a.clone(),
    }
}

fn parse_fps(fps: &str) -> Result<(u32, u32)> {
    let (numerator, denominator) = fps
        .split_once('/')
        .ok_or_else(|| UdeError::InvalidDocument("fps must look like \"30/1\"".to_string()))?;
    let numerator = numerator
        .parse::<u32>()
        .map_err(|_| UdeError::InvalidDocument("invalid fps numerator".to_string()))?;
    let denominator = denominator
        .parse::<u32>()
        .map_err(|_| UdeError::InvalidDocument("invalid fps denominator".to_string()))?;
    if numerator == 0 || denominator == 0 {
        return Err(UdeError::InvalidDocument(
            "fps numerator/denominator must be positive".to_string(),
        ));
    }
    Ok((numerator, denominator))
}

fn validate_track(property: &str, track: &[Keyframe], frames: u32) -> Result<()> {
    validate_property(property)?;
    let mut previous = None;
    for keyframe in track {
        if keyframe.frame >= frames {
            return Err(UdeError::InvalidDocument(format!(
                "keyframe frame {} is outside duration {frames}",
                keyframe.frame
            )));
        }
        if previous == Some(keyframe.frame) {
            return Err(UdeError::InvalidDocument(format!(
                "duplicate keyframe frame {}",
                keyframe.frame
            )));
        }
        if !keyframe.value.is_finite() {
            return Err(UdeError::InvalidDocument(
                "keyframe value must be finite".to_string(),
            ));
        }
        if let Easing::Bezier(points) = keyframe.easing
            && points.iter().any(|value| !value.is_finite())
        {
            return Err(UdeError::InvalidDocument(
                "bezier controls must be finite".to_string(),
            ));
        }
        previous = Some(keyframe.frame);
    }
    Ok(())
}

fn sample_track(track: &[Keyframe], frame: u32) -> f32 {
    if track.is_empty() {
        return 0.0;
    }
    if frame <= track[0].frame {
        return track[0].value;
    }
    if frame >= track[track.len() - 1].frame {
        return track[track.len() - 1].value;
    }
    for pair in track.windows(2) {
        let [left, right] = pair else {
            continue;
        };
        if frame < left.frame || frame > right.frame {
            continue;
        }
        if matches!(left.easing, Easing::Hold) {
            return left.value;
        }
        let span = (right.frame - left.frame) as f32;
        let t = ((frame - left.frame) as f32 / span).clamp(0.0, 1.0);
        let t = ease(&left.easing, t);
        return left.value + (right.value - left.value) * t;
    }
    track[track.len() - 1].value
}

fn ease(easing: &Easing, t: f32) -> f32 {
    match easing {
        Easing::Linear => t,
        Easing::Hold => 0.0,
        Easing::EaseIn => t * t,
        Easing::EaseOut => 1.0 - (1.0 - t) * (1.0 - t),
        Easing::EaseInOut => t * t * (3.0 - 2.0 * t),
        Easing::Bezier(points) => {
            let [x1, y1, x2, y2] = *points;
            let mut low = 0.0;
            let mut high = 1.0;
            let mut guess = t;
            for _ in 0..20 {
                let x = cubic(guess, x1, x2);
                if (x - t).abs() < 0.0001 {
                    break;
                }
                if x < t {
                    low = guess;
                } else {
                    high = guess;
                }
                guess = (low + high) / 2.0;
            }
            cubic(guess, y1, y2)
        }
    }
}

fn cubic(t: f32, p1: f32, p2: f32) -> f32 {
    let inv = 1.0 - t;
    3.0 * inv * inv * t * p1 + 3.0 * inv * t * t * p2 + t * t * t
}

fn validate_content(
    kind: LayerKind,
    fill: Option<&str>,
    text: Option<&TextSpec>,
    image: Option<&ImageSpec>,
    video: Option<&VideoSpec>,
    particle: Option<&ParticleSpec>,
    path: Option<&PathSpec>,
    scene3d: Option<&ude_scene3d::Scene3d>,
) -> Result<()> {
    match kind {
        LayerKind::Rect | LayerKind::Ellipse => {
            let fill = fill.ok_or_else(|| {
                UdeError::InvalidDocument("rect/ellipse layer needs a fill colour".to_string())
            })?;
            parse_hex(fill)?;
            if text.is_some() || image.is_some() || video.is_some() {
                return Err(UdeError::InvalidDocument(
                    "rect/ellipse layer must not carry text/image/video content".to_string(),
                ));
            }
        }
        LayerKind::Text => {
            let text = text.ok_or_else(|| {
                UdeError::InvalidDocument("text layer needs text content".to_string())
            })?;
            if text.text.trim().is_empty() {
                return Err(UdeError::InvalidDocument("text is empty".to_string()));
            }
            if !text.size.is_finite() || text.size <= 0.0 {
                return Err(UdeError::InvalidDocument(
                    "text size must be positive".to_string(),
                ));
            }
            if text.font.trim().is_empty() {
                return Err(UdeError::InvalidDocument("text font is empty".to_string()));
            }
            if !text.line_height.is_finite() || text.line_height <= 0.0 {
                return Err(UdeError::InvalidDocument(
                    "text line_height must be positive".to_string(),
                ));
            }
            parse_hex(&text.color)?;
            let mut previous_end = 0;
            for run in &text.runs {
                run.validate(&text.text)?;
                if run.start < previous_end {
                    return Err(UdeError::InvalidDocument(
                        "text runs must be sorted and non-overlapping".to_string(),
                    ));
                }
                previous_end = run.end;
            }
            if fill.is_some() || image.is_some() || video.is_some() {
                return Err(UdeError::InvalidDocument(
                    "text layer must not carry fill/image/video content".to_string(),
                ));
            }
        }
        LayerKind::Image => {
            let image = image.ok_or_else(|| {
                UdeError::InvalidDocument("image layer needs image content".to_string())
            })?;
            if image.src.trim().is_empty() {
                return Err(UdeError::InvalidDocument("image src is empty".to_string()));
            }
            if fill.is_some() || text.is_some() || video.is_some() {
                return Err(UdeError::InvalidDocument(
                    "image layer must not carry fill/text/video content".to_string(),
                ));
            }
        }
        LayerKind::Video => {
            let video = video.ok_or_else(|| {
                UdeError::InvalidDocument("video layer needs video content".to_string())
            })?;
            if video.src.trim().is_empty() {
                return Err(UdeError::InvalidDocument("video src is empty".to_string()));
            }
            if fill.is_some() || text.is_some() || image.is_some() {
                return Err(UdeError::InvalidDocument(
                    "video layer must not carry fill/text/image content".to_string(),
                ));
            }
        }
        LayerKind::Particle => {
            let particle = particle.ok_or_else(|| {
                UdeError::InvalidDocument("particle layer needs particle content".to_string())
            })?;
            particle.validate()?;
            if fill.is_some() || text.is_some() || image.is_some() || video.is_some() {
                return Err(UdeError::InvalidDocument(
                    "particle layer must not carry fill/text/image/video content".to_string(),
                ));
            }
        }
        LayerKind::Path => {
            let path = path.ok_or_else(|| {
                UdeError::InvalidDocument("path layer needs path content".to_string())
            })?;
            path.validate()?;
            if fill.is_some()
                || text.is_some()
                || image.is_some()
                || video.is_some()
                || particle.is_some()
            {
                return Err(UdeError::InvalidDocument(
                    "path layer must not carry fill/text/image/video/particle content".to_string(),
                ));
            }
        }
        LayerKind::Scene3d => {
            let _scene = scene3d.ok_or_else(|| {
                UdeError::InvalidDocument("scene3d layer needs scene content".to_string())
            })?;
            if fill.is_some()
                || text.is_some()
                || image.is_some()
                || video.is_some()
                || particle.is_some()
                || path.is_some()
            {
                return Err(UdeError::InvalidDocument(
                    "scene3d layer must not carry fill/text/image/video/particle/path content"
                        .to_string(),
                ));
            }
        }
        LayerKind::Precomp => {
            if fill.is_some()
                || text.is_some()
                || image.is_some()
                || video.is_some()
                || particle.is_some()
                || path.is_some()
            {
                return Err(UdeError::InvalidDocument(
                    "precomp layer must not carry fill/text/image/video content".to_string(),
                ));
            }
        }
        LayerKind::Group => {
            if fill.is_some()
                || text.is_some()
                || image.is_some()
                || video.is_some()
                || particle.is_some()
                || path.is_some()
            {
                return Err(UdeError::InvalidDocument(
                    "group layer must not carry fill/text/image/video content".to_string(),
                ));
            }
        }
    }
    Ok(())
}

fn default_visible() -> bool {
    true
}

fn default_opacity() -> f32 {
    1.0
}

fn default_scale() -> f32 {
    1.0
}

fn default_anchor() -> f32 {
    0.5
}

fn default_weight() -> u16 {
    400
}

fn default_line_height() -> f32 {
    1.2
}

fn default_frames() -> u32 {
    1
}

fn default_fps() -> String {
    "30/1".to_string()
}

/// Deserialization compatibility for v1/v2 flat documents.
#[derive(Deserialize)]
struct DocumentCompat {
    #[serde(default)]
    schema_version: u32,
    #[serde(default)]
    meta: Meta,
    #[serde(default)]
    composition: Option<Composition>,
    #[serde(default)]
    precomps: BTreeMap<String, Composition>,
    #[serde(default)]
    assets: Vec<Asset>,
    #[serde(default)]
    extensions: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    canvas: Option<Canvas>,
    #[serde(default)]
    layers: Vec<Layer>,
    #[serde(default)]
    filters: Vec<FilterEntry>,
}

fn inherit_subpath_paint(path: &mut PathSpec) {
    for subpath in &mut path.subpaths {
        if subpath.fill.is_none() { subpath.fill = path.fill.clone(); }
        if subpath.stroke.is_none() && !path.stroke.is_empty() { subpath.stroke = Some(path.stroke.clone()); }
        if subpath.width == 0.0 { subpath.width = path.width; }
        if subpath.width_profile.is_empty() { subpath.width_profile = path.width_profile.clone(); }
    }
}

impl Document {
    fn canonicalize_vectors(&mut self) {
        fn walk(layers: &mut [Layer]) {
            for layer in layers {
                if let Some(path) = layer.path.as_mut() { inherit_subpath_paint(path); }
                walk(&mut layer.children);
            }
        }
        walk(&mut self.composition.layers);
        for composition in self.precomps.values_mut() { walk(&mut composition.layers); }
    }
}

impl From<DocumentCompat> for Document {
    fn from(value: DocumentCompat) -> Self {
        let composition = value.composition.unwrap_or_else(|| Composition {
            id: "comp-1".to_string(),
            name: "Untitled".to_string(),
            canvas: value.canvas.unwrap_or(Canvas {
                width: 1,
                height: 1,
                background: "#FFFFFF".to_string(),
            }),
            duration: Duration::default(),
            layers: value.layers,
            filters: value.filters,
            filter_keyframes: BTreeMap::new(),
            audio: None,
            audio_tracks: Vec::new(),
        });
        let mut document = Self {
            schema_version: if value.schema_version == 0 {
                SCHEMA_VERSION
            } else {
                value.schema_version
            },
            meta: value.meta,
            composition,
            precomps: value.precomps,
            assets: value.assets,
            extensions: value.extensions,
        };
        document.ensure_ids();
        document.canonicalize_vectors();
        document
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_and_validates() {
        let mut doc = Document::new(800, 600, "#F2F2EC").unwrap();
        doc.add_rect(RectSpec {
            id: Some("a".into()),
            name: None,
            x: 10.0,
            y: 20.0,
            w: 100.0,
            h: 50.0,
            corner_radius: 0.0,
            fill: "#20241C".into(),
        })
        .unwrap();
        doc.validate().unwrap();
        assert_eq!(doc.layers().len(), 1);
        assert_eq!(doc.layers()[0].kind, LayerKind::Rect);
        assert_eq!(doc.layers()[0].opacity, 1.0);
    }

    #[test]
    fn rejects_duplicate_ids() {
        let mut doc = Document::new(100, 100, "#FFFFFF").unwrap();
        let spec = RectSpec {
            id: Some("a".into()),
            name: None,
            x: 0.0,
            y: 0.0,
            w: 10.0,
            h: 10.0,
            corner_radius: 0.0,
            fill: "#000000".into(),
        };
        doc.add_rect(spec.clone()).unwrap();
        assert!(doc.add_rect(spec).is_err());
    }

    #[test]
    fn rejects_bad_canvas() {
        assert!(Document::new(0, 100, "#FFFFFF").is_err());
        assert!(Document::new(9000, 100, "#FFFFFF").is_err());
    }

    #[test]
    fn rejects_bad_fill() {
        let mut doc = Document::new(100, 100, "#FFFFFF").unwrap();
        assert!(
            doc.add_rect(RectSpec::new(0.0, 0.0, 10.0, 10.0, "not-a-colour"))
                .is_err()
        );
    }

    #[test]
    fn adds_text_and_image_layers() {
        let mut doc = Document::new(400, 300, "#FFFFFF").unwrap();
        let mut text = LayerSpec::new(LayerKind::Text, 20.0, 20.0, 300.0, 80.0);
        text.text = Some(TextSpec {
            text: "Hello".into(),
            size: 32.0,
            font: "Arial".into(),
            weight: 600,
            color: "#111111".into(),
            align: TextAlign::Left,
            line_height: 1.2,
            italic: false,
            vertical: false,
            runs: Vec::new(),
        });
        doc.add_layer(text).unwrap();

        let mut image = LayerSpec::new(LayerKind::Image, 20.0, 120.0, 200.0, 120.0);
        image.image = Some(ImageSpec {
            src: "assets/sample.png".into(),
            fit: ImageFit::Cover,
        });
        image.opacity = 0.8;
        image.blend = BlendMode::Multiply;
        doc.add_layer(image).unwrap();
        doc.validate().unwrap();

        assert_eq!(doc.layers()[1].blend, BlendMode::Multiply);
        assert!((doc.layers()[1].opacity - 0.8).abs() < 1e-6);
    }

    #[test]
    fn v1_document_still_deserializes() {
        let json = r##"{
            "schema_version": 1,
            "canvas": {"width": 100, "height": 100, "background": "#FFFFFF"},
            "layers": [{"id":"a","name":"a","visible":true,"x":0,"y":0,"w":10,"h":10,"fill":"#000000"}]
        }"##;
        let doc: Document = serde_json::from_str(json).unwrap();
        assert_eq!(doc.schema_version, 1);
        assert_eq!(doc.layers()[0].kind, LayerKind::Rect);
        assert_eq!(doc.layers()[0].opacity, 1.0);
        assert_eq!(doc.layers()[0].blend, BlendMode::Normal);
        doc.validate().unwrap();
    }

    #[test]
    fn v2_flat_effects_and_filters_become_plain_entries() {
        let json = r##"{
            "schema_version": 2,
            "canvas": {"width": 100, "height": 100, "background": "#FFFFFF"},
            "layers": [{
                "id": "a", "name": "a", "visible": true,
                "x": 0, "y": 0, "w": 100, "h": 100, "fill": "#C83232",
                "effects": [{
                    "type": "dropShadow", "color": "#000000", "opacity": 0.5,
                    "angle": 135, "distance": 4, "spread": 0, "size": 2
                }]
            }],
            "filters": [{"type": "posterize", "levels": 4}]
        }"##;
        let doc: Document = serde_json::from_str(json).unwrap();
        assert_eq!(doc.schema_version, 2);
        assert_eq!(doc.layers()[0].effects.len(), 1);
        assert!(doc.layers()[0].effects[0].scope().is_none());
        assert_eq!(doc.filters().len(), 1);
        assert!(doc.filters()[0].scope().is_none());
        doc.validate().unwrap();
    }

    #[test]
    fn rejects_invalid_mask_and_transform() {
        let mut doc = Document::new(100, 100, "#FFFFFF").unwrap();
        let mut layer = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, 10.0, 10.0);
        layer.fill = Some("#000000".into());
        layer.mask = Some(MaskSpec::Ellipse {
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 10.0,
            feather: 0.0,
            invert: false,
            opacity: 1.0,
        });
        assert!(doc.add_layer(layer).is_err());

        let mut layer = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, 10.0, 10.0);
        layer.fill = Some("#000000".into());
        layer.transform.scale_x = 0.0;
        assert!(doc.add_layer(layer).is_err());
    }

    #[test]
    fn evaluates_keyframes_and_duration() {
        let mut doc = Document::new(100, 100, "#FFFFFF").unwrap();
        doc.set_duration(3, Some("30/1".into())).unwrap();
        let mut layer = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, 10.0, 10.0);
        layer.id = Some("a".into());
        layer.fill = Some("#000000".into());
        doc.add_layer(layer).unwrap();
        doc.set_keyframe(
            "a",
            "x",
            Keyframe {
                frame: 0,
                value: 0.0,
                easing: Easing::Linear,
            },
        )
        .unwrap();
        doc.set_keyframe(
            "a",
            "x",
            Keyframe {
                frame: 2,
                value: 10.0,
                easing: Easing::Linear,
            },
        )
        .unwrap();

        assert_eq!(doc.evaluate(0).unwrap().layers()[0].x, 0.0);
        assert_eq!(doc.evaluate(1).unwrap().layers()[0].x, 5.0);
        assert_eq!(doc.evaluate(2).unwrap().layers()[0].x, 10.0);

        doc.add_effect(
            "a",
            EffectEntry::Scoped {
                id: Some("fx".into()),
                effect: LayerEffect::ColorOverlay {
                    color: "#FF0000".into(),
                    opacity: 0.2,
                    blend: BlendMode::Normal,
                },
                scope: None,
            },
        )
        .unwrap();
        doc.set_keyframe(
            "a",
            "effects.fx.opacity",
            Keyframe {
                frame: 0,
                value: 0.2,
                easing: Easing::Linear,
            },
        )
        .unwrap();
        doc.set_keyframe(
            "a",
            "effects.fx.opacity",
            Keyframe {
                frame: 2,
                value: 0.8,
                easing: Easing::Linear,
            },
        )
        .unwrap();
        let evaluated = doc.evaluate(1).unwrap();
        let effect = serde_json::to_value(evaluated.layers()[0].effects[0].effect()).unwrap();
        assert!((effect["opacity"].as_f64().unwrap() - 0.5).abs() < 1e-6);

        doc.add_filter(FilterEntry::Plain(crate::filter::CanvasFilter::Blur {
            radius: 2.0,
        }))
        .unwrap();
        let filter_id = doc.filters()[0].id().unwrap().to_string();
        doc.set_filter_keyframe(
            &format!("filters.{filter_id}.radius"),
            Keyframe {
                frame: 0,
                value: 2.0,
                easing: Easing::Linear,
            },
        )
        .unwrap();
        doc.set_filter_keyframe(
            &format!("filters.{filter_id}.radius"),
            Keyframe {
                frame: 2,
                value: 6.0,
                easing: Easing::Linear,
            },
        )
        .unwrap();
        let evaluated = doc.evaluate(1).unwrap();
        let filter = serde_json::to_value(evaluated.filters()[0].filter()).unwrap();
        assert!((filter["radius"].as_f64().unwrap() - 4.0).abs() < 1e-6);

        doc.set_layer_timing(
            "a",
            LayerTiming {
                start_frame: 1,
                end_frame: Some(2),
            },
        )
        .unwrap();
        assert!(!doc.evaluate(0).unwrap().layers()[0].visible);
        assert!(doc.evaluate(1).unwrap().layers()[0].visible);
        assert!(!doc.evaluate(2).unwrap().layers()[0].visible);

        assert!(
            doc.set_keyframe(
                "a",
                "bad",
                Keyframe {
                    frame: 0,
                    value: 1.0,
                    easing: Easing::Linear
                }
            )
            .is_err()
        );
    }

    #[test]
    fn mask_keyframes_interpolate() {
        let mut doc = Document::new(100, 100, "#000000").unwrap();
        doc.set_duration(60, Some("30/1".into())).unwrap();
        let mut spec = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, 100.0, 100.0);
        spec.fill = Some("#FFFFFF".into());
        spec.mask_keys = vec![
            MaskKeyframe {
                frame: 0,
                mask: MaskSpec::Path {
                    points: vec![[0.0, 0.0], [50.0, 0.0], [50.0, 50.0]],
                    feather: 0.0,
                    invert: false,
                    opacity: 1.0,
                },
            },
            MaskKeyframe {
                frame: 30,
                mask: MaskSpec::Path {
                    points: vec![[50.0, 50.0], [100.0, 50.0], [100.0, 100.0]],
                    feather: 0.0,
                    invert: false,
                    opacity: 1.0,
                },
            },
        ];
        doc.add_layer(spec).unwrap();
        let evaluated = doc.evaluate(15).unwrap();
        let mask = evaluated.layers()[0].mask.as_ref().expect("mask");
        if let MaskSpec::Path { points, .. } = mask {
            assert!((points[0][0] - 25.0).abs() < 0.001, "{points:?}");
        } else {
            panic!("expected path mask");
        }
    }

    #[test]
    fn path_layer_validates_and_adds() {
        let mut doc = Document::new(100, 100, "#000000").unwrap();
        let mut spec = LayerSpec::new(LayerKind::Path, 0.0, 0.0, 100.0, 100.0);
        spec.path = Some(PathSpec {
            points: vec![[0.1, 0.8], [0.4, 0.2], [0.9, 0.6]],
            subpaths: Vec::new(),
            fill: None,
            holes: Vec::new(),
            fill_rule: "evenodd".into(),
            stroke: "#FFFFFF".into(),
            width: 3.0,
            closed: false,
            progress: 1.0,
            curves: Vec::new(),
            width_profile: Vec::new(),
            dash: Vec::new(),
        });
        let layer = doc.add_layer(spec).unwrap().clone();
        assert_eq!(layer.kind, LayerKind::Path);
        doc.validate().unwrap();
    }

    #[test]
    fn path_layer_rejects_bad_geometry() {
        let mut doc = Document::new(100, 100, "#000000").unwrap();
        let mut spec = LayerSpec::new(LayerKind::Path, 0.0, 0.0, 100.0, 100.0);
        spec.path = Some(PathSpec {
            points: vec![[0.1, 1.2]],
            subpaths: Vec::new(),
            fill: None,
            holes: Vec::new(),
            fill_rule: "evenodd".into(),
            stroke: "#FFFFFF".into(),
            width: 3.0,
            closed: false,
            progress: 1.0,
            curves: Vec::new(),
            width_profile: Vec::new(),
            dash: Vec::new(),
        });
        assert!(doc.add_layer(spec).is_err());
    }

    #[test]
    fn particle_layer_validates_and_adds() {
        let mut doc = Document::new(100, 100, "#000000").unwrap();
        let mut spec = LayerSpec::new(LayerKind::Particle, 0.0, 0.0, 100.0, 100.0);
        spec.particle = Some(ParticleSpec {
            count: 20_000,
            seed: 7,
            colors: vec!["#FFFFFF".into()],
            size_min: 1.0,
            size_max: 3.0,
            speed_x: 0.0,
            speed_y: -0.01,
            speed_jitter: 0.2,
            alpha_min: 0.2,
            alpha_max: 1.0,
            wrap: true,
        });
        let layer = doc.add_layer(spec).unwrap().clone();
        assert_eq!(layer.kind, LayerKind::Particle);
        doc.validate().unwrap();
    }

    #[test]
    fn particle_layer_rejects_bad_count_and_size() {
        let mut doc = Document::new(100, 100, "#000000").unwrap();
        let mut spec = LayerSpec::new(LayerKind::Particle, 0.0, 0.0, 100.0, 100.0);
        spec.particle = Some(ParticleSpec {
            count: 0,
            seed: 1,
            colors: vec!["#FFFFFF".into()],
            size_min: 1.0,
            size_max: 3.0,
            speed_x: 0.0,
            speed_y: 0.0,
            speed_jitter: 0.0,
            alpha_min: 0.0,
            alpha_max: 1.0,
            wrap: true,
        });
        assert!(doc.add_layer(spec).is_err());

        let mut spec = LayerSpec::new(LayerKind::Particle, 0.0, 0.0, 100.0, 100.0);
        spec.particle = Some(ParticleSpec {
            count: 10,
            seed: 1,
            colors: vec!["#FFFFFF".into()],
            size_min: 8.0,
            size_max: 3.0,
            speed_x: 0.0,
            speed_y: 0.0,
            speed_jitter: 0.0,
            alpha_min: 0.0,
            alpha_max: 1.0,
            wrap: true,
        });
        assert!(doc.add_layer(spec).is_err());
    }

    #[test]
    fn groups_flatten_to_children() {
        let mut doc = Document::new(100, 100, "#FFFFFF").unwrap();
        for id in ["a", "b"] {
            let mut spec = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, 10.0, 10.0);
            spec.id = Some(id.into());
            spec.fill = Some("#000000".into());
            doc.add_layer(spec).unwrap();
        }
        doc.group_layers(
            &["a".to_string(), "b".to_string()],
            Some("g".into()),
            Some("group".into()),
        )
        .unwrap();
        assert_eq!(doc.layers().len(), 1);
        assert_eq!(doc.flatten_layers().len(), 3);
        assert_eq!(doc.renderable_layers().len(), 1);
        assert_eq!(doc.renderable_layers()[0].kind, LayerKind::Group);
        assert_eq!(doc.ungroup("g").unwrap(), 2);
        assert_eq!(doc.layers().len(), 2);
    }
}
