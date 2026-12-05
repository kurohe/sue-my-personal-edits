//! A transform in progress: the box (`quad`), flips and turns, reset, how
//! the ghost keeps up (`tune`), and the pixels the box puts (`render`).

use crate::transform::{self, Lattice, Quad};
use super::*;

impl TransformSession {
    pub(super) fn box_size(&self) -> [f32; 2] {
        [self.rect[2] - self.rect[0], self.rect[3] - self.rect[1]]
    }

    /// The box as it stands, in picture pixels.
    pub(crate) fn quad(&self) -> Quad {
        if self.free {
            self.corners
        } else {
            let [w, h] = self.box_size();
            transform::rotated(self.center, w, h, self.scale, self.angle)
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
            let middle = transform::middle(&self.corners);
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
    pub(super) fn turn_about(&mut self, pivot: [f32; 2], by: f32, center: [f32; 2], angle: f32, quad: Quad) {
        if self.free {
            self.corners = transform::turned(&quad, pivot, by);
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
    pub(super) fn tune(&mut self, frame_ms: f32, dragging: bool) {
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
    pub(super) fn points(&self) -> Option<Vec<[f32; 2]>> {
        self.mesh.as_ref().map(|mesh| mesh.to.clone())
    }

    /// The pixels of part `index` as the box puts them, sampled as
    /// `interpolation` says.
    pub(super) fn render(
        &self,
        index: usize,
        keep_original: bool,
        interpolation: transform::Interpolation,
    ) -> Vec<u8> {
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
        transform::place_with(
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
    pub(super) fn local_quad(&self, index: usize) -> Quad {
        let part = &self.parts[index];
        let quad = self.quad();
        let [bx0, by0, _, _] = self.rect;
        let [bw, bh] = self.box_size().map(|value| value.max(1.0));
        let [px0, py0, px1, py1] = part.picture_rect();
        let uv = |x: f32, y: f32| [(x - bx0) / bw, (y - by0) / bh];
        let [ox, oy] = part.offset.map(|value| value as f32);
        [uv(px0, py0), uv(px1, py0), uv(px1, py1), uv(px0, py1)].map(|at| {
            let [x, y] = transform::on_quad(&quad, at);
            [x - ox, y - oy]
        })
    }
}

/// `top` (straight RGBA8) laid over `under`, the same size.
pub(super) fn over(under: &[u8], top: &[u8]) -> Vec<u8> {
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
pub(super) fn turn([x, y]: [f32; 2], angle: f32) -> [f32; 2] {
    let (sin, cos) = angle.sin_cos();
    [x * cos - y * sin, x * sin + y * cos]
}
