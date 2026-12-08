//! The settings a brush keeps: [`Tip`] (what the Tool Property palette
//! edits), its shapes, dynamics and jitter, a stroke's [`Sample`]s and
//! how it is [`Finish`]ed. These are data only; every stroke is painted by
//! the brush engine (`sue-brush`).

use sue_model::{BrushPreset, Response};

/// Side of an undo tile, in pixels.
pub const TILE: u32 = 64;

/// How soft the edge of a hard brush is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AntiAlias {
    /// Hard pixels.
    None,
    /// A thin soft edge.
    #[default]
    Weak,
    /// A medium soft edge.
    Medium,
    /// A wide soft edge.
    Strong,
}

impl AntiAlias {
    /// Every level, weakest first.
    pub const ALL: [Self; 4] = [Self::None, Self::Weak, Self::Medium, Self::Strong];

    /// Width of the soft edge, in pixels.
    #[must_use]
    pub const fn edge(self) -> f32 {
        match self {
            Self::None => 0.0,
            Self::Weak => 0.9,
            Self::Medium => 1.5,
            Self::Strong => 2.5,
        }
    }

    /// What people read.
    #[must_use]
    pub fn label(self) -> String {
        match self {
            Self::None => tr!("none"),
            Self::Weak => tr!("weak"),
            Self::Medium => tr!("medium"),
            Self::Strong => tr!("strong"),
        }
    }
}

/// How the pen changes one setting along a stroke, as Clip Studio Paint's
/// dynamics do: each input that is on scales the setting between its
/// minimum and full through its curve, and the inputs multiply.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dynamics {
    /// Pen pressure changes it.
    pub pressure: bool,
    /// The share left at the lightest pressure, 0 to 1.
    pub pressure_min: f32,
    /// How pressure becomes the amount.
    pub pressure_curve: Response,
    /// The pen's speed changes it.
    pub velocity: bool,
    /// The share left when the pen is still, 0 to 1.
    pub velocity_min: f32,
    /// How speed (still to fast) becomes the amount.
    pub velocity_curve: Response,
    /// How far the pen leans changes it (Clip Studio Paint's Tilt).
    pub tilt: bool,
    /// The share left with the pen upright (or a mouse, which has no
    /// tilt), 0 to 1.
    pub tilt_min: f32,
    /// How the lean (upright to flat) becomes the amount.
    pub tilt_curve: Response,
    /// Chance changes it along the stroke.
    pub random: bool,
    /// The least share chance leaves, 0 to 1.
    pub random_min: f32,
}

impl Default for Dynamics {
    fn default() -> Self {
        Self::NONE
    }
}

impl Dynamics {
    /// Nothing changes the setting.
    pub const NONE: Self = Self {
        pressure: false,
        pressure_min: 0.0,
        pressure_curve: Response::LINEAR,
        velocity: false,
        velocity_min: 0.0,
        velocity_curve: Response::LINEAR,
        tilt: false,
        tilt_min: 0.0,
        tilt_curve: Response::LINEAR,
        random: false,
        random_min: 0.0,
    };

    /// Pen pressure changes the setting, down to `min` of it.
    #[must_use]
    pub const fn pressure(min: f32) -> Self {
        Self {
            pressure: true,
            pressure_min: min,
            ..Self::NONE
        }
    }

    /// `true` if any input is on.
    #[must_use]
    pub const fn any(&self) -> bool {
        self.pressure || self.velocity || self.tilt || self.random
    }

    /// The share of the setting at `pressure`, `speed`, `tilt` (the pen's
    /// lean, 0 upright to 1 flat) and `chance` (each 0 to 1).
    #[must_use]
    pub fn factor(&self, pressure: f32, speed: f32, tilt: f32, chance: f32) -> f32 {
        let scale = |on: bool, min: f32, amount: f32| {
            if on {
                let min = min.clamp(0.0, 1.0);
                min + (1.0 - min) * amount.clamp(0.0, 1.0)
            } else {
                1.0
            }
        };
        scale(
            self.pressure,
            self.pressure_min,
            self.pressure_curve.eval(pressure),
        ) * scale(
            self.velocity,
            self.velocity_min,
            self.velocity_curve.eval(speed),
        ) * scale(self.tilt, self.tilt_min, self.tilt_curve.eval(tilt))
            * scale(self.random, self.random_min, chance)
    }
}

/// How a stroke's starting and ending are measured (Clip Studio Paint's
/// How to specify).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TaperMode {
    /// Starting and ending in pixels.
    #[default]
    Length,
    /// Starting and ending as percentages of the whole stroke.
    Percent,
    /// The stroke fades out by the ending length from where it began.
    Fade,
}

impl TaperMode {
    /// Every mode, as the menu lists them.
    pub const ALL: [Self; 3] = [Self::Length, Self::Percent, Self::Fade];

    /// What people read.
    #[must_use]
    pub fn label(self) -> String {
        match self {
            Self::Length => tr!("specify-length"),
            Self::Percent => tr!("by-percentage"),
            Self::Fade => tr!("fade"),
        }
    }
}

/// Color jitter: how far the paint's color wanders (Clip Studio Paint's
/// Color Jitter). Amounts are 0 to 1: hue as a share of half the color
/// wheel, saturation and luminosity as shares of their range, and how far
/// toward the sub color.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Jitter {
    /// Change brush tip color: every dab differs (brushes that stamp).
    pub tip: bool,
    /// Hue for each dab.
    pub hue: f32,
    /// Saturation for each dab.
    pub saturation: f32,
    /// Luminosity for each dab.
    pub value: f32,
    /// Blend with sub color for each dab.
    pub sub: f32,
    /// Randomize per stroke: the whole stroke differs.
    pub stroke: bool,
    /// Hue for each stroke.
    pub stroke_hue: f32,
    /// Saturation for each stroke.
    pub stroke_saturation: f32,
    /// Luminosity for each stroke.
    pub stroke_value: f32,
}

