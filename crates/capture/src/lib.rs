//! File output (SER sequences, PNG stills) and flat-field logic.

pub mod debayer;
pub mod fits;
pub mod flats;
pub mod prominence;
pub mod ser;
pub mod sink;
pub mod still;
pub mod tags;

pub use flats::{default_dark_frames, DARK_FRAMES_BYTES, DarkFrame, FlatAccumulator, FlatDecision, FlatField, FlatSetting, FlatTarget, SharedFlat};
pub use ser::{direct_io, direct_io_supported, set_direct_io, SerWriter};
pub use sink::{BurstSpec, Finished, Format, FrameSink, Resolution};
pub use still::{read_png, write_png, write_png_rgb};
pub use tags::FrameTags;
pub use fits::{write_fits, write_fits_with, FitsMeta, FitsWcs};
