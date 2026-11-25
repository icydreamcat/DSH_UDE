//! Document model v3: schema and operations are split by responsibility.

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Deserializer, Serialize};

mod eval;
mod ops;
mod types;

#[cfg(test)]
mod tests;

use eval::*;
pub use types::*;

use crate::blend::BlendMode;
use crate::color::parse_hex;
use crate::effect::{EffectEntry, LayerEffect};
use crate::error::{Result, UdeError};
use crate::filter::FilterEntry;
use crate::mask::MaskSpec;

pub const MAX_CANVAS: u32 = 8192;
pub const MAX_LAYERS: usize = 500;
pub const SCHEMA_VERSION: u32 = 4;
