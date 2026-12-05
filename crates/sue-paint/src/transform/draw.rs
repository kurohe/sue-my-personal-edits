//! What the transform shows over the canvas each frame: the ghost, the
//! box and its handles or the lattice, the launcher under the box, and
//! Enter and Esc. The settings are in `settings`.

use egui::{Key, Pos2, Rect, Ui, pos2};
use sue_wm::icons::Icon;
use sue_wm::{AppletContext, Theme};
use crate::launchers::{Button, Slot};
use crate::studio::{Gesture, SuePaint};
use crate::transform::Mode;
use super::ghost::piece_mesh;
use super::*;

impl SuePaint {
    /// The ghost, the box, its handles, the rotation centre or the lattice,
    /// and the Transform launcher under the box; Enter keeps, Esc puts the
    /// layers back. The settings are Tool Property's (`transform_properties`).
    pub(crate) fn transform_ui(
        &mut self,
        ui: &mut Ui,
        viewport: Rect,
        size: [u32; 2],
        cx: &mut AppletContext<'_>,
        theme: &Theme,
    ) {
        let Some(view) = self.docs.get(self.active).map(|doc| doc.view) else {
            return;
        };
        // The GPU preview's textures and hidden pieces, once.
        let zoom = view
            .to_screen(viewport, size, pos2(1.0, 0.0))
            .distance(view.to_screen(viewport, size, pos2(0.0, 0.0)));
        let dragging = self.gesture.is_some();
        let frame_ms = ui.input(|input| input.unstable_dt) * 1000.0;
        if let Some(session) = self.transform.as_mut() {
            session.tune(frame_ms, dragging);
        }
        if dragging {
            // Keep frames coming, so the frame time means something.
            ui.ctx().request_repaint();
        }
        self.prepare_gpu(ui.ctx(), cx, zoom);
        let Some(session) = self.transform.as_ref() else {
            return;
        };
        let screen = |p: [f32; 2]| view.to_screen(viewport, size, pos2(p[0], p[1]));
        let quad = session.quad();
        let corners: Vec<Pos2> = quad.iter().map(|p| screen(*p)).collect();
        let painter = ui.painter().with_clip_rect(viewport);
        // The pieces as a ghost, drawn through the box or the lattice: no
        // pixel work while dragging.
        for index in 0..session.parts.len() {
            if let Some(mesh) = piece_mesh(session, index, &quad, &screen) {
                painter.add(mesh);
            }
        }
        let held = match &self.gesture {
            Some(Gesture::Transform { handle, .. }) => Some(*handle),
            _ => None,
        };
        if let Some(mesh) = &session.mesh {
            let at = |column: usize, row: usize| screen(mesh.to[row * mesh.columns + column]);
            for row in 0..mesh.rows {
                let line: Vec<Pos2> = (0..mesh.columns).map(|column| at(column, row)).collect();
                crate::canvas::marks::guide(&painter, line, false, theme);
            }
            for column in 0..mesh.columns {
                let line: Vec<Pos2> = (0..mesh.rows).map(|row| at(column, row)).collect();
                crate::canvas::marks::guide(&painter, line, false, theme);
            }
            for (index, point) in mesh.to.iter().enumerate() {
                crate::launchers::note_mark(
                    ui.ctx(),
                    &format!("transform.point.{index}"),
                    screen(*point),
                );
                crate::canvas::marks::dot(
                    &painter,
                    screen(*point),
                    held == Some(Handle::Point(index)),
                    theme,
                );
            }
        } else {
            crate::canvas::marks::guide(&painter, corners.clone(), true, theme);
            let rotate_only = session.mode == Mode::Rotate;
            for (index, at) in corners.iter().enumerate() {
                if !rotate_only {
                    crate::canvas::marks::handle(
                        &painter,
                        *at,
                        held == Some(Handle::Corner(index)),
                        theme,
                    );
                }
            }
            if !rotate_only {
                for edge in 0..4 {
                    let (a, b) = (corners[edge], corners[(edge + 1) % 4]);
                    crate::canvas::marks::handle(
                        &painter,
                        pos2((a.x + b.x) / 2.0, (a.y + b.y) / 2.0),
                        held == Some(Handle::Edge(edge)),
                        theme,
                    );
                }
            }
            if !session.mode.frees_corners() {
                crate::canvas::marks::pivot(
                    &painter,
                    screen(session.pivot_point()),
                    held == Some(Handle::Pivot),
                    theme,
                );
            }
        }
        for (corner, at) in corners.iter().enumerate() {
            crate::launchers::note_mark(ui.ctx(), &format!("transform.corner.{corner}"), *at);
        }
        if let Some(session) = self.transform.as_ref() {
            crate::launchers::note_mark(ui.ctx(), "transform.pivot", screen(session.pivot_point()));
        }
        // The Transform launcher, under the box.
        let mut action: Option<BarAction> = None;
        if self.transform_launcher && self.gesture.is_none() {
            let slots = [
                Button::own("transform.reset", Icon::Reset, tr!("reset")),
                Button::own(
                    "transform.flip_h",
                    Icon::FlipHorizontal,
                    tr!("flip-horizontal"),
                ),
                Button::own("transform.flip_v", Icon::FlipVertical, tr!("flip-vertical")),
                Button::own(
                    "transform.left",
                    Icon::RotateLeft,
                    tr!("rotate-90-degrees-left"),
                ),
                Button::own(
                    "transform.right",
                    Icon::RotateRight,
                    tr!("rotate-90-degrees-right"),
                ),
                Button::own("transform.cancel", Icon::Cancel, tr!("cancel")),
                Button::own("transform.ok", Icon::Confirm, tr!("ok")),
            ]
            .map(Slot::Button);
            // A lattice is not flipped or turned whole: Reset, Cancel, OK.
            let slots: Vec<Slot> = if self
                .transform
                .as_ref()
                .is_some_and(|session| session.mesh.is_some())
            {
                [&slots[0], &slots[5], &slots[6]]
                    .into_iter()
                    .cloned()
                    .collect()
            } else {
                slots.to_vec()
            };
            let (clicked, _) = crate::launchers::bar(ui, viewport, &corners, &slots, theme);
            if let Some(session) = self.transform.as_mut() {
                match clicked.as_deref() {
                    Some("launcher.transform.reset") => action = Some(BarAction::Reset),
                    Some("launcher.transform.flip_h") => session.flip(true),
                    Some("launcher.transform.flip_v") => session.flip(false),
                    Some("launcher.transform.left") => session.quarter_turn(false),
                    Some("launcher.transform.right") => session.quarter_turn(true),
                    Some("launcher.transform.cancel") => action = Some(BarAction::Cancel),
                    Some(_) => action = Some(BarAction::Ok),
                    None => {}
                }
            }
        }
        let (enter, escape) = ui.input(|input| {
            (
                input.key_pressed(Key::Enter),
                input.key_pressed(Key::Escape),
            )
        });
        let typing = ui.ctx().text_edit_focused();
        if enter && !typing {
            action = Some(BarAction::Ok);
        } else if escape && !typing {
            action = Some(BarAction::Cancel);
        }
        // OK or Cancel pressed in Tool Property.
        match self
            .transform
            .as_mut()
            .and_then(|session| session.asked.take())
        {
            Some(true) => action = Some(BarAction::Ok),
            Some(false) => action = Some(BarAction::Cancel),
            None => {}
        }
        match action {
            Some(BarAction::Reset) => {
                if let Some(session) = self.transform.as_mut() {
                    session.reset();
                }
                self.transform_preview(cx);
            }
            Some(BarAction::Cancel) => self.finish_transform(cx, false),
            Some(BarAction::Ok) => self.finish_transform(cx, true),
            None => self.transform_preview(cx),
        }
    }
}

/// A small muted name before the control it names, on a bar.
pub(crate) fn caption(ui: &mut Ui, text: &str, theme: &Theme) {
    ui.label(
        egui::RichText::new(text)
            .font(theme.text_font(sue_wm::ui::TextRole::Caption))
            .color(theme.text_muted()),
    );
}
