//! Transforming a layer or the selected part of it, as Clip Studio Paint's
//! Scale/Rotate and Free Transform do. The piece is lifted off the layer
//! and drawn onto a quadrilateral: a rotated, scaled rectangle for
//! Scale/Rotate, any four corners for Free Transform. Both are one
//! projective mapping (a homography) from the piece's rectangle to the
//! quad, worked backwards so every pixel of the result samples the piece
//! with premultiplied bilinear filtering.
//!
//! Sue Paint's transforms, as in Clip Studio Paint: Scale/Rotate (Ctrl+T),
//! Free Transform (Ctrl+Shift+T), Scale, Rotate, Skew, Distort,
//! Perspective and Mesh Transformation. The selected part of the current
//! layer (or all of it, or every layer of the current folder and of the
//! layers picked with it) goes in a box with handles:
//!
//! - a corner scales (keeping the shape unless Shift, or unless Keep
//!   aspect ratio is off), or in the modes that free the corners goes
//!   its own way; Ctrl on a corner distorts in any mode;
//! - an edge stretches, inside moves, outside turns around the rotation
//!   centre (Shift turns in steps of 15 degrees);
//! - the rotation centre is a handle of its own, and Tool Property puts it on
//!   any of the box's corners, edges or its middle;
//! - Mesh Transformation lays a lattice of a chosen number of points each
//!   way, each dragged on its own.
//!
//! Tool Property holds what Clip Studio Paint keeps in the Transform's
//! settings (the mode, the rotation centre, Keep aspect ratio, Keep
//! original image, the scale, angle and position as numbers, the lattice's
//! points) with Reset, Cancel and OK. Enter keeps it as one undo step for
//! every layer it changed, Esc puts everything back.
//!
//! While the box is dragged, the pieces are not re-rendered: each is
//! uploaded once as a texture and drawn through the box as a mesh, so a
//! drag costs a few vertices a frame. The pixel work (`place_with`) is
//! done once, when the transform is kept. The ghost is always drawn over
//! the canvas, so a visible layer stacked above the transformed ones is
//! covered while the box is dragged (re-rendering for that case was
//! never built).
//!
//! The files: `quad`, `mode`, `lattice`, `sample` and `pixels` are the
//! maths and the pixel work, and know nothing of the screen. `session` is
//! a transform in progress, `start` lifts the pieces, `ghost` is the
//! preview, `input` the handles and drags, `finish` OK and Cancel, `draw`
//! what is drawn each frame, `frame` the grips other tools share and
//! `settings` the Tool Property rows.

use sue_core::EntityId;

mod draw;
mod finish;
mod frame;
mod ghost;
mod input;
mod lattice;
mod mode;
mod pixels;
mod quad;
mod sample;
mod session;
mod start;
#[cfg(test)]
mod tests;

pub use lattice::Lattice;
pub use mode::{Mode, drag_angle, drag_corner};
pub use pixels::{lift, place, place_with};
pub use quad::{Quad, middle, on_quad, rotated, turned};
pub use sample::Interpolation;
pub(crate) use draw::caption;
pub(crate) use frame::{FrameGrip, constrained, frame_grip, grip_points, scale_ratio, stalk_of};

/// What a press in the transform box grabbed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Handle {
    /// A corner, 0 top left, then clockwise.
    Corner(usize),
    /// An edge: 0 top, 1 right, 2 bottom, 3 left.
    Edge(usize),
    /// The inside: moves it.
    Move,
    /// Outside the box: turns it around the rotation centre.
    Rotate,
    /// The rotation centre itself.
    Pivot,
    /// A point of Mesh Transformation's lattice, by its place in it.
    Point(usize),
}

/// Where the rotation centre sits: one of the box's nine points, or
/// wherever it was dragged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Pivot {
    #[default]
    Middle,
    /// A point of the box: `(u, v)` in halves, 0 to 2 each way.
    Point(u8, u8),
    /// Dragged, in picture pixels.
    Free,
}

