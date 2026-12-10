//! Rulers, as in Clip Studio Paint: special rulers
//! (parallel lines, radial lines, concentric circles), the symmetrical
//! ruler, and the omni ruler (a line that becomes a horizon with lines to
//! vanishing points).
//! Each is kept on the picture as text, so it undoes, saves and opens
//! again with it.
//!
//! A stroke follows them while snapping is on (Snap to Ruler for the
//! curve, figure, pen and omni rulers, Snap to Special Ruler for the
//! special ones): once the pen has moved a little, the guide through where
//! it began that runs most like the pen is chosen, and every point after is
//! put on it. A free omni ruler's lines are instanced copies, and a stroke
//! follows the one nearest where it begins.
//!
//! The Special Ruler is deprecated: it is no longer laid, but a picture
//! that has one keeps it, drawn and followed as before.

use sue_core::txn::SetProperty;
use sue_core::{Arena, EntityId, Value};

use crate::doc::Edit;

mod omni;
pub use omni::{CopyKind, Instance as OmniInstance, MAX_COPIES, Omni};

/// The special ruler, deprecated: no longer laid, kept for pictures that
/// have one ([`Special::to_text`]).
pub const SPECIAL: &str = "ruler.special";
/// The symmetrical ruler: its center and angle (radians), `x,y,angle`.
pub const SYMMETRY: &str = "ruler.symmetry";
/// Curve, figure and pen rulers: paths joined by `|`, each `o:` (open) or
/// `c:` (closed) and its points `x,y x,y ...`.
pub const PATHS: &str = "ruler.paths";
/// The omni ruler: its lines, horizon and lock ([`Omni::to_text`]).
pub const OMNI: &str = "ruler.omni";
/// Every ruler a picture keeps.
pub const ALL: [&str; 4] = [SPECIAL, SYMMETRY, PATHS, OMNI];
/// The rulers move with the layer they belong to (`Bool`; Link Ruler to
/// Layer).
pub const LINK_LAYER: &str = "ruler.link_layer";
/// Where the rulers' layer was when they were linked to it, `x,y`: they
/// show moved by how far it has moved since.
pub const ANCHOR: &str = "ruler.anchor";

/// A ruler along a path: a curve ruler, a figure ruler or one drawn with
/// the ruler pen (picture pixels).
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    /// Its points, close enough together to follow.
    pub points: Vec<[f32; 2]>,
    /// The last point joins the first.
    pub closed: bool,
}

impl Path {
    /// A Bezier curve ruler: from the first of `points` to the last, the
    /// ones between pulling it (one for a quadratic curve, two for a
    /// cubic), sampled every 2 pixels or so.
    #[must_use]
    pub fn bezier(points: &[[f32; 2]]) -> Self {
        let n = points.len();
        if n < 3 {
            return Self::curve(points);
        }
        let reach: f32 = points
            .windows(2)
            .map(|pair| distance(pair[0], pair[1]))
            .sum();
        let steps = (reach / 2.0).ceil().clamp(8.0, 2000.0) as usize;
        // De Casteljau: the curve of any number of points.
        let at = |t: f32| {
            let mut work = points.to_vec();
            for round in 1..n {
                for index in 0..n - round {
                    let (a, b) = (work[index], work[index + 1]);
                    work[index] = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                }
            }
            work[0]
        };
        Self {
            points: (0..=steps)
                .map(|step| at(step as f32 / steps as f32))
                .collect(),
            closed: false,
        }
    }

    /// A curve ruler through `points`: a smooth curve (Catmull-Rom) sampled
    /// every 2 pixels.
    #[must_use]
    pub fn curve(points: &[[f32; 2]]) -> Self {
        let mut out = Vec::new();
        for index in 0..points.len().saturating_sub(1) {
            let p1 = points[index];
            let p2 = points[index + 1];
            let p0 = if index == 0 { p1 } else { points[index - 1] };
            let p3 = points.get(index + 2).copied().unwrap_or(p2);
            let steps = (distance(p1, p2) / 2.0).ceil().max(1.0) as usize;
            for step in 0..steps {
                let u = step as f32 / steps as f32;
                let (u2, u3) = (u * u, u * u * u);
                out.push([0, 1].map(|axis| {
                    0.5 * (2.0 * p1[axis]
                        + (p2[axis] - p0[axis]) * u
                        + (2.0 * p0[axis] - 5.0 * p1[axis] + 4.0 * p2[axis] - p3[axis]) * u2
                        + (3.0 * p1[axis] - p0[axis] - 3.0 * p2[axis] + p3[axis]) * u3)
                }));
            }
        }
        out.extend(points.last());
        Self {
            points: out,
            closed: false,
        }
    }

    /// A figure ruler: the rectangle or (with `ellipse`) the ellipse in the
    /// box from `a` to `b`.
    #[must_use]
    pub fn figure(a: [f32; 2], b: [f32; 2], ellipse: bool) -> Self {
        let (min, max) = (
            [a[0].min(b[0]), a[1].min(b[1])],
            [a[0].max(b[0]), a[1].max(b[1])],
        );
        let points = if ellipse {
            let center = [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0];
            let radius = [(max[0] - min[0]) / 2.0, (max[1] - min[1]) / 2.0];
            (0..96)
                .map(|step| {
                    let theta = step as f32 * std::f32::consts::TAU / 96.0;
                    [
                        center[0] + radius[0] * theta.cos(),
                        center[1] + radius[1] * theta.sin(),
                    ]
                })
                .collect()
        } else {
            vec![min, [max[0], min[1]], max, [min[0], max[1]]]
        };
        Self {
            points,
            closed: true,
        }
    }

