//! Tool Property for the Ruler tool.

use egui::Ui;

use super::{Category, Rows};
use crate::tools::SubTool;

/// The Ruler tool's sub tools, and a command they ask for: Delete Ruler.
pub(super) fn ruler_properties(
    ui: &mut Ui,
    rows: &mut Rows<'_>,
    sub: &mut SubTool,
) -> Option<&'static str> {
    let mut command = None;
    // Where the ruler is laid: on the layer being edited, or on a new
    // layer of its own.
    rows.check(
        ui,
        "ruler-at-editing-layer",
        Category::Operation,
        &tr!("create-at-editing-layer"),
        Some(&tr!("create-at-editing-layer-hint")),
        &mut sub.at_editing_layer,
    );
    if sub.mode == 2 || (sub.mode == 9 && !sub.omni_quad) {
        rows.slider(
            ui,
            "ruler-step-of-angle",
            Category::Operation,
            &tr!("step-of-angle"),
            &mut sub.angle_step,
            0.0..=90.0,
            &tr!("degrees-short"),
            false,
        );
    }
    match sub.mode {
        6 => {
            rows.choice_u8(
                ui,
                "ruler-curve",
                Category::Operation,
                &tr!("curve"),
                &mut sub.kind,
                &[
                    tr!("curve-spline"),
                    tr!("curve-quadratic-bezier"),
                    tr!("curve-cubic-bezier"),
                ],
            );
            rows.hint(
                ui,
                &match sub.kind {
                    1 => tr!("click-quadratic-bezier"),
                    2 => tr!("click-cubic-bezier"),
                    _ => tr!("click-place-points-click-last-one"),
                },
            );
            rows.hint(ui, &tr!("ctrl-1-snap-ruler-turns-rulers"));
        }
        8 => rows.hint(ui, &tr!("draw-ruler-freehand-strokes-start-follow")),
        9 => {
            let mut mode = usize::from(sub.omni_quad);
            if rows.dropdown(
                ui,
                "omni-mode",
                Category::Operation,
                &tr!("omni-mode"),
                &mut mode,
                &[tr!("omni-mode-lines"), tr!("omni-mode-quad")],
            ) {
                sub.omni_quad = mode == 1;
            }
        }
        _ => {}
    }
    match sub.mode {
        9 => {
            if !sub.omni_quad {
                rows.check(
                    ui,
                    "omni-perspective",
                    Category::Operation,
                    &tr!("omni-perspective"),
                    Some(&tr!("omni-perspective-hint")),
                    &mut sub.omni_perspective,
                );
            }
            // Right angles only mean something on free lines.
            let free = !sub.omni_quad && !sub.omni_perspective;
            if !sub.omni_quad {
                rows.check_when(
                    ui,
                    "omni-right-angle",
                    Category::Operation,
                    &tr!("omni-right-angle"),
                    Some(&tr!("omni-right-angle-hint")),
                    &mut sub.omni_right_angle,
                    free,
                );
            }
            rows.check_when(
                ui,
                "omni-segment",
                Category::Operation,
                &tr!("omni-segment"),
                Some(&tr!("omni-segment-hint")),
                &mut sub.omni_segment,
                sub.omni_quad || free,
            );
            if sub.omni_quad {
                rows.hint(ui, &tr!("drag-lay-omni-quad"));
            } else if sub.omni_perspective {
                rows.hint(ui, &tr!("drag-lay-omni-ruler"));
                rows.hint(ui, &tr!("omni-ruler-stages-hint"));
                rows.hint(ui, &tr!("omni-ruler-horizon-hint"));
                rows.hint(ui, &tr!("omni-ruler-merge-hint"));
            } else {
                // Each free line is laid as copies of it, of the kind chosen
                // (parallel, radial or concentric), and a stroke follows the
                // nearest one. Instancing the copies keeps this fast.
                let kinds = super::names(&crate::rulers::CopyKind::NAMES);
                rows.choice_u8(
                    ui,
                    "omni-copy-kind",
                    Category::Operation,
                    &tr!("line-copy-kind"),
                    &mut sub.omni_copy_kind,
                    &kinds,
                );
                rows.slider_u32(
                    ui,
                    "omni-lines",
                    Category::Operation,
                    &tr!("line-copies"),
                    &mut sub.omni_copies,
                    1..=crate::rulers::MAX_COPIES,
                );
                // Radial lines can copy strokes through them.
                if crate::rulers::CopyKind::from_index(sub.omni_copy_kind)
                    == crate::rulers::CopyKind::Radial
                {
                    rows.check(
                        ui,
                        "omni-symmetry",
                        Category::Operation,
                        &tr!("omni-symmetry"),
                        Some(&tr!("omni-symmetry-hint")),
                        &mut sub.omni_symmetry,
                    );
                }
                rows.hint(ui, &tr!("drag-lay-omni-free"));
            }
        }
        _ => {}
    }
    if rows.button(
        ui,
        "delete-ruler",
        Category::Operation,
        &tr!("delete-ruler"),
    ) {
        command = Some("layer.ruler.delete");
    }
    command
}
