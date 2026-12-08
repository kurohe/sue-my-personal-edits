//! The brushes of the picture studios.
//!
//! Every new stroke is painted by the brush engine (the `sue-brush`
//! crate); [`engine`] reads a sub tool's tip as the brush it paints with.
//! The [`Tip`] a sub tool keeps its settings in (what the Tool Property
//! palette edits) lives in [`tip`].

pub mod engine;
pub mod tip;

pub use tip::{
    AntiAlias, Copy2D, Dynamics, Finish, Jitter, SAME, Sample, TAP_SECONDS, TILE,
    TILT_TURN_LEAST, TaperMode, Tip, TipShape, copied, register_shape, shape, shapes, symmetry,
    tilt_turn,
};