    fn text(&self) -> String {
        let points: Vec<String> = self
            .points
            .iter()
            .map(|[x, y]| format!("{x},{y}"))
            .collect();
        format!(
            "{}:{}",
            if self.closed { "c" } else { "o" },
            points.join(" ")
        )
    }

    fn from_text(text: &str) -> Option<Self> {
        let (kind, points) = text.split_once(':')?;
        let points: Vec<[f32; 2]> = points
            .split_whitespace()
            .map(|point| match numbers(point).as_slice() {
                &[x, y] => Some([x, y]),
                _ => None,
            })
            .collect::<Option<_>>()?;
        (points.len() >= 2).then_some(Self {
            points,
            closed: kind == "c",
        })
    }

    /// The segments to follow, the closing one too.
    fn segments(&self) -> impl Iterator<Item = ([f32; 2], [f32; 2])> + '_ {
        let closing = self
            .closed
            .then(|| (self.points[self.points.len() - 1], self.points[0]));
        self.points
            .windows(2)
            .map(|pair| (pair[0], pair[1]))
            .chain(closing)
    }

    /// The point of the path nearest `p`, and the direction there.
    fn nearest(&self, p: [f32; 2]) -> ([f32; 2], [f32; 2]) {
        let mut best = (self.points[0], [1.0, 0.0], f32::INFINITY);
        for (a, b) in self.segments() {
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let length = dx * dx + dy * dy;
            let t = if length > 0.0 {
                (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let at = [a[0] + dx * t, a[1] + dy * t];
            let away = distance(at, p);
            if away < best.2 {
                best = (at, unit([dx, dy]).unwrap_or([1.0, 0.0]), away);
            }
        }
        (best.0, best.1)
    }
}

fn numbers(text: &str) -> Vec<f32> {
    text.split(',')
        .filter_map(|value| value.trim().parse().ok())
        .collect()
}

/// `v` at length 1, or `None` when it has none.
fn unit([x, y]: [f32; 2]) -> Option<[f32; 2]> {
    let length = x.hypot(y);
    (length > 1e-4).then(|| [x / length, y / length])
}

fn distance(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// How many times a symmetrical ruler of `lines` turns around its middle;
/// Clip Studio Paint counts the mirrored lines among them.
#[must_use]
pub const fn turns(lines: u32, mirror: bool) -> u32 {
    let lines = if lines == 0 { 1 } else { lines };
    if mirror { lines.div_ceil(2) } else { lines }
}

/// A special ruler.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Special {
    /// Lines at an angle (radians).
    Parallel(f32),
    /// Lines through a center.
    Radial([f32; 2]),
    /// Circles around a center.
    Concentric([f32; 2]),
}

impl Special {
    /// The kinds of special ruler, in order (for pictures that have one).
    pub const NAMES: [&str; 3] = ["Parallel line", "Radial line", "Concentric circle"];

    /// The ruler as text, for the picture.
    #[must_use]
    pub fn to_text(&self) -> String {
        match *self {
            Self::Parallel(angle) => format!("parallel:{angle}"),
            Self::Radial([x, y]) => format!("radial:{x},{y}"),
            Self::Concentric([x, y]) => format!("concentric:{x},{y}"),
        }
    }

    /// A ruler read back from [`Self::to_text`].
    #[must_use]
    pub fn from_text(text: &str) -> Option<Self> {
        let (kind, values) = text.split_once(':')?;
        match (kind, numbers(values).as_slice()) {
            ("parallel", &[angle]) => Some(Self::Parallel(angle)),
            ("radial", &[x, y]) => Some(Self::Radial([x, y])),
            ("concentric", &[x, y]) => Some(Self::Concentric([x, y])),
            _ => None,
        }
    }

    fn shifted(self, [dx, dy]: [f32; 2]) -> Self {
        match self {
            Self::Parallel(angle) => Self::Parallel(angle),
            Self::Radial([x, y]) => Self::Radial([x + dx, y + dy]),
            Self::Concentric([x, y]) => Self::Concentric([x + dx, y + dy]),
        }
    }
}

/// Where two lines, each through two points, cross; `None` when they run
/// parallel (Add vanishing point).
#[must_use]
pub fn crossing([a, b]: [[f32; 2]; 2], [c, d]: [[f32; 2]; 2]) -> Option<[f32; 2]> {
    let (r, s) = ([b[0] - a[0], b[1] - a[1]], [d[0] - c[0], d[1] - c[1]]);
    let cross = r[0] * s[1] - r[1] * s[0];
    let scale = r[0].hypot(r[1]) * s[0].hypot(s[1]);
    if scale <= 0.0 || cross.abs() < scale * 1e-3 {
        return None;
    }
    let t = ((c[0] - a[0]) * s[1] - (c[1] - a[1]) * s[0]) / cross;
    Some([a[0] + r[0] * t, a[1] + r[1] * t])
}

/// A line, circle or path a stroke follows.
#[derive(Clone, Debug, PartialEq)]
pub enum Guide {
    /// The line through `origin` along `direction` (length 1).
    Line {
        /// A point on it.
        origin: [f32; 2],
        /// Its direction.
        direction: [f32; 2],
    },
    /// The circle around `center`, `radius` from it.
    Circle {
        /// Its middle.
        center: [f32; 2],
        /// Its radius.
        radius: f32,
    },
    /// A curve, figure or pen ruler.
    Path(Path),
}

impl Guide {
    /// The point of the guide nearest `p`.
    #[must_use]
    pub fn project(&self, p: [f32; 2]) -> [f32; 2] {
        match *self {
            Self::Line { origin, direction } => {
                let t = (p[0] - origin[0]) * direction[0] + (p[1] - origin[1]) * direction[1];
                [origin[0] + direction[0] * t, origin[1] + direction[1] * t]
            }
            Self::Circle { center, radius } => {
                let out = unit([p[0] - center[0], p[1] - center[1]]).unwrap_or([1.0, 0.0]);
                [center[0] + out[0] * radius, center[1] + out[1] * radius]
            }
            Self::Path(ref path) => path.nearest(p).0,
        }
    }

    /// How closely the guide at `at` runs along `toward` (length 1), 0 to 1.
    fn along(&self, at: [f32; 2], toward: [f32; 2]) -> f32 {
        let tangent = match *self {
            Self::Line { direction, .. } => Some(direction),
            Self::Circle { center, .. } => {
                unit([at[0] - center[0], at[1] - center[1]]).map(|out| [-out[1], out[0]])
            }
            Self::Path(ref path) => Some(path.nearest(at).1),
        };
        tangent.map_or(0.0, |[x, y]| (x * toward[0] + y * toward[1]).abs())
    }
}

/// A picture's rulers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rulers {
    /// The special ruler.
    pub special: Option<Special>,
    /// The symmetrical ruler's center and angle.
    pub symmetry: Option<([f32; 2], f32)>,
    /// Curve, figure and pen rulers.
    pub paths: Vec<Path>,
    /// The omni ruler.
    pub omni: Option<Omni>,
}

