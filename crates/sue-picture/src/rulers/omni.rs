//! The omni ruler, which turns as the pen lays more of it. The first
//! stroke is a line that runs on past both its ends, as the linear
//! ruler's does; its two ends are its handles. A second stroke that
//! crosses it lays a flat horizon across the picture. From then on every
//! line runs from its vanishing point, a handle on that horizon, to its
//! far end. Where two lines cross is an intersection: a dot that shows
//! but is not dragged. A vanishing point slides along the horizon, turning
//! its lines about their far ends. One dragged onto another merges with
//! it, and merged vanishing points move as one. The horizon itself is
//! dragged up or down: each vanishing point keeps its place across and
//! moves only up or down with it, the intersections stay where they are,
//! and each line turns to run from its vanishing point to its intersection.
//! Locked, the vanishing points and the horizon stay put.
//!
//! With Perspective off the ruler is free instead: every stroke is a line
//! with two ends, each a handle, and there is no horizon, vanishing point
//! or intersection.

use super::{crossing, numbers};

/// How near two positions count as the same place (picture pixels).
const SAME_PLACE: f32 = 0.5;

/// Where an omni ruler is in its making.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// One line, as a linear ruler.
    Line,
    /// A horizon and lines crossing each other.
    Perspective,
}

/// An omni ruler (picture pixels).
#[derive(Clone, Debug, PartialEq)]
pub struct Omni {
    /// One line while it is a linear ruler. Once there is a horizon, as
    /// many as were laid: each runs from its vanishing point on the horizon
    /// (its first end) to its far end (its second).
    pub lines: Vec<[[f32; 2]; 2]>,
    /// The horizon's height: a flat line across the picture through every
    /// vanishing point.
    pub horizon: Option<f32>,
    /// The vanishing points and the horizon stay where they are.
    pub locked: bool,
    /// Free lines: each stroke is a line with two ends, with no horizon.
    pub free: bool,
}

impl Omni {
    fn empty() -> Self {
        Self {
            lines: Vec::new(),
            horizon: None,
            locked: false,
            free: false,
        }
    }

    /// The stage the ruler is at.
    #[must_use]
    pub fn stage(&self) -> Stage {
        match self.horizon {
            Some(_) => Stage::Perspective,
            None => Stage::Line,
        }
    }

    /// Every intersection: where two lines cross, by the two lines' places
    /// in [`Self::lines`] (the lower first), and where.
    #[must_use]
    pub fn intersections(&self) -> Vec<(usize, usize, [f32; 2])> {
        let mut out = Vec::new();
        if self.free {
            return out;
        }
        for i in 0..self.lines.len() {
            for j in i + 1..self.lines.len() {
                if let Some(at) = crossing(self.lines[i], self.lines[j]) {
                    // Lines merged at one vanishing point cross on the horizon,
                    // at that point: an intersection there is not one.
                    if self
                        .horizon
                        .is_some_and(|height| (at[1] - height).abs() <= SAME_PLACE)
                    {
                        continue;
                    }
                    out.push((i, j, at));
                }
            }
        }
        out
    }

    /// The ruler `stroke` lays on `this` (a stroke is a line through its
    /// two ends): the first line; then a second that crosses it, which
    /// lays the horizon; then, from there on, one more line for each
    /// stroke. Otherwise why not, as text.
    pub fn with_stroke(this: Option<&Self>, stroke: [[f32; 2]; 2]) -> Result<Self, String> {
        let mut out = this
            .filter(|omni| !omni.free)
            .cloned()
            .unwrap_or_else(Self::empty);
        match out.stage() {
            Stage::Line => match out.lines.first().copied() {
                None => out.lines.push(stroke),
                Some(first) => out = out.with_pair(first, stroke)?,
            },
            Stage::Perspective => out = out.with_line(stroke)?,
        }
        Ok(out)
    }

    /// The ruler `stroke` adds to `this` with Perspective off: one more free
    /// line with its two ends. A perspective ruler is not carried on: the
    /// free one starts over.
    #[must_use]
    pub fn with_free_stroke(this: Option<&Self>, stroke: [[f32; 2]; 2]) -> Self {
        let mut out = this
            .filter(|omni| omni.free)
            .cloned()
            .unwrap_or_else(Self::empty);
        out.free = true;
        out.lines.push(stroke);
        out
    }

