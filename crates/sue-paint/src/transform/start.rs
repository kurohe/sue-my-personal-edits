//! Beginning a transform: which layers it takes, and their pixels lifted
//! off (the one place the layers' pixels are read).

use crate::doc;
use sue_wm::AppletContext;
use crate::studio::SuePaint;
use crate::transform::{self, Lattice, Mode};
use super::*;

impl SuePaint {
    /// The layers a transform changes: the current layer, or the raster
    /// layers of the current folder, and those of the layers picked with
    /// it (Ctrl+click in the Layer palette). A layer that cannot be drawn
    /// on (locked, hidden, vector, text) is left as it is.
    pub(super) fn transform_targets(&self, cx: &AppletContext<'_>) -> Result<Vec<doc::LayerInfo>, String> {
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
            let Some((rect, piece, rest)) =
                transform::lift(&before, size[0], size[1], shifted.as_ref())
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