impl Rulers {
    /// The rulers on `picture` where they show: moved with their layer
    /// since they were linked to it ([`link_shift`]).
    #[must_use]
    pub fn of(arena: &Arena, picture: EntityId) -> Self {
        let stored = Self::stored(arena, picture);
        let shift = link_shift(arena, picture);
        if shift == [0.0, 0.0] {
            stored
        } else {
            stored.shifted(shift)
        }
    }

    /// The rulers as `picture` keeps them, not moved with their layer.
    #[must_use]
    pub fn stored(arena: &Arena, picture: EntityId) -> Self {
        let Ok(entity) = arena.get_by_id(picture) else {
            return Self::default();
        };
        Self::read(|key| entity.property(key).and_then(Value::as_str))
    }

    /// The rulers `seen` while `editing` is the layer edited: none where
    /// their showing area leaves it out.
    #[must_use]
    pub fn seen(arena: &Arena, picture: EntityId, editing: Option<EntityId>) -> Self {
        if shown(arena, picture, editing) {
            Self::of(arena, picture)
        } else {
            Self::default()
        }
    }

    /// The rulers that `text` gives for each key.
    fn read<'t>(text: impl Fn(&str) -> Option<&'t str>) -> Self {
        Self {
            special: text(SPECIAL).and_then(Special::from_text),
            symmetry: text(SYMMETRY).and_then(|text| match numbers(text).as_slice() {
                &[x, y, angle] => Some(([x, y], angle)),
                _ => None,
            }),
            paths: text(PATHS)
                .map(|text| text.split('|').filter_map(Path::from_text).collect())
                .unwrap_or_default(),
            omni: text(OMNI).and_then(Omni::from_text),
        }
    }

    /// The rulers that hold only `text` under `key` (a ruler's text as it
    /// was before a drag).
    #[must_use]
    pub fn from_key_text(key: &str, text: Option<&str>) -> Self {
        Self::read(|wanted| if wanted == key { text } else { None })
    }

    /// `true` when there is no ruler.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The same rulers moved by `by` (into a layer's own pixels).
    #[must_use]
    pub fn shifted(&self, by: [f32; 2]) -> Self {
        let move_point = |[x, y]: [f32; 2]| [x + by[0], y + by[1]];
        Self {
            special: self.special.map(|special| special.shifted(by)),
            symmetry: self
                .symmetry
                .map(|(center, angle)| (move_point(center), angle)),
            paths: self
                .paths
                .iter()
                .map(|path| Path {
                    points: path.points.iter().copied().map(move_point).collect(),
                    closed: path.closed,
                })
                .collect(),
            omni: self.omni.as_ref().map(|omni| omni.shifted(by)),
        }
    }

    /// The handle of a ruler within `reach` of `p`, nearest first.
    #[must_use]
    pub fn handle_at(&self, p: [f32; 2], reach: f32) -> Option<Handle> {
        let mut handles: Vec<(Handle, [f32; 2])> = Vec::new();
        if let Some(omni) = &self.omni {
            for (i, j, at) in omni.intersections() {
                handles.push((Handle::OmniDot(i, j), at));
            }
            if omni.horizon.is_some() {
                for (index, line) in omni.lines.iter().enumerate() {
                    handles.push((Handle::OmniHorizon(index), line[0]));
                }
            } else {
                for (line, ends) in omni.lines.iter().enumerate() {
                    handles.push((Handle::OmniEnd(line, 0), ends[0]));
                    handles.push((Handle::OmniEnd(line, 1), ends[1]));
                }
            }
        }
        handles
            .into_iter()
            .map(|(handle, at)| (handle, distance(at, p)))
            .filter(|(_, away)| *away <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(handle, _)| handle)
    }

    /// The omni ruler's horizon when `p` is within `reach` of it: the
    /// handle a double-click takes up, to be dragged up or down.
    #[must_use]
    pub fn horizon_at(&self, p: [f32; 2], reach: f32) -> Option<Handle> {
        let height = self.omni.as_ref()?.horizon?;
        ((p[1] - height).abs() <= reach).then_some(Handle::Horizon)
    }

    /// The rulers with `handle` dragged to `to`. An omni ruler's vanishing
    /// point snaps onto another within `snap` (picture pixels).
    #[must_use]
    pub fn moved(&self, handle: Handle, to: [f32; 2], snap: f32) -> Self {
        let mut out = self.clone();
        match handle {
            Handle::OmniDot(i, j) => {
                out.omni = out.omni.as_ref().map(|omni| omni.dot_moved(i, j, to));
            }
            Handle::OmniEnd(line, end) => {
                out.omni = out.omni.as_ref().map(|omni| omni.end_moved(line, end, to));
            }
            Handle::OmniHorizon(index) => {
                out.omni = out.omni.as_ref().map(|omni| omni.vanishing_moved(index, to[0], snap));
            }
            Handle::Horizon => {
                out.omni = out.omni.as_ref().map(|omni| omni.horizon_dragged(to[1]));
            }
        }
        out
    }

    /// These rulers with a free omni ruler instanced as `copies` of `kind`.
    #[must_use]
    pub fn instanced(mut self, copies: u32, kind: CopyKind) -> Self {
        self.omni = self.omni.map(|omni| omni.with_copies(copies, kind));
        self
    }

    /// The text `key` holds for these rulers (`None` when there is none).
    #[must_use]
    pub fn text(&self, key: &str) -> Option<String> {
        match key {
            SPECIAL => self.special.map(|special| special.to_text()),
            SYMMETRY => self
                .symmetry
                .map(|([x, y], angle)| format!("{x},{y},{angle}")),
            PATHS => (!self.paths.is_empty()).then(|| {
                self.paths
                    .iter()
                    .map(Path::text)
                    .collect::<Vec<_>>()
                    .join("|")
            }),
            OMNI => self.omni.as_ref().map(Omni::to_text),
            _ => None,
        }
    }
}