    /// The horizon and the first two lines. The horizon lies flat through
    /// the highest of the four ends, and each line starts from where it
    /// meets it.
    fn with_pair(mut self, first: [[f32; 2]; 2], second: [[f32; 2]; 2]) -> Result<Self, String> {
        if crossing(first, second).is_none() {
            return Err(tr!("omni-ruler-lines-side-by-side"));
        }
        let height = first
            .iter()
            .chain(second.iter())
            .map(|point| point[1])
            .fold(f32::INFINITY, f32::min);
        let (Some(from_first), Some(from_second)) = (meet(first, height), meet(second, height))
        else {
            return Err(tr!("omni-ruler-level-line"));
        };
        self.horizon = Some(height);
        self.lines = vec![
            [from_first, far_end(from_first, first)],
            [from_second, far_end(from_second, second)],
        ];
        Ok(self)
    }

    /// The ruler with one more line: `stroke` from where it meets the
    /// horizon to its far end.
    fn with_line(mut self, stroke: [[f32; 2]; 2]) -> Result<Self, String> {
        let Some(height) = self.horizon else {
            return Err(tr!("omni-ruler-level-line"));
        };
        let Some(from) = meet(stroke, height) else {
            return Err(tr!("omni-ruler-level-line"));
        };
        self.lines.push([from, far_end(from, stroke)]);
        Ok(self)
    }

    /// The ruler with vanishing point `index` (its line's handle on the
    /// horizon) slid along the horizon to `x`. Every line that starts at
    /// the same place moves with it, so a merged vanishing point moves as
    /// one. Within `snap` (picture pixels) of another vanishing point it
    /// snaps onto that one, so letting go there merges the two. Locked, or
    /// with no horizon, it stays as it was.
    #[must_use]
    pub fn vanishing_moved(&self, index: usize, x: f32, snap: f32) -> Self {
        let mut out = self.clone();
        let (Some(height), false) = (self.horizon, self.locked) else {
            return out;
        };
        let Some(from) = self.lines.get(index).map(|line| line[0][0]) else {
            return out;
        };
        let at = self.snapped_x(x, snap, from);
        for line in out.lines.iter_mut() {
            if (line[0][0] - from).abs() <= SAME_PLACE {
                line[0] = [at, height];
            }
        }
        out
    }

    /// Where a vanishing point dragged to `x` lands: the nearest other
    /// vanishing point within `snap` of it (other than the one at `from`),
    /// or `x` itself.
    fn snapped_x(&self, x: f32, snap: f32, from: f32) -> f32 {
        let mut nearest: Option<(f32, f32)> = None;
        for line in &self.lines {
            let other = line[0][0];
            if (other - from).abs() <= SAME_PLACE {
                continue;
            }
            let away = (other - x).abs();
            if away <= snap && nearest.is_none_or(|(_, best)| away < best) {
                nearest = Some((other, away));
            }
        }
        nearest.map_or(x, |(at, _)| at)
    }

    /// The ruler with the intersection where lines `i` and `j` cross dragged
    /// to `to`: both lines turn about their vanishing points to meet there.
    /// Locked, or where `to` would sit level with the horizon, it stays as it
    /// was.
    #[must_use]
    pub fn dot_moved(&self, i: usize, j: usize, to: [f32; 2]) -> Self {
        let mut out = self.clone();
        let Some(height) = self.horizon else {
            return out;
        };
        if self.locked || (to[1] - height).abs() < 1e-3 {
            return out;
        }
        for k in [i, j] {
            if let Some(line) = out.lines.get_mut(k) {
                line[1] = to;
            }
        }
        out
    }

    /// The ruler with its horizon dragged to height `y`. Each vanishing point
    /// keeps its place across and moves only up or down to the new horizon;
    /// the intersections stay where they are, and each line turns to run from
    /// its vanishing point to its first intersection (a line that crosses no
    /// other keeps its far end). Locked, or where that point would sit on the
    /// new horizon, it stays as it was.
    #[must_use]
    pub fn horizon_dragged(&self, y: f32) -> Self {
        let mut out = self.clone();
        if self.locked || self.horizon.is_none() {
            return out;
        }
        let dots = self.intersections();
        let mut lines = Vec::with_capacity(self.lines.len());
        for (index, line) in self.lines.iter().enumerate() {
            let pivot = dots
                .iter()
                .find(|(i, j, _)| *i == index || *j == index)
                .map_or(line[1], |(_, _, at)| *at);
            if (pivot[1] - y).abs() < 1e-3 {
                return out;
            }
            lines.push([[line[0][0], y], pivot]);
        }
        out.horizon = Some(y);
        out.lines = lines;
        out
    }

    /// The ruler with end `end` (0 or 1) of line `line` dragged to `to`,
    /// while it is still a linear ruler.
    #[must_use]
    pub fn end_moved(&self, line: usize, end: usize, to: [f32; 2]) -> Self {
        let mut out = self.clone();
        if let Some(ends) = out.lines.get_mut(line) {
            ends[end.min(1)] = to;
        }
        out
    }

