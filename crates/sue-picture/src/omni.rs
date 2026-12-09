//! The omni ruler: one ruler that stands for the perspective, guide and
//! figure rulers. It starts as a flat square, which the person turns into
//! any quadrilateral (the same projective mapping as the transform's Free
//! Transform, from [`crate::transform`]). Its two vanishing points are the
//! crossings of its opposite edges, and each can be locked. Its two far
//! points extend outward into a cube of `depth`, and `copies` cubes are laid
//! along the depth axis, as the Array modifier does in Blender.
//!
//! Kept on the picture as text, like the other rulers, under [`OMNI`].

use sue_core::{Arena, EntityId, Value};

use crate::doc::Edit;
use crate::rulers;
use crate::transform::{Quad, on_quad, rotated};

/// The property the omni ruler is kept under on the picture.
pub const OMNI: &str = "ruler.omni";

/// One omni ruler.
#[derive(Clone, Debug, PartialEq)]
pub struct Omni {
    /// The front face: top left, top right, bottom right, bottom left, in
    /// picture pixels.
    pub corners: Quad,
    /// Whether the vanishing points are locked: the horizontal one (where
    /// the top and bottom edges meet) and the vertical one (left and right).
    pub locks: [bool; 2],
    /// How far a cube extends from the front face, in picture pixels (0 is
    /// a flat ruler).
    pub depth: f32,
    /// How many cubes the array lays, the first included (at least 1).
    pub copies: u32,
}

impl Omni {
    /// The flat square a new omni ruler starts as: a third of the shorter
    /// side of a `width` by `height` picture, in its middle.
    #[must_use]
    pub fn flat([width, height]: [u32; 2]) -> Self {
        let (w, h) = (width as f32, height as f32);
        let side = w.min(h) / 3.0;
        Self {
            corners: rotated([w / 2.0, h / 2.0], side, side, [1.0, 1.0], 0.0),
            locks: [false, false],
            depth: 0.0,
            copies: 1,
        }
    }

    /// The vanishing points, the horizontal one then the vertical one: where
    /// the opposite edges of the front face meet. `None` for an edge pair
    /// that runs parallel (a square has none).
    #[must_use]
    pub fn vanishing_points(&self) -> [Option<[f32; 2]>; 2] {
        let [c0, c1, c2, c3] = self.corners;
        [
            rulers::crossing([c0, c1], [c3, c2]),
            rulers::crossing([c0, c3], [c1, c2]),
        ]
    }

    /// Where the square point `uv` (0 to 1 each way) lands on the front face.
    #[must_use]
    pub fn map(&self, uv: [f32; 2]) -> [f32; 2] {
        on_quad(&self.corners, uv)
    }

    /// The direction a cube extends in: from the front face toward the first
    /// vanishing point, or straight down the picture when there is none.
    /// (Which vanishing point is the depth direction is not settled yet.)
    #[must_use]
    pub fn depth_axis(&self) -> [f32; 2] {
        let [c0, _, _, c2] = self.corners;
        let centre = [(c0[0] + c2[0]) / 2.0, (c0[1] + c2[1]) / 2.0];
        match self.vanishing_points()[0] {
            Some(point) => unit([point[0] - centre[0], point[1] - centre[1]]).unwrap_or([0.0, 1.0]),
            None => [0.0, 1.0],
        }
    }

    /// The front face of each copy of the array: copy `i` is moved `i` cube
    /// depths along the depth axis. Its back face is that quad moved one
    /// more depth.
    #[must_use]
    pub fn instances(&self) -> Vec<Quad> {
        let [ax, ay] = self.depth_axis();
        (0..self.copies)
            .map(|i| {
                let step = self.depth * i as f32;
                self.corners
                    .map(|[x, y]| [x + ax * step, y + ay * step])
            })
            .collect()
    }