/// How far `picture`'s rulers show from where they are kept: how far the
/// layer they belong to has moved since Link Ruler to Layer linked them
/// (nothing while they are not linked).
#[must_use]
pub fn link_shift(arena: &Arena, picture: EntityId) -> [f32; 2] {
    let Ok(entity) = arena.get_by_id(picture) else {
        return [0.0, 0.0];
    };
    let linked = entity
        .property(LINK_LAYER)
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let owner = entity.property(LAYER).and_then(Value::as_entity);
    let (true, Some(owner)) = (linked, owner) else {
        return [0.0, 0.0];
    };
    let Ok(layer) = arena.get_by_id(owner) else {
        return [0.0, 0.0];
    };
    let now = sue_model::picture::LayerStyle::of(layer).offset;
    let anchor = entity
        .property(ANCHOR)
        .and_then(Value::as_str)
        .map(numbers)
        .and_then(|values| match values.as_slice() {
            &[x, y] => Some([x, y]),
            _ => None,
        })
        .unwrap_or([0.0, 0.0]);
    [now[0] as f32 - anchor[0], now[1] as f32 - anchor[1]]
}

/// `true` while `picture`'s rulers move with their layer (Link Ruler to
/// Layer).
#[must_use]
pub fn layer_linked(arena: &Arena, picture: EntityId) -> bool {
    flag(arena, picture, LINK_LAYER)
}

fn flag(arena: &Arena, picture: EntityId, key: &str) -> bool {
    arena
        .get_by_id(picture)
        .ok()
        .and_then(|entity| entity.property(key))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// The edit that sets `key` of `picture` to `text`, a ruler where it
/// shows ([`Rulers::of`]): kept where that is before the rulers moved
/// with their layer, so it shows where it was laid. Named `label`.
#[must_use]
pub fn edit_shown(
    arena: &Arena,
    picture: EntityId,
    key: &str,
    text: Option<String>,
    label: &str,
) -> Edit {
    edit(picture, key, kept_text(arena, picture, key, text), label)
}

/// `text`, ruler `key` where it shows, as `picture` keeps it: moved back
/// by how far the rulers' layer moved since they were linked to it.
#[must_use]
pub fn kept_text(
    arena: &Arena,
    picture: EntityId,
    key: &str,
    text: Option<String>,
) -> Option<String> {
    let shift = link_shift(arena, picture);
    match text {
        Some(text) if shift != [0.0, 0.0] => {
            Rulers::read(|wanted| (wanted == key).then_some(text.as_str()))
                .shifted([-shift[0], -shift[1]])
                .text(key)
                .or(Some(text))
        }
        other => other,
    }
}

/// The edit that links `picture`'s rulers to their layer (`on`) or
/// unlinks them, named `label`; the rulers stay where they show. Linked
/// with no layer of their own, they take `current`. `None` when there is
/// no such layer.
#[must_use]
pub fn link_layer_edit(
    arena: &Arena,
    picture: EntityId,
    on: bool,
    current: Option<EntityId>,
    label: &str,
) -> Option<Edit> {
    let entity = arena.get_by_id(picture).ok()?;
    if on {
        let owner = entity
            .property(LAYER)
            .and_then(Value::as_entity)
            .filter(|owner| arena.get_by_id(*owner).is_ok())
            .or(current)?;
        let at = sue_model::picture::LayerStyle::of(arena.get_by_id(owner).ok()?).offset;
        let mut out = Edit::new(label)
            .then(SetProperty::new(picture, LINK_LAYER, true))
            .then(SetProperty::new(
                picture,
                ANCHOR,
                format!("{},{}", at[0], at[1]),
            ));
        if entity.property(LAYER).and_then(Value::as_entity) != Some(owner) {
            out = out.then(SetProperty::new(picture, LAYER, Value::Entity(owner)));
        }
        return Some(out);
    }
    // The rulers kept where they show now, then no link.
    let shown = Rulers::of(arena, picture);
    let mut out = Edit::new(label);
    if link_shift(arena, picture) != [0.0, 0.0] {
        for key in ALL {
            if let Some(text) = shown.text(key) {
                out = out.then(SetProperty::new(picture, key, text));
            }
        }
    }
    Some(
        out.then(SetProperty::remove(picture, LINK_LAYER))
            .then(SetProperty::remove(picture, ANCHOR)),
    )
}

/// A part of a ruler that can be dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    /// Where two of an omni ruler's lines cross, by the two lines.
    OmniDot(usize, usize),
    /// One end of an omni ruler's line: the line, then the end.
    OmniEnd(usize, usize),
    /// A vanishing point: one of an omni ruler's lines' handles on its horizon.
    OmniHorizon(usize),
    /// The omni ruler's horizon itself, dragged up or down.
    Horizon,
}

