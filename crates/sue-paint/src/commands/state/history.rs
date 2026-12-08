//! Undo and Redo, and when they work.

use sue_wm::{AppletContext, Call, Facts, ItemState};

use super::super::when;
use crate::studio::SuePaint;

/// A transform or puppet warp in progress holds its own copy of the
/// layers' pixels, read when it began; history stays still until it is
/// kept or cancelled, so that copy never goes stale.
fn editing_copy(paint: &SuePaint) -> bool {
    paint.transform.is_some() || paint.warp.is_some()
}

/// Works while there is a step to undo (and no transform holds a copy).
pub(in crate::commands) fn can_undo(paint: &SuePaint, facts: &Facts<'_>, _: Call<'_>) -> ItemState {
    when(facts.history.can_undo() && !editing_copy(paint))
}

/// Works while there is a step to redo (and no transform holds a copy).
pub(in crate::commands) fn can_redo(paint: &SuePaint, facts: &Facts<'_>, _: Call<'_>) -> ItemState {
    when(facts.history.can_redo() && !editing_copy(paint))
}

/// Edit, Undo and Edit, Redo: the words being typed are kept first.
fn step_history(cx: &mut AppletContext<'_>, redo: bool) {
    if let Err(error) = cx.undo(redo) {
        cx.fail(tr!("undo-failed", error = error));
    }
}

pub(in crate::commands) fn undo(paint: &mut SuePaint, cx: &mut AppletContext<'_>, _: Call<'_>) {
    if !editing_copy(paint) {
        step_history(cx, false);
    }
}

pub(in crate::commands) fn redo(paint: &mut SuePaint, cx: &mut AppletContext<'_>, _: Call<'_>) {
    if !editing_copy(paint) {
        step_history(cx, true);
    }
}