/// `color` moved by up to `amounts` (hue, saturation, luminosity, toward
/// `sub`) with the four chances in `chance` (0 to 1).
fn jittered(color: [f32; 3], sub: [f32; 3], amounts: [f32; 4], chance: [f32; 4]) -> [f32; 3] {
    let spread = |amount: f32, chance: f32| (chance * 2.0 - 1.0) * amount.clamp(0.0, 1.0);
    let mut hsv = crate::color::Hsv::from_rgb(color);
    hsv.h = (hsv.h + spread(amounts[0], chance[0]) * 180.0).rem_euclid(360.0);
    hsv.s = (hsv.s + spread(amounts[1], chance[1])).clamp(0.0, 1.0);
    hsv.v = (hsv.v + spread(amounts[2], chance[2])).clamp(0.0, 1.0);
    let rgb = hsv.to_rgb();
    let toward = chance[3] * amounts[3].clamp(0.0, 1.0);
    [0, 1, 2].map(|i| rgb[i] + (sub[i] - rgb[i]) * toward)
}

/// An affine map of layer pixels, `[a, b, c, d, tx, ty]`: a point goes to
/// `(a x + b y + tx, c x + d y + ty)`. A stroke paints once through each of
/// its copies (symmetry rulers).
pub type Copy2D = [f32; 6];

/// Leaves points where they are.
pub const SAME: Copy2D = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// `point` through `copy`.
#[must_use]
pub fn copied(copy: &Copy2D, [x, y]: [f32; 2]) -> [f32; 2] {
    [
        copy[0] * x + copy[1] * y + copy[4],
        copy[2] * x + copy[3] * y + copy[5],
    ]
}

/// The copies of a symmetry ruler through `center` along `angle`
/// (radians): `lines` turns around the center and, with `mirror`, each
/// one's reflection across the ruler too (`lines` 1 with `mirror` is a
/// left and right mirror).
#[must_use]
pub fn symmetry(center: [f32; 2], angle: f32, lines: u32, mirror: bool) -> Vec<Copy2D> {
    let lines = lines.clamp(1, 32);
    let mut out = Vec::new();
    for turn in 0..lines {
        let theta = turn as f32 * std::f32::consts::TAU / lines as f32;
        let (sin, cos) = theta.sin_cos();
        let rotation = [cos, -sin, sin, cos];
        let mut kinds = vec![rotation];
        if mirror {
            // A reflection across the ruler's line, then the turn.
            let (s2, c2) = (2.0 * angle).sin_cos();
            let reflect = [c2, s2, s2, -c2];
            kinds.push([
                rotation[0] * reflect[0] + rotation[1] * reflect[2],
                rotation[0] * reflect[1] + rotation[1] * reflect[3],
                rotation[2] * reflect[0] + rotation[3] * reflect[2],
                rotation[2] * reflect[1] + rotation[3] * reflect[3],
            ]);
        }
        for [a, b, c, d] in kinds {
            // About the center: p' = M (p - center) + center.
            out.push([
                a,
                b,
                c,
                d,
                center[0] - (a * center[0] + b * center[1]),
                center[1] - (c * center[0] + d * center[1]),
            ]);
        }
    }
    out
}

/// A steady chance from 0 to 1 for `seed` and `salt`.
fn noise(seed: u32, salt: u32) -> f32 {
    let mut h = seed ^ salt.wrapping_mul(0x9E37_79B1);
    h ^= h >> 16;
    h = h.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 13;
    h = h.wrapping_mul(0xC2B2_AE35);
    h ^= h >> 16;
    (h & 0xFFFF) as f32 / 65_535.0
}

/// The shape and behavior of a brush.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tip {
    /// Diameter in pixels.
    pub size: f32,
    /// 0 to 1.
    pub opacity: f32,
    /// 1 is a hard disc; lower values fade toward the rim.
    pub hardness: f32,
    /// Edge softness of hard tips.
    pub aa: AntiAlias,
    /// Distance between dabs of dabbed brushes, as a fraction of the size.
    pub spacing: f32,
    /// Dabs add up (airbrush) instead of reaching the opacity at most (pen).
    pub build_up: bool,
    /// Strength of one dab when building up, 0 to 1.
    pub flow: f32,
    /// Paper grain that breaks up the stroke (pencils), 0 to 1.
    pub grain: f32,
    /// What changes the size along a stroke (Brush Size Dynamics).
    pub size_by: Dynamics,
    /// What changes the opacity along a stroke (Opacity Dynamics).
    pub opacity_by: Dynamics,
    /// The size is measured on the screen, so the brush looks the same at
    /// any zoom (Specify by size on screen).
    pub screen_size: bool,
    /// The line never gets thinner than a pixel, even at the lightest
    /// pressure (At least 1 pixel).
    pub at_least_one: bool,
    /// Removes pixels instead of painting them.
    pub eraser: bool,
    /// Length over which a stroke grows from a point to full size, in
    /// pixels.
    pub taper_start: f32,
    /// Length over which a stroke thins to a point at its end, in pixels
    /// (a percentage of the stroke `By percentage`, and the length it fades
    /// out by with `Fade`).
    pub taper_end: f32,
    /// How the starting and ending are measured.
    pub taper_mode: TaperMode,
    /// The starting and ending thin the brush.
    pub taper_size: bool,
    /// The starting and ending fade the paint.
    pub taper_opacity: bool,
    /// Quicker strokes get longer starts and ends (Starting and ending by
    /// speed).
    pub taper_by_speed: bool,
    /// How far the color wanders.
    pub jitter: Jitter,
    /// How much of the color under the brush it picks up and drags along,
    /// 0 to 1 (painting brushes).
    pub mix: f32,
    /// A picture's shape for each dab (see [`register_shape`]), or 0 for
    /// the round tip.
    pub shape: u32,
    /// Each dab turns with the line (Clip Studio Paint's direction of the
    /// line), so a chain or a lace runs along the stroke.
    pub follow: bool,
    /// Each dab turns the way the pen leans (Clip Studio Paint's direction
    /// of the pen's tilt), so a flat or chisel tip follows the hand; while
    /// the pen stands (nearly) upright, or reports no tilt, it turns with
    /// the line when [`Tip::follow`] says so, else not at all.
    pub follow_tilt: bool,
    /// Each dab's turn, in degrees (added to the line's or the pen's when
    /// it follows one).
    pub angle: f32,
    /// How far dabs fall from the line, in brush sizes, at random (spray
    /// and decorations).
    pub scatter: f32,
    /// How much smaller a dab may be, at random, 0 to 1.
    pub size_jitter: f32,
    /// How far a dab may turn, at random, 0 (none) to 1 (all the way).
    pub turn_jitter: f32,
    /// The shape is laid along the stroke as a ribbon (Clip Studio Paint's
    /// ribbon decorations): stretched round every bend, one shape every
    /// `spacing` of the brush's size, instead of stamped in dabs.
    pub ribbon: bool,
    /// A picture tip with colors paints them instead of the brush's color
    /// (Clip Studio Paint's colored brush tips).
    pub keep_colors: bool,
    /// How many pictures the tip has: the shapes numbered from `shape` on,
    /// one picked at random for each dab (more than 1 for a brush tip of
    /// several pictures).
    pub shape_count: u32,
}

