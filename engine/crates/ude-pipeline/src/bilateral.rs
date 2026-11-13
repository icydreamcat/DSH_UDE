//! Bilateral interface stage.
//!
//! This is the required terminal stage.  It must consume two colour domains,
//! not pixel-centre points.  While it is absent the pipeline returns an error;
//! it must never substitute point fitting.

use ude_matte::region_graph::LabelMap;

#[derive(Debug)]
pub enum Error {
    Unavailable,
}

pub struct Face {
    pub region: usize,
}

pub fn fit(_map: &LabelMap) -> Result<Vec<Face>, Error> {
    Err(Error::Unavailable)
}
