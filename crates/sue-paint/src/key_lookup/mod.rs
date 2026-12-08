//! Which key runs a command, as tooltips and menus show it (`Ctrl+Z`).
//! `menu` reads the text the menus already carry, `chords` the rice
//! settings and defaults.

use sue_rice::RiceSchema;
use sue_wm::Menu;

use crate::studio::SuePaint;

mod chords;
mod menu;

pub(crate) use chords::{all_chords, first_chord};
pub(crate) use menu::shortcut_in;

/// The key the menus show for `command`, else its first chord; empty for
/// none.
pub(crate) fn keys_with_menus(menus: &[Menu], command: &str, rice: &RiceSchema) -> String {
    shortcut_in(menus, command).map_or_else(|| first_chord(rice, command), str::to_owned)
}

impl SuePaint {
    /// The key the menus show for `command` (they are kept current by
    /// `Bound`); empty for none.
    pub(crate) fn keys_of(&self, command: &str) -> String {
        shortcut_in(&self.menus, command).map_or_else(String::new, str::to_owned)
    }
}
