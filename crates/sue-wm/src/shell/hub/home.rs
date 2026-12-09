//! The Hub's Home: New and Open, a card per studio (and per tool), the
//! work to jump back into, and the buttons of Your work, which open the
//! Files place already sorted.
//!
//! With no work to jump back into (a first run), Home does not leave a
//! blank half page: Start Something New offers the studios' kinds of
//! work, each one click from a new file, and Good to Know shows three
//! things worth knowing on day one (the command search, opening files
//! by dropping them, and Settings), each a button that does it.

use egui::{Align, Layout, Rect, Ui, UiBuilder, Vec2, vec2};

use super::kit::{self, Studio};
use super::{HubAct, HubButton};
use crate::icons::Icon;
use crate::ui::{Density, Space, TextRole};
use crate::{AppletId, AppletRole, ItemState, MenuItem, ShellRequest, ShellView, Theme};

use super::super::{Shell, ShellIo, pinned, templates};

/// The widest Home grows; past it the page keeps a calm column in the
/// middle.
const COLUMN: f32 = 1240.0;

impl Shell {
    /// Home, in `pane`.
    pub(super) fn home_ui(
        &mut self,
        ui: &mut Ui,
        pane: Rect,
        io: &mut ShellIo<'_>,
        theme: &Theme,
        view: ShellView,
        narrow: bool,
        full: bool,
        acts: &mut Vec<HubAct>,
    ) {
        let margin = Self::hub_margin(narrow, theme);
        let gap = theme.space(if narrow { Space::S4 } else { Space::S5 });
        egui::ScrollArea::vertical()
            .id_salt("sue-hub-home")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let room = (ui.available_width() - margin * 2.0).max(0.0);
                let width = room.min(COLUMN);
                let left = pane.left() + margin + (room - width) / 2.0;
                let top = ui.cursor().top() + margin * if narrow { 1.0 } else { 0.8 };
                let mut column = ui.new_child(
                    UiBuilder::new()
                        .max_rect(Rect::from_min_size(
                            egui::pos2(left, top),
                            vec2(width, f32::INFINITY),
                        ))
                        .layout(Layout::top_down(Align::Min)),
                );
                column.spacing_mut().item_spacing = Vec2::splat(gap);
                self.home_header(&mut column, width, io, theme, narrow, acts);
                column.add_space(gap);
                self.home_studios(&mut column, width, io, theme, narrow, acts);
                column.add_space(gap);
                // Jump back in: the most recent work, as a feed the page scrolls.
                self.files_section(&mut column, width, io, theme, view.clone(), full, acts);
                column.add_space(gap);
                // Room at the end for the notices, so nothing has to stay
                // under them: the page scrolls clear of the stack.
                column.add_space(margin.max(self.toasts.covered()));
                // The column's height, so the scroll area knows it.
                let used = column.min_rect();
                ui.allocate_space(vec2(
                    ui.available_width(),
                    used.bottom() - ui.cursor().top(),
                ));
            });
    }

    /// The page's name, then New and Open.
    fn home_header(
        &mut self,
        ui: &mut Ui,
        width: f32,
        io: &mut ShellIo<'_>,
        theme: &Theme,
        narrow: bool,
        acts: &mut Vec<HubAct>,
    ) {
        // The logo stands big beside the name and grows with the page; a
        // phone keeps the small row.
        let logo = if narrow {
            0.0
        } else {
            (width * 0.16).clamp(96.0, 220.0)
        };
        let height = Density::of(ui)
            .icon_button()
            .max(theme.text_size(TextRole::Display) * 1.4)
            .max(logo);
        let (row, _) = ui.allocate_exact_size(vec2(width, height), egui::Sense::hover());
        let mut name = row.left_center();
        if logo > 0.0 {
            let mark = Rect::from_min_size(
                egui::pos2(row.left(), row.center().y - logo / 2.0),
                Vec2::splat(logo),
            );
            let painter = ui.painter();
            // Its own drawing; the white silhouette, tinted to the text,
            // if that cannot be drawn.
            if !crate::brand::logo_mark(painter, &mut *io.textures, mark) {
                crate::brand::mark(painter, &mut *io.textures, mark, theme.text);
            }
            name.x += logo + theme.space(Space::S5);
        }
        ui.painter().text(
            name,
            egui::Align2::LEFT_CENTER,
            if narrow {
                tr!("hub-home")
            } else {
                tr!("hub-welcome")
            },
            theme.text_font(TextRole::Display),
            theme.text,
        );
        let mut buttons = ui.new_child(
            UiBuilder::new()
                .max_rect(row)
                .layout(Layout::right_to_left(Align::Center)),
        );
        buttons.spacing_mut().item_spacing.x = theme.space(Space::S4);
        let open = crate::ui::button("sue-hub-open", &tr!("hub-open"))
            .icon(Icon::FileOpen)
            .hint(&tr!("hub-open-hint"))
            .show(&mut buttons, theme);
        self.hub.buttons.push((HubButton::Open, open.rect));
        if open.clicked() {
            acts.push(HubAct::request(ShellRequest::Command(
                "file.open".to_owned(),
            )));
        }
        let new = crate::ui::button("sue-hub-new", &tr!("hub-new"))
            .primary()
            .icon(Icon::Plus)
            .hint(&tr!("hub-new-hint"))
            .show(&mut buttons, theme);
        self.hub.buttons.push((HubButton::New, new.rect));
        // In reading order: New, then Open.
        self.hub.walk.push(new.clone());
        self.hub.walk.push(open.clone());
        // New's menu: every studio's kinds of work, by category.
        let all = templates(io.applets, &io.world.rice);
        let mut kinds: Vec<(String, Vec<MenuItem>)> = Vec::new();
        for (index, (_, template)) in all.iter().enumerate() {
            let item = MenuItem::action(template.label.clone(), format!("hub-new:{index}"));
            match kinds
                .iter_mut()
                .find(|(kind, _)| *kind == template.category)
            {
                Some((_, list)) => list.push(item),
                None => kinds.push((template.category.clone(), vec![item])),
            }
        }
        let items: Vec<MenuItem> = kinds
            .into_iter()
            .map(|(kind, list)| MenuItem::sub(kind, list))
            .collect();
        let picked = self.hub.new_menu.dropdown(
            ui,
            new.rect,
            new.clicked(),
            &items,
            &|_| ItemState::on(),
            theme,
        );
        if let Some((applet, template)) = picked
            .and_then(|command| command.strip_prefix("hub-new:")?.parse::<usize>().ok())
            .and_then(|index| all.get(index))
        {
            acts.push(HubAct::request(ShellRequest::Create {
                applet: applet.clone(),
                key: template.key.clone(),
            }));
        }
    }

    /// A card per studio, then per tool, each under its heading.
    fn home_studios(
        &mut self,
        ui: &mut Ui,
        width: f32,
        io: &mut ShellIo<'_>,
        theme: &Theme,
        narrow: bool,
        acts: &mut Vec<HubAct>,
    ) {
        let density = Density::of(ui);
        let gap = ui.spacing().item_spacing.x;
        let pinned = pinned(&io.world.rice, io.applets);
        for (title, role) in [
            (tr!("studios"), AppletRole::Studio),
            (tr!("tools"), AppletRole::Tool),
        ] {
            let cards: Vec<(AppletId, String, String, Icon)> = io
                .applets
                .with_role(role)
                .map(|manifest| {
                    let _language =
                        sue_lang::scope(&crate::applet_language(&io.world.rice, &manifest.id));
                    (
                        manifest.id.clone(),
                        manifest.title(),
                        manifest.blurb(),
                        manifest.icon,
                    )
                })
                .collect();
            if cards.is_empty() {
                continue;
            }
            kit::heading(ui, width, &title, None, theme);
            let (columns, each, height) = if narrow {
                let height = density.icon_button() * 1.5 + theme.card_padding() * 2.0;
                (1, width, height)
            } else {
                let least = theme.space(Space::S9) * 7.0;
                let (columns, each) = kit::grid(width, least, gap);
                let height = density.row() * 1.6
                    + theme.card_padding() * 2.0
                    + theme.space(Space::S5)
                    + theme.text_size(TextRole::Title) * 1.4
                    + theme.space(Space::S2)
                    + theme.text_size(TextRole::Caption) * 2.8;
                (columns, each, height)
            };
            for row in cards.chunks(columns) {
                ui.horizontal(|ui| {
                    for (id, name, summary, icon) in row {
                        let out = kit::studio_card(
                            ui,
                            vec2(each, height),
                            &Studio {
                                name,
                                summary,
                                icon: *icon,
                                pinned: pinned.as_ref() == Some(id),
                            },
                            id.as_str(),
                            theme,
                        );
                        self.hub_boxes.push((id.clone(), out.card, out.pin));
                        self.hub.walk.push(out.response.clone());
                        if out.toggle_pin {
                            acts.push(HubAct::Pin(id.clone()));
                        } else if out.open {
                            acts.push(HubAct::Applet(id.clone()));
                        }
                    }
                });
            }
            ui.add_space(gap);
        }
    }
}
