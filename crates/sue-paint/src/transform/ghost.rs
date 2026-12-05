//! The ghost drawn while a box is dragged: the pieces as textures at a
//! resolution the zoom and the frame time allow, and the mesh through the
//! box that shows them. No pixel work while dragging.

use crate::doc;
use egui::{Pos2, pos2};
use sue_core::RasterTile2D;
use sue_wm::AppletContext;
use crate::studio::SuePaint;
use crate::transform::{self, Quad};
use super::*;

/// One texture for `piece` (`width` by `height`, straight RGBA8) halved
/// `lod` times, with a clear pixel all round it: a mesh that reaches past
/// the piece (a lattice dragged out) then shows nothing there.
pub(super) fn piece_texture(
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
pub(super) fn piece_mesh(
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
            let at = transform::on_quad(quad, [(x - bx0) / bw, (y - by0) / bh]);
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
pub(super) fn scale_to_lod(scale: f32, most: u32) -> u32 {
    if scale >= 1.0 || scale <= 0.0 {
        0
    } else {
        ((1.0 / scale).log2().floor() as u32).min(most)
    }
}

/// `piece` (straight RGBA8, `width` by `height`) shrunk to `1 / 2^lod`
/// by averaging over premultiplied colour, so clear pixels add no tint.
pub(super) fn shrunk(piece: &[u8], width: u32, height: u32, lod: u32) -> ([usize; 2], Vec<u8>) {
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
    pub(super) fn prepare_gpu(&mut self, ctx: &egui::Context, cx: &mut AppletContext<'_>, zoom: f32) {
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
            let options = if sampling == transform::Interpolation::Nearest {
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
