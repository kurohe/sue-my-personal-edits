//! How a frame with handles is grabbed and dragged. The transform's box
//! works this way, and the camera's and the light table's frames reuse it.

use egui::{Pos2, Vec2, pos2};
use crate::transform::{self, Quad};
use super::*;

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
    let middle = transform::middle(quad);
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