impl Handle {
    /// The picture property it changes.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::OmniDot(..) | Self::OmniEnd(..) | Self::OmniHorizon(_) | Self::Horizon => OMNI,
        }
    }
}

/// The layer the rulers belong to (`Entity`); none: the whole picture.
pub const LAYER: &str = "ruler.layer";
/// Where the rulers show ([`ShowRange::id`], `Text`); none: everywhere.
pub const RANGE: &str = "ruler.range";

/// Where a picture's rulers show and guide strokes, as Clip Studio
/// Paint's ruler show range: by the layer they belong to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ShowRange {
    /// While any layer is edited.
    #[default]
    AllLayers,
    /// While a layer in the same folder as the ruler's layer is edited.
    SameFolder,
    /// Only while the ruler's own layer is edited.
    EditingLayer,
}

impl ShowRange {
    /// Every choice, in the menu's order.
    pub const ALL: [Self; 3] = [Self::AllLayers, Self::SameFolder, Self::EditingLayer];

    /// Its stable name in saved pictures.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::AllLayers => "all_layers",
            Self::SameFolder => "same_folder",
            Self::EditingLayer => "editing_layer",
        }
    }

    /// The choice named `id`.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|range| range.id() == id)
    }

    /// What people read.
    #[must_use]
    pub fn label(self) -> String {
        match self {
            Self::AllLayers => tr!("ruler-show-in-all-layers"),
            Self::SameFolder => tr!("ruler-show-in-same-folder"),
            Self::EditingLayer => tr!("ruler-show-when-editing-target"),
        }
    }

    /// Where `picture`'s rulers show (everywhere when it says nothing, as
    /// every picture made before the show range).
    #[must_use]
    pub fn of(arena: &Arena, picture: EntityId) -> Self {
        arena
            .get_by_id(picture)
            .ok()
            .and_then(|entity| entity.property(RANGE))
            .and_then(Value::as_str)
            .and_then(Self::from_id)
            .unwrap_or_default()
    }

    /// The edit that sets `picture`'s rulers to belong to `layer` and show
    /// as `self` says, named `label`; one undo step.
    #[must_use]
    pub fn edit(self, picture: EntityId, layer: Option<EntityId>, label: &str) -> Edit {
        let range = match self {
            Self::AllLayers => SetProperty::remove(picture, RANGE),
            other => SetProperty::new(picture, RANGE, other.id()),
        };
        Edit::new(label).then(range).then(match layer {
            Some(layer) => SetProperty::new(picture, LAYER, Value::Entity(layer)),
            None => SetProperty::remove(picture, LAYER),
        })
    }
}

/// `true` if `picture`'s rulers show (and guide strokes) while `editing`
/// is the layer being edited.
#[must_use]
pub fn shown(arena: &Arena, picture: EntityId, editing: Option<EntityId>) -> bool {
    let owner = arena
        .get_by_id(picture)
        .ok()
        .and_then(|entity| entity.property(LAYER))
        .and_then(Value::as_entity);
    let Some(owner) = owner else {
        return true;
    };
    match ShowRange::of(arena, picture) {
        ShowRange::AllLayers => true,
        ShowRange::EditingLayer => editing == Some(owner),
        ShowRange::SameFolder => editing.is_some_and(|editing| {
            crate::doc::folder_of(arena, editing) == crate::doc::folder_of(arena, owner)
        }),
    }
}

/// The edit that sets `key` of `picture` to `value`, or takes it away for
/// `None`, named `label`.
#[must_use]
pub fn edit(picture: EntityId, key: &str, value: Option<String>, label: &str) -> Edit {
    Edit::new(label).then(match value {
        Some(value) => SetProperty::new(picture, key, value),
        None => SetProperty::remove(picture, key),
    })
}

/// A stroke following rulers: still choosing its guide, then on it.
#[derive(Clone, Debug, PartialEq)]
pub enum Snap {
    /// Waiting for the pen to move from `start` to choose among `guides`.
    Choosing {
        /// Where the stroke began.
        start: [f32; 2],
        /// The guides through it.
        guides: Vec<Guide>,
    },
    /// Following its guide.
    On(Guide),
}

impl Snap {
    /// A stroke beginning at `start` (layer pixels, the layer at
    /// `offset`) within `reach` of a line of the grid every `step`
    /// picture pixels follows that line (View, Snap to Grid); near a
    /// crossing it goes along whichever line the pen heads down.
    #[must_use]
    pub fn grid(start: [f32; 2], offset: [f32; 2], step: f32, reach: f32) -> Option<Self> {
        if step <= 0.0 {
            return None;
        }
        let picture = [start[0] + offset[0], start[1] + offset[1]];
        let near = |value: f32| (value / step).round() * step;
        let (x, y) = (near(picture[0]), near(picture[1]));
        let mut guides = Vec::new();
        if (picture[0] - x).abs() <= reach {
            guides.push(Guide::Line {
                origin: [x - offset[0], start[1]],
                direction: [0.0, 1.0],
            });
        }
        if (picture[1] - y).abs() <= reach {
            guides.push(Guide::Line {
                origin: [start[0], y - offset[1]],
                direction: [1.0, 0.0],
            });
        }
        match guides.len() {
            0 => None,
            1 => guides.pop().map(Self::On),
            _ => Some(Self::Choosing { start, guides }),
        }
    }