/// A brush tip's shape made from a picture: how much each spot of a
/// square covers, 0 to 1 (Edit, Create Brush Tip from Image).
#[derive(Debug, PartialEq)]
pub struct TipShape {
    /// What people read.
    pub name: String,
    /// The square's side in samples.
    pub side: u32,
    /// `side * side` coverages, row by row.
    pub cover: Vec<f32>,
    /// Its own colors, straight sRGB 0 to 1, `side * side` row by row,
    /// for a picture with colors (a flower, a jewel); `None` for a shape
    /// that paints in the brush's color.
    pub colors: Option<Vec<[f32; 3]>>,
}

impl TipShape {
    /// The shape from straight RGBA8 `pixels`: dark paint on an opaque
    /// picture, or the alpha of one with transparency, centered in a
    /// square at most 128 samples a side.
    #[must_use]
    pub fn from_rgba(name: &str, pixels: &[u8], width: u32, height: u32) -> Option<Self> {
        if width == 0 || height == 0 || pixels.len() != (width * height * 4) as usize {
            return None;
        }
        let clear = pixels.chunks(4).any(|pixel| pixel[3] < 250);
        let value = |pixel: &[u8]| {
            let alpha = f32::from(pixel[3]) / 255.0;
            if clear {
                alpha
            } else {
                let luma = (0.299 * f32::from(pixel[0])
                    + 0.587 * f32::from(pixel[1])
                    + 0.114 * f32::from(pixel[2]))
                    / 255.0;
                1.0 - luma
            }
        };
        let longest = width.max(height);
        let side = longest.min(128);
        let scale = longest as f32 / side as f32;
        let (left, top) = (
            (longest - width) as f32 / 2.0,
            (longest - height) as f32 / 2.0,
        );
        let mut cover = vec![0.0; (side * side) as usize];
        // A picture on clear with colors in it keeps them (gray ones paint
        // in the brush's color).
        let colored = clear
            && pixels.chunks(4).any(|pixel| {
                pixel[3] > 32
                    && pixel[..3].iter().max().unwrap_or(&0) - pixel[..3].iter().min().unwrap_or(&0)
                        > 24
            });
        let mut colors = colored.then(|| vec![[0.0_f32; 3]; (side * side) as usize]);
        for y in 0..side {
            for x in 0..side {
                // The average over the square each sample stands for.
                let (x0, y0) = (x as f32 * scale - left, y as f32 * scale - top);
                let mut tint = [0.0_f32; 4];
                let (mut sum, mut count) = (0.0, 0.0);
                let steps = scale.ceil().max(1.0) as u32;
                for sy in 0..steps {
                    for sx in 0..steps {
                        let px = (x0 + (sx as f32 + 0.5) * scale / steps as f32).floor();
                        let py = (y0 + (sy as f32 + 0.5) * scale / steps as f32).floor();
                        count += 1.0;
                        if px >= 0.0 && py >= 0.0 && (px as u32) < width && (py as u32) < height {
                            let at = ((py as u32 * width + px as u32) * 4) as usize;
                            let pixel = &pixels[at..at + 4];
                            sum += value(pixel);
                            let alpha = f32::from(pixel[3]) / 255.0;
                            for channel in 0..3 {
                                tint[channel] += f32::from(pixel[channel]) / 255.0 * alpha;
                            }
                            tint[3] += alpha;
                        }
                    }
                }
                cover[(y * side + x) as usize] = sum / count;
                if let Some(colors) = colors.as_mut() {
                    let weight = tint[3].max(1e-6);
                    colors[(y * side + x) as usize] =
                        [tint[0] / weight, tint[1] / weight, tint[2] / weight];
                }
            }
        }
        Some(Self {
            name: name.to_owned(),
            side,
            cover,
            colors,
        })
    }

    /// Its own color at `(u, v)`, each -1 to 1 across the tip (the nearest
    /// sample), or `None` for a shape without colors.
    #[must_use]
    pub fn color_at(&self, u: f32, v: f32) -> Option<[f32; 3]> {
        let colors = self.colors.as_ref()?;
        let side = self.side as f32;
        let x = ((u + 1.0) * 0.5 * side).clamp(0.0, side - 1.0) as usize;
        let y = ((v + 1.0) * 0.5 * side).clamp(0.0, side - 1.0) as usize;
        colors.get(y * self.side as usize + x).copied()
    }

