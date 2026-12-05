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
//! The file, top to bottom: the shared types; the maths and the pixel work
//! (quads, modes, lattice, sampling, pixels), which know nothing of the
//! screen; a transform in progress and how it begins; the ghost preview,
//! pointer input, OK and Cancel, the frame grips other tools share, what
//! is drawn each frame; and the tests. The Tool Property rows are in
//! `panels::tool_property`.

use egui::{Key, Modifiers, Pos2, Rect, Ui, pos2};
use sue_core::{EntityId, RasterTile2D};
use sue_wm::icons::Icon;
use sue_wm::{AppletContext, ArenaEdit, Theme};

use crate::doc;
use crate::launchers::{Button, Slot};
use crate::select::Selection;
use crate::studio::{Gesture, SuePaint};
use crate::view::View;

// ----- Shared types ----------------------------------------------------------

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
            Self::Point(u, v) => Some(on_quad(quad, [f32::from(u) / 2.0, f32::from(v) / 2.0])),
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
    #[allow(
        dead_code,
        reason = "the ghost is drawn over the canvas, not shown in the layers"
    )]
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

// ----- Quads and the projective mapping ------------------------------------
//
// Quads (four corners) and the projective mapping, a homography, between
// the unit square and one: where a point of the piece lands in the box.

/// A quad's corners: top left, top right, bottom right, bottom left.
pub type Quad = [[f32; 2]; 4];

/// A 3 by 3 matrix, row by row.
type Matrix = [f64; 9];

/// The homography from the unit square to `quad` (Heckbert's square to
/// quad): corner 0 at (0, 0), 1 at (1, 0), 2 at (1, 1), 3 at (0, 1).
#[must_use]
fn square_to_quad(quad: &Quad) -> Matrix {
    let [[x0, y0], [x1, y1], [x2, y2], [x3, y3]] = quad.map(|[x, y]| [f64::from(x), f64::from(y)]);
    let (sx, sy) = (x0 - x1 + x2 - x3, y0 - y1 + y2 - y3);
    if sx.abs() < 1e-12 && sy.abs() < 1e-12 {
        // A parallelogram: affine.
        return [x1 - x0, x2 - x1, x0, y1 - y0, y2 - y1, y0, 0.0, 0.0, 1.0];
    }
    let (dx1, dx2, dy1, dy2) = (x1 - x2, x3 - x2, y1 - y2, y3 - y2);
    let det = dx1 * dy2 - dx2 * dy1;
    let g = (sx * dy2 - dx2 * sy) / det;
    let h = (dx1 * sy - sx * dy1) / det;
    [
        x1 - x0 + g * x1,
        x3 - x0 + h * x3,
        x0,
        y1 - y0 + g * y1,
        y3 - y0 + h * y3,
        y0,
        g,
        h,
        1.0,
    ]
}

/// The inverse of `m`, or `None` if it squashes everything flat.
fn invert(m: &Matrix) -> Option<Matrix> {
    let [a, b, c, d, e, f, g, h, i] = *m;
    let det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
    if det.abs() < 1e-12 {
        return None;
    }
    Some(
        [
            e * i - f * h,
            c * h - b * i,
            b * f - c * e,
            f * g - d * i,
            a * i - c * g,
            c * d - a * f,
            d * h - e * g,
            b * g - a * h,
            a * e - b * d,
        ]
        .map(|value| value / det),
    )
}

/// `p` through `m`.
fn apply(m: &Matrix, [x, y]: [f64; 2]) -> [f64; 2] {
    let w = m[6] * x + m[7] * y + m[8];
    [
        (m[0] * x + m[1] * y + m[2]) / w,
        (m[3] * x + m[4] * y + m[5]) / w,
    ]
}

/// Where the point `uv` of the unit square lands on `quad`.
#[must_use]
pub fn on_quad(quad: &Quad, [u, v]: [f32; 2]) -> [f32; 2] {
    let [x, y] = apply(&square_to_quad(quad), [f64::from(u), f64::from(v)]);
    [x as f32, y as f32]
}

/// The corners of a `width` by `height` rectangle scaled by `scale`,
/// turned `angle` radians and centered on `center`.
#[must_use]
pub fn rotated(center: [f32; 2], width: f32, height: f32, scale: [f32; 2], angle: f32) -> Quad {
    let (sin, cos) = angle.sin_cos();
    let (hw, hh) = (width * scale[0] / 2.0, height * scale[1] / 2.0);
    [[-hw, -hh], [hw, -hh], [hw, hh], [-hw, hh]]
        .map(|[x, y]| [center[0] + x * cos - y * sin, center[1] + x * sin + y * cos])
}

/// The middle of `quad`: where its rotation centre starts.
#[must_use]
pub fn middle(quad: &Quad) -> [f32; 2] {
    let sum = quad.iter().fold([0.0, 0.0], |sum, corner| {
        [sum[0] + corner[0], sum[1] + corner[1]]
    });
    [sum[0] / 4.0, sum[1] / 4.0]
}

/// `quad` turned `angle` radians (clockwise on the screen) around
/// `pivot`, the rotation centre, which can be anywhere.
#[must_use]
pub fn turned(quad: &Quad, pivot: [f32; 2], angle: f32) -> Quad {
    let (sin, cos) = angle.sin_cos();
    quad.map(|[x, y]| {
        let (dx, dy) = (x - pivot[0], y - pivot[1]);
        [
            pivot[0] + dx * cos - dy * sin,
            pivot[1] + dx * sin + dy * cos,
        ]
    })
}

// ----- Modes ---------------------------------------------------------------
//
// The transform modes (Scale/Rotate, Free, Scale, Rotate, Skew, Distort,
// Perspective) and how a drag of a corner or of the turn moves the box
// in each.

/// What dragging a corner of the transform box does (Clip Studio Paint's
/// transform modes, in Tool Property's order).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Mode {
    /// A corner scales, keeping the shape; outside turns.
    #[default]
    ScaleRotate,
    /// A corner scales; nothing turns.
    Scale,
    /// Every drag turns it.
    Rotate,
    /// Each corner goes where it is dragged.
    Free,
    /// A corner slides its edge along itself.
    Skew,
    /// Each corner goes where it is dragged (as Free, kept apart for the
    /// menu).
    Distort,
    /// A corner and the one across its edge move apart or together.
    Perspective,
}

impl Mode {
    /// Every mode, in Tool Property's order.
    pub const ALL: [Self; 7] = [
        Self::ScaleRotate,
        Self::Scale,
        Self::Rotate,
        Self::Free,
        Self::Skew,
        Self::Distort,
        Self::Perspective,
    ];

    #[cfg(test)]
    /// Its stable name in saved settings.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::ScaleRotate => "scale_rotate",
            Self::Scale => "scale",
            Self::Rotate => "rotate",
            Self::Free => "free",
            Self::Skew => "skew",
            Self::Distort => "distort",
            Self::Perspective => "perspective",
        }
    }

    #[cfg(test)]
    /// The mode named `id`.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.id() == id)
    }

    /// What people read.
    #[must_use]
    pub fn label(self) -> String {
        match self {
            Self::ScaleRotate => tr!("scale-rotate"),
            Self::Scale => tr!("scale"),
            Self::Rotate => tr!("rotate"),
            Self::Free => tr!("free-transform"),
            Self::Skew => tr!("skew"),
            Self::Distort => tr!("distort"),
            Self::Perspective => tr!("perspective"),
        }
    }

    /// `true` if its corners move one by one (the box stops being a
    /// rotated rectangle).
    #[must_use]
    pub const fn frees_corners(self) -> bool {
        matches!(
            self,
            Self::Free | Self::Skew | Self::Distort | Self::Perspective
        )
    }
}

/// The angle from `pivot` to `from` turned to the angle from `pivot` to
/// `to`, snapped to steps of `step` radians when `step` is above nothing
/// (Snap angle, or Shift).
#[must_use]
pub fn drag_angle(pivot: [f32; 2], from: [f32; 2], to: [f32; 2], step: f32) -> f32 {
    let a = (from[1] - pivot[1]).atan2(from[0] - pivot[0]);
    let b = (to[1] - pivot[1]).atan2(to[0] - pivot[0]);
    let angle = b - a;
    if step > 0.0 {
        (angle / step).round() * step
    } else {
        angle
    }
}

/// `quad` with corner `corner` (0 top left, then clockwise) dragged to
/// `to` in `mode`, scaling about `pivot` where the mode scales. `keep`
/// keeps the shape where the mode would let it change (Shift in Scale).
#[must_use]
pub fn drag_corner(
    quad: &Quad,
    mode: Mode,
    corner: usize,
    to: [f32; 2],
    pivot: [f32; 2],
    keep: bool,
) -> Quad {
    let corner = corner % 4;
    let mut out = *quad;
    let from = quad[corner];
    match mode {
        Mode::Free | Mode::Distort => out[corner] = to,
        Mode::Rotate => {
            let angle = drag_angle(pivot, from, to, 0.0);
            out = turned(quad, pivot, angle);
        }
        Mode::ScaleRotate | Mode::Scale => {
            // Scale along the box's own sides, about the pivot.
            let across = sub(quad[1], quad[0]);
            let down = sub(quad[3], quad[0]);
            let (ua, ud) = (unit(across), unit(down));
            let (before, after) = (sub(from, pivot), sub(to, pivot));
            let ratio = |axis: [f32; 2]| {
                let was = dot(before, axis);
                if was.abs() < 1e-4 {
                    1.0
                } else {
                    dot(after, axis) / was
                }
            };
            let (mut sx, mut sy) = (ratio(ua), ratio(ud));
            if keep {
                let both = if sx.abs() > sy.abs() { sx } else { sy };
                (sx, sy) = (both, both);
            }
            out = quad.map(|point| {
                let d = sub(point, pivot);
                let (along, downward) = (dot(d, ua) * sx, dot(d, ud) * sy);
                [
                    pivot[0] + ua[0] * along + ud[0] * downward,
                    pivot[1] + ua[1] * along + ud[1] * downward,
                ]
            });
        }
        Mode::Skew => {
            // The corner and its neighbour along the top or bottom edge
            // slide together along that edge.
            let partner = [1, 0, 3, 2][corner];
            let edge = unit(sub(quad[partner], quad[corner]));
            let along = dot(sub(to, from), edge);
            for at in [corner, partner] {
                out[at] = [quad[at][0] + edge[0] * along, quad[at][1] + edge[1] * along];
            }
        }
        Mode::Perspective => {
            // The corner goes along its edge; the one across the edge goes
            // the other way, as far.
            let partner = [1, 0, 3, 2][corner];
            let edge = unit(sub(quad[partner], quad[corner]));
            let along = dot(sub(to, from), edge);
            out[corner] = [from[0] + edge[0] * along, from[1] + edge[1] * along];
            out[partner] = [
                quad[partner][0] - edge[0] * along,
                quad[partner][1] - edge[1] * along,
            ];
        }
    }
    out
}