impl Pivot {
    /// The choices the bar lists, in reading order, then Free.
    pub(crate) const LIST: [Self; 10] = [
        Self::Point(0, 0),
        Self::Point(1, 0),
        Self::Point(2, 0),
        Self::Point(0, 1),
        Self::Middle,
        Self::Point(2, 1),
        Self::Point(0, 2),
        Self::Point(1, 2),
        Self::Point(2, 2),
        Self::Free,
    ];

    pub(crate) fn label(self) -> String {
        match self {
            Self::Middle | Self::Point(1, 1) => tr!("pivot-middle"),
            Self::Point(0, 0) => tr!("pivot-top-left"),
            Self::Point(1, 0) => tr!("pivot-top"),
            Self::Point(2, 0) => tr!("pivot-top-right"),
            Self::Point(0, 1) => tr!("pivot-left"),
            Self::Point(2, 1) => tr!("pivot-right"),
            Self::Point(0, 2) => tr!("pivot-bottom-left"),
            Self::Point(1, 2) => tr!("pivot-bottom"),
            Self::Point(..) => tr!("pivot-bottom-right"),
            Self::Free => tr!("pivot-free"),
        }
    }

    /// Where it is on `quad`, or `None` for a dragged one.
    fn on(self, quad: &Quad) -> Option<[f32; 2]> {
        match self {
            Self::Middle => Some(middle(quad)),
            Self::Point(u, v) => Some(on_quad(
                quad,
                [f32::from(u) / 2.0, f32::from(v) / 2.0],
            )),
            Self::Free => None,
        }
    }
}

/// What transforms keep from one use to the next (the Transform's Tool
/// Property in Clip Studio Paint), and Puppet warp's settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TransformPrefs {
    /// A corner keeps the box's shape (Shift does the other).
    pub keep_aspect: bool,
    /// What is transformed stays where it was too (Keep original image).
    pub keep_original: bool,
    /// Mesh Transformation's points across and down.
    pub mesh: [usize; 2],
    /// Where a new transform puts its rotation centre.
    pub pivot: Pivot,
    /// How the moved pixels are sampled (Interpolation method).
    pub interpolation: Interpolation,
    /// Puppet warp's settings.
    pub puppet: crate::warp::PuppetSettings,
}

impl Default for TransformPrefs {
    fn default() -> Self {
        Self {
            keep_aspect: true,
            keep_original: false,
            mesh: [4, 4],
            pivot: Pivot::Middle,
            interpolation: Interpolation::Smooth,
            // A mesh square of 16 pixels: as fine as a bend needs, and
            // coarse enough to see the drawing through its lines.
            puppet: crate::warp::PuppetSettings {
                spacing: 16,
                ..crate::warp::PuppetSettings::default()
            },
        }
    }
}

/// One layer being transformed.
#[derive(Clone, Debug)]
pub(crate) struct Part {
    pub layer: EntityId,
    pub size: [u32; 2],
    pub before: Vec<u8>,
    pub rest: Vec<u8>,
    pub piece: Vec<u8>,
    /// The piece's rectangle in the layer's pixels.
    pub rect: [u32; 4],
    pub offset: [i64; 2],
}

impl Part {
    /// The piece's rectangle in picture pixels.
    fn picture_rect(&self) -> [f32; 4] {
        let [ox, oy] = self.offset.map(|value| value as f32);
        let [x0, y0, x1, y1] = self.rect.map(|value| value as f32);
        [x0 + ox, y0 + oy, x1 + ox, y1 + oy]
    }

    fn piece_size(&self) -> [u32; 2] {
        [self.rect[2] - self.rect[0], self.rect[3] - self.rect[1]]
    }

    /// The layer without the piece, or with it when the original stays.
    fn base(&self, keep_original: bool) -> &[u8] {
        if keep_original {
            &self.before
        } else {
            &self.rest
        }
    }
}