    /// Its coverage at `(u, v)`, each -1 to 1 across the tip, bilinear.
    #[must_use]
    pub fn at(&self, u: f32, v: f32) -> f32 {
        if u.abs() > 1.0 || v.abs() > 1.0 {
            return 0.0;
        }
        let side = self.side as f32;
        let x = ((u + 1.0) * 0.5 * side - 0.5).clamp(0.0, side - 1.0);
        let y = ((v + 1.0) * 0.5 * side - 0.5).clamp(0.0, side - 1.0);
        let (x0, y0) = (x.floor() as u32, y.floor() as u32);
        let (x1, y1) = ((x0 + 1).min(self.side - 1), (y0 + 1).min(self.side - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let get = |x: u32, y: u32| self.cover[(y * self.side + x) as usize];
        let top = get(x0, y0) + (get(x1, y0) - get(x0, y0)) * fx;
        let bottom = get(x0, y1) + (get(x1, y1) - get(x0, y1)) * fx;
        top + (bottom - top) * fy
    }
}

fn shapes_lock() -> &'static std::sync::RwLock<Vec<std::sync::Arc<TipShape>>> {
    static SHAPES: std::sync::OnceLock<std::sync::RwLock<Vec<std::sync::Arc<TipShape>>>> =
        std::sync::OnceLock::new();
    SHAPES.get_or_init(|| std::sync::RwLock::new(Vec::new()))
}

/// Makes `shape` a brush tip shape (a same-named one is replaced) and
/// returns its number for [`Tip::shape`].
pub fn register_shape(shape: TipShape) -> u32 {
    let mut shapes = shapes_lock()
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let shape = std::sync::Arc::new(shape);
    if let Some(index) = shapes.iter().position(|known| known.name == shape.name) {
        shapes[index] = shape;
        return index as u32 + 1;
    }
    shapes.push(shape);
    shapes.len() as u32
}

/// The brush tip shape numbered `id`.
#[must_use]
pub fn shape(id: u32) -> Option<std::sync::Arc<TipShape>> {
    let index = id.checked_sub(1)? as usize;
    shapes_lock()
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(index)
        .cloned()
}

/// Every brush tip shape: its number and name.
#[must_use]
pub fn shapes() -> Vec<(u32, String)> {
    shapes_lock()
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .enumerate()
        .map(|(index, shape)| (index as u32 + 1, shape.name.clone()))
        .collect()
}

fn shape_named(name: &str) -> Option<u32> {
    shapes()
        .into_iter()
        .find(|(_, known)| known == name)
        .map(|(id, _)| id)
}

impl Tip {
    /// The tip as text, `key=value` pairs joined by semicolons, for a
    /// vector line to keep its brush. [`Self::from_text`] skips keys it
    /// does not know and leaves out ones it misses at their defaults.
    #[must_use]
    pub fn to_text(&self) -> String {
        let flag = |on: bool| if on { "1" } else { "0" }.to_owned();
        let mut out = vec![
            ("size".to_owned(), self.size.to_string()),
            ("opacity".to_owned(), self.opacity.to_string()),
            ("hardness".to_owned(), self.hardness.to_string()),
            ("aa".to_owned(), (self.aa as u8).to_string()),
            ("spacing".to_owned(), self.spacing.to_string()),
            ("build_up".to_owned(), flag(self.build_up)),
            ("flow".to_owned(), self.flow.to_string()),
            ("grain".to_owned(), self.grain.to_string()),
            ("screen_size".to_owned(), flag(self.screen_size)),
            ("at_least_one".to_owned(), flag(self.at_least_one)),
            ("eraser".to_owned(), flag(self.eraser)),
            ("taper_start".to_owned(), self.taper_start.to_string()),
            ("taper_end".to_owned(), self.taper_end.to_string()),
            ("taper_mode".to_owned(), (self.taper_mode as u8).to_string()),
            ("taper_size".to_owned(), flag(self.taper_size)),
            ("taper_opacity".to_owned(), flag(self.taper_opacity)),
            ("taper_by_speed".to_owned(), flag(self.taper_by_speed)),
            ("mix".to_owned(), self.mix.to_string()),
            ("follow".to_owned(), flag(self.follow)),
            ("follow_tilt".to_owned(), flag(self.follow_tilt)),
            ("angle".to_owned(), self.angle.to_string()),
            ("scatter".to_owned(), self.scatter.to_string()),
            ("size_jitter".to_owned(), self.size_jitter.to_string()),
            ("turn_jitter".to_owned(), self.turn_jitter.to_string()),
            ("ribbon".to_owned(), flag(self.ribbon)),
            ("keep_colors".to_owned(), flag(self.keep_colors)),
            ("shape_count".to_owned(), self.shape_count.to_string()),
            ("jitter.tip".to_owned(), flag(self.jitter.tip)),
            ("jitter.hue".to_owned(), self.jitter.hue.to_string()),
            (
                "jitter.saturation".to_owned(),
                self.jitter.saturation.to_string(),
            ),
            ("jitter.value".to_owned(), self.jitter.value.to_string()),
            ("jitter.sub".to_owned(), self.jitter.sub.to_string()),
            ("jitter.stroke".to_owned(), flag(self.jitter.stroke)),
            (
                "jitter.stroke_hue".to_owned(),
                self.jitter.stroke_hue.to_string(),
            ),
            (
                "jitter.stroke_saturation".to_owned(),
                self.jitter.stroke_saturation.to_string(),
            ),
            (
                "jitter.stroke_value".to_owned(),
                self.jitter.stroke_value.to_string(),
            ),
        ];
        for (name, by) in [("size_by", &self.size_by), ("opacity_by", &self.opacity_by)] {
            out.extend([
                (format!("{name}.pressure"), flag(by.pressure)),
                (format!("{name}.pressure_min"), by.pressure_min.to_string()),
                (
                    format!("{name}.pressure_curve"),
                    by.pressure_curve.to_string(),
                ),
                (format!("{name}.velocity"), flag(by.velocity)),
                (format!("{name}.velocity_min"), by.velocity_min.to_string()),
                (
                    format!("{name}.velocity_curve"),
                    by.velocity_curve.to_string(),
                ),
                (format!("{name}.tilt"), flag(by.tilt)),
                (format!("{name}.tilt_min"), by.tilt_min.to_string()),
                (format!("{name}.tilt_curve"), by.tilt_curve.to_string()),
                (format!("{name}.random"), flag(by.random)),
                (format!("{name}.random_min"), by.random_min.to_string()),
            ]);
        }
        if let Some(shape) = shape(self.shape) {
            out.push(("shape".to_owned(), shape.name.replace([';', '='], " ")));
        }
        out.iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join(";")
    }