    /// The same ruler moved by `by` (into a layer's own pixels).
    #[must_use]
    pub fn shifted(&self, by: [f32; 2]) -> Self {
        let move_point = |[x, y]: [f32; 2]| [x + by[0], y + by[1]];
        Self {
            lines: self.lines.iter().map(|line| line.map(move_point)).collect(),
            horizon: self.horizon.map(|height| height + by[1]),
            locked: self.locked,
            free: self.free,
        }
    }

    /// The ruler as text, for the picture: `l:` for each line's two ends,
    /// `h:` for the horizon, `lock` when locked, joined by `|`.
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut parts: Vec<String> = self
            .lines
            .iter()
            .map(|[[x0, y0], [x1, y1]]| format!("l:{x0},{y0},{x1},{y1}"))
            .collect();
        if let Some(height) = self.horizon {
            parts.push(format!("h:{height}"));
        }
        if self.free {
            parts.push("free".to_owned());
        }
        if self.locked {
            parts.push("lock".to_owned());
        }
        parts.join("|")
    }

    /// An omni ruler read back from [`Self::to_text`]. Plane corners kept
    /// by an older version are skipped.
    #[must_use]
    pub fn from_text(text: &str) -> Option<Self> {
        let mut out = Self::empty();
        for part in text.split('|') {
            if part == "lock" {
                out.locked = true;
            } else if part == "free" {
                out.free = true;
            } else if let Some(line) = part.strip_prefix("l:") {
                match numbers(line).as_slice() {
                    &[x0, y0, x1, y1] => out.lines.push([[x0, y0], [x1, y1]]),
                    _ => return None,
                }
            } else if let Some(height) = part.strip_prefix("h:") {
                match numbers(height).as_slice() {
                    &[y] => out.horizon = Some(y),
                    _ => return None,
                }
            } else if part.starts_with("p:") {
                continue;
            } else {
                return None;
            }
        }
        let shape_ok = match out.horizon {
            Some(_) => out.lines.len() >= 2 && !out.free,
            None if out.free => !out.lines.is_empty(),
            None => out.lines.len() == 1,
        };
        shape_ok.then_some(out)
    }
}

/// Where `line` meets the flat line at height `y`, or `None` when it runs
/// level and never does.
fn meet([a, b]: [[f32; 2]; 2], y: f32) -> Option<[f32; 2]> {
    let rise = b[1] - a[1];
    if rise.abs() < 1e-6 {
        return None;
    }
    let t = (y - a[1]) / rise;
    Some([a[0] + (b[0] - a[0]) * t, y])
}

