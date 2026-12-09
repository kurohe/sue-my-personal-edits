//! The Ruler tool on the canvas: rulers laid by a drag (special,
//! symmetrical, figure, omni), the curve ruler clicked point by
//! point, the ruler pen drawn freehand, and ruler handles dragged.

use egui::{Pos2, Rect, pos2};
use sue_wm::AppletContext;

use super::Press;
use crate::dialogs::OmniPopup;
use crate::studio::{Gesture, SuePaint};
use crate::tools::{SubTool, Tool};

impl SuePaint {
    /// The Ruler tool pressed.
    pub(super) fn ruler_press(&mut self, press: &Press, sub: SubTool, cx: &mut AppletContext<'_>) {
        let Press {
            pos,
            p,
            op,
            viewport,
            size,
            ..
        } = *press;
        let tool = Tool::Ruler;
        // Whether this press is the second of a double-click: the horizon of
        // an omni ruler is taken up by one.
        let double = self.ruler_click_is_double(pos);
        let Some(doc) = self.docs.get(self.active) else {
            return;
        };
        if sub.mode == 6 {
            // Curve Ruler: each click places a point; clicking the
            // last one again (or Enter) lays the ruler.
            let near_last = self.curve_points.last().is_some_and(|last| {
                doc.view
                    .to_screen(viewport, size, pos2(last[0], last[1]))
                    .distance(pos)
                    <= 8.0
            });
            if near_last {
                self.finish_curve(cx);
            } else {
                self.curve_points.push([p.x, p.y]);
                // A quadratic Bezier curve lays on its third click, a
                // cubic one on its fourth.
                let wanted = match sub.kind {
                    1 => 3,
                    2 => 4,
                    _ => usize::MAX,
                };
                if self.curve_points.len() >= wanted {
                    self.finish_curve(cx);
                }
            }
        } else if sub.mode == 8 {
            self.gesture = Some(Gesture::RulerPen {
                points: vec![[p.x, p.y]],
            });
        } else {
            let picture = doc.picture;
            let rulers = crate::rulers::Rulers::of(&cx.world.arena, picture);
            let reach = 9.0 / doc.view.zoom.max(0.01);
            let hit = doc
                .show_rulers
                .then(|| rulers.handle_at([p.x, p.y], reach))
                .flatten();
            let horizon = (double && doc.show_rulers)
                .then(|| rulers.horizon_at([p.x, p.y], reach))
                .flatten();
            match hit.or(horizon) {
                Some(handle) => {
                    self.gesture = Some(Gesture::RulerHandle {
                        handle,
                        before: crate::rulers::Rulers::stored(&cx.world.arena, picture)
                            .text(handle.key()),
                    });
                }
                None => {
                    self.gesture = Some(Gesture::Shape {
                        tool,
                        sub: Box::new(sub),
                        op,
                        from: p,
                        to: p,
                    });
                }
            }
        }
    }

    /// A Ruler tool drag from `from` to `to` (picture pixels): lays the
    /// sub tool's ruler, as Clip Studio Paint's Create ruler tools do.
    pub(super) fn ruler_drag(
        &mut self,
        from: Pos2,
        to: Pos2,
        sub: &SubTool,
        cx: &mut AppletContext<'_>,
    ) {
        use crate::rulers::{self, Rulers, Special};
        use std::f32::consts::FRAC_PI_2;
        let Some(picture) = self.picture() else {
            return;
        };
        let (dx, dy) = (to.x - from.x, to.y - from.y);
        let length = dx.hypot(dy);
        let dragged = length >= 4.0;
        // The sub tool's Step of angle, or Shift's 45 degrees, keeps
        // the line to its steps.
        let step = if sub.mode == 9 && sub.omni_right_angle && !sub.omni_perspective {
            90.0
        } else {
            sub.angle_step
        };
        let angle = crate::canvas::shape::snapped_angle(dy.atan2(dx), step, self.modifiers.shift)
            .unwrap_or_else(|| dy.atan2(dx));
        let end = [from.x + angle.cos() * length, from.y + angle.sin() * length];
        let (key, text, label) = match sub.mode {
            7 => {
                if !dragged {
                    return;
                }
                let path = rulers::Path::figure([from.x, from.y], [to.x, to.y], sub.kind == 1);
                let mut all = Rulers::of(&cx.world.arena, picture);
                all.paths.push(path);
                (
                    rulers::PATHS,
                    all.text(rulers::PATHS),
                    tr!("create-figure-ruler"),
                )
            }
            2 => {
                let special = match sub.kind {
                    0 => Special::Parallel(if dragged { angle } else { 0.0 }),
                    1 => Special::Radial([from.x, from.y]),
                    _ => Special::Concentric([from.x, from.y]),
                };
                (
                    rulers::SPECIAL,
                    Some(special.to_text()),
                    tr!("create-special-ruler"),
                )
            }
            9 => {
                // Omni Ruler: a line, then one that crosses it, then more lines to the vanishing point.
                if !dragged {
                    return;
                }
                let current = Rulers::of(&cx.world.arena, picture).omni;
                let stroke = [[from.x, from.y], end];
                let omni = if sub.omni_perspective {
                    match rulers::Omni::with_stroke(current.as_ref(), stroke) {
                        Ok(omni) => omni,
                        Err(error) => {
                            cx.fail(error);
                            return;
                        }
                    }
                } else {
                    rulers::Omni::with_free_stroke(current.as_ref(), stroke)
                };
                (
                    rulers::OMNI,
                    Some(omni.to_text()),
                    tr!("create-omni-ruler"),
                )
            }
            _ => {
                // Through where the drag began, along it (upright for a
                // click).
                let ruler = Rulers {
                    symmetry: Some(([from.x, from.y], if dragged { angle } else { FRAC_PI_2 })),
                    ..Rulers::default()
                };
                (
                    rulers::SYMMETRY,
                    ruler.text(rulers::SYMMETRY),
                    tr!("create-symmetrical-ruler"),
                )
            }
        };
        let edit = rulers::edit_shown(&cx.world.arena, picture, key, text, &label);
        if self.apply_ruler(cx, edit, sub, &label)
            && let Some(doc) = self.doc_mut()
        {
            doc.show_rulers = true;
            if matches!(sub.mode, 6..=9) {
                doc.snap_ruler = true;
            } else {
                doc.ruler_on = true;
            }
        }
        // One omni ruler is present: its settings popup opens under the pointer.
        if sub.mode == 9 && self.omni_popup.is_none() {
            self.omni_popup = Some(OmniPopup::default());
        }
    }

