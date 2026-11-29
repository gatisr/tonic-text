//! Text pipeline of the Supertonic TTS tools (rules, numbers, letters, questions, chunker, book input), free of
//! server and model dependencies so it also builds for WebAssembly.
pub mod chunker;
pub mod input;
pub mod letters;
pub mod numbers;
pub mod preprocess;
pub mod questions;

/// Characters per model call (`/v1` `max_chunk_length`, text rules' `max_chunk_len`): tiny
/// chunks would turn one request into thousands of model runs.
pub const CHUNK_LEN_RANGE: std::ops::RangeInclusive<usize> = 20..=1000;
