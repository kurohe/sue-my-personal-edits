//! Putting a shape into the selection.

use crate::brush::AntiAlias;
use crate::select::{Op, Selection};
use crate::studio::SuePaint;

impl SuePaint {
    /// `shape` (a mask over the picture, as made with [`Op::Replace`])
    /// softened by `aa` and combined into the selection as `op` says.
    pub(super) fn select_shape(&mut self, shape: &Selection, op: Op, aa: AntiAlias) {
        let Some(doc) = self.docs.get_mut(self.active) else {
            return;
        };
        let [width, height] = shape.size();
        let mask = crate::fill::antialias(shape.mask(), width, height, aa);
        let mut selection = doc
            .selection
            .clone()
            .unwrap_or_else(|| Selection::new(width, height));
        selection.apply_mask(&mask, op);
        doc.set_selection(Some(selection));
    }
}
