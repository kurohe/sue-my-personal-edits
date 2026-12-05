//! The pixel work: lifting a piece off a layer, and placing it on a quad.
//! The only code that writes transformed pixels.

use crate::select::Selection;
use super::quad::{Quad, apply, invert, middle, square_to_quad};
use super::sample::Interpolation;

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
    let (mu, mv) = (1.0 / f64::from(size[0].max(1)), 1.0 / f64::from(size[1].max(1)));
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
                    let mixed =
                        f32::from(source[channel]) * a + f32::from(row[at + channel]) * under * (1.0 - a);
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
