//! The shortcut text the menus already carry.

use sue_wm::{Menu, MenuItem};

/// The key the menus show beside `command`, when a menu has it and shows
/// one.
pub(crate) fn shortcut_in<'m>(menus: &'m [Menu], command: &str) -> Option<&'m str> {
    fn find<'m>(items: &'m [MenuItem], command: &str) -> Option<&'m str> {
        items.iter().find_map(|item| match item {
            MenuItem::Action {
                command: found,
                shortcut,
                ..
            } if found == command && !shortcut.is_empty() => Some(shortcut.as_str()),
            MenuItem::Sub { items, .. } => find(items, command),
            _ => None,
        })
    }
    menus.iter().find_map(|menu| find(&menu.items, command))
}
