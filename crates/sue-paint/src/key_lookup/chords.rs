//! The chords a command has in the rice settings, else by default.

use sue_rice::{Keybinds, RiceSchema};
use sue_wm::shortcuts::{SparseKeys, chords_among};

/// Every chord that runs `command` now; empty for none or unknown.
pub(crate) fn all_chords(rice: &RiceSchema, command: &str) -> String {
    chords_of(rice, command).map_or_else(String::new, |chords| chords.to_string())
}

/// The first chord that runs `command` now; empty for none or unknown.
pub(crate) fn first_chord(rice: &RiceSchema, command: &str) -> String {
    chords_of(rice, command)
        .and_then(|chords| chords.first().map(|chord| chord.to_string()))
        .unwrap_or_default()
}

fn chords_of(rice: &RiceSchema, command: &str) -> Option<Keybinds> {
    let registry = crate::commands::registry();
    let (found, _) = registry.find(command)?;
    let section = registry.keys_section();
    let sparse = SparseKeys::read(rice, section);
    Some(chords_among(rice, section, command, &found.default_chords(), &sparse))
}