    /// `true` when this press is the second of a double-click on the Ruler
    /// tool: within 400 ms and 6 pixels of the last press.
    fn ruler_click_is_double(&mut self, pos: Pos2) -> bool {
        let now = std::time::Instant::now();
        let double = self.last_ruler_click.is_some_and(|(at, last)| {
            now.duration_since(at) <= std::time::Duration::from_millis(400)
                && last.distance(pos) <= 6.0
        });
        self.last_ruler_click = if double { None } else { Some((now, pos)) };
        double
    }

    /// A ruler handle dragged to `pos`. Each drag works the ruler out from
    /// what it was before the drag, so a vanishing point that snapped onto
    /// another comes off it again when it is dragged away.
    pub(super) fn ruler_handle_drag(
        &mut self,
        pos: Pos2,
        viewport: Rect,
        size: [u32; 2],
        cx: &mut AppletContext<'_>,
    ) {
        let Some(Gesture::RulerHandle { handle, before }) = &self.gesture else {
            return;
        };
        let (handle, before) = (*handle, before.clone());
        let Some(doc) = self.docs.get(self.active) else {
            return;
        };
        let p = doc.view.to_picture(viewport, size, pos);
        // Within 12 screen pixels of another vanishing point, one snaps onto it.
        let snap = 12.0 / doc.view.zoom.max(0.01);
        let picture = doc.picture;
        let key = handle.key();
        let base = crate::rulers::Rulers::from_key_text(key, before.as_deref())
            .shifted(crate::rulers::link_shift(&cx.world.arena, picture));
        let moved = base.moved(handle, [p.x, p.y], snap);
        let kept = crate::rulers::kept_text(&cx.world.arena, picture, key, moved.text(key));
        if let Some(text) = kept
            && let Ok(entity) = cx.world.arena.get_by_id_mut(picture)
        {
            // Shown as it moves; one undo step when it is let go.
            entity.properties_mut().set(key, text);
        }
    }

    /// A ruler handle let go.
    pub(super) fn ruler_handle_release(&mut self, gesture: Gesture, cx: &mut AppletContext<'_>) {
        let Gesture::RulerHandle { handle, before } = gesture else {
            return;
        };
        let Some(picture) = self.picture() else {
            return;
        };
        let key = handle.key();
        let after = crate::rulers::Rulers::stored(&cx.world.arena, picture).text(key);
        // Back as it was, then the move as one undo step.
        if let Ok(entity) = cx.world.arena.get_by_id_mut(picture) {
            match &before {
                Some(text) => {
                    entity.properties_mut().set(key, text.clone());
                }
                None => {
                    entity.properties_mut().remove(key);
                }
            }
        }
        if after != before {
            Self::apply(
                cx,
                crate::rulers::edit(picture, key, after, &tr!("move-ruler")),
            );
        }
    }

    /// The ruler pen carried on to `pos`.
    pub(super) fn ruler_pen_drag(&mut self, pos: Pos2, viewport: Rect, size: [u32; 2]) {
        let (Some(Gesture::RulerPen { points }), Some(doc)) =
            (self.gesture.as_mut(), self.docs.get_mut(self.active))
        else {
            return;
        };
        let p = doc.view.to_picture(viewport, size, pos);
        if points
            .last()
            .is_none_or(|last| (last[0] - p.x).hypot(last[1] - p.y) > 2.0 / doc.view.zoom.max(0.01))
        {
            points.push([p.x, p.y]);
        }
    }

    /// The ruler pen lifted: a ruler along what it drew.
    pub(super) fn ruler_pen_release(&mut self, gesture: Gesture, cx: &mut AppletContext<'_>) {
        let Gesture::RulerPen { points } = gesture else {
            return;
        };
        if points.len() >= 2 {
            // Smoothed a little, as a pen line would be.
            let path = crate::rulers::Path::curve(&crate::correct::simplified_points(&points, 1.0));
            self.add_ruler_path(cx, path, &tr!("create-ruler"));
        }
    }
}
