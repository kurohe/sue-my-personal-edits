//! The transform modes (Scale/Rotate, Free, Scale, Rotate, Skew, Distort,
//! Perspective) and how a drag of a corner or of the turn moves the box
//! in each.

use super::quad::{Quad, turned};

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
