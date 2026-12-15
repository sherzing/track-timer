//! track-timer pipeline: pure functions from raw file bytes to laps. No IO, no clock, no randomness
//! outside the test-data generator, so the same input always gives the same laps.
pub mod analyze;
pub mod geo;
pub mod model;
pub mod parse;
pub mod synth;

pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
