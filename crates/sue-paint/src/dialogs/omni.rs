//! The Omni Ruler's settings popup, opened when one is laid: Lock
//! vanishing points. It floats under the pointer like the color popup
//! and closes on a click outside or Esc. A change of the lock is kept on
//! the ruler as it is made, as one undo step each.

use egui::{Id, Rect};
use sue_wm::ui::popover;
use sue_wm::{AppletContext, Theme};

use super::fill::check;
use super::note;
use crate::rulers::{self, Rulers};
use crate::studio::SuePaint;

/// The size of the square the popup opens under, around the pointer.
const ANCHOR: f32 = 8.0;

/// The Omni Ruler's popup while it is open. Where it opens is worked out
/// on the first frame it shows (`None` before).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct OmniPopup {
    /// The place it opens under.
    pub anchor: Option<Rect>,
}

impl SuePaint {
    /// Draws the Omni Ruler's popup, if open.
    pub(super) fn omni_popup_ui(
        &mut self,
        ctx: &egui::Context,
        cx: &mut AppletContext<'_>,
        theme: &Theme,
    ) {
        let Some(mut popup) = self.omni_popup.take() else {
            return;
        };
        let Some(picture) = self.picture() else {
            return;
        };
        let Some(stored) = Rulers::of(&cx.world.arena, picture).omni else {
            return;
        };
        let anchor = *popup.anchor.get_or_insert_with(|| {
            let at = ctx
                .input(|input| input.pointer.interact_pos())
                .unwrap_or_else(|| ctx.content_rect().center());
            Rect::from_center_size(at, egui::Vec2::splat(ANCHOR))
        });
        let mut locked = stored.locked;
        let mut open = true;
        popover(
            ctx,
            Id::new("sue-paint-omni-popup"),
            anchor,
            &mut open,
            theme,
            |ui| {
                let name = tr!("lock-vanishing-points");
                check(ui, "sue-paint-omni-lock", &mut locked, &name, "", theme);
                note(ui, &tr!("omni-ruler-lock-hint"), theme);
            },
        );
        if locked != stored.locked {
            let mut ruler = stored;
            ruler.locked = locked;
            let label = tr!("lock-vanishing-points");
            let edit = rulers::edit_shown(
                &cx.world.arena,
                picture,
                rulers::OMNI,
                Some(ruler.to_text()),
                &label,
            );
            Self::apply(cx, edit);
        }
        if open {
            self.omni_popup = Some(popup);
        }
    }
}
