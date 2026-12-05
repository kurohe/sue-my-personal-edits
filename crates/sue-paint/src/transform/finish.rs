//! Ending a transform: OK writes the pixels once as one undo step (the
//! layer grows when the result leaves it), Cancel puts the layers back.

use crate::doc;
use sue_core::RasterTile2D;
use sue_wm::{AppletContext, ArenaEdit};
use crate::studio::SuePaint;
use crate::transform::{self, Quad};
use super::*;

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
    pub(super) fn grow_for_transform(
        cx: &mut AppletContext<'_>,
        session: &TransformSession,
        index: usize,
        quad: &Quad,
        (keep_original, interpolation): (bool, transform::Interpolation),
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
            let [x, y] = transform::on_quad(quad, at);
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
        let after = transform::place_with(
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