/// The end of `stroke` farther from `handle`: the one the line runs to.
fn far_end(handle: [f32; 2], stroke: [[f32; 2]; 2]) -> [f32; 2] {
    let away = |p: [f32; 2]| (p[0] - handle[0]).hypot(p[1] - handle[1]);
    if away(stroke[0]) >= away(stroke[1]) {
        stroke[0]
    } else {
        stroke[1]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A slanted first line, and an upright one that crosses it.
    const SLANT: [[f32; 2]; 2] = [[0.0, 100.0], [100.0, 0.0]];
    const UPRIGHT: [[f32; 2]; 2] = [[50.0, -50.0], [50.0, 50.0]];

    fn near(a: [f32; 2], b: [f32; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3
    }

    fn pair() -> Omni {
        let line = Omni::with_stroke(None, SLANT).unwrap();
        Omni::with_stroke(Some(&line), UPRIGHT).unwrap()
    }

    fn three() -> Omni {
        Omni::with_stroke(Some(&pair()), [[0.0, 0.0], [100.0, 60.0]]).unwrap()
    }

    #[test]
    fn a_line_then_a_crossing_lays_the_horizon() {
        let line = Omni::with_stroke(None, SLANT).unwrap();
        assert_eq!(line.stage(), Stage::Line);
        let pair = pair();
        assert_eq!(pair.stage(), Stage::Perspective);
        assert_eq!(pair.horizon, Some(-50.0));
        assert!(near(pair.lines[0][0], [150.0, -50.0]));
        assert!(near(pair.lines[1][0], [50.0, -50.0]));
        let dots = pair.intersections();
        assert_eq!(dots.len(), 1);
        assert!(near(dots[0].2, [50.0, 50.0]));
    }

    #[test]
    fn each_line_gets_its_own_intersection() {
        let three = three();
        assert_eq!(three.lines.len(), 3);
        let dots = three.intersections();
        assert_eq!(dots.len(), 3);
        assert!(near(dots[0].2, [50.0, 50.0]));
        assert!(near(dots[1].2, [62.5, 37.5]));
        assert!(near(dots[2].2, [50.0, 30.0]));
    }

    #[test]
    fn a_dragged_intersection_turns_its_two_lines_to_meet_there() {
        let moved = pair().dot_moved(0, 1, [80.0, 10.0]);
        assert!(near(moved.intersections()[0].2, [80.0, 10.0]));
        let mut locked = pair();
        locked.locked = true;
        assert_eq!(locked.dot_moved(0, 1, [80.0, 10.0]), locked);
    }

    #[test]
    fn a_vanishing_point_slides_along_the_horizon_and_turns_its_lines() {
        let moved = pair().vanishing_moved(0, 100.0, 0.0);
        assert!(near(moved.lines[0][0], [100.0, -50.0]));
        assert!(near(moved.lines[1][0], [50.0, -50.0]));
        assert!(near(moved.intersections()[0].2, [50.0, 25.0]));
    }

    #[test]
    fn a_vanishing_point_dragged_onto_another_merges_with_it() {
        let merged = pair().vanishing_moved(0, 52.0, 5.0);
        assert!(near(merged.lines[0][0], [50.0, -50.0]));
        assert!(near(merged.lines[1][0], [50.0, -50.0]));
        // Let go out of reach, and it stays apart.
        let apart = pair().vanishing_moved(0, 62.0, 5.0);
        assert!(near(apart.lines[0][0], [62.0, -50.0]));
    }

    #[test]
    fn a_merged_vanishing_point_is_not_an_intersection() {
        let merged = pair().vanishing_moved(0, 52.0, 5.0);
        assert!(
            merged.intersections().is_empty(),
            "{:?}",
            merged.intersections()
        );
    }

    #[test]
    fn merged_vanishing_points_move_as_one() {
        let merged = pair()
            .vanishing_moved(0, 52.0, 5.0)
            .vanishing_moved(1, 80.0, 0.0);
        assert!(near(merged.lines[0][0], [80.0, -50.0]));
        assert!(near(merged.lines[1][0], [80.0, -50.0]));
    }

    #[test]
    fn the_horizon_moves_the_vanishing_points_only_up_and_down_and_the_intersections_stay() {
        let moved = pair().horizon_dragged(0.0);
        assert_eq!(moved.horizon, Some(0.0));
        assert!(near(moved.lines[0][0], [150.0, 0.0]));
        assert!(near(moved.lines[1][0], [50.0, 0.0]));
        assert!(near(moved.intersections()[0].2, [50.0, 50.0]));
        // A far end cannot sit on the horizon: that move is refused.
        assert_eq!(pair().horizon_dragged(50.0), pair());
    }

    #[test]
    fn locked_the_vanishing_points_and_the_horizon_stay() {
        let mut locked = pair();
        locked.locked = true;
        assert_eq!(locked.horizon_dragged(0.0), locked);
        assert_eq!(locked.vanishing_moved(0, 100.0, 0.0), locked);
    }

    #[test]
    fn free_strokes_are_lines_with_two_ends_and_no_horizon() {
        let one = Omni::with_free_stroke(None, SLANT);
        let two = Omni::with_free_stroke(Some(&one), UPRIGHT);
        assert!(two.free);
        assert_eq!(two.horizon, None);
        assert_eq!(two.lines, vec![SLANT, UPRIGHT]);
        // They cross, but a free ruler shows no intersection.
        assert!(two.intersections().is_empty());
        assert_eq!(Omni::from_text(&two.to_text()), Some(two));
    }

    #[test]
    fn changing_between_free_and_perspective_starts_over() {
        let free = Omni::with_free_stroke(None, SLANT);
        let perspective = Omni::with_stroke(Some(&free), UPRIGHT).unwrap();
        assert!(!perspective.free);
        assert_eq!(perspective.lines, vec![UPRIGHT]);
        let back = Omni::with_free_stroke(Some(&pair()), SLANT);
        assert!(back.free);
        assert_eq!(back.lines, vec![SLANT]);
    }

    #[test]
    fn parallel_lines_do_not_lay_the_horizon() {
        let line = Omni::with_stroke(None, SLANT).unwrap();
        assert!(Omni::with_stroke(Some(&line), [[0.0, 150.0], [100.0, 50.0]]).is_err());
    }

    #[test]
    fn a_level_line_cannot_meet_the_horizon() {
        let level = Omni::with_stroke(None, [[0.0, 0.0], [100.0, 0.0]]).unwrap();
        assert!(Omni::with_stroke(Some(&level), UPRIGHT).is_err());
        assert!(Omni::with_stroke(Some(&pair()), [[0.0, 0.0], [100.0, 0.0]]).is_err());
    }

    #[test]
    fn the_text_reads_back() {
        let many = three();
        let mut locked = many.clone();
        locked.locked = true;
        for omni in [many, locked] {
            assert_eq!(Omni::from_text(&omni.to_text()), Some(omni));
        }
    }
}
