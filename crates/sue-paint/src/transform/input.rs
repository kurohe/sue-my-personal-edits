//! Pointer input on the box: which handle a press grabbed
//! (`transform_press`), a drag of a given handle starting (`begin_drag`),
//! and the drag itself (`transform_drag`).

use egui::{Modifiers, Pos2, Rect, pos2};
use crate::studio::{Gesture, SuePaint};
use crate::transform::{self, Mode};
use crate::view::View;
use super::session::turn;
use super::*;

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
                let by = transform::drag_angle(grab, start, p, step);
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
                    let pivot = transform::middle(&quad);
                    corners = transform::drag_corner(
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
                let by = transform::drag_angle(grab, start, p, step);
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