    /// A stroke beginning at `start` following `rulers`: the curve, figure
    /// and pen rulers with `ruler` on when it starts within `reach` of one,
    /// then a free omni ruler's nearest instanced line, also with `ruler`
    /// on; the special ones with `special` on. `None` when there is nothing
    /// to follow.
    #[must_use]
    pub fn begin(
        rulers: &Rulers,
        start: [f32; 2],
        ruler: bool,
        special: bool,
        reach: f32,
    ) -> Option<Self> {
        if ruler {
            // The nearest curve, figure or pen ruler the stroke starts on.
            let near = rulers
                .paths
                .iter()
                .map(|path| (path, distance(path.nearest(start).0, start)))
                .filter(|(_, away)| *away <= reach)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((path, _)) = near {
                return Some(Self::On(Guide::Path(path.clone())));
            }
            // A quad: toward whichever vanishing point the pen heads for.
            if let Some(omni) = &rulers.omni {
                let mut guides: Vec<Guide> = omni
                    .quad_directions(start)
                    .into_iter()
                    .map(|direction| Guide::Line {
                        origin: start,
                        direction,
                    })
                    .collect();
                match guides.len() {
                    0 => {}
                    1 => return guides.pop().map(Self::On),
                    _ => return Some(Self::Choosing { start, guides }),
                }
            }
            // A free omni ruler's nearest line or circle, of its copies.
            if let Some(omni) = &rulers.omni
                && let Some(instance) = omni.nearest_instance(start)
            {
                let guide = match instance {
                    OmniInstance::Line([a, b]) => unit([b[0] - a[0], b[1] - a[1]]).map(|direction| {
                        Guide::Line {
                            origin: a,
                            direction,
                        }
                    }),
                    OmniInstance::Circle { center, radius } => Some(Guide::Circle { center, radius }),
                };
                if let Some(guide) = guide {
                    return Some(Self::On(guide));
                }
            }
        }
        if !special {
            return None;
        }
        let mut guides: Vec<Guide> = Vec::new();
        match rulers.special {
            Some(Special::Parallel(angle)) => guides.push(Guide::Line {
                origin: start,
                direction: [angle.cos(), angle.sin()],
            }),
            Some(Special::Radial(center)) => {
                if let Some(direction) = unit([center[0] - start[0], center[1] - start[1]]) {
                    guides.push(Guide::Line {
                        origin: start,
                        direction,
                    });
                }
            }
            Some(Special::Concentric(center)) => {
                let radius = distance(start, center);
                if radius >= 1.0 {
                    guides.push(Guide::Circle { center, radius });
                }
            }
            None => {}
        }
        match guides.len() {
            0 => None,
            1 => guides.pop().map(Self::On),
            _ => Some(Self::Choosing { start, guides }),
        }
    }

    /// `p` on the guide, choosing the guide once the pen is `reach` from
    /// where it began; `None` while it is still choosing.
    pub fn follow(&mut self, p: [f32; 2], reach: f32) -> Option<[f32; 2]> {
        match self {
            Self::On(guide) => Some(guide.project(p)),
            Self::Choosing { start, guides } => {
                let toward = unit([p[0] - start[0], p[1] - start[1]])
                    .filter(|_| distance(p, *start) >= reach)?;
                let at = *start;
                let guide = guides
                    .iter()
                    .max_by(|a, b| a.along(at, toward).total_cmp(&b.along(at, toward)))?
                    .clone();
                let on = guide.project(p);
                *self = Self::On(guide);
                Some(on)
            }
        }
    }

    /// `p` on the guide once there is one.
    #[must_use]
    pub fn project(&self, p: [f32; 2]) -> [f32; 2] {
        match self {
            Self::On(guide) => guide.project(p),
            Self::Choosing { .. } => p,
        }
    }

    /// `true` once the guide is chosen.
    #[must_use]
    pub const fn chosen(&self) -> bool {
        matches!(self, Self::On(_))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: [f32; 2], b: [f32; 2]) -> bool {
        distance(a, b) < 1e-2
    }

    #[test]
    fn strokes_near_a_grid_line_follow_it() {
        let mut snap = Snap::grid([62.0, 10.0], [0.0, 0.0], 64.0, 4.0).unwrap();
        assert_eq!(
            snap.follow([70.0, 40.0], 2.0),
            Some([64.0, 40.0]),
            "down the line at x 64"
        );
        assert!(
            Snap::grid([30.0, 30.0], [0.0, 0.0], 64.0, 4.0).is_none(),
            "far from every line"
        );
        // Near a crossing, the way the pen goes picks the line.
        let mut snap = Snap::grid([63.0, 65.0], [0.0, 0.0], 64.0, 4.0).unwrap();
        assert_eq!(snap.follow([90.0, 66.0], 2.0), Some([90.0, 64.0]));
    }

    #[test]
    fn rulers_read_back_from_their_text() {
        for special in [
            Special::Parallel(0.5),
            Special::Radial([10.0, -4.5]),
            Special::Concentric([3.0, 7.0]),
        ] {
            assert_eq!(Special::from_text(&special.to_text()), Some(special));
        }
        let rulers = Rulers {
            special: Some(Special::Radial([10.0, -4.5])),
            symmetry: Some(([5.0, 6.0], 1.5)),
            ..Rulers::default()
        };
        let mut arena = Arena::new();
        let picture = sue_core::Entity::empty("Picture", "sue.image");
        let id = picture.id();
        arena.insert_keep_id(picture).unwrap();
        for key in ALL {
            if let Some(text) = rulers.text(key) {
                let mut set = edit(id, key, Some(text), "Ruler");
                sue_core::ReversibleTransaction::apply(&mut set, &mut arena).unwrap();
            }
        }
        assert_eq!(Rulers::of(&arena, id), rulers);
        let mut gone = edit(id, SYMMETRY, None, "Delete Ruler");
        sue_core::ReversibleTransaction::apply(&mut gone, &mut arena).unwrap();
        assert_eq!(Rulers::of(&arena, id).symmetry, None);
        sue_core::ReversibleTransaction::revert(&mut gone, &mut arena).unwrap();
        assert_eq!(Rulers::of(&arena, id), rulers, "and back on undo");
    }

