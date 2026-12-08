//! Where a canvas begins and ends: New, Open, Recent, Close, Back to
//! the Hub and Quit.

use sue_wm::{AppletContext, Call, Facts, ItemState, ShellRequest};

use super::super::when;
use crate::dialogs::Dialog;
use crate::doc::NewPicture;
use crate::studio::{Clip, SuePaint};

/// Works while something is copied.
pub(in crate::commands) fn clipboard_state(paint: &SuePaint, _: &Facts<'_>, _: Call<'_>) -> ItemState {
    when(paint.clipboard.is_some())
}

/// The launcher's Start Page is gone: the command, under the name
/// shortcuts saved, goes back to the Hub as File, Back to the Hub
/// (`file.leave`) does, and offers it in the palette.
pub(in crate::commands) fn start_page(paint: &mut SuePaint, cx: &mut AppletContext<'_>, _: Call<'_>) {
    paint.dialog = None;
    cx.request(ShellRequest::Hub);
}

pub(in crate::commands) fn new(paint: &mut SuePaint, cx: &mut AppletContext<'_>, _: Call<'_>) {
    paint.dialog = Some(Dialog::New(SuePaint::new_dialog(cx)));
}

/// A canvas the size of what was copied, with it pasted in.
pub(in crate::commands) fn new_from_clipboard(paint: &mut SuePaint, cx: &mut AppletContext<'_>, _: Call<'_>) {
    let Some(clip) = paint.clipboard.clone() else {
        return;
    };
    let spec = NewPicture {
        name: tr!("illustration"),
        width: clip.raster.width(),
        height: clip.raster.height(),
        dpi: 72.0,
        paper: Some(sue_core::Color::srgb8(255, 255, 255)),
        timelapse: false,
    };
    paint.make_picture(cx, &spec);
    paint.clipboard = Some(Clip {
        raster: clip.raster.clone(),
        origin: [0, 0],
    });
    paint.paste(cx, &tr!("pasted"));
    paint.clipboard = Some(clip);
}

pub(in crate::commands) fn open(paint: &mut SuePaint, cx: &mut AppletContext<'_>, _: Call<'_>) {
    paint.pick_image(cx, false);
}

pub(in crate::commands) fn clear_recent(paint: &mut SuePaint, cx: &mut AppletContext<'_>, _: Call<'_>) {
    for path in std::mem::take(&mut paint.recent_files) {
        cx.request(ShellRequest::Forget(path));
    }
}

/// Open Recent's entries: `file.recent.open.<n>` opens the n-th file.
pub(in crate::commands) fn open_recent(paint: &mut SuePaint, cx: &mut AppletContext<'_>, call: Call<'_>) {
    let Some(path) = call
        .arg
        .parse::<usize>()
        .ok()
        .and_then(|index| paint.recent_files.get(index))
        .cloned()
    else {
        return;
    };
    if sue_platform::fs::exists(&path) {
        paint.open_picked(cx, &path, false);
    } else {
        cx.fail(tr!("is-gone", path = path.display()));
        cx.request(ShellRequest::Forget(path));
    }
}

pub(in crate::commands) fn close(paint: &mut SuePaint, _: &mut AppletContext<'_>, _: Call<'_>) {
    if let Some(picture) = paint.picture() {
        paint.closed.insert(picture);
        paint.docs.retain(|doc| doc.picture != picture);
        paint.active = paint.active.min(paint.docs.len().saturating_sub(1));
    }
}

pub(in crate::commands) fn leave(_: &mut SuePaint, cx: &mut AppletContext<'_>, _: Call<'_>) {
    cx.request(ShellRequest::Hub);
}

pub(in crate::commands) fn quit(_: &mut SuePaint, cx: &mut AppletContext<'_>, _: Call<'_>) {
    cx.request(ShellRequest::Command("app.quit".to_owned()));
}
