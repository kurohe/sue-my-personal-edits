//! Writing a canvas back: Save, Save As, Revert and Export Back to the
//! same `.clip` (the work itself is in `studio/saving.rs`).

use sue_wm::{AppletContext, Call, Facts, ItemState};

use super::super::when;
use crate::studio::SuePaint;

/// Save: the project, or the file the canvas was opened from (see
/// `studio/saving.rs`).
pub(in crate::commands) fn save(paint: &mut SuePaint, cx: &mut AppletContext<'_>, _: Call<'_>) {
    paint.save(cx);
}

pub(in crate::commands) fn save_as(paint: &mut SuePaint, cx: &mut AppletContext<'_>, _: Call<'_>) {
    paint.save_as(cx);
}

pub(in crate::commands) fn revert(paint: &mut SuePaint, cx: &mut AppletContext<'_>, _: Call<'_>) {
    paint.revert(cx);
}

/// File, Export Back to the Same .clip: writes the canvas into the
/// `.clip` it was opened from, in one step.
pub(in crate::commands) fn export_clip_back(paint: &mut SuePaint, cx: &mut AppletContext<'_>, _: Call<'_>) {
    paint.export_clip_back(cx);
}

/// Works while the canvas in front came from a `.clip`.
pub(in crate::commands) fn clip_back_state(paint: &SuePaint, _: &Facts<'_>, _: Call<'_>) -> ItemState {
    when(
        paint
            .picture()
            .is_some_and(|picture| paint.clip_paths.contains_key(&picture)),
    )
}