    /// The ruler as text, for the picture.
    #[must_use]
    pub fn to_text(&self) -> String {
        let corners = self
            .corners
            .iter()
            .map(|[x, y]| format!("{x},{y}"))
            .collect::<Vec<_>>()
            .join(";");
        format!(
            "{corners}|{},{}|{}|{}",
            u8::from(self.locks[0]),
            u8::from(self.locks[1]),
            self.depth,
            self.copies
        )
    }

    /// A ruler read back from [`Self::to_text`].
    #[must_use]
    pub fn from_text(text: &str) -> Option<Self> {
        let fields: Vec<&str> = text.split('|').collect();
        let &[corners, locks, depth, copies] = fields.as_slice() else {
            return None;
        };
        let points: Vec<[f32; 2]> = corners
            .split(';')
            .map(|point| {
                let (x, y) = point.split_once(',')?;
                Some([x.parse().ok()?, y.parse().ok()?])
            })
            .collect::<Option<_>>()?;
        let corners: Quad = points.try_into().ok()?;
        let (a, b) = locks.split_once(',')?;
        let depth: f32 = depth.parse().ok()?;
        let copies: u32 = copies.parse().ok()?;
        (depth.is_finite() && depth >= 0.0 && copies >= 1).then_some(Self {
            corners,
            locks: [a == "1", b == "1"],
            depth,
            copies,
        })
    }

    /// The omni ruler on `picture`, if there is one.
    #[must_use]
    pub fn of(arena: &Arena, picture: EntityId) -> Option<Self> {
        let entity = arena.get_by_id(picture).ok()?;
        entity
            .property(OMNI)
            .and_then(Value::as_str)
            .and_then(Self::from_text)
    }

    /// The edit that puts `omni` on `picture` (or takes it away), as one
    /// undo step named `label`.
    #[must_use]
    pub fn edit(picture: EntityId, omni: Option<&Self>, label: &str) -> Edit {
        rulers::edit(picture, OMNI, omni.map(Self::to_text), label)
    }
}

/// `v` as a unit vector, or `None` for a zero vector.
fn unit([x, y]: [f32; 2]) -> Option<[f32; 2]> {
    let length = x.hypot(y);
    (length > 1e-6).then(|| [x / length, y / length])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_square_has_no_vanishing_points() {
        let omni = Omni::flat([900, 600]);
        assert_eq!(omni.vanishing_points(), [None, None]);
        assert_eq!(omni.copies, 1);
        assert_eq!(omni.depth, 0.0);
    }

    #[test]
    fn a_trapezoid_meets_its_sides_in_a_vanishing_point() {
        let omni = Omni {
            corners: [[0.0, 0.0], [100.0, 0.0], [80.0, 100.0], [20.0, 100.0]],
            locks: [false, false],
            depth: 0.0,
            copies: 1,
        };
        let [horizontal, vertical] = omni.vanishing_points();
        assert_eq!(horizontal, None, "top and bottom run level");
        let point = vertical.expect("the sides meet");
        assert!((point[0] - 50.0).abs() < 1e-3 && (point[1] - 250.0).abs() < 1e-3, "{point:?}");
    }

    #[test]
    fn the_text_reads_back_as_it_was_written() {
        let omni = Omni {
            corners: [[1.5, 2.0], [100.0, 2.0], [100.0, 90.0], [1.5, 90.0]],
            locks: [true, false],
            depth: 40.0,
            copies: 3,
        };
        assert_eq!(Omni::from_text(&omni.to_text()), Some(omni));
        assert_eq!(Omni::from_text("garbage"), None);
        // A negative depth is not a ruler.
        assert_eq!(Omni::from_text("0,0;10,0;10,10;0,10|0,0|-5|1"), None);
    }

    #[test]
    fn copies_are_laid_one_depth_apart_along_the_depth_axis() {
        let omni = Omni {
            corners: [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]],
            locks: [false, false],
            depth: 10.0,
            copies: 3,
        };
        let instances = omni.instances();
        assert_eq!(instances.len(), 3);
        let offsets: Vec<f32> = instances.iter().map(|quad| quad[0][1]).collect();
        assert_eq!(offsets, [0.0, 10.0, 20.0]);
    }
}
