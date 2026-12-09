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
    if matches!(sub.mode, 2 | 9) {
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
        7 => {
            rows.choice_u8(
                ui,
                "ruler-figure",
                Category::Operation,
                &tr!("figure"),
                &mut sub.kind,
                &[tr!("rectangle"), tr!("ellipse")],
            );
            rows.hint(ui, &tr!("drag-lay-ruler-strokes-start-follow"));
        }
        8 => rows.hint(ui, &tr!("draw-ruler-freehand-strokes-start-follow")),
        9 => {
            rows.check(
                ui,
                "omni-perspective",
                Category::Operation,
                &tr!("omni-perspective"),
                Some(&tr!("omni-perspective-hint")),
                &mut sub.omni_perspective,
            );
            // Both only mean something without perspective.
            let free = !sub.omni_perspective;
            rows.check_when(
                ui,
                "omni-right-angle",
                Category::Operation,
                &tr!("omni-right-angle"),
                Some(&tr!("omni-right-angle-hint")),
                &mut sub.omni_right_angle,
                free,
            );
            rows.check_when(
                ui,
                "omni-segment",
                Category::Operation,
                &tr!("omni-segment"),
                Some(&tr!("omni-segment-hint")),
                &mut sub.omni_segment,
                free,
            );
            if sub.omni_perspective {
                rows.hint(ui, &tr!("drag-lay-omni-ruler"));
                rows.hint(ui, &tr!("omni-ruler-stages-hint"));
                rows.hint(ui, &tr!("omni-ruler-horizon-hint"));
                rows.hint(ui, &tr!("omni-ruler-merge-hint"));
            } else {
                rows.hint(ui, &tr!("drag-lay-omni-free"));
            }
        }
        2 => {
            let names = super::names(&crate::rulers::Special::NAMES);
            rows.choice_u8(
                ui,
                "special-ruler",
                Category::Operation,
                &tr!("special-ruler"),
                &mut sub.kind,
                &names,
            );
            rows.hint(
                ui,
                &match sub.kind {
                    0 => tr!("drag-set-lines-direction-every-stroke"),
                    1 => tr!("click-middle-every-stroke-runs-toward"),
                    _ => tr!("click-middle-every-stroke-goes-round"),
                },
            );
            rows.hint(ui, &tr!("ctrl-2-snap-special-ruler-turns"));
        }
        _ => {
            rows.hint(ui, &tr!("drag-canvas-lay-ruler-strokes-draw"));
            rows.slider_u32(
                ui,
                "ruler-lines",
                Category::Operation,
                &tr!("number-of-lines"),
                &mut sub.lines,
                2..=32,
            );
            rows.check(
                ui,
                "line-symmetry",
                Category::Operation,
                &tr!("line-symmetry"),
                Some(&tr!("every-other-line-mirrored-as-clip")),
                &mut sub.mirror,
            );
            rows.hint(ui, &tr!("ctrl-2-snap-special-ruler-turns"));
        }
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