    /// A tip read back from [`Self::to_text`].
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        let values: std::collections::HashMap<&str, &str> = text
            .split(';')
            .filter_map(|pair| pair.split_once('='))
            .collect();
        let number = |key: &str, into: &mut f32| {
            if let Some(value) = values.get(key).and_then(|value| value.parse().ok()) {
                *into = value;
            }
        };
        let flag = |key: &str, into: &mut bool| {
            if let Some(value) = values.get(key) {
                *into = *value == "1";
            }
        };
        let curve = |key: &str, into: &mut Response| {
            if let Some(value) = values.get(key).and_then(|value| value.parse().ok()) {
                *into = value;
            }
        };
        let index = |key: &str| values.get(key).and_then(|value| value.parse::<u8>().ok());
        let mut tip = Self::default();
        number("size", &mut tip.size);
        number("opacity", &mut tip.opacity);
        number("hardness", &mut tip.hardness);
        if let Some(id) = values.get("shape").and_then(|name| shape_named(name)) {
            tip.shape = id;
        }
        if let Some(aa) = index("aa") {
            tip.aa = match aa {
                0 => AntiAlias::None,
                1 => AntiAlias::Weak,
                2 => AntiAlias::Medium,
                _ => AntiAlias::Strong,
            };
        }
        number("spacing", &mut tip.spacing);
        flag("build_up", &mut tip.build_up);
        number("flow", &mut tip.flow);
        number("grain", &mut tip.grain);
        flag("screen_size", &mut tip.screen_size);
        flag("at_least_one", &mut tip.at_least_one);
        flag("eraser", &mut tip.eraser);
        number("taper_start", &mut tip.taper_start);
        number("taper_end", &mut tip.taper_end);
        if let Some(mode) = index("taper_mode") {
            tip.taper_mode = match mode {
                0 => TaperMode::Length,
                1 => TaperMode::Percent,
                _ => TaperMode::Fade,
            };
        }
        flag("taper_size", &mut tip.taper_size);
        flag("taper_opacity", &mut tip.taper_opacity);
        flag("taper_by_speed", &mut tip.taper_by_speed);
        number("mix", &mut tip.mix);
        flag("follow", &mut tip.follow);
        // Tips saved before it have none: they keep their turn.
        flag("follow_tilt", &mut tip.follow_tilt);
        number("angle", &mut tip.angle);
        number("scatter", &mut tip.scatter);
        number("size_jitter", &mut tip.size_jitter);
        number("turn_jitter", &mut tip.turn_jitter);
        flag("ribbon", &mut tip.ribbon);
        flag("keep_colors", &mut tip.keep_colors);
        if let Some(count) = values
            .get("shape_count")
            .and_then(|value| value.parse().ok())
        {
            tip.shape_count = count;
        }
        flag("jitter.tip", &mut tip.jitter.tip);
        number("jitter.hue", &mut tip.jitter.hue);
        number("jitter.saturation", &mut tip.jitter.saturation);
        number("jitter.value", &mut tip.jitter.value);
        number("jitter.sub", &mut tip.jitter.sub);
        flag("jitter.stroke", &mut tip.jitter.stroke);
        number("jitter.stroke_hue", &mut tip.jitter.stroke_hue);
        number(
            "jitter.stroke_saturation",
            &mut tip.jitter.stroke_saturation,
        );
        number("jitter.stroke_value", &mut tip.jitter.stroke_value);
        for (name, by) in [
            ("size_by", &mut tip.size_by),
            ("opacity_by", &mut tip.opacity_by),
        ] {
            flag(&format!("{name}.pressure"), &mut by.pressure);
            number(&format!("{name}.pressure_min"), &mut by.pressure_min);
            curve(&format!("{name}.pressure_curve"), &mut by.pressure_curve);
            flag(&format!("{name}.velocity"), &mut by.velocity);
            number(&format!("{name}.velocity_min"), &mut by.velocity_min);
            curve(&format!("{name}.velocity_curve"), &mut by.velocity_curve);
            // Tips saved before tilt have none of these: tilt stays off.
            flag(&format!("{name}.tilt"), &mut by.tilt);
            number(&format!("{name}.tilt_min"), &mut by.tilt_min);
            curve(&format!("{name}.tilt_curve"), &mut by.tilt_curve);
            flag(&format!("{name}.random"), &mut by.random);
            number(&format!("{name}.random_min"), &mut by.random_min);
        }
        tip
    }
}