fn sub(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot(a: [f32; 2], b: [f32; 2]) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

fn unit(a: [f32; 2]) -> [f32; 2] {
    let length = a[0].hypot(a[1]);
    if length < 1e-6 {
        [1.0, 0.0]
    } else {
        [a[0] / length, a[1] / length]
    }
}

// ----- Mesh lattice --------------------------------------------------------
//
// Mesh Transformation's lattice: a grid of points, each dragged on its own.

/// Mesh Transformation's lattice: a grid of points over the piece, a
/// chosen number across and down, each dragged on its own.
#[derive(Clone, Debug, PartialEq)]
pub struct Lattice {
    /// Points across, at least 2.
    pub columns: usize,
    /// Points down, at least 2.
    pub rows: usize,
    /// Where each point started, row by row.
    pub from: Vec<[f32; 2]>,
    /// Where each point is now.
    pub to: Vec<[f32; 2]>,
}

impl Lattice {
    /// The most points either way.
    pub const MOST: usize = 33;

    /// A `columns` by `rows` lattice of points (clamped to 2 to
    /// [`Self::MOST`]) spread evenly over `[x0, y0, x1, y1]`.
    #[must_use]
    pub fn over([x0, y0, x1, y1]: [f32; 4], columns: usize, rows: usize) -> Self {
        let (columns, rows) = (columns.clamp(2, Self::MOST), rows.clamp(2, Self::MOST));
        let from: Vec<[f32; 2]> = (0..rows)
            .flat_map(|row| (0..columns).map(move |column| (column, row)))
            .map(|(column, row)| {
                [
                    x0 + (x1 - x0) * column as f32 / (columns - 1) as f32,
                    y0 + (y1 - y0) * row as f32 / (rows - 1) as f32,
                ]
            })
            .collect();
        Self {
            columns,
            rows,
            to: from.clone(),
            from,
        }
    }

    #[cfg(test)]
    /// Moves point `(column, row)` to `to`.
    pub fn drag(&mut self, column: usize, row: usize, to: [f32; 2]) -> bool {
        if column >= self.columns || row >= self.rows {
            return false;
        }
        self.to[row * self.columns + column] = to;
        true
    }

    /// `source` (RGBA8, `width` by `height`) bent by the lattice.
    #[must_use]
    pub fn apply(&self, source: &[u8], width: u32, height: u32) -> Vec<u8> {
        if self.from == self.to {
            return source.to_vec();
        }
        crate::warp::lattice(
            source,
            width,
            height,
            [self.columns, self.rows],
            &self.from,
            &self.to,
            crate::warp::Interpolation::Smooth,
        )
    }
}

// ----- Sampling ------------------------------------------------------------
//
// How a transform samples the piece it moves: nearest, smooth (bilinear)
// or bicubic.

/// How a transform samples the piece it moves (Interpolation method):
/// each pixel of the result reads the piece between its pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Interpolation {
    /// The nearest pixel: hard edges, every pixel whole, for pixel art
    /// and line art that must stay crisp.
    Nearest,
    /// Between the four nearest pixels (bilinear): smooth.
    #[default]
    Smooth,
    /// Between the sixteen nearest pixels (bicubic): smooth and sharper
    /// where a picture is scaled up.
    Bicubic,
}

impl Interpolation {
    /// Every choice, in Tool Property's order.
    pub const ALL: [Self; 3] = [Self::Nearest, Self::Smooth, Self::Bicubic];

    #[cfg(test)]
    /// Its stable name in saved settings.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Nearest => "nearest",
            Self::Smooth => "smooth",
            Self::Bicubic => "bicubic",
        }
    }

    #[cfg(test)]
    /// The choice saved as `id`, if it is one.
    #[must_use]
    pub fn of_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|choice| choice.id() == id)
    }

    /// The pixel of `source` (`width` by `height`, straight RGBA8) at
    /// `x`, `y` (pixel centres at halves), transparent outside it.
    #[must_use]
    pub fn sample(self, source: &[u8], width: u32, height: u32, x: f32, y: f32) -> [u8; 4] {
        match self {
            Self::Smooth => crate::warp::sample(source, width, height, x, y),
            Self::Nearest => {
                let (nx, ny) = (x.floor(), y.floor());
                if nx < 0.0 || ny < 0.0 || nx >= width as f32 || ny >= height as f32 {
                    return [0; 4];
                }
                let at = ((ny as u32 * width + nx as u32) * 4) as usize;
                [source[at], source[at + 1], source[at + 2], source[at + 3]]
            }
            Self::Bicubic => bicubic(source, width, height, x, y),
        }
    }
}

/// Catmull-Rom's weight for a pixel `t` away (0 to 2).
fn cubic_weight(t: f32) -> f32 {
    let t = t.abs();
    if t < 1.0 {
        1.5 * t * t * t - 2.5 * t * t + 1.0
    } else if t < 2.0 {
        -0.5 * t * t * t + 2.5 * t * t - 4.0 * t + 2.0
    } else {
        0.0
    }
}