/// What a transform's preview shows: the box, the lattice's points,
/// whether the original stays under it and how the pixels are sampled.
pub(crate) type Shown = (Quad, Option<Vec<[f32; 2]>>, bool, Interpolation);

/// The ghost's textures, one per part, each with its size in pixels
/// (without the clear border). `egui::TextureHandle` has no `Debug`, so
/// this says only how many there are.
#[derive(Clone, Default)]
pub(crate) struct Textures(Vec<(egui::TextureHandle, [usize; 2])>);

impl std::fmt::Debug for Textures {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Textures({})", self.0.len())
    }
}

/// The frame time the ghost aims for, in milliseconds. While dragging
/// runs slower than this, the ghost's resolution is halved, again and
/// again, until it does not.
const TARGET_MS: f32 = 22.0;

/// The most times the ghost's resolution is halved for speed.
const MOST_QUALITY_LOSS: u32 = 2;

/// How solid the ghost is (1 is not see-through at all).
const GHOST_ALPHA: f32 = 1.0;

/// A transform in progress.
#[derive(Clone, Debug)]
pub(crate) struct TransformSession {
    /// Every layer it changes; the first is the current one.
    pub parts: Vec<Part>,
    /// The box as it began, in picture pixels: around every piece.
    pub rect: [f32; 4],
    pub mode: Mode,
    /// Every corner its own (a mode that frees them, or Ctrl on one).
    pub free: bool,
    /// Scale/Rotate: the middle, the scale each way and the turn.
    pub center: [f32; 2],
    pub scale: [f32; 2],
    pub angle: f32,
    /// The corners when they are free, in picture pixels.
    pub corners: Quad,
    /// The rotation centre and where it is when dragged.
    pub pivot: Pivot,
    pub pivot_at: [f32; 2],
    /// Mesh Transformation's lattice, in picture pixels.
    pub mesh: Option<Lattice>,
    /// What the preview last showed.
    #[allow(dead_code, reason = "the ghost is drawn over the canvas, not shown in the layers")]
    pub shown: Option<Shown>,
    /// The selection was transformed, so it moves along.
    pub selected: bool,
    /// Tool Property's OK (`true`) or Cancel (`false`) was pressed: the
    /// canvas ends the transform on its next frame.
    pub asked: Option<bool>,
    /// What the layers and the ghost's textures were last set up for
    /// (Keep original image, sampling); `None` before the first frame.
    prepared: Option<(bool, Interpolation)>,
    /// The ghost's textures by how many times they are halved.
    cache: Vec<(u32, Textures)>,
    /// How many times the ghost is halved now.
    lod: u32,
    /// How many extra times it is halved to keep up (0 to
    /// `MOST_QUALITY_LOSS`), the frame time it is judged by and the
    /// frames since it last changed.
    quality: u32,
    cost: f32,
    calm: u32,
    /// The layers with only their piece, for the lattice to bend.
    alone: Vec<Vec<u8>>,
}

/// What the transform bar or launcher asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BarAction {
    Reset,
    Cancel,
    Ok,
}

/// The mode a transform command starts in, by its name.
#[must_use]
pub(crate) fn mode_of(command: &str) -> Mode {
    match command {
        "edit.transform.scale_only" => Mode::Scale,
        "edit.transform.rotate" => Mode::Rotate,
        "edit.transform.free" => Mode::Free,
        "edit.transform.distort" => Mode::Distort,
        "edit.transform.skew" => Mode::Skew,
        "edit.transform.perspective" => Mode::Perspective,
        _ => Mode::ScaleRotate,
    }
}

/// What people read for an interpolation method.
pub(crate) fn interpolation_label(choice: Interpolation) -> String {
    match choice {
        Interpolation::Nearest => tr!("tp-interpolation-nearest"),
        Interpolation::Smooth => tr!("tp-interpolation-smooth"),
        Interpolation::Bicubic => tr!("tp-interpolation-bicubic"),
    }
}