impl Default for Tip {
    fn default() -> Self {
        Self {
            size: 8.0,
            opacity: 1.0,
            hardness: 1.0,
            aa: AntiAlias::Weak,
            spacing: 0.06,
            build_up: false,
            flow: 1.0,
            grain: 0.0,
            size_by: Dynamics::pressure(0.15),
            opacity_by: Dynamics::NONE,
            screen_size: false,
            at_least_one: false,
            eraser: false,
            taper_start: 0.0,
            taper_end: 0.0,
            taper_mode: TaperMode::Length,
            taper_size: true,
            taper_opacity: false,
            taper_by_speed: false,
            jitter: Jitter::default(),
            mix: 0.0,
            shape: 0,
            follow: false,
            follow_tilt: false,
            angle: 0.0,
            scatter: 0.0,
            size_jitter: 0.0,
            turn_jitter: 0.0,
            ribbon: false,
            keep_colors: false,
            shape_count: 1,
        }
    }
}

impl Tip {
    /// Radius and strength of the brush at `pressure` (0 to 1), the pen
    /// still and chance at its fullest.
    #[must_use]
    pub fn dab(&self, pressure: f32) -> (f32, f32) {
        self.dab_at(pressure, 0.0, 0.0, 1.0)
    }

    /// Radius and strength of the brush at `pressure`, `speed`, `tilt`
    /// and `chance` (each 0 to 1), through its dynamics.
    #[must_use]
    pub fn dab_at(&self, pressure: f32, speed: f32, tilt: f32, chance: f32) -> (f32, f32) {
        let scale = self.size_by.factor(pressure, speed, tilt, chance);
        let strength = self.opacity * self.opacity_by.factor(pressure, speed, tilt, chance);
        ((self.size * 0.5 * scale).max(0.0), strength.clamp(0.0, 1.0))
    }

    /// How much of a disc of `radius` covers a pixel whose center is
    /// `distance` from its center, 0 to 1.
    #[must_use]
    pub fn coverage(&self, distance: f32, radius: f32) -> f32 {
        if self.hardness >= 0.99 {
            let edge = self.aa.edge();
            if edge <= 0.0 {
                if distance <= radius { 1.0 } else { 0.0 }
            } else {
                ((radius - distance) / edge + 0.5).clamp(0.0, 1.0)
            }
        } else {
            let t = distance / radius.max(1e-3);
            if t >= 1.0 {
                return 0.0;
            }
            let inner = self.hardness.clamp(0.0, 0.98);
            if t <= inner {
                1.0
            } else {
                let u = (t - inner) / (1.0 - inner);
                1.0 - u * u * (3.0 - 2.0 * u)
            }
        }
    }

    /// How far from the center a disc of `radius` covers pixels fully
    /// (where [`Self::coverage`] is 1 without working it out), or 0.
    #[must_use]
    pub fn inner(&self, radius: f32) -> f32 {
        if self.hardness >= 0.99 {
            (radius - self.aa.edge() * 0.5).max(0.0)
        } else {
            radius * self.hardness.clamp(0.0, 0.98)
        }
    }

    /// `true` if the brush stamps dabs that add up (airbrushes, mixing
    /// brushes) rather than painting one continuous line.
    #[must_use]
    pub fn dabbed(&self) -> bool {
        self.build_up || self.mix > 0.0 || self.shape != 0
    }
}

/// One point of a stroke: where (layer pixels) and how hard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    /// Position in the layer's pixels.
    pub at: [f32; 2],
    /// Pen pressure, 0 to 1.
    pub pressure: f32,
    /// How fast the pen moved there, 0 (still) to 1 (fast).
    pub speed: f32,
    /// How far the pen leaned there, 0 (upright, or no tilt known) to 1
    /// (flat).
    pub tilt: f32,
    /// Which way the pen leaned there, in the layer's space: `[x, y]`,
    /// each -1 to 1, toward which the top of the pen points, as long as
    /// its lean (`[0, 0]` upright, or no tilt known). Turn with pen tilt
    /// ([`Tip::follow_tilt`]) turns dabs with it.
    pub lean: [f32; 2],
    /// How much of the brush's width it has there (a vector line's width
    /// as corrected), 1 as drawn.
    pub width: f32,
    /// How much of the brush's opacity it has there, 0 to 1.
    pub alpha: f32,
}

impl Sample {
    /// This sample through `copy` (a symmetry ruler's copy): its place,
    /// and the way the pen leans, turned and mirrored with it.
    #[must_use]
    pub fn through(self, copy: &Copy2D) -> Self {
        let [x, y] = self.lean;
        Self {
            at: copied(copy, self.at),
            lean: [copy[0] * x + copy[1] * y, copy[2] * x + copy[3] * y],
            ..self
        }
    }
}

/// The least lean, as [`Sample::lean`]'s length, whose direction Turn with
/// pen tilt follows: about 3 degrees. Nearer upright, a pen's direction is
/// mostly the tablet's noise, and a flat tip would spin.
pub const TILT_TURN_LEAST: f32 = 3.0 / 90.0;

/// The turn, in radians, for a pen leaning `lean` ([`Sample::lean`]): the
/// direction it leans toward, 0 along the layer's x axis and a quarter
/// turn along y (down the picture). `None` while it stands upright, or
/// nearly ([`TILT_TURN_LEAST`]).
#[must_use]
pub fn tilt_turn(lean: [f32; 2]) -> Option<f32> {
    let [x, y] = lean;
    (x.is_finite() && y.is_finite() && x.hypot(y) >= TILT_TURN_LEAST).then(|| y.atan2(x))
}

/// The shortest touch that is a tap, in seconds; anything shorter is the
/// pen bouncing on the tablet.
pub const TAP_SECONDS: f32 = 0.04;