    #[test]
    fn special_rulers_hold_strokes_on_them() {
        let circle = Rulers {
            special: Some(Special::Concentric([0.0, 0.0])),
            ..Rulers::default()
        };
        let mut snap = Snap::begin(&circle, [10.0, 0.0], true, true, 5.0).unwrap();
        let p = snap.follow([0.0, 20.0], 2.0).unwrap();
        assert!(near(p, [0.0, 10.0]), "on the circle it began on");
        let radial = Rulers {
            special: Some(Special::Radial([0.0, 0.0])),
            ..Rulers::default()
        };
        let mut snap = Snap::begin(&radial, [10.0, 10.0], true, true, 5.0).unwrap();
        assert!(near(snap.follow([20.0, 22.0], 2.0).unwrap(), [21.0, 21.0]));
    }

    #[test]
    fn curve_figure_and_pen_rulers_hold_strokes_that_start_on_them() {
        let curve = Path::curve(&[[0.0, 0.0], [50.0, 30.0], [100.0, 0.0]]);
        assert!(curve.points.len() > 20);
        assert!(near(*curve.points.last().unwrap(), [100.0, 0.0]));
        let rulers = Rulers {
            paths: vec![curve, Path::figure([200.0, 200.0], [300.0, 260.0], false)],
            ..Rulers::default()
        };
        let mut arena = Arena::new();
        let picture = sue_core::Entity::empty("Picture", "sue.image");
        let id = picture.id();
        arena.insert_keep_id(picture).unwrap();
        let mut set = edit(id, PATHS, rulers.text(PATHS), "Ruler");
        sue_core::ReversibleTransaction::apply(&mut set, &mut arena).unwrap();
        let back = Rulers::of(&arena, id);
        assert_eq!(back.paths.len(), 2);
        assert!(back.paths[1].closed);
        // A stroke starting on the curve stays on it.
        let mut snap = Snap::begin(&back, [50.0, 31.0], true, true, 5.0).unwrap();
        let p = snap.follow([52.0, 60.0], 2.0).unwrap();
        assert!((p[1] - 30.0).abs() < 2.0, "{p:?}");
        // One on the rectangle's edge follows the edge round the corner.
        let mut snap = Snap::begin(&back, [250.0, 201.0], true, true, 5.0).unwrap();
        assert!(near(
            snap.follow([320.0, 230.0], 2.0).unwrap(),
            [300.0, 230.0]
        ));
        // Far from every ruler, or with Snap to Ruler off: free.
        assert_eq!(Snap::begin(&back, [150.0, 150.0], true, true, 5.0), None);
        assert_eq!(Snap::begin(&back, [50.0, 31.0], false, true, 5.0), None);
    }

    #[test]
    fn vanishing_points_come_from_two_lines() {
        let point = crossing([[0.0, 0.0], [10.0, 5.0]], [[0.0, 20.0], [10.0, 15.0]]).unwrap();
        assert!(near(point, [20.0, 10.0]));
        assert_eq!(
            crossing([[0.0, 0.0], [10.0, 0.0]], [[0.0, 5.0], [10.0, 5.0]]),
            None
        );
    }

    #[test]
    fn an_omni_ruler_takes_its_vanishing_points_and_horizon_by_their_handles() {
        let line = Omni::with_stroke(None, [[0.0, 100.0], [100.0, 0.0]]).unwrap();
        let omni = Omni::with_stroke(Some(&line), [[50.0, -50.0], [50.0, 50.0]]).unwrap();
        let rulers = Rulers {
            omni: Some(omni),
            ..Rulers::default()
        };
        // The vanishing points are the handles on the horizon; the
        // intersection where the lines cross can be dragged too.
        assert_eq!(rulers.handle_at([150.0, -50.0], 6.0), Some(Handle::OmniHorizon(0)));
        assert_eq!(rulers.handle_at([50.0, 50.0], 6.0), Some(Handle::OmniDot(0, 1)));
        assert_eq!(rulers.horizon_at([300.0, -48.0], 6.0), Some(Handle::Horizon));
        assert_eq!(rulers.horizon_at([300.0, 0.0], 6.0), None);
        let raised = rulers.moved(Handle::Horizon, [300.0, 10.0], 0.0);
        let raised = raised.omni.as_ref().unwrap();
        assert_eq!(raised.horizon, Some(10.0));
        assert!(near(raised.intersections()[0].2, [50.0, 50.0]));
        let merged = rulers.moved(Handle::OmniHorizon(0), [52.0, 0.0], 5.0);
        assert!(near(merged.omni.as_ref().unwrap().lines[0][0], [50.0, -50.0]));
    }

