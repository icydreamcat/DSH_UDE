//! Document schema types and serde compatibility.

use super::*;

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
    pub(crate) fn validate(&self, text: &str) -> Result<()> {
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

pub(crate) fn validate_audio_track(track: &AudioTrack) -> Result<()> {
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
    #[serde(default = "default_one")]
    pub fill_opacity: f32,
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
    pub fill_opacity: f32,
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
            fill_opacity: 1.0,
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

fn default_visible() -> bool {
    true
}

fn default_one() -> f32 { 1.0 }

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

pub(crate) fn inherit_subpath_paint(path: &mut PathSpec) {
    for subpath in &mut path.subpaths {
        if subpath.fill.is_none() { subpath.fill = path.fill.clone(); }
        if subpath.stroke.is_none() && !path.stroke.is_empty() { subpath.stroke = Some(path.stroke.clone()); }
        if subpath.width == 0.0 { subpath.width = path.width; }
        if subpath.width_profile.is_empty() { subpath.width_profile = path.width_profile.clone(); }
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