/// How a stroke is finished when the pen lifts.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Finish {
    /// Post correction, 0 (none) to 10: the path is smoothed into a clean
    /// curve, keeping sharp corners.
    pub correction: u32,
    /// The pen's velocity as it lifted (layer pixels per second), to carry
    /// a quick flick on into a fine point. `None` ends where the pen lifted.
    pub flick: Option<[f32; 2]>,
}

/// The brush engine's preset for a [`Tip`], and the tip a preset says.
/// The tip's settings map one to one onto the preset's parameters and
/// bindings; what a tip has no field for (paint behaviours, a paper's
/// size, how mixing drags) is the preset's own and is kept by
/// `sue_brush::presets::keep_unsaid`.
impl Tip {
    /// The preset this tip paints as.
    #[must_use]
    pub fn to_preset(&self) -> BrushPreset {
        use sue_model::brush::{
            Binding, ColorJitter, EngineKind, Mixing, PictureRef, Pick, Spacing, Taper, Texture,
            TextureSource, TipSource, input, param,
        };
        let mut preset = BrushPreset::default();
        let name = shape(self.shape)
            .map(|shape| shape.name.clone())
            .filter(|name| !name.is_empty());
        let tip = match name {
            Some(name) => TipSource::Images {
                pictures: vec![PictureRef::Named(name)],
                pick: Pick::Random,
                keep_colors: self.keep_colors,
            },
            None => TipSource::Round,
        };
        preset.set(param::SIZE, self.size);
        preset.set(param::OPACITY, self.opacity);
        preset.set(param::HARDNESS, self.hardness);
        preset.set(param::SPACING, self.spacing);
        preset.set(param::FLOW, self.flow);
        preset.set(param::ANGLE, self.angle);
        preset.set(param::SCATTER, self.scatter);
        preset.spacing = Spacing::Ratio;
        if self.grain > 0.0 {
            preset.texture = Some(Texture::new(TextureSource::Grain));
            preset.set(param::TEXTURE_STRENGTH, self.grain);
        }
        if self.mix > 0.0 {
            preset.mix = Some(Mixing::new(self.mix));
        }
        for (param, by) in [
            (param::SIZE, &self.size_by),
            (param::OPACITY, &self.opacity_by),
        ] {
            for (input, on, min, curve) in [
                (
                    input::PRESSURE,
                    by.pressure,
                    by.pressure_min,
                    by.pressure_curve,
                ),
                (
                    input::SPEED,
                    by.velocity,
                    by.velocity_min,
                    by.velocity_curve,
                ),
                (input::TILT, by.tilt, by.tilt_min, by.tilt_curve),
                (input::RANDOM, by.random, by.random_min, Response::LINEAR),
            ] {
                // A minimum is held within 0 to 1, as it is used.
                let min = min.clamp(0.0, 1.0);
                if on || min != 0.0 || !curve.is_linear() {
                    preset.dynamics.push(
                        Binding::new(param, input)
                            .range(min, 1.0)
                            .curve(curve)
                            .switched(on),
                    );
                }
            }
        }
        if self.size_jitter > 0.0 {
            preset.dynamics.push(
                Binding::new(param::SIZE, input::RANDOM)
                    .range(1.0, 1.0 - self.size_jitter.min(1.0)),
            );
        }
        if self.follow {
            preset.dynamics.push(
                Binding::new(param::ANGLE, input::DIRECTION)
                    .range(0.0, 360.0)
                    .added(),
            );
        }
        if self.follow_tilt {
            preset.dynamics.push(
                Binding::new(param::ANGLE, input::TILT_DIRECTION)
                    .range(0.0, 360.0)
                    .added(),
            );
        }
        if self.turn_jitter > 0.0 {
            let reach = self.turn_jitter.min(1.0) * 180.0;
            preset.dynamics.push(
                Binding::new(param::ANGLE, input::RANDOM)
                    .range(-reach, reach)
                    .added(),
            );
        }
        preset.engine = match &tip {
            TipSource::Images { .. } if self.ribbon => EngineKind::Ribbon,
            TipSource::Images { .. } => EngineKind::Dab,
            TipSource::Round if self.build_up || self.mix > 0.0 => EngineKind::Dab,
            TipSource::Round => EngineKind::Stroke,
        };
        preset.tip = tip;
        preset.antialias = match self.aa {
            AntiAlias::None => sue_model::brush::AntiAlias::None,
            AntiAlias::Weak => sue_model::brush::AntiAlias::Weak,
            AntiAlias::Medium => sue_model::brush::AntiAlias::Medium,
            AntiAlias::Strong => sue_model::brush::AntiAlias::Strong,
        };
        preset.min_width = if self.at_least_one { 1.0 } else { 0.0 };
        preset.size_on_screen = self.screen_size;
        preset.taper = Taper {
            start: self.taper_start,
            end: self.taper_end,
            mode: match self.taper_mode {
                TaperMode::Length => sue_model::brush::TaperMode::Length,
                TaperMode::Percent => sue_model::brush::TaperMode::Percent,
                TaperMode::Fade => sue_model::brush::TaperMode::Fade,
            },
            size: self.taper_size,
            opacity: self.taper_opacity,
            by_speed: self.taper_by_speed,
        };
        let jitter = &self.jitter;
        preset.color = ColorJitter {
            tip: jitter.tip,
            hue: jitter.hue,
            saturation: jitter.saturation,
            luminosity: jitter.value,
            sub: jitter.sub,
            stroke: jitter.stroke,
            stroke_hue: jitter.stroke_hue,
            stroke_saturation: jitter.stroke_saturation,
            stroke_luminosity: jitter.stroke_value,
        };
        preset.erase = self.eraser;
        preset.build_up = self.build_up;
        preset
    }

