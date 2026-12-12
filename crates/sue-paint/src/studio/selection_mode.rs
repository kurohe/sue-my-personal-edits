//! The Selection tool as a shortcut to a selection layer.
//!
//! Picking the Selection tool makes a layer and hands the canvas, Sub Tool
//! and Tool Property over to the Figure and the brush tools, which draw
//! what is to be selected on it. Tool Property gets one more button,
//! Confirm selection: it puts the layer in Selection mode and groups the
//! selected layers with it in a folder the Layer palette does not list
//! ([`crate::doc::confirm_selection`]).

use sue_wm::AppletContext;

use super::SuePaint;
use crate::tools::Tool;

/// The tools a selection is drawn with.
const DRAWING: [Tool; 6] = [
    Tool::Figure,
    Tool::Pen,
    Tool::Pencil,
    Tool::Brush,
    Tool::Airbrush,
    Tool::Decoration,
];

impl SuePaint {
    /// Once a frame: starts a selection when the Selection tool is picked,
    /// ends it when a tool that does not draw is, and confirms it when
    /// asked.
    pub(crate) fn selection_tick(&mut self, cx: &mut AppletContext<'_>) {
        if let Some(layer) = self.selection_session
            && cx.world.arena.get_by_id(layer).is_err()
        {
            self.selection_session = None;
            self.selection_confirm = false;
        }
        if std::mem::take(&mut self.selection_confirm) {
            self.confirm_selection(cx);
            return;
        }
        let tool = self.toolbox.tool();
        let session = self.selection_session;
        match session {
            None if tool == Tool::Select => self.begin_selection(cx),
            Some(_) if tool == Tool::Select => self.toolbox.pick(Tool::Figure),
            Some(_) if !DRAWING.contains(&tool) => self.selection_session = None,
            _ => {}
        }
    }

    /// A new layer over the current one to draw the selection on, with the
    /// Figure tool in hand.
    fn begin_selection(&mut self, cx: &mut AppletContext<'_>) {
        self.toolbox.pick(Tool::Figure);
        let selected = self.picked_layers(&cx.world.arena);
        let Some(picture) = self.picture() else {
            return;
        };
        let (spawn, layer) = match crate::doc::add_raster_layer(
            &cx.world.arena,
            picture,
            self.layer(),
            tr!("selection-layer-name"),
            None,
        ) {
            Ok(made) => made,
            Err(error) => {
                cx.fail(error);
                return;
            }
        };
        if !Self::apply(cx, spawn) {
            return;
        }
        self.sync_docs(&cx.world.arena);
        if let Some(doc) = self.doc_mut() {
            doc.layer = Some(layer);
            // The new layer is current now; the selection stays.
            doc.picked = selected;
        }
        self.selection_session = Some(layer);
    }

    /// Confirm selection: the drawn layer takes what it covers, grouped out
    /// of sight, and the Move Layer tool is in hand to carry it.
    fn confirm_selection(&mut self, cx: &mut AppletContext<'_>) {
        let Some(layer) = self.selection_session else {
            return;
        };
        let picked = self.picked_layers(&cx.world.arena);
        match crate::doc::confirm_selection(&cx.world.arena, layer, &picked) {
            Ok(edit) => {
                if Self::apply(cx, edit) {
                    self.sync_docs(&cx.world.arena);
                    if let Some(doc) = self.doc_mut() {
                        doc.layer = Some(layer);
                    }
                    self.selection_session = None;
                    self.toolbox.pick(Tool::MoveLayer);
                }
            }
            Err(error) => cx.fail(error),
        }
    }
}
