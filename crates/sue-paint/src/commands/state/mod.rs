//! The states a canvas and the app go through: `session` (new, open,
//! close, leave, quit), `save` (save, save as, revert, export back) and
//! `history` (undo, redo). Each file is the commands and the `state` of
//! their menu items; the table that lists them stays in `file` and `edit`.

mod history;
mod save;
mod session;

pub(super) use history::{can_redo, can_undo, redo, undo};
pub(super) use save::{clip_back_state, export_clip_back, revert, save, save_as};
pub(super) use session::{
    clear_recent, clipboard_state, close, leave, new, new_from_clipboard, open, open_recent, quit,
    start_page,
};
