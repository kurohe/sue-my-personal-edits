//! Quads (four corners) and the projective mapping, a homography, between
//! the unit square and one: where a point of the piece lands in the box.

/// A quad's corners: top left, top right, bottom right, bottom left.
pub type Quad = [[f32; 2]; 4];

/// A 3 by 3 matrix, row by row.
pub(super) type Matrix = [f64; 9];

/// The homography from the unit square to `quad` (Heckbert's square to
/// quad): corner 0 at (0, 0), 1 at (1, 0), 2 at (1, 1), 3 at (0, 1).
#[must_use]
pub(super) fn square_to_quad(quad: &Quad) -> Matrix {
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
pub(super) fn invert(m: &Matrix) -> Option<Matrix> {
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
pub(super) fn apply(m: &Matrix, [x, y]: [f64; 2]) -> [f64; 2] {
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