    #[test]
    fn the_ruler_show_range_follows_the_layer_being_edited_and_undoes() {
        use sue_core::{ReversibleTransaction, UndoStack};
        let mut arena = Arena::new();
        let (mut make, picture) = crate::doc::create(&crate::doc::NewPicture {
            name: "Rulers".to_owned(),
            width: 8,
            height: 8,
            dpi: 72.0,
            paper: None,
            timelapse: false,
        })
        .unwrap();
        make.apply(&mut arena).unwrap();
        let first = crate::doc::layers(&arena, picture).last().unwrap().id;
        let (mut spawn, second) =
            crate::doc::add_raster_layer(&arena, picture, Some(first), "B".to_owned(), None)
                .unwrap();
        spawn.apply(&mut arena).unwrap();
        // A picture from before the show range shows its rulers everywhere.
        assert_eq!(ShowRange::of(&arena, picture), ShowRange::AllLayers);
        assert!(shown(&arena, picture, Some(second)));
        // The picture as it stands: its rulers' properties.
        let state = |arena: &Arena| {
            let entity = arena.get_by_id(picture).unwrap();
            (
                entity.property(RANGE).cloned(),
                entity.property(LAYER).cloned(),
            )
        };
        let before = state(&arena);
        let mut stack = UndoStack::new();
        let only_first =
            ShowRange::EditingLayer.edit(picture, Some(first), "Show only when editing");
        stack.apply(&mut arena, only_first).unwrap();
        let after = state(&arena);
        assert!(shown(&arena, picture, Some(first)));
        assert!(!shown(&arena, picture, Some(second)));
        assert!(!shown(&arena, picture, None));
        // Both layers are outside folders: the same folder shows on both.
        let same = ShowRange::SameFolder.edit(picture, Some(first), "Same folder");
        stack.apply(&mut arena, same).unwrap();
        assert!(shown(&arena, picture, Some(second)));
        // Undo and redo, exactly (rule 7).
        stack.undo(&mut arena).unwrap();
        assert_eq!(state(&arena), after);
        stack.undo(&mut arena).unwrap();
        assert_eq!(state(&arena), before);
        assert_eq!(before, (None, None), "nothing written before");
        stack.redo(&mut arena).unwrap();
        assert_eq!(state(&arena), after);
        for range in ShowRange::ALL {
            assert_eq!(ShowRange::from_id(range.id()), Some(range));
            assert!(!range.label().is_empty());
        }
    }

    #[test]
    fn linked_rulers_move_with_their_layer() {
        use sue_core::{ReversibleTransaction, UndoStack};
        let mut arena = Arena::new();
        let (mut make, picture) = crate::doc::create(&crate::doc::NewPicture {
            name: "Rulers".to_owned(),
            width: 64,
            height: 64,
            dpi: 72.0,
            paper: None,
            timelapse: false,
        })
        .unwrap();
        make.apply(&mut arena).unwrap();
        let layer = crate::doc::layers(&arena, picture).last().unwrap().id;
        let mut stack = UndoStack::new();
        let ruler = Rulers {
            symmetry: Some(([0.0, 0.0], 0.0)),
            ..Rulers::default()
        };
        stack
            .apply(
                &mut arena,
                edit(picture, SYMMETRY, ruler.text(SYMMETRY), "Ruler"),
            )
            .unwrap();
        let link = link_layer_edit(&arena, picture, true, Some(layer), "Link").unwrap();
        stack.apply(&mut arena, link).unwrap();
        assert!(layer_linked(&arena, picture));
        stack
            .apply(
                &mut arena,
                Edit::new("Move")
                    .then(SetProperty::new(layer, sue_model::picture::X, 5_i64))
                    .then(SetProperty::new(layer, sue_model::picture::Y, 3_i64)),
            )
            .unwrap();
        assert_eq!(link_shift(&arena, picture), [5.0, 3.0]);
        assert_eq!(
            Rulers::of(&arena, picture).symmetry,
            Some(([5.0, 3.0], 0.0))
        );
        assert_eq!(
            Rulers::stored(&arena, picture).symmetry,
            Some(([0.0, 0.0], 0.0))
        );
        // A ruler laid where it shows is kept where that is before the move.
        let kept = kept_text(&arena, picture, SYMMETRY, Some("5,3,0".to_owned()));
        assert_eq!(kept.as_deref(), Some("0,0,0"));
        // Unlinked, the rulers stay where they show; undo puts all back.
        let before = arena.get_by_id(picture).unwrap().clone();
        let unlink = link_layer_edit(&arena, picture, false, None, "Unlink").unwrap();
        stack.apply(&mut arena, unlink).unwrap();
        assert!(!layer_linked(&arena, picture));
        assert_eq!(
            Rulers::of(&arena, picture).symmetry,
            Some(([5.0, 3.0], 0.0))
        );
        stack.undo(&mut arena).unwrap();
        assert_eq!(*arena.get_by_id(picture).unwrap(), before);
        // Rulers on a layer show only while that layer is edited.
        let elsewhere = ShowRange::EditingLayer.edit(picture, Some(layer), "Only");
        stack.apply(&mut arena, elsewhere).unwrap();
        assert!(Rulers::seen(&arena, picture, None).symmetry.is_none());
        assert!(Rulers::seen(&arena, picture, Some(layer)).symmetry.is_some());
    }

    #[test]
    fn a_merged_vanishing_point_on_the_horizon_is_grabbed_not_a_dot() {
        let line = Omni::with_stroke(None, [[0.0, 100.0], [100.0, 0.0]]).unwrap();
        let pair = Omni::with_stroke(Some(&line), [[50.0, -50.0], [50.0, 50.0]]).unwrap();
        let merged = pair.vanishing_moved(0, 52.0, 5.0);
        let rulers = Rulers {
            omni: Some(merged),
            ..Rulers::default()
        };
        assert_eq!(
            rulers.handle_at([50.0, -50.0], 6.0),
            Some(Handle::OmniHorizon(0))
        );
        // Dragged away, the point moves, and both its lines move with it.
        let moved = rulers.moved(Handle::OmniHorizon(0), [120.0, -50.0], 0.0);
        let omni = moved.omni.as_ref().unwrap();
        assert!(near(omni.lines[0][0], [120.0, -50.0]));
        assert!(near(omni.lines[1][0], [120.0, -50.0]));
    }
}
