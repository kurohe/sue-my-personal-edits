//! Aspect rows, and the selection modes that Auto Select shares.

use egui::Ui;

use super::{Category, Rows};
use crate::select::{Aspect, Op};

/// Aspect: any shape, a square (or circle), or a ratio of its own.
pub(super) fn aspect_rows(ui: &mut Ui, rows: &mut Rows<'_>, aspect: &mut Aspect) {
    let mut chosen = match aspect {
        Aspect::Free => 0,
        Aspect::Square => 1,
        Aspect::Ratio { .. } => 2,
    };
    if rows.choice(
        ui,
        "selection-aspect",
        Category::Operation,
        &tr!("aspect"),
        &mut chosen,
        &[tr!("free"), tr!("aspect-square"), tr!("aspect-ratio")],
    ) {
        *aspect = match chosen {
            0 => Aspect::Free,
            1 => Aspect::Square,
            _ => Aspect::Ratio {
                width: 16.0,
                height: 9.0,
            },
        };
    }
    if let Aspect::Ratio { width, height } = aspect {
        rows.slider(
            ui,
            "selection-aspect-width",
            Category::Operation,
            &tr!("aspect-width"),
            width,
            1.0..=100.0,
            "",
            false,
        );
        rows.slider(
            ui,
            "selection-aspect-height",
            Category::Operation,
            &tr!("aspect-height"),
            height,
            1.0..=100.0,
            "",
            false,
        );
        *width = width.max(1.0);
        *height = height.max(1.0);
    }
}

/// How a new selection meets the one there: new, add, subtract or
/// intersect (Clip Studio Paint's Selection mode).
pub(super) fn select_ops(ui: &mut Ui, rows: &mut Rows<'_>, select_op: &mut Op) {
    let names: Vec<String> = Op::ALL.iter().map(|op| op.label()).collect();
    let mut chosen = Op::ALL.iter().position(|op| op == select_op).unwrap_or(0);
    if rows.choice(
        ui,
        "selection-mode",
        Category::Selection,
        &tr!("mode"),
        &mut chosen,
        &names,
    ) {
        *select_op = Op::ALL[chosen];
    }
    rows.hint(ui, &tr!("shift-adds-alt-subtracts-both-intersect"));
}