    /// The tip `preset` says: every setting a tip has a field for, and
    /// nothing of what it has not.
    #[must_use]
    pub fn of_preset(preset: &BrushPreset) -> Self {
        use sue_model::brush::{BrushRegistry, Combine, EngineKind, PictureRef, TipSource};
        use sue_model::brush::{Binding, input, param};
        let registry = BrushRegistry::standard();
        let value = |key: &str| registry.value(preset, key).unwrap_or(0.0);
        // A size binding to random that runs from 1 down is a jitter, not
        // a dynamic of its own.
        let jitter = |binding: &Binding| {
            binding.param == param::SIZE
                && binding.input == input::RANDOM
                && binding.min == 1.0
                && binding.max < 1.0
        };
        let find = |param: &str, input: &str| {
            preset.dynamics.iter().find(|binding| {
                binding.param == param && binding.input == input && !jitter(binding)
            })
        };
        let added = |input: &str| {
            preset.dynamics.iter().find(|binding| {
                binding.param == param::ANGLE
                    && binding.input == input
                    && binding.combine == Combine::Add
                    && binding.on
            })
        };
        let dynamics = |param: &str| {
            let mut by = Dynamics::NONE;
            let read = |input: &str, on: &mut bool, min: &mut f32, curve: Option<&mut Response>| {
                let binding = find(param, input).filter(|binding| binding.combine != Combine::Add);
                *on = binding.is_some_and(|binding| binding.on);
                *min = binding.map_or(0.0, |binding| binding.min);
                if let Some(curve) = curve {
                    *curve = binding.map_or(Response::LINEAR, |binding| binding.curve);
                }
            };
            read(
                input::PRESSURE,
                &mut by.pressure,
                &mut by.pressure_min,
                Some(&mut by.pressure_curve),
            );
            read(
                input::SPEED,
                &mut by.velocity,
                &mut by.velocity_min,
                Some(&mut by.velocity_curve),
            );
            read(
                input::TILT,
                &mut by.tilt,
                &mut by.tilt_min,
                Some(&mut by.tilt_curve),
            );
            read(input::RANDOM, &mut by.random, &mut by.random_min, None);
            by
        };
        let (name, keep_colors, count) = match &preset.tip {
            TipSource::Images {
                pictures,
                keep_colors,
                ..
            } => (
                pictures.first().and_then(|picture| match picture {
                    PictureRef::Named(name) => Some(name.as_str()),
                    PictureRef::Hash(_) => None,
                }),
                *keep_colors,
                pictures.len().max(1),
            ),
            TipSource::Round => (None, false, 1),
        };
        let taper = &preset.taper;
        let color = &preset.color;
        Self {
            size: value(param::SIZE),
            opacity: value(param::OPACITY),
            hardness: value(param::HARDNESS),
            aa: match preset.antialias {
                sue_model::brush::AntiAlias::None => AntiAlias::None,
                sue_model::brush::AntiAlias::Weak => AntiAlias::Weak,
                sue_model::brush::AntiAlias::Medium => AntiAlias::Medium,
                sue_model::brush::AntiAlias::Strong => AntiAlias::Strong,
            },
            spacing: value(param::SPACING),
            build_up: preset.build_up,
            flow: value(param::FLOW),
            grain: if preset.texture.is_some() {
                value(param::TEXTURE_STRENGTH)
            } else {
                0.0
            },
            size_by: dynamics(param::SIZE),
            opacity_by: dynamics(param::OPACITY),
            screen_size: preset.size_on_screen,
            at_least_one: preset.min_width >= 1.0,
            eraser: preset.erase,
            taper_start: taper.start,
            taper_end: taper.end,
            taper_mode: match taper.mode {
                sue_model::brush::TaperMode::Length => TaperMode::Length,
                sue_model::brush::TaperMode::Percent => TaperMode::Percent,
                sue_model::brush::TaperMode::Fade => TaperMode::Fade,
            },
            taper_size: taper.size,
            taper_opacity: taper.opacity,
            taper_by_speed: taper.by_speed,
            jitter: Jitter {
                tip: color.tip,
                hue: color.hue,
                saturation: color.saturation,
                value: color.luminosity,
                sub: color.sub,
                stroke: color.stroke,
                stroke_hue: color.stroke_hue,
                stroke_saturation: color.stroke_saturation,
                stroke_value: color.stroke_luminosity,
            },
            mix: preset.mix.map_or(0.0, |mix| mix.amount),
            shape: name.and_then(shape_named).unwrap_or(0),
            follow: added(input::DIRECTION).is_some(),
            follow_tilt: added(input::TILT_DIRECTION).is_some(),
            angle: value(param::ANGLE),
            scatter: value(param::SCATTER),
            size_jitter: preset
                .dynamics
                .iter()
                .find(|binding| jitter(binding))
                .map_or(0.0, |binding| {
                    shortest(
                        1.0 - binding.max,
                        |jitter| 1.0 - jitter.min(1.0),
                        binding.max,
                    )
                }),
            turn_jitter: added(input::RANDOM).map_or(0.0, |binding| {
                shortest(
                    binding.max / 180.0,
                    |jitter| jitter.min(1.0) * 180.0,
                    binding.max,
                )
            }),
            ribbon: preset.engine == EngineKind::Ribbon,
            keep_colors,
            shape_count: u32::try_from(count).unwrap_or(1),
        }
    }
}

/// The number with the fewest decimals near `guess` that `rule` turns
/// into exactly `target`, so a setting held as `0.4` and the model as
/// `1 - 0.4` reads `0.4` again; `guess` when none does.
fn shortest(guess: f32, rule: impl Fn(f32) -> f32, target: f32) -> f32 {
    (1..=9)
        .map(|digits| {
            let scale = (0..digits).fold(1.0_f64, |scale, _| scale * 10.0);
            ((f64::from(guess) * scale).round() / scale) as f32
        })
        .find(|candidate| rule(*candidate) == target)
        .unwrap_or(guess)
}