/// Bicubic (Catmull-Rom) sampling over premultiplied colors, so a clear
/// pixel's color never bleeds in; outside the source is clear.
fn bicubic(source: &[u8], width: u32, height: u32, x: f32, y: f32) -> [u8; 4] {
    let (x, y) = (x - 0.5, y - 0.5);
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let mut sum = [0.0_f32; 4];
    for dy in -1..=2_i64 {
        let wy = cubic_weight(fy - dy as f32);
        let py = y0 as i64 + dy;
        if wy == 0.0 || py < 0 || py >= i64::from(height) {
            continue;
        }
        for dx in -1..=2_i64 {
            let wx = cubic_weight(fx - dx as f32);
            let px = x0 as i64 + dx;
            if wx == 0.0 || px < 0 || px >= i64::from(width) {
                continue;
            }
            let at = ((py as u32 * width + px as u32) * 4) as usize;
            let weight = wx * wy;
            let a = f32::from(source[at + 3]) / 255.0;
            for channel in 0..3 {
                sum[channel] += f32::from(source[at + channel]) * a * weight;
            }
            sum[3] += a * weight;
        }
    }
    let alpha = sum[3].clamp(0.0, 1.0);
    if alpha <= 1e-6 {
        return [0; 4];
    }
    [
        (sum[0] / alpha).round().clamp(0.0, 255.0) as u8,
        (sum[1] / alpha).round().clamp(0.0, 255.0) as u8,
        (sum[2] / alpha).round().clamp(0.0, 255.0) as u8,
        (alpha * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}

// ----- Pixel work ----------------------------------------------------------
//
// The pixel work: lifting a piece off a layer, and placing it on a quad.
// The only code that writes transformed pixels.

/// The piece to transform: the part of a layer (RGBA8) under `selection`
/// (in the layer's pixels), or all of its pixels. Returns the piece's
/// rectangle `[x0, y0, x1, y1]`, its pixels and the layer without it.
#[must_use]
pub fn lift(
    pixels: &[u8],
    width: u32,
    height: u32,
    selection: Option<&Selection>,
) -> Option<([u32; 4], Vec<u8>, Vec<u8>)> {
    let cover = |x: u32, y: u32| selection.map_or(1.0, |selection| selection.at(x, y));
    let mut bounds: Option<[u32; 4]> = None;
    for y in 0..height {
        for x in 0..width {
            if pixels[((y * width + x) * 4 + 3) as usize] == 0 || cover(x, y) <= 0.0 {
                continue;
            }
            bounds = Some(match bounds {
                None => [x, y, x + 1, y + 1],
                Some([x0, y0, x1, y1]) => [x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1)],
            });
        }
    }
    let [x0, y0, x1, y1] = bounds?;
    let (w, h) = (x1 - x0, y1 - y0);
    let mut piece = vec![0; (w * h * 4) as usize];
    let mut rest = pixels.to_vec();
    for y in y0..y1 {
        for x in x0..x1 {
            let at = ((y * width + x) * 4) as usize;
            let to = (((y - y0) * w + (x - x0)) * 4) as usize;
            let share = cover(x, y);
            piece[to..to + 4].copy_from_slice(&pixels[at..at + 4]);
            piece[to + 3] = (f32::from(pixels[at + 3]) * share).round() as u8;
            rest[at + 3] = (f32::from(pixels[at + 3]) * (1.0 - share)).round() as u8;
        }
    }
    Some(([x0, y0, x1, y1], piece, rest))
}

#[cfg(test)]
/// `rest` (the layer without the piece, `width` by `height`) with `piece`
/// (`size` pixels) laid over it on `quad`, straight RGBA8, sampled
/// smoothly.
#[must_use]
pub fn place(
    rest: &[u8],
    width: u32,
    height: u32,
    piece: &[u8],
    size: [u32; 2],
    quad: &Quad,
) -> Vec<u8> {
    place_with(
        rest,
        width,
        height,
        piece,
        size,
        quad,
        Interpolation::Smooth,
    )
}

/// [`place`], sampling the piece as `interpolation` says.
#[must_use]
#[allow(clippy::too_many_arguments, reason = "place and how it samples")]
pub fn place_with(
    rest: &[u8],
    width: u32,
    height: u32,
    piece: &[u8],
    size: [u32; 2],
    quad: &Quad,
    interpolation: Interpolation,
) -> Vec<u8> {
    let mut out = rest.to_vec();
    let Some(back) = invert(&square_to_quad(quad)) else {
        return out;
    };
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for [x, y] in quad {
        (x0, y0, x1, y1) = (x0.min(*x), y0.min(*y), x1.max(*x), y1.max(*y));
    }
    // Which side of the horizon the quad is on: pixels on the other side
    // map backwards and must not draw.
    let w_of = |x: f64, y: f64| back[6] * x + back[7] * y + back[8];
    let mid = middle(quad);
    let side = w_of(f64::from(mid[0]), f64::from(mid[1])).signum();
    // One source pixel of margin, so the edge fades instead of cutting.
    let (mu, mv) = (
        1.0 / f64::from(size[0].max(1)),
        1.0 / f64::from(size[1].max(1)),
    );
    let clamp = |value: f32, top: u32| (value.max(0.0) as u32).min(top);
    let (ys, ye) = (clamp(y0.floor(), height), clamp(y1.ceil() + 1.0, height));
    let (xs, xe) = (clamp(x0.floor(), width), clamp(x1.ceil() + 1.0, width));
    if ys >= ye || xs >= xe {
        return out;
    }
    let row_bytes = width as usize * 4;
    let rows = (ye - ys) as usize;
    // One band of rows per thread: every pixel reads only the piece.
    let threads = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(rows.div_ceil(16))
        .max(1);
    let per = rows.div_ceil(threads);
    let paint = |first: u32, band: &mut [u8]| {
        for (dy, row) in band.chunks_mut(row_bytes).enumerate() {
            let y = first + dy as u32;
            for x in xs..xe {
                let (px, py) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
                if w_of(px, py) * side <= 0.0 {
                    continue;
                }
                let [u, v] = apply(&back, [px, py]);
                if !(-mu..=1.0 + mu).contains(&u) || !(-mv..=1.0 + mv).contains(&v) {
                    continue;
                }
                let source = interpolation.sample(
                    piece,
                    size[0],
                    size[1],
                    (u * f64::from(size[0])) as f32,
                    (v * f64::from(size[1])) as f32,
                );
                let a = f32::from(source[3]) / 255.0;
                if a <= 0.0 {
                    continue;
                }
                let at = x as usize * 4;
                let under = f32::from(row[at + 3]) / 255.0;
                let alpha = a + under * (1.0 - a);
                for channel in 0..3 {
                    let mixed = f32::from(source[channel]) * a
                        + f32::from(row[at + channel]) * under * (1.0 - a);
                    row[at + channel] = (mixed / alpha).round().clamp(0.0, 255.0) as u8;
                }
                row[at + 3] = (alpha * 255.0).round() as u8;
            }
        }
    };
    let band = &mut out[ys as usize * row_bytes..ye as usize * row_bytes];
    std::thread::scope(|scope| {
        for (n, chunk) in band.chunks_mut(per * row_bytes).enumerate() {
            let first = ys + (n * per) as u32;
            let paint = &paint;
            scope.spawn(move || paint(first, chunk));
        }
    });
    out
}

// ----- A transform in progress ---------------------------------------------
//
// A transform in progress: the box (`quad`), flips and turns, reset, how
// the ghost keeps up (`tune`), and the pixels the box puts (`render`).

impl TransformSession {
    fn box_size(&self) -> [f32; 2] {
        [self.rect[2] - self.rect[0], self.rect[3] - self.rect[1]]
    }

    /// The box as it stands, in picture pixels.
    pub(crate) fn quad(&self) -> Quad {
        if self.free {
            self.corners
        } else {
            let [w, h] = self.box_size();
            rotated(self.center, w, h, self.scale, self.angle)
        }
    }

    /// The rotation centre now, in picture pixels.
    pub(crate) fn pivot_point(&self) -> [f32; 2] {
        self.pivot.on(&self.quad()).unwrap_or(self.pivot_at)
    }

    /// Mirrors the box: left to right when `horizontal`, else top to
    /// bottom, across its own middle.
    pub(crate) fn flip(&mut self, horizontal: bool) {
        if self.free {
            let middle = middle(&self.corners);
            let axis = usize::from(!horizontal);
            for corner in &mut self.corners {
                corner[axis] = 2.0 * middle[axis] - corner[axis];
            }
        } else if horizontal {
            self.scale[0] = -self.scale[0];
        } else {
            self.scale[1] = -self.scale[1];
        }
    }

    /// Turns the box a quarter around the rotation centre, clockwise
    /// when `clockwise`.
    pub(crate) fn quarter_turn(&mut self, clockwise: bool) {
        let quarter = if clockwise {
            std::f32::consts::FRAC_PI_2
        } else {
            -std::f32::consts::FRAC_PI_2
        };
        let pivot = self.pivot_point();
        self.turn_about(pivot, quarter, self.center, self.angle, self.quad());
    }

    /// Turned by `by` around `pivot` from how it was (`center`, `angle`,
    /// `quad`).
    fn turn_about(&mut self, pivot: [f32; 2], by: f32, center: [f32; 2], angle: f32, quad: Quad) {
        if self.free {
            self.corners = turned(&quad, pivot, by);
        } else {
            let (sin, cos) = by.sin_cos();
            let (dx, dy) = (center[0] - pivot[0], center[1] - pivot[1]);
            self.center = [
                pivot[0] + dx * cos - dy * sin,
                pivot[1] + dx * sin + dy * cos,
            ];
            self.angle = angle + by;
        }
    }

    /// Judges how the ghost keeps up: while dragging, a frame time over
    /// the target halves its resolution once more; letting go brings the
    /// full resolution back.
    fn tune(&mut self, frame_ms: f32, dragging: bool) {
        if !dragging {
            (self.quality, self.cost, self.calm) = (0, TARGET_MS, 0);
            return;
        }
        self.cost = self.cost * 0.8 + frame_ms.min(100.0) * 0.2;
        self.calm += 1;
        if self.calm >= 6 && self.cost > TARGET_MS * 1.1 && self.quality < MOST_QUALITY_LOSS {
            self.quality += 1;
            self.calm = 0;
            // The change itself costs a frame; do not judge by it.
            self.cost = TARGET_MS;
        }
    }

    /// Back to where it started.
    pub(crate) fn reset(&mut self) {
        let [x0, y0, x1, y1] = self.rect;
        self.center = [(x0 + x1) / 2.0, (y0 + y1) / 2.0];
        self.scale = [1.0, 1.0];
        self.angle = 0.0;
        self.corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
        self.free = self.mode.frees_corners();
        if let Some(mesh) = &mut self.mesh {
            mesh.to.clone_from(&mesh.from);
        }
    }

    /// The lattice's points where they are now, if it is a mesh.
    fn points(&self) -> Option<Vec<[f32; 2]>> {
        self.mesh.as_ref().map(|mesh| mesh.to.clone())
    }

    /// The pixels of part `index` as the box puts them, sampled as
    /// `interpolation` says.
    fn render(&self, index: usize, keep_original: bool, interpolation: Interpolation) -> Vec<u8> {
        let part = &self.parts[index];
        let [w, h] = part.size;
        if let Some(mesh) = &self.mesh {
            let [ox, oy] = part.offset.map(|value| value as f32);
            let shift = |points: &[[f32; 2]]| -> Vec<[f32; 2]> {
                points.iter().map(|[x, y]| [x - ox, y - oy]).collect()
            };
            let local = Lattice {
                columns: mesh.columns,
                rows: mesh.rows,
                from: shift(&mesh.from),
                to: shift(&mesh.to),
            };
            let bent = local.apply(&self.alone[index], w, h);
            return over(part.base(keep_original), &bent);
        }
        let local = self.local_quad(index);
        place_with(
            part.base(keep_original),
            w,
            h,
            &part.piece,
            part.piece_size(),
            &local,
            interpolation,
        )
    }

    /// Where part `index`'s piece lands, as a quad in the layer's pixels.
    fn local_quad(&self, index: usize) -> Quad {
        let part = &self.parts[index];
        let quad = self.quad();
        let [bx0, by0, _, _] = self.rect;
        let [bw, bh] = self.box_size().map(|value| value.max(1.0));
        let [px0, py0, px1, py1] = part.picture_rect();
        let uv = |x: f32, y: f32| [(x - bx0) / bw, (y - by0) / bh];
        let [ox, oy] = part.offset.map(|value| value as f32);
        [uv(px0, py0), uv(px1, py0), uv(px1, py1), uv(px0, py1)].map(|at| {
            let [x, y] = on_quad(&quad, at);
            [x - ox, y - oy]
        })
    }
}

/// `top` (straight RGBA8) laid over `under`, the same size.
fn over(under: &[u8], top: &[u8]) -> Vec<u8> {
    let mut out = under.to_vec();
    for (pixel, source) in out
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(top.as_chunks::<4>().0)
    {
        let a = f32::from(source[3]) / 255.0;
        if a <= 0.0 {
            continue;
        }
        let below = f32::from(pixel[3]) / 255.0;
        let alpha = a + below * (1.0 - a);
        for channel in 0..3 {
            let mixed =
                f32::from(source[channel]) * a + f32::from(pixel[channel]) * below * (1.0 - a);
            pixel[channel] = (mixed / alpha).round().clamp(0.0, 255.0) as u8;
        }
        pixel[3] = (alpha * 255.0).round() as u8;
    }
    out
}

/// `v` turned by `angle` radians.
fn turn([x, y]: [f32; 2], angle: f32) -> [f32; 2] {
    let (sin, cos) = angle.sin_cos();
    [x * cos - y * sin, x * sin + y * cos]
}

// ----- Beginning -----------------------------------------------------------
//
// Beginning a transform: which layers it takes, and their pixels lifted
// off (the one place the layers' pixels are read).

impl SuePaint {
    /// The layers a transform changes: the current layer, or the raster
    /// layers of the current folder, and those of the layers picked with
    /// it (Ctrl+click in the Layer palette). A layer that cannot be drawn
    /// on (locked, hidden, vector, text) is left as it is.
    fn transform_targets(&self, cx: &AppletContext<'_>) -> Result<Vec<doc::LayerInfo>, String> {
        let arena = &cx.world.arena;
        let Some(picture) = self.picture() else {
            return Err(tr!("pick-layer-draw-first"));
        };
        let current = self.layer_info(arena).ok_or(tr!("pick-layer-draw-first"))?;
        let mut ids = vec![current.id];
        if let Some(doc) = self.doc() {
            for id in &doc.picked {
                if !ids.contains(id) {
                    ids.push(*id);
                }
            }
        }
        let mut wanted = Vec::new();
        for id in ids {
            if doc::is_folder(arena, id) {
                wanted.extend(doc::members(arena, picture, id));
            } else {
                wanted.push(id);
            }
        }
        if wanted.len() == 1 && wanted[0] == current.id {
            // One layer: say why it cannot be, as a stroke would.
            return self.paintable(arena).map(|info| vec![info]);
        }
        let layers = doc::layers(arena, picture);
        let found: Vec<doc::LayerInfo> = layers
            .into_iter()
            .filter(|info| wanted.contains(&info.id))
            .filter(|info| {
                info.kind == sue_model::picture::LayerKind::Raster
                    && !info.locked
                    && info.style.visible
                    && !crate::vector::is_vector(arena, info.id)
                    && doc::raster(arena, info.id)
                        .is_some_and(|raster| raster.format() == sue_core::PixelFormat::Rgba8)
            })
            .collect();
        if found.is_empty() {
            return Err(tr!("nothing-to-transform-here"));
        }
        // The current layer first, the rest in stacking order.
        let mut ordered: Vec<doc::LayerInfo> = Vec::with_capacity(found.len());
        let (first, others): (Vec<_>, Vec<_>) =
            found.into_iter().partition(|info| info.id == current.id);
        ordered.extend(first);
        ordered.extend(others);
        Ok(ordered)
    }

    /// Starts a transform in `mode`, or Mesh Transformation with `mesh`.
    pub(crate) fn start_transform_in(
        &mut self,
        cx: &mut AppletContext<'_>,
        mode: Mode,
        mesh: bool,
    ) {
        if self.transform.is_some() || self.warp.is_some() {
            return;
        }
        let targets = match self.transform_targets(cx) {
            Ok(targets) => targets,
            Err(error) => {
                cx.fail(error);
                return;
            }
        };
        let selection = self.doc().and_then(|doc| doc.selection.clone());
        let mut parts = Vec::new();
        for info in targets {
            let Some(raster) = doc::raster(&cx.world.arena, info.id) else {
                continue;
            };
            let Some(before) = raster.bytes().map(<[u8]>::to_vec) else {
                continue;
            };
            let size = [raster.width(), raster.height()];
            let shifted = selection
                .as_ref()
                .map(|selection| selection.shifted(info.style.offset));
            let Some((rect, piece, rest)) = lift(&before, size[0], size[1], shifted.as_ref())
            else {
                continue;
            };
            parts.push(Part {
                layer: info.id,
                size,
                before,
                rest,
                piece,
                rect,
                offset: info.style.offset,
            });
        }
        if parts.is_empty() {
            cx.notify(tr!("nothing-to-transform-here"));
            return;
        }
        let mut rect = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for part in &parts {
            let [x0, y0, x1, y1] = part.picture_rect();
            rect = [
                rect[0].min(x0),
                rect[1].min(y0),
                rect[2].max(x1),
                rect[3].max(y1),
            ];
        }
        let alone = if mesh {
            parts
                .iter()
                .map(|part| {
                    let mut only = vec![0; part.before.len()];
                    let [w, _] = part.size;
                    let [x0, y0, x1, y1] = part.rect;
                    let pw = (x1 - x0) as usize;
                    for y in y0..y1 {
                        let to = ((y * w + x0) * 4) as usize;
                        let from = ((y - y0) as usize * pw) * 4;
                        only[to..to + pw * 4].copy_from_slice(&part.piece[from..from + pw * 4]);
                    }
                    only
                })
                .collect()
        } else {
            Vec::new()
        };
        let [columns, rows] = self.transform_prefs.mesh;
        let mut session = TransformSession {
            parts,
            rect,
            mode,
            free: mode.frees_corners(),
            center: [0.0; 2],
            scale: [1.0, 1.0],
            angle: 0.0,
            corners: [[0.0; 2]; 4],
            pivot: self.transform_prefs.pivot,
            pivot_at: [(rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0],
            mesh: mesh.then(|| Lattice::over(rect, columns, rows)),
            shown: None,
            selected: selection.is_some(),
            asked: None,
            prepared: None,
            cache: Vec::new(),
            lod: 0,
            quality: 0,
            cost: TARGET_MS,
            calm: 0,
            alone,
        };
        if session.pivot == Pivot::Free {
            session.pivot = Pivot::Middle;
        }
        session.reset();
        // Every way of sampling shows an untouched box as it was.
        let interpolation = self.transform_prefs.interpolation;
        session.shown = Some((session.quad(), session.points(), false, interpolation));
        self.transform = Some(session);
    }
}

// ----- The ghost preview ---------------------------------------------------
//
// The ghost drawn while a box is dragged: the pieces as textures at a
// resolution the zoom and the frame time allow, and the mesh through the
// box that shows them. No pixel work while dragging.

/// One texture for `piece` (`width` by `height`, straight RGBA8) halved
/// `lod` times, with a clear pixel all round it: a mesh that reaches past
/// the piece (a lattice dragged out) then shows nothing there.
fn piece_texture(
    ctx: &egui::Context,
    name: String,
    piece: &[u8],
    width: u32,
    height: u32,
    lod: u32,
    options: egui::TextureOptions,
) -> (egui::TextureHandle, [usize; 2]) {
    let (size, pixels) = shrunk(piece, width, height, lod);
    let (pw, ph) = (size[0] + 2, size[1] + 2);
    let mut padded = vec![0_u8; pw * ph * 4];
    for y in 0..size[1] {
        let to = ((y + 1) * pw + 1) * 4;
        let from = y * size[0] * 4;
        padded[to..to + size[0] * 4].copy_from_slice(&pixels[from..from + size[0] * 4]);
    }
    let image = egui::ColorImage::from_rgba_unmultiplied([pw, ph], &padded);
    (ctx.load_texture(name, image, options), size)
}

/// Part `index`'s piece as a ghost: a textured mesh through the box (or
/// through the lattice), in screen points. A box with free corners is cut
/// into a grid, because two triangles would bend a perspective wrongly; a
/// turned and scaled rectangle is a parallelogram, which two triangles
/// draw exactly.
fn piece_mesh(
    session: &TransformSession,
    index: usize,
    quad: &Quad,
    screen: &dyn Fn([f32; 2]) -> Pos2,
) -> Option<egui::Mesh> {
    let (_, textures) = session
        .cache
        .iter()
        .find(|(level, _)| *level == session.lod)?;
    let (texture, size) = textures.0.get(index)?;
    let mut mesh = egui::Mesh::with_texture(texture.id());
    let tint = egui::Color32::from_white_alpha((GHOST_ALPHA * 255.0).round() as u8);
    let part = &session.parts[index];
    let [px0, py0, px1, py1] = part.picture_rect();
    let (pw, ph) = ((px1 - px0).max(1.0), (py1 - py0).max(1.0));
    // The point (s, t) of the piece, 0 to 1 each way, in the texture.
    let uv = |s: f32, t: f32| {
        pos2(
            (s * size[0] as f32 + 1.0) / (size[0] as f32 + 2.0),
            (t * size[1] as f32 + 1.0) / (size[1] as f32 + 2.0),
        )
    };
    if let Some(lattice) = &session.mesh {
        for (from, to) in lattice.from.iter().zip(&lattice.to) {
            mesh.vertices.push(egui::epaint::Vertex {
                pos: screen(*to),
                uv: uv((from[0] - px0) / pw, (from[1] - py0) / ph),
                color: tint,
            });
        }
        let columns = lattice.columns as u32;
        for row in 0..lattice.rows as u32 - 1 {
            for column in 0..columns - 1 {
                let a = row * columns + column;
                mesh.indices
                    .extend([a, a + 1, a + columns + 1, a, a + columns + 1, a + columns]);
            }
        }
        return Some(mesh);
    }
    let cells: usize = if session.free { 16 } else { 1 };
    let [bx0, by0, _, _] = session.rect;
    let [bw, bh] = session.box_size().map(|value| value.max(1.0));
    for j in 0..=cells {
        for i in 0..=cells {
            let (s, t) = (i as f32 / cells as f32, j as f32 / cells as f32);
            let (x, y) = (px0 + pw * s, py0 + ph * t);
            let at = on_quad(quad, [(x - bx0) / bw, (y - by0) / bh]);
            mesh.vertices.push(egui::epaint::Vertex {
                pos: screen(at),
                uv: uv(s, t),
                color: tint,
            });
        }
    }
    let row = cells as u32 + 1;
    for j in 0..cells as u32 {
        for i in 0..cells as u32 {
            let a = j * row + i;
            mesh.indices
                .extend([a, a + 1, a + row + 1, a, a + row + 1, a + row]);
        }
    }
    Some(mesh)
}

/// The level of detail for a view at `scale` screen pixels per picture
/// pixel: how many times the piece can be halved before it would show
/// smaller than its pixels (Krita's `scaleToLod`).
fn scale_to_lod(scale: f32, most: u32) -> u32 {
    if scale >= 1.0 || scale <= 0.0 {
        0
    } else {
        ((1.0 / scale).log2().floor() as u32).min(most)
    }
}

/// `piece` (straight RGBA8, `width` by `height`) shrunk to `1 / 2^lod`
/// by averaging over premultiplied colour, so clear pixels add no tint.
fn shrunk(piece: &[u8], width: u32, height: u32, lod: u32) -> ([usize; 2], Vec<u8>) {
    if lod == 0 {
        return ([width as usize, height as usize], piece.to_vec());
    }
    let f = 1_u32 << lod;
    let (nw, nh) = (width.div_ceil(f).max(1), height.div_ceil(f).max(1));
    let mut out = vec![0_u8; (nw * nh * 4) as usize];
    for ny in 0..nh {
        for nx in 0..nw {
            let (mut r, mut g, mut b, mut a, mut n) = (0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32);
            for y in (ny * f)..((ny + 1) * f).min(height) {
                for x in (nx * f)..((nx + 1) * f).min(width) {
                    let at = ((y * width + x) * 4) as usize;
                    let alpha = f32::from(piece[at + 3]);
                    r += f32::from(piece[at]) * alpha;
                    g += f32::from(piece[at + 1]) * alpha;
                    b += f32::from(piece[at + 2]) * alpha;
                    a += alpha;
                    n += 1.0;
                }
            }
            let to = ((ny * nw + nx) * 4) as usize;
            if a > 0.0 {
                out[to] = (r / a).round().clamp(0.0, 255.0) as u8;
                out[to + 1] = (g / a).round().clamp(0.0, 255.0) as u8;
                out[to + 2] = (b / a).round().clamp(0.0, 255.0) as u8;
                out[to + 3] = (a / n).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    ([nw as usize, nh as usize], out)
}

impl SuePaint {
    /// The ghost's set-up, every frame but cheap once done: the pieces as
    /// textures at the resolution the zoom and the frame time allow (made
    /// once for each), and the layers without the pieces (written once,
    /// and again only when Keep original image changes).
    fn prepare_gpu(&mut self, ctx: &egui::Context, cx: &mut AppletContext<'_>, zoom: f32) {
        let keep = self.transform_prefs.keep_original;
        let sampling = self.transform_prefs.interpolation;
        let Some(session) = self.transform.as_mut() else {
            return;
        };
        // The level follows the zoom and how far the ghost has had to
        // drop, and is raised until every piece fits the largest texture.
        let side = ctx.input(|input| input.max_texture_side) as u32;
        let mut lod = scale_to_lod(zoom, 4) + session.quality;
        for part in &session.parts {
            let [w, h] = part.piece_size();
            while lod < 12 && (w.div_ceil(1 << lod) > side || h.div_ceil(1 << lod) > side) {
                lod += 1;
            }
        }
        let before = session.prepared;
        if before.is_none_or(|(_, was)| was != sampling) {
            session.cache.clear();
        }
        if !session.cache.iter().any(|(level, _)| *level == lod) {
            // Bicubic has no sampler on the GPU: the ghost is smooth, and
            // the real thing is done properly when the transform is kept.
            let options = if sampling == Interpolation::Nearest {
                egui::TextureOptions::NEAREST
            } else {
                egui::TextureOptions::LINEAR
            };
            let textures = Textures(
                session
                    .parts
                    .iter()
                    .enumerate()
                    .map(|(index, part)| {
                        let [w, h] = part.piece_size();
                        piece_texture(
                            ctx,
                            format!("sue-paint-transform-piece-{index}-{lod}"),
                            &part.piece,
                            w,
                            h,
                            lod,
                            options,
                        )
                    })
                    .collect(),
            );
            session.cache.push((lod, textures));
            if session.cache.len() > 4 {
                session.cache.remove(0);
            }
        }
        session.lod = lod;
        if before.is_none_or(|(was, _)| was != keep) {
            for part in &session.parts {
                if let Some(bytes) = doc::raster_mut(&mut cx.world.arena, part.layer)
                    .and_then(RasterTile2D::bytes_mut)
                    .filter(|bytes| bytes.len() == part.before.len())
                {
                    bytes.copy_from_slice(part.base(keep));
                }
            }
            if let Some(doc) = self.docs.get_mut(self.active) {
                doc.compositor
                    .refresh(&cx.world.arena, [0, 0, u32::MAX, u32::MAX]);
            }
        }
        if let Some(session) = self.transform.as_mut() {
            session.prepared = Some((keep, sampling));
        }
    }

    /// Nothing to redraw while the box is dragged: the canvas keeps
    /// showing the layers without the pieces, and the pieces are a ghost
    /// drawn over it by [`Self::transform_ui`]. The pixels are made once,
    /// when the transform is kept.
    pub(crate) fn transform_preview(&mut self, _cx: &mut AppletContext<'_>) {}
}

// ----- Pointer input -------------------------------------------------------
//
// Pointer input on the box: which handle a press grabbed
// (`transform_press`), a drag of a given handle starting (`begin_drag`),
// and the drag itself (`transform_drag`).

impl SuePaint {
    /// A press while transforming: grabs the rotation centre, a lattice
    /// point, a handle, the inside or the outside.
    pub(crate) fn transform_press(
        &mut self,
        pos: Pos2,
        view: View,
        viewport: Rect,
        size: [u32; 2],
    ) {
        let Some(session) = self.transform.as_ref() else {
            return;
        };
        let reach = crate::canvas::marks::GRAB_REACH;
        let quad = session.quad();
        let screen = |p: [f32; 2]| view.to_screen(viewport, size, pos2(p[0], p[1]));
        let near = |p: [f32; 2]| screen(p).distance(pos) <= reach;
        let p = view.to_picture(viewport, size, pos);
        let at = [p.x, p.y];
        let pivot = session.pivot_point();
        let handle = if let Some(mesh) = &session.mesh {
            mesh.to
                .iter()
                .position(|point| near(*point))
                .map_or(Handle::Move, Handle::Point)
        } else if session.mode != Mode::Rotate && (0..4).any(|corner| near(quad[corner])) {
            Handle::Corner((0..4).find(|&corner| near(quad[corner])).unwrap_or(0))
        } else if screen(pivot).distance(pos) <= reach / 2.0 && !session.mode.frees_corners() {
            Handle::Pivot
        } else if let Some(edge) = (0..4).find(|&edge| {
            let (a, b) = (quad[edge], quad[(edge + 1) % 4]);
            session.mode != Mode::Rotate && near([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0])
        }) {
            Handle::Edge(edge)
        } else if (crate::manga::signed_distance(&quad, at) <= 0.0 && session.mode != Mode::Rotate)
            || (session.mode.frees_corners() && session.mode != Mode::Free)
        {
            Handle::Move
        } else {
            Handle::Rotate
        };
        self.begin_drag(handle, at);
    }

    /// A drag of `handle` begins at `at` (picture pixels), without asking
    /// where a press landed: what a press calls once it knows the handle,
    /// and what Move layer calls to carry the pieces along.
    pub(crate) fn begin_drag(&mut self, handle: Handle, at: [f32; 2]) {
        let Some(session) = self.transform.as_ref() else {
            return;
        };
        let pivot = session.pivot_point();
        let grab = match handle {
            Handle::Pivot => pivot,
            Handle::Point(index) => session.mesh.as_ref().map_or(at, |mesh| mesh.to[index]),
            _ => pivot,
        };
        self.gesture = Some(Gesture::Transform {
            handle,
            start: at,
            quad: session.quad(),
            center: session.center,
            scale: session.scale,
            angle: session.angle,
            grab,
            points: session.points().unwrap_or_default(),
        });
    }

    /// A drag while transforming, to `p` in picture pixels.
    pub(crate) fn transform_drag(&mut self, p: [f32; 2], modifiers: Modifiers) {
        let Some(Gesture::Transform {
            handle,
            start,
            quad,
            center,
            scale,
            angle,
            grab,
            ref points,
        }) = self.gesture
        else {
            return;
        };
        let points = points.clone();
        let keep_aspect = self.transform_prefs.keep_aspect;
        let Some(session) = self.transform.as_mut() else {
            return;
        };
        let [w, h] = session.box_size();
        let delta = if self.move_lift && handle == Handle::Move {
            [(p[0] - start[0]).round(), (p[1] - start[1]).round()]
        } else {
            [p[0] - start[0], p[1] - start[1]]
        };
        // Where a point that was grabbed at press is now: a handle follows
        // the pointer's movement, not the pointer itself, so it does not
        // jump by however far from its centre it was grabbed.
        let moved = |at: [f32; 2]| [at[0] + delta[0], at[1] + delta[1]];
        let step = if modifiers.shift {
            15_f32.to_radians()
        } else {
            0.0
        };
        match handle {
            Handle::Pivot => {
                session.pivot = Pivot::Free;
                session.pivot_at = [grab[0] + delta[0], grab[1] + delta[1]];
                return;
            }
            Handle::Point(index) => {
                if let Some(mesh) = session.mesh.as_mut()
                    && let Some(point) = mesh.to.get_mut(index)
                {
                    *point = [grab[0] + delta[0], grab[1] + delta[1]];
                }
                return;
            }
            Handle::Move if session.mesh.is_some() => {
                if let Some(mesh) = session.mesh.as_mut() {
                    for (point, was) in mesh.to.iter_mut().zip(&points) {
                        *point = [was[0] + delta[0], was[1] + delta[1]];
                    }
                }
                return;
            }
            Handle::Rotate => {
                let by = drag_angle(grab, start, p, step);
                session.turn_about(grab, by, center, angle, quad);
                return;
            }
            _ => {}
        }
        // Ctrl on a corner distorts, whatever the mode.
        if let Handle::Corner(i) = handle
            && modifiers.command
            && !session.free
        {
            session.free = true;
            session.corners = quad;
            session.corners[i] = moved(quad[i]);
            return;
        }
        if session.free {
            let mut corners = quad;
            match handle {
                Handle::Corner(i) if modifiers.command => corners[i] = moved(quad[i]),
                Handle::Corner(i) => {
                    let pivot = middle(&quad);
                    corners = drag_corner(
                        &quad,
                        session.mode,
                        i,
                        moved(quad[i]),
                        pivot,
                        modifiers.shift,
                    );
                }
                Handle::Edge(i) => {
                    for corner in [i, (i + 1) % 4] {
                        corners[corner] = [quad[corner][0] + delta[0], quad[corner][1] + delta[1]];
                    }
                }
                _ => corners = quad.map(|[x, y]| [x + delta[0], y + delta[1]]),
            }
            session.corners = corners;
            // A dragged rotation centre goes along when the box moves
            // whole (after Ctrl on a corner freed it), as it does before.
            if session.pivot == Pivot::Free && handle == Handle::Move {
                session.pivot_at = [grab[0] + delta[0], grab[1] + delta[1]];
            }
            return;
        }
        match handle {
            Handle::Move => {
                session.center = [center[0] + delta[0], center[1] + delta[1]];
                if session.pivot == Pivot::Free {
                    session.pivot_at = [grab[0] + delta[0], grab[1] + delta[1]];
                }
            }
            Handle::Corner(_) if session.mode == Mode::Rotate => {
                let by = drag_angle(grab, start, p, step);
                session.turn_about(grab, by, center, angle, quad);
            }
            Handle::Corner(i) => {
                let fixed = quad[(i + 2) % 4];
                let held = moved(quad[i]);
                let local = turn([held[0] - fixed[0], held[1] - fixed[1]], -angle);
                let (mut sx, mut sy) = (local[0].abs() / w.max(1.0), local[1].abs() / h.max(1.0));
                // Keep aspect ratio, unless Shift says otherwise (or
                // Shift keeps it when the setting is off).
                if keep_aspect != modifiers.shift {
                    let both = sx.max(sy);
                    (sx, sy) = (both, both);
                }
                let half = [
                    local[0].signum() * w * sx / 2.0,
                    local[1].signum() * h * sy / 2.0,
                ];
                let shift = turn(half, angle);
                session.scale = [
                    sx.max(0.01) * scale[0].signum(),
                    sy.max(0.01) * scale[1].signum(),
                ];
                session.center = [fixed[0] + shift[0], fixed[1] + shift[1]];
            }
            Handle::Edge(i) => {
                let (a, b) = (quad[(i + 2) % 4], quad[(i + 3) % 4]);
                let fixed = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
                let (a, b) = (quad[i], quad[(i + 1) % 4]);
                let held = moved([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]);
                let local = turn([held[0] - fixed[0], held[1] - fixed[1]], -angle);
                let mut next = scale;
                let half = if i % 2 == 0 {
                    let size = (local[1].abs() / h.max(1.0)).max(0.01);
                    next[1] = size * scale[1].signum();
                    [0.0, local[1].signum() * h * size / 2.0]
                } else {
                    let size = (local[0].abs() / w.max(1.0)).max(0.01);
                    next[0] = size * scale[0].signum();
                    [local[0].signum() * w * size / 2.0, 0.0]
                };
                let shift = turn(half, angle);
                session.scale = next;
                session.center = [fixed[0] + shift[0], fixed[1] + shift[1]];
            }
            Handle::Rotate | Handle::Pivot | Handle::Point(_) => {}
        }
    }
}

// ----- OK and Cancel -------------------------------------------------------
//
// Ending a transform: OK writes the pixels once as one undo step (the
// layer grows when the result leaves it), Cancel puts the layers back.

impl SuePaint {
    /// Ends the transform: keeps it as one undo step for every layer it
    /// changed (the selection moves with it), or puts the layers back.
    pub(crate) fn finish_transform(&mut self, cx: &mut AppletContext<'_>, keep: bool) {
        let Some(session) = self.transform.take() else {
            return;
        };
        self.gesture = None;
        let keep_original = self.transform_prefs.keep_original;
        let interpolation = self.transform_prefs.interpolation;
        let label = if session.mesh.is_some() {
            tr!("mesh-transformation")
        } else {
            self.transform_label(session.free)
        };
        let quad = session.quad();
        if !keep {
            for part in &session.parts {
                if let Some(bytes) = doc::raster_mut(&mut cx.world.arena, part.layer)
                    .and_then(RasterTile2D::bytes_mut)
                    .filter(|bytes| bytes.len() == part.before.len())
                {
                    bytes.copy_from_slice(&part.before);
                }
            }
            if let Some(doc) = self.docs.get_mut(self.active) {
                doc.compositor
                    .refresh(&cx.world.arena, [0, 0, u32::MAX, u32::MAX]);
            }
            return;
        }
        crate::launchers::one_step(cx, label.clone(), |cx| {
            for index in 0..session.parts.len() {
                // Past the layer's edges (the canvas's, for most layers):
                // the layer grows to keep all of it, as Clip Studio Paint
                // keeps what is moved off the canvas, so moving it back
                // brings it back.
                if session.mesh.is_none()
                    && Self::grow_for_transform(
                        cx,
                        &session,
                        index,
                        &quad,
                        (keep_original, interpolation),
                        &label,
                    )
                {
                    continue;
                }
                let part = &session.parts[index];
                let after = session.render(index, keep_original, interpolation);
                if let Some(bytes) = doc::raster_mut(&mut cx.world.arena, part.layer)
                    .and_then(RasterTile2D::bytes_mut)
                    .filter(|bytes| bytes.len() == after.len())
                {
                    bytes.copy_from_slice(&after);
                }
                if let Some(patch) =
                    doc::diff_patch(&part.before, &after, part.size[0], part.size[1])
                {
                    cx.record(ArenaEdit(sue_core::txn::RasterEdit::new(
                        part.layer,
                        label.clone(),
                        vec![patch],
                    )));
                }
            }
        });
        if let Some(doc) = self.docs.get_mut(self.active) {
            doc.compositor
                .refresh(&cx.world.arena, [0, 0, u32::MAX, u32::MAX]);
        }
        if session.selected
            && session.mesh.is_none()
            && let Some(doc) = self.doc_mut()
            && let Some(old) = doc.selection.as_ref()
        {
            let [width, height] = old.size();
            let mut moved = crate::select::Selection::new(width, height);
            moved.polygon(&quad, crate::select::Op::Replace);
            doc.set_selection(Some(moved));
        }
    }

    /// Keeps the transform of part `index` when it reaches past the
    /// layer's edges: the layer grows to hold all of it and moves by as
    /// much. `false` (nothing done) when the result fits the layer.
    fn grow_for_transform(
        cx: &mut AppletContext<'_>,
        session: &TransformSession,
        index: usize,
        quad: &Quad,
        (keep_original, interpolation): (bool, Interpolation),
        label: &str,
    ) -> bool {
        let part = &session.parts[index];
        let [width, height] = part.size;
        let [ox, oy] = part.offset.map(|value| value as f32);
        // Where this part's corners land, in the layer's pixels.
        let [bx0, by0, _, _] = session.rect;
        let [bw, bh] = session.box_size().map(|value| value.max(1.0));
        let [px0, py0, px1, py1] = part.picture_rect();
        let uv = |x: f32, y: f32| [(x - bx0) / bw, (y - by0) / bh];
        let local: Quad = [uv(px0, py0), uv(px1, py0), uv(px1, py1), uv(px0, py1)].map(|at| {
            let [x, y] = on_quad(quad, at);
            [x - ox, y - oy]
        });
        let (mut low, mut high) = ([0.0_f32, 0.0], [width as f32, height as f32]);
        for [x, y] in local {
            low = [low[0].min(x), low[1].min(y)];
            high = [high[0].max(x), high[1].max(y)];
        }
        let low = low.map(|value| value.floor() as i64);
        let high = high.map(|value| value.ceil() as i64);
        if low == [0, 0] && high == [i64::from(width), i64::from(height)] {
            return false;
        }
        let (grown_width, grown_height) = ((high[0] - low[0]) as u32, (high[1] - low[1]) as u32);
        if grown_width > 16_384 || grown_height > 16_384 {
            return false;
        }
        // What stays of the layer, placed in the grown one.
        let mut base = vec![0_u8; grown_width as usize * grown_height as usize * 4];
        let (dx, dy) = ((-low[0]) as usize, (-low[1]) as usize);
        let row = width as usize * 4;
        let source = part.base(keep_original);
        for y in 0..height as usize {
            let at = ((y + dy) * grown_width as usize + dx) * 4;
            base[at..at + row].copy_from_slice(&source[y * row..(y + 1) * row]);
        }
        let moved: Quad = local.map(|[x, y]| [x - low[0] as f32, y - low[1] as f32]);
        let after = place_with(
            &base,
            grown_width,
            grown_height,
            &part.piece,
            part.piece_size(),
            &moved,
            interpolation,
        );
        let Ok(grown) = RasterTile2D::from_bytes(
            grown_width,
            grown_height,
            sue_core::PixelFormat::Rgba8,
            after,
        ) else {
            return false;
        };
        // The layer as it was, so the step's undo has it.
        if let Some(bytes) = doc::raster_mut(&mut cx.world.arena, part.layer)
            .and_then(RasterTile2D::bytes_mut)
            .filter(|bytes| bytes.len() == part.before.len())
        {
            bytes.copy_from_slice(&part.before);
        }
        let offset = [part.offset[0] + low[0], part.offset[1] + low[1]];
        let edit = sue_core::txn::Batch::new(label.to_owned())
            .then(sue_core::txn::ReplaceComponent::new(
                part.layer, grown, label,
            ))
            .then(sue_core::txn::SetProperty::new(
                part.layer,
                sue_model::picture::X,
                offset[0],
            ))
            .then(sue_core::txn::SetProperty::new(
                part.layer,
                sue_model::picture::Y,
                offset[1],
            ));
        Self::apply(cx, edit)
    }
}

// ----- Frame grips ---------------------------------------------------------
//
// How a frame with handles is grabbed and dragged. The transform's box
// works this way, and the camera's and the light table's frames reuse it.

/// What a press on a frame with handles grabbed (the camera's, the light
/// table's).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FrameGrip {
    /// Inside, or anywhere that is not a handle: moves it.
    Inside,
    /// A corner, 0 top left, then clockwise: scales it.
    Corner(usize),
    /// The middle of an edge, 0 top, then clockwise: scales it.
    Edge(usize),
    /// The handle on its stalk, or outside it: turns it.
    Turn,
    /// Its centre of rotation (the light table's): moves that centre.
    Centre,
}

/// Where the turning handle of `quad` (screen points) is: from the middle
/// of its top edge, `length` further out from its middle.
#[must_use]
pub(crate) fn stalk_of(quad: &[Pos2; 4], length: f32) -> (Pos2, Pos2) {
    let top = pos2((quad[0].x + quad[1].x) / 2.0, (quad[0].y + quad[1].y) / 2.0);
    let middle = pos2(
        quad.iter().map(|at| at.x).sum::<f32>() / 4.0,
        quad.iter().map(|at| at.y).sum::<f32>() / 4.0,
    );
    let out = (top - middle).normalized();
    let out = if out.x.is_finite() && out.length() > 0.5 {
        out
    } else {
        egui::Vec2::new(0.0, -1.0)
    };
    (top, top + out * length)
}

/// What a press at `pos` grabs of `quad` (screen points), whose turning
/// handle is at `stalk`; a press outside the frame turns it when
/// `outside_turns`, else moves it.
#[must_use]
pub(crate) fn frame_grip(
    quad: &[Pos2; 4],
    stalk: Pos2,
    pos: Pos2,
    outside_turns: bool,
) -> FrameGrip {
    let reach = crate::canvas::marks::GRAB_REACH;
    if stalk.distance(pos) <= reach {
        return FrameGrip::Turn;
    }
    if let Some(corner) = (0..4).find(|&corner| quad[corner].distance(pos) <= reach) {
        return FrameGrip::Corner(corner);
    }
    if let Some(edge) = (0..4).find(|&edge| {
        let (a, b) = (quad[edge], quad[(edge + 1) % 4]);
        pos2((a.x + b.x) / 2.0, (a.y + b.y) / 2.0).distance(pos) <= reach
    }) {
        return FrameGrip::Edge(edge);
    }
    let points = quad.map(|at| [at.x, at.y]);
    if outside_turns && !crate::camera::inside(&points, [pos.x, pos.y]) {
        FrameGrip::Turn
    } else {
        FrameGrip::Inside
    }
}

/// The point `grip` holds on `quad` (picture pixels) and the point it
/// scales about: the opposite corner or edge, or the middle with Alt.
#[must_use]
pub(crate) fn grip_points(
    quad: &Quad,
    grip: FrameGrip,
    from_middle: bool,
) -> Option<([f32; 2], [f32; 2])> {
    let middle = middle(quad);
    let mid = |a: [f32; 2], b: [f32; 2]| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    let (held, across) = match grip {
        FrameGrip::Corner(i) => (quad[i % 4], quad[(i + 2) % 4]),
        FrameGrip::Edge(i) => (
            mid(quad[i % 4], quad[(i + 1) % 4]),
            mid(quad[(i + 2) % 4], quad[(i + 3) % 4]),
        ),
        FrameGrip::Inside | FrameGrip::Turn | FrameGrip::Centre => return None,
    };
    Some((held, if from_middle { middle } else { across }))
}

/// How much a frame scales when the point `held` (picture pixels) is
/// dragged to `to` while `anchor` stays: along the line between them.
#[must_use]
pub(crate) fn scale_ratio(anchor: [f32; 2], held: [f32; 2], to: [f32; 2]) -> f32 {
    let along = [held[0] - anchor[0], held[1] - anchor[1]];
    let length = along[0] * along[0] + along[1] * along[1];
    if length < 1e-6 {
        return 1.0;
    }
    (((to[0] - anchor[0]) * along[0] + (to[1] - anchor[1]) * along[1]) / length).max(0.01)
}

/// A move of `by` kept to the axis it goes along most (Shift).
#[must_use]
pub(crate) fn constrained(by: [f32; 2], shift: bool) -> [f32; 2] {
    if !shift {
        by
    } else if by[0].abs() >= by[1].abs() {
        [by[0], 0.0]
    } else {
        [0.0, by[1]]
    }
}

// ----- Drawing each frame --------------------------------------------------
//
// What the transform shows over the canvas each frame: the ghost, the
// box and its handles or the lattice, the launcher under the box, and
// Enter and Esc. The settings are in `settings`.

impl SuePaint {
    /// The ghost, the box, its handles, the rotation centre or the lattice,
    /// and the Transform launcher under the box; Enter keeps, Esc puts the
    /// layers back. The settings are Tool Property's (`transform_properties`).
    pub(crate) fn transform_ui(
        &mut self,
        ui: &mut Ui,
        viewport: Rect,
        size: [u32; 2],
        cx: &mut AppletContext<'_>,
        theme: &Theme,
    ) {
        let Some(view) = self.docs.get(self.active).map(|doc| doc.view) else {
            return;
        };
        // The GPU preview's textures and hidden pieces, once.
        let zoom = view
            .to_screen(viewport, size, pos2(1.0, 0.0))
            .distance(view.to_screen(viewport, size, pos2(0.0, 0.0)));
        let dragging = self.gesture.is_some();
        let frame_ms = ui.input(|input| input.unstable_dt) * 1000.0;
        if let Some(session) = self.transform.as_mut() {
            session.tune(frame_ms, dragging);
        }
        if dragging {
            // Keep frames coming, so the frame time means something.
            ui.ctx().request_repaint();
        }
        self.prepare_gpu(ui.ctx(), cx, zoom);
        let Some(session) = self.transform.as_ref() else {
            return;
        };
        let screen = |p: [f32; 2]| view.to_screen(viewport, size, pos2(p[0], p[1]));
        let quad = session.quad();
        let corners: Vec<Pos2> = quad.iter().map(|p| screen(*p)).collect();
        let painter = ui.painter().with_clip_rect(viewport);
        // The pieces as a ghost, drawn through the box or the lattice: no
        // pixel work while dragging.
        for index in 0..session.parts.len() {
            if let Some(mesh) = piece_mesh(session, index, &quad, &screen) {
                painter.add(mesh);
            }
        }
        let held = match &self.gesture {
            Some(Gesture::Transform { handle, .. }) => Some(*handle),
            _ => None,
        };
        if let Some(mesh) = &session.mesh {
            let at = |column: usize, row: usize| screen(mesh.to[row * mesh.columns + column]);
            for row in 0..mesh.rows {
                let line: Vec<Pos2> = (0..mesh.columns).map(|column| at(column, row)).collect();
                crate::canvas::marks::guide(&painter, line, false, theme);
            }
            for column in 0..mesh.columns {
                let line: Vec<Pos2> = (0..mesh.rows).map(|row| at(column, row)).collect();
                crate::canvas::marks::guide(&painter, line, false, theme);
            }
            for (index, point) in mesh.to.iter().enumerate() {
                crate::launchers::note_mark(
                    ui.ctx(),
                    &format!("transform.point.{index}"),
                    screen(*point),
                );
                crate::canvas::marks::dot(
                    &painter,
                    screen(*point),
                    held == Some(Handle::Point(index)),
                    theme,
                );
            }
        } else {
            crate::canvas::marks::guide(&painter, corners.clone(), true, theme);
            let rotate_only = session.mode == Mode::Rotate;
            for (index, at) in corners.iter().enumerate() {
                if !rotate_only {
                    crate::canvas::marks::handle(
                        &painter,
                        *at,
                        held == Some(Handle::Corner(index)),
                        theme,
                    );
                }
            }
            if !rotate_only {
                for edge in 0..4 {
                    let (a, b) = (corners[edge], corners[(edge + 1) % 4]);
                    crate::canvas::marks::handle(
                        &painter,
                        pos2((a.x + b.x) / 2.0, (a.y + b.y) / 2.0),
                        held == Some(Handle::Edge(edge)),
                        theme,
                    );
                }
            }
            if !session.mode.frees_corners() {
                crate::canvas::marks::pivot(
                    &painter,
                    screen(session.pivot_point()),
                    held == Some(Handle::Pivot),
                    theme,
                );
            }
        }
        for (corner, at) in corners.iter().enumerate() {
            crate::launchers::note_mark(ui.ctx(), &format!("transform.corner.{corner}"), *at);
        }
        if let Some(session) = self.transform.as_ref() {
            crate::launchers::note_mark(ui.ctx(), "transform.pivot", screen(session.pivot_point()));
        }
        // The Transform launcher, under the box.
        let mut action: Option<BarAction> = None;
        if self.transform_launcher && self.gesture.is_none() {
            let slots = [
                Button::own("transform.reset", Icon::Reset, tr!("reset")),
                Button::own(
                    "transform.flip_h",
                    Icon::FlipHorizontal,
                    tr!("flip-horizontal"),
                ),
                Button::own("transform.flip_v", Icon::FlipVertical, tr!("flip-vertical")),
                Button::own(
                    "transform.left",
                    Icon::RotateLeft,
                    tr!("rotate-90-degrees-left"),
                ),
                Button::own(
                    "transform.right",
                    Icon::RotateRight,
                    tr!("rotate-90-degrees-right"),
                ),
                Button::own("transform.cancel", Icon::Cancel, tr!("cancel")),
                Button::own("transform.ok", Icon::Confirm, tr!("ok")),
            ]
            .map(Slot::Button);
            // A lattice is not flipped or turned whole: Reset, Cancel, OK.
            let slots: Vec<Slot> = if self
                .transform
                .as_ref()
                .is_some_and(|session| session.mesh.is_some())
            {
                [&slots[0], &slots[5], &slots[6]]
                    .into_iter()
                    .cloned()
                    .collect()
            } else {
                slots.to_vec()
            };
            let (clicked, _) = crate::launchers::bar(ui, viewport, &corners, &slots, theme);
            if let Some(session) = self.transform.as_mut() {
                match clicked.as_deref() {
                    Some("launcher.transform.reset") => action = Some(BarAction::Reset),
                    Some("launcher.transform.flip_h") => session.flip(true),
                    Some("launcher.transform.flip_v") => session.flip(false),
                    Some("launcher.transform.left") => session.quarter_turn(false),
                    Some("launcher.transform.right") => session.quarter_turn(true),
                    Some("launcher.transform.cancel") => action = Some(BarAction::Cancel),
                    Some(_) => action = Some(BarAction::Ok),
                    None => {}
                }
            }
        }
        let (enter, escape) = ui.input(|input| {
            (
                input.key_pressed(Key::Enter),
                input.key_pressed(Key::Escape),
            )
        });
        let typing = ui.ctx().text_edit_focused();
        if enter && !typing {
            action = Some(BarAction::Ok);
        } else if escape && !typing {
            action = Some(BarAction::Cancel);
        }
        // OK or Cancel pressed in Tool Property.
        match self
            .transform
            .as_mut()
            .and_then(|session| session.asked.take())
        {
            Some(true) => action = Some(BarAction::Ok),
            Some(false) => action = Some(BarAction::Cancel),
            None => {}
        }
        match action {
            Some(BarAction::Reset) => {
                if let Some(session) = self.transform.as_mut() {
                    session.reset();
                }
                self.transform_preview(cx);
            }
            Some(BarAction::Cancel) => self.finish_transform(cx, false),
            Some(BarAction::Ok) => self.finish_transform(cx, true),
            None => self.transform_preview(cx),
        }
    }
}

/// A small muted name before the control it names, on a bar.
pub(crate) fn caption(ui: &mut Ui, text: &str, theme: &Theme) {
    ui.label(
        egui::RichText::new(text)
            .font(theme.text_font(sue_wm::ui::TextRole::Caption))
            .color(theme.text_muted()),
    );
}

// ----- Tests -----------------------------------------------------------------

#[cfg(test)]
mod tests {
    /// The maths and the pixel work: quads, drags, the lattice, lifting,
    /// placing and sampling.
    mod engine {
        use super::super::*;
        use crate::select::Selection;

        fn close(a: [f32; 2], b: [f32; 2]) -> bool {
            (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3
        }

        #[test]
        fn quads_map_the_square_corner_to_corner() {
            let quad: Quad = [[10.0, 10.0], [50.0, 0.0], [60.0, 60.0], [0.0, 40.0]];
            for (corner, uv) in [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]
                .iter()
                .enumerate()
            {
                assert!(close(on_quad(&quad, *uv), quad[corner]), "corner {corner}");
            }
            // A turned rectangle is a parallelogram, mapped affinely.
            let turned = rotated(
                [50.0, 50.0],
                40.0,
                20.0,
                [1.0, 1.0],
                std::f32::consts::FRAC_PI_2,
            );
            assert!(close(turned[0], [60.0, 30.0]));
            assert!(close(on_quad(&turned, [0.5, 0.5]), [50.0, 50.0]));
        }

        #[test]
        fn a_lifted_piece_scales_into_its_new_place() {
            let (width, height) = (40, 40);
            let mut pixels = vec![0; (width * height * 4) as usize];
            for y in 10..20 {
                for x in 10..20 {
                    pixels[((y * width + x) * 4) as usize..][..4]
                        .copy_from_slice(&[200, 30, 30, 255]);
                }
            }
            let (rect, piece, rest) = lift(&pixels, width, height, None).unwrap();
            assert_eq!(rect, [10, 10, 20, 20]);
            assert!(
                rest.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 0),
                "lifted off"
            );
            // Twice as big, from 5 to 25.
            let quad = rotated([15.0, 15.0], 10.0, 10.0, [2.0, 2.0], 0.0);
            let out = place(&rest, width, height, &piece, [10, 10], &quad);
            let alpha = |x: u32, y: u32| out[((y * width + x) * 4 + 3) as usize];
            assert_eq!(alpha(6, 6), 255);
            assert_eq!(alpha(23, 23), 255);
            assert_eq!(alpha(3, 3), 0);
            assert_eq!(
                &out[((15 * width + 15) * 4) as usize..][..3],
                &[200, 30, 30]
            );
            // With a selection only the selected part lifts.
            let mut selection = Selection::new(width, height);
            selection.rect([10, 10, 15, 20], crate::select::Op::Replace);
            let (rect, _, rest) = lift(&pixels, width, height, Some(&selection)).unwrap();
            assert_eq!(rect, [10, 10, 15, 20]);
            assert_eq!(
                rest[((12 * width + 17) * 4 + 3) as usize],
                255,
                "the rest stays"
            );
            assert!(lift(&[0; 64], 4, 4, None).is_none(), "nothing to lift");
        }

        fn near(a: [f32; 2], b: [f32; 2]) -> bool {
            (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3
        }

        const BOX: Quad = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];

        #[test]
        fn transform_modes_are_data_with_stable_names() {
            assert_eq!(Mode::ALL.len(), 7);
            for mode in Mode::ALL {
                assert_eq!(Mode::from_id(mode.id()), Some(mode));
                assert!(!mode.label().is_empty());
            }
            assert!(Mode::Free.frees_corners() && !Mode::ScaleRotate.frees_corners());
        }

        #[test]
        fn each_mode_drags_a_corner_its_own_way() {
            let pivot = middle(&BOX);
            assert_eq!(pivot, [5.0, 5.0]);
            // Free and Distort: that corner alone.
            let free = drag_corner(&BOX, Mode::Free, 2, [14.0, 12.0], pivot, false);
            assert_eq!(free[2], [14.0, 12.0]);
            assert_eq!(&free[..2], &BOX[..2]);
            // Scale about the far corner, freely or keeping the shape.
            let scaled = drag_corner(&BOX, Mode::Scale, 2, [20.0, 15.0], BOX[0], false);
            assert!(near(scaled[2], [20.0, 15.0]) && near(scaled[0], [0.0, 0.0]));
            let kept = drag_corner(&BOX, Mode::Scale, 2, [20.0, 15.0], BOX[0], true);
            assert!(near(kept[2], [20.0, 20.0]), "{kept:?}");
            // Rotate: a quarter turn of a corner turns the box about the pivot.
            let turned_box = drag_corner(&BOX, Mode::Rotate, 1, [10.0, 10.0], pivot, false);
            assert!(near(turned_box[0], [10.0, 0.0]), "{turned_box:?}");
            // Skew: the top edge slides along itself.
            let skewed = drag_corner(&BOX, Mode::Skew, 0, [3.0, 4.0], pivot, false);
            assert!(near(skewed[0], [3.0, 0.0]) && near(skewed[1], [13.0, 0.0]));
            assert_eq!(&skewed[2..], &BOX[2..]);
            // Perspective: the corner and the one across its edge mirror.
            let perspective = drag_corner(&BOX, Mode::Perspective, 0, [2.0, 0.0], pivot, false);
            assert!(near(perspective[0], [2.0, 0.0]) && near(perspective[1], [8.0, 0.0]));
        }

        #[test]
        fn a_turned_piece_keeps_its_edge_and_stays_inside_its_quad() {
            let (width, height) = (24, 24);
            let piece = vec![255_u8; 6 * 6 * 4];
            let rest = vec![0_u8; (width * height * 4) as usize];
            let quad = rotated([12.0, 12.0], 6.0, 6.0, [2.0, 2.0], 0.5);
            let out = place(&rest, width, height, &piece, [6, 6], &quad);
            let alpha = |x: u32, y: u32| out[((y * width + x) * 4 + 3) as usize];
            assert_eq!(alpha(12, 12), 255);
            assert_eq!(alpha(0, 0), 0);
            assert_eq!(alpha(23, 0), 0);
        }

        #[test]
        fn the_rotation_centre_can_be_moved() {
            // Turned about its middle, the middle stays; about a corner, the
            // corner stays and the middle goes round it.
            let about_middle = turned(&BOX, [5.0, 5.0], std::f32::consts::FRAC_PI_2);
            assert!(near(middle(&about_middle), [5.0, 5.0]));
            let about_corner = turned(&BOX, [0.0, 0.0], std::f32::consts::FRAC_PI_2);
            assert!(near(about_corner[0], [0.0, 0.0]));
            assert!(near(middle(&about_corner), [-5.0, 5.0]));
            // A drag snapped to 45 degree steps.
            let step = std::f32::consts::FRAC_PI_4;
            let angle = drag_angle([0.0, 0.0], [10.0, 0.0], [10.0, 6.0], step);
            assert!((angle - step).abs() < 1e-5);
            let free = drag_angle([0.0, 0.0], [10.0, 0.0], [10.0, 6.0], 0.0);
            assert!((free - 0.540_42).abs() < 1e-4);
        }

        #[test]
        fn a_lattice_of_any_grid_bends_the_piece() {
            // An 8 by 8 square in a 32 by 32 picture.
            let (width, height) = (32_u32, 32_u32);
            let mut source = vec![0_u8; (width * height * 4) as usize];
            for y in 8..16 {
                for x in 8..16 {
                    source[((y * width + x) * 4) as usize..][..4].copy_from_slice(&[0, 0, 0, 255]);
                }
            }
            let mut lattice = Lattice::over([0.0, 0.0, 32.0, 32.0], 5, 3);
            assert_eq!((lattice.columns, lattice.rows), (5, 3));
            assert_eq!(lattice.from.len(), 15);
            assert_eq!(lattice.from[4], [32.0, 0.0]);
            assert_eq!(lattice.apply(&source, width, height), source, "untouched");
            assert_eq!(
                Lattice::over([0.0, 0.0, 1.0, 1.0], 1, 99).columns,
                2,
                "clamped"
            );
            // Every point moved right by 8: the whole piece moves.
            for row in 0..3 {
                for column in 0..5 {
                    let [x, y] = lattice.from[row * 5 + column];
                    assert!(lattice.drag(column, row, [x + 8.0, y]));
                }
            }
            assert!(!lattice.drag(5, 0, [0.0, 0.0]));
            let moved = lattice.apply(&source, width, height);
            let alpha = |pixels: &[u8], x: u32, y: u32| pixels[((y * width + x) * 4 + 3) as usize];
            assert_eq!(alpha(&moved, 20, 12), 255);
            assert_eq!(alpha(&moved, 10, 12), 0);
            // One middle point dragged bends the piece near it only.
            let mut bend = Lattice::over([0.0, 0.0, 32.0, 32.0], 5, 3);
            bend.drag(1, 1, [8.0, 22.0]);
            let bent = bend.apply(&source, width, height);
            assert_ne!(bent, source);
            assert_eq!(alpha(&source, 12, 17), 0);
            assert_eq!(alpha(&bent, 12, 17), 255, "the bottom edge came down");
            assert_eq!(alpha(&bent, 12, 10), 255, "the top stays");
        }

        #[test]
        fn each_interpolation_samples_its_own_way() {
            // A 2 by 2 checker of black and white, scaled up eight times.
            let mut piece = vec![0_u8; 16];
            for (index, value) in [0_u8, 255, 255, 0].into_iter().enumerate() {
                piece[index * 4..index * 4 + 4].copy_from_slice(&[value, value, value, 255]);
            }
            let (width, height) = (16, 16);
            let rest = vec![0_u8; (width * height * 4) as usize];
            let quad = rotated([8.0, 8.0], 2.0, 2.0, [8.0, 8.0], 0.0);
            let shades = |interpolation: Interpolation| {
                let out = place_with(&rest, width, height, &piece, [2, 2], &quad, interpolation);
                let mut seen: Vec<u8> = (0..width * height)
                    .map(|index| out[(index * 4) as usize])
                    .collect();
                seen.sort_unstable();
                seen.dedup();
                seen
            };
            // Hard edges: only the two colors there were.
            assert_eq!(shades(Interpolation::Nearest), vec![0, 255]);
            // Smooth and bicubic blend between them.
            assert!(shades(Interpolation::Smooth).len() > 4);
            assert!(shades(Interpolation::Bicubic).len() > 4);
            // Bicubic keeps more contrast near a pixel's middle than bilinear.
            let at = |interpolation: Interpolation| {
                let out = place_with(&rest, width, height, &piece, [2, 2], &quad, interpolation);
                out[((5 * width + 5) * 4) as usize]
            };
            assert!(at(Interpolation::Bicubic) <= at(Interpolation::Smooth));
            for choice in Interpolation::ALL {
                assert_eq!(Interpolation::of_id(choice.id()), Some(choice));
            }
        }
    }

    /// The box, its handles, the modes, the lattice and `over`.
    mod ui {
        use super::super::over;
        use super::super::*;
        use crate::studio::{Gesture, SuePaint};
        use crate::transform_ui::{Lattice, Mode, Quad};
        use egui::{Modifiers, pos2};

        fn session(mode: Mode) -> TransformSession {
            let mut session = TransformSession {
                parts: Vec::new(),
                rect: [10.0, 10.0, 30.0, 20.0],
                mode,
                free: false,
                center: [0.0; 2],
                scale: [1.0, 1.0],
                angle: 0.0,
                corners: [[0.0; 2]; 4],
                pivot: Pivot::Middle,
                pivot_at: [20.0, 15.0],
                mesh: None,
                shown: None,
                selected: false,
                asked: None,
                prepared: None,
                cache: Vec::new(),
                lod: 0,
                quality: 0,
                cost: TARGET_MS,
                calm: 0,
                alone: Vec::new(),
            };
            session.reset();
            session
        }

        fn grab(paint: &mut SuePaint, handle: Handle, start: [f32; 2]) {
            let session = paint.transform.as_ref().unwrap();
            paint.gesture = Some(Gesture::Transform {
                handle,
                start,
                quad: session.quad(),
                center: session.center,
                scale: session.scale,
                angle: session.angle,
                grab: match handle {
                    Handle::Point(index) => session.mesh.as_ref().unwrap().to[index],
                    _ => session.pivot_point(),
                },
                points: session.points().unwrap_or_default(),
            });
        }

        fn close(a: [f32; 2], b: [f32; 2]) -> bool {
            (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3
        }

        #[test]
        fn handles_scale_stretch_turn_and_bend_the_box() {
            let mut paint = SuePaint {
                transform: Some(session(Mode::ScaleRotate)),
                ..SuePaint::default()
            };
            // The bottom right corner out to twice the size: the top left stays.
            grab(&mut paint, Handle::Corner(2), [30.0, 20.0]);
            paint.transform_drag([50.0, 30.0], Modifiers::NONE);
            let quad = paint.transform.as_ref().unwrap().quad();
            assert!(close(quad[0], [10.0, 10.0]) && close(quad[2], [50.0, 30.0]));
            // With Shift, the aspect is free.
            paint.transform = Some(session(Mode::ScaleRotate));
            grab(&mut paint, Handle::Corner(2), [30.0, 20.0]);
            paint.transform_drag([50.0, 20.0], Modifiers::SHIFT);
            assert_eq!(paint.transform.as_ref().unwrap().scale, [2.0, 1.0]);
            // With Keep aspect ratio off, a plain drag is free and Shift keeps.
            paint.transform_prefs.keep_aspect = false;
            paint.transform = Some(session(Mode::ScaleRotate));
            grab(&mut paint, Handle::Corner(2), [30.0, 20.0]);
            paint.transform_drag([50.0, 20.0], Modifiers::NONE);
            assert_eq!(paint.transform.as_ref().unwrap().scale, [2.0, 1.0]);
            paint.transform_prefs.keep_aspect = true;
            // Outside the box turns it around its middle.
            paint.transform = Some(session(Mode::ScaleRotate));
            grab(&mut paint, Handle::Rotate, [40.0, 15.0]);
            paint.transform_drag([20.0, 35.0], Modifiers::NONE);
            let angle = paint.transform.as_ref().unwrap().angle;
            assert!(
                (angle - std::f32::consts::FRAC_PI_2).abs() < 1e-3,
                "{angle}"
            );
            // The launcher's flips mirror the box; a quarter turn turns it.
            let mut flipped = session(Mode::ScaleRotate);
            flipped.flip(true);
            assert!(
                (flipped.quad()[0][0] - 30.0).abs() < 1e-3,
                "the left edge went right"
            );
            flipped.flip(true);
            assert_eq!(flipped.scale, [1.0, 1.0]);
            let mut turned = session(Mode::ScaleRotate);
            turned.quarter_turn(true);
            assert!((turned.angle - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
            let mut free = session(Mode::Free);
            free.flip(false);
            assert!(
                (free.corners[0][1] - 20.0).abs() < 1e-3,
                "the top went down"
            );
            // Free Transform moves one corner alone.
            paint.transform = Some(session(Mode::Free));
            grab(&mut paint, Handle::Corner(1), [30.0, 10.0]);
            paint.transform_drag([40.0, 0.0], Modifiers::NONE);
            let quad = paint.transform.as_ref().unwrap().quad();
            assert_eq!(quad[1], [40.0, 0.0]);
            assert_eq!(quad[0], [10.0, 10.0]);
        }

        #[test]
        fn ctrl_on_a_corner_distorts_in_scale_rotate() {
            let mut paint = SuePaint {
                transform: Some(session(Mode::ScaleRotate)),
                ..SuePaint::default()
            };
            grab(&mut paint, Handle::Corner(2), [30.0, 20.0]);
            paint.transform_drag([36.0, 28.0], Modifiers::COMMAND);
            let distorted = paint.transform.as_ref().unwrap();
            assert!(distorted.free, "the corners are free now");
            let quad = distorted.quad();
            assert_eq!(quad[2], [36.0, 28.0]);
            assert_eq!(quad[0], [10.0, 10.0]);
            assert_eq!(quad[1], [30.0, 10.0]);
        }

        #[test]
        fn the_rotation_centre_moves_and_the_box_turns_round_it() {
            let mut paint = SuePaint {
                transform: Some(session(Mode::ScaleRotate)),
                ..SuePaint::default()
            };
            // Its middle at first; dragged onto the top left corner.
            assert_eq!(
                paint.transform.as_ref().unwrap().pivot_point(),
                [20.0, 15.0]
            );
            grab(&mut paint, Handle::Pivot, [20.0, 15.0]);
            paint.transform_drag([10.0, 10.0], Modifiers::NONE);
            let moved = paint.transform.as_ref().unwrap();
            assert_eq!(moved.pivot, Pivot::Free);
            assert_eq!(moved.pivot_point(), [10.0, 10.0]);
            // A quarter turn about it keeps that corner where it is.
            grab(&mut paint, Handle::Rotate, [30.0, 10.0]);
            paint.transform_drag([10.0, 30.0], Modifiers::NONE);
            let quad = paint.transform.as_ref().unwrap().quad();
            assert!(close(quad[0], [10.0, 10.0]), "{quad:?}");
            assert!(close(quad[1], [10.0, 30.0]), "{quad:?}");
            // A named point of the box: the bottom right corner.
            let mut corner = session(Mode::ScaleRotate);
            corner.pivot = Pivot::Point(2, 2);
            assert!(close(corner.pivot_point(), [30.0, 20.0]));
            corner.quarter_turn(true);
            assert!(close(corner.quad()[2], [30.0, 20.0]), "{:?}", corner.quad());
            // Shift turns in steps of 15 degrees.
            paint.transform = Some(session(Mode::ScaleRotate));
            grab(&mut paint, Handle::Rotate, [40.0, 15.0]);
            paint.transform_drag([40.0, 20.0], Modifiers::SHIFT);
            let angle = paint.transform.as_ref().unwrap().angle;
            assert!(
                (angle.to_degrees() - 15.0).abs() < 1e-3,
                "{}",
                angle.to_degrees()
            );
        }

        #[test]
        fn a_dragged_centre_moves_with_a_distorted_box() {
            let mut paint = SuePaint {
                transform: Some(session(Mode::ScaleRotate)),
                ..SuePaint::default()
            };
            grab(&mut paint, Handle::Pivot, [20.0, 15.0]);
            paint.transform_drag([12.0, 12.0], Modifiers::NONE);
            grab(&mut paint, Handle::Corner(2), [30.0, 20.0]);
            paint.transform_drag([36.0, 28.0], Modifiers::COMMAND);
            assert!(paint.transform.as_ref().unwrap().free);
            // Moved whole by (5, 3): the centre goes along.
            grab(&mut paint, Handle::Move, [20.0, 15.0]);
            paint.transform_drag([25.0, 18.0], Modifiers::NONE);
            let moved = paint.transform.as_ref().unwrap();
            assert!(
                close(moved.pivot_point(), [17.0, 15.0]),
                "{:?}",
                moved.pivot_point()
            );
            assert!(close(moved.quad()[0], [15.0, 13.0]), "{:?}", moved.quad());
        }

        #[test]
        fn each_mode_drags_its_corner_its_own_way() {
            let mut paint = SuePaint {
                transform: Some(session(Mode::Skew)),
                ..SuePaint::default()
            };
            // Skew: the top edge slides along itself.
            grab(&mut paint, Handle::Corner(0), [10.0, 10.0]);
            paint.transform_drag([14.0, 13.0], Modifiers::NONE);
            let quad = paint.transform.as_ref().unwrap().quad();
            assert!(
                close(quad[0], [14.0, 10.0]) && close(quad[1], [34.0, 10.0]),
                "{quad:?}"
            );
            // Perspective: the corners of the top edge move apart.
            paint.transform = Some(session(Mode::Perspective));
            grab(&mut paint, Handle::Corner(0), [10.0, 10.0]);
            paint.transform_drag([6.0, 10.0], Modifiers::NONE);
            let quad = paint.transform.as_ref().unwrap().quad();
            assert!(
                close(quad[0], [6.0, 10.0]) && close(quad[1], [34.0, 10.0]),
                "{quad:?}"
            );
            // Rotate: a corner turns the box about its middle.
            paint.transform = Some(session(Mode::Rotate));
            grab(&mut paint, Handle::Corner(1), [30.0, 10.0]);
            paint.transform_drag([30.0, 20.0], Modifiers::NONE);
            assert!(paint.transform.as_ref().unwrap().angle.abs() > 0.1);
            // Mode names come from the commands.
            assert_eq!(mode_of("edit.transform.skew"), Mode::Skew);
            assert_eq!(mode_of("edit.transform.scale"), Mode::ScaleRotate);
        }

        #[test]
        fn a_mesh_of_any_grid_moves_point_by_point() {
            let mut mesh = session(Mode::ScaleRotate);
            mesh.mesh = Some(Lattice::over(mesh.rect, 5, 3));
            let mut paint = SuePaint {
                transform: Some(mesh),
                ..SuePaint::default()
            };
            assert_eq!(
                paint.transform.as_ref().unwrap().points().unwrap().len(),
                15
            );
            grab(&mut paint, Handle::Point(7), [20.0, 15.0]);
            paint.transform_drag([22.0, 19.0], Modifiers::NONE);
            let points = paint.transform.as_ref().unwrap().points().unwrap();
            assert_eq!(points[7], [22.0, 19.0]);
            assert_eq!(points[0], [10.0, 10.0]);
            // Inside, away from the points, moves them all.
            grab(&mut paint, Handle::Move, [12.0, 12.0]);
            paint.transform_drag([13.0, 12.0], Modifiers::NONE);
            let moved = paint.transform.as_ref().unwrap().points().unwrap();
            assert_eq!(moved[0], [11.0, 10.0]);
            paint.transform.as_mut().unwrap().reset();
            assert_eq!(
                paint.transform.as_ref().unwrap().points().unwrap()[7],
                [20.0, 15.0]
            );
        }

        #[test]
        fn frames_are_grabbed_by_their_handles_and_scale_about_the_other_side() {
            let quad = [
                pos2(0.0, 0.0),
                pos2(100.0, 0.0),
                pos2(100.0, 50.0),
                pos2(0.0, 50.0),
            ];
            let (from, stalk) = stalk_of(&quad, 30.0);
            assert_eq!(from, pos2(50.0, 0.0));
            assert!((stalk.y + 30.0).abs() < 1e-3, "up from the top: {stalk:?}");
            assert_eq!(frame_grip(&quad, stalk, stalk, false), FrameGrip::Turn);
            assert_eq!(
                frame_grip(&quad, stalk, pos2(99.0, 49.0), false),
                FrameGrip::Corner(2)
            );
            assert_eq!(
                frame_grip(&quad, stalk, pos2(100.0, 26.0), false),
                FrameGrip::Edge(1)
            );
            assert_eq!(
                frame_grip(&quad, stalk, pos2(30.0, 30.0), true),
                FrameGrip::Inside
            );
            assert_eq!(
                frame_grip(&quad, stalk, pos2(300.0, 30.0), true),
                FrameGrip::Turn
            );
            assert_eq!(
                frame_grip(&quad, stalk, pos2(300.0, 30.0), false),
                FrameGrip::Inside
            );
            let box_: Quad = [[0.0, 0.0], [100.0, 0.0], [100.0, 50.0], [0.0, 50.0]];
            let (held, anchor) = grip_points(&box_, FrameGrip::Corner(2), false).unwrap();
            assert_eq!((held, anchor), ([100.0, 50.0], [0.0, 0.0]));
            assert!((scale_ratio(anchor, held, [200.0, 100.0]) - 2.0).abs() < 1e-5);
            let (_, middle) = grip_points(&box_, FrameGrip::Edge(1), true).unwrap();
            assert_eq!(middle, [50.0, 25.0]);
            assert_eq!(constrained([5.0, 2.0], true), [5.0, 0.0]);
            assert_eq!(constrained([1.0, -3.0], true), [0.0, -3.0]);
            assert_eq!(constrained([1.0, -3.0], false), [1.0, -3.0]);
        }

        #[test]
        fn laying_over_mixes_straight_alpha() {
            let under = [0, 0, 255, 255, 0, 0, 0, 0];
            let top = [255, 0, 0, 255, 255, 0, 0, 0];
            assert_eq!(over(&under, &top), [255, 0, 0, 255, 0, 0, 0, 0]);
            let half = [255, 0, 0, 128, 0, 0, 0, 0];
            let mixed = over(&under, &half);
            assert_eq!(mixed[3], 255);
            assert!(mixed[0] > 120 && mixed[2] > 120);
        }
    }
}
