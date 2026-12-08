//! Materials, as in Clip Studio Paint's Material palette: tones, patterns,
//! pictures and brush tips ready to put on the canvas. Sue Paint brings
//! screentones and patterns of its own, drawn at any size; pictures
//! registered with Edit, Register Material are PNG files in the materials
//! location (`materials/`), and brush tips made from pictures sit beside
//! them (`tips/`), so every project has them.
//!
//! The kinds of material are not a fixed list: each registers in a
//! [`MaterialKinds`] registry with how it is found and placed, and a later
//! kind (3D models, brushes) registers the same way. The materials found
//! are entities of a [`Library`], an arena of its own beside the project,
//! whose favorites and use change through transactions.

use std::path::{Path, PathBuf};

use sue_core::{Arena, Entity, EntityId, PixelFormat, RasterTile2D, Value};
use sue_wm::icons::Icon;

/// How a material goes onto a canvas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    /// It covers the canvas (tones and patterns), in the drawing color.
    Cover,
    /// It sits in the middle, shrunk to fit (pictures).
    Fit,
    /// Its layers go onto the canvas (templates).
    Layers,
    /// It goes onto the canvas as a 3D layer of its own (3D models).
    Model,
}

/// Finds the materials of a kind in the materials location, if any.
pub type Scan = fn(Option<&Path>) -> Vec<Material>;

/// A kind of material, registered with [`MaterialKinds::register`].
#[derive(Clone, Debug)]
pub struct MaterialKind {
    /// Its id, under the registering feature's namespace, e.g.
    /// `sue_paint.tone`.
    pub id: String,
    /// What people read, kept in English (`localize` shows it).
    pub name: String,
    /// Its picture in lists.
    pub glyph: Icon,
    /// How it goes onto a canvas.
    pub placement: Placement,
    /// Finds its materials.
    pub scan: Scan,
}

/// The kinds of material Sue Paint knows, in the order they register.
#[derive(Clone, Debug, Default)]
pub struct MaterialKinds {
    kinds: Vec<MaterialKind>,
}

impl MaterialKinds {
    /// Sue Paint's own kinds: tones, patterns, pictures, brush tips,
    /// effect lines, balloons, templates, and 3D models.
    #[must_use]
    pub fn builtin() -> Self {
        let mut kinds = Self::default();
        let own: [(&str, &str, Icon, Placement, Scan); 8] = [
            (
                TONE,
                "Tones",
                Icon::MaterialTone,
                Placement::Cover,
                scan_tones,
            ),
            (
                PATTERN,
                "Patterns",
                Icon::MaterialPattern,
                Placement::Cover,
                scan_patterns,
            ),
            (IMAGE, "Images", Icon::Picture, Placement::Fit, scan_images),
            (
                TIP,
                "Brush tips",
                Icon::ToolBrush,
                Placement::Fit,
                scan_tips,
            ),
            (
                EFFECT,
                "Effect lines",
                Icon::MaterialPattern,
                Placement::Cover,
                |_| scan_own(EFFECT, Placement::Cover),
            ),
            (BALLOON, "Balloons", Icon::Feedback, Placement::Fit, |_| {
                scan_own(BALLOON, Placement::Fit)
            }),
            (
                TEMPLATE,
                "Templates",
                Icon::Projects,
                Placement::Layers,
                scan_templates,
            ),
            (
                MODEL,
                "3D models",
                Icon::Cube,
                Placement::Model,
                scan_models,
            ),
        ];
        for (id, name, glyph, placement, scan) in own {
            kinds
                .register(MaterialKind {
                    id: id.to_owned(),
                    name: name.to_owned(),
                    glyph,
                    placement,
                    scan,
                })
                .expect("distinct built-in kinds");
        }
        kinds
    }

    /// Adds a kind.
    ///
    /// # Errors
    /// If a kind with its id is already registered.
    pub fn register(&mut self, kind: MaterialKind) -> Result<(), String> {
        if self.get(&kind.id).is_some() {
            return Err(format!("material kind {} is already registered", kind.id));
        }
        self.kinds.push(kind);
        Ok(())
    }

    /// The kind with `id`.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&MaterialKind> {
        self.kinds.iter().find(|kind| kind.id == id)
    }

    /// Every kind, in order.
    pub fn iter(&self) -> impl Iterator<Item = &MaterialKind> {
        self.kinds.iter()
    }

    /// Every material of every kind found in `folder` (the materials
    /// location), kind by kind.
    #[must_use]
    pub fn scan(&self, folder: Option<&Path>) -> Vec<Material> {
        self.kinds
            .iter()
            .flat_map(|kind| (kind.scan)(folder))
            .collect()
    }
}

/// Sue Paint's screentones.
pub const TONE: &str = "sue_paint.tone";
/// Sue Paint's patterns.
pub const PATTERN: &str = "sue_paint.pattern";
/// Pictures registered as materials.
pub const IMAGE: &str = "sue_paint.image";
/// Brush tips made from pictures.
pub const TIP: &str = "sue_paint.tip";
/// Effect lines: focus lines, speed lines and the like, over the canvas.
pub const EFFECT: &str = "sue_paint.effect";
/// Balloons for the words of a comic.
pub const BALLOON: &str = "sue_paint.balloon";
/// Templates: layers (frame borders, guides, anything) that a new canvas
/// starts with or that go onto a canvas together.
pub const TEMPLATE: &str = "sue_paint.template";
/// 3D models imported into the library, as 3D layers.
pub const MODEL: &str = "sue_paint.model3d";
/// The extension of a template file: a layered `.clip` picture, so a
/// template can be shared and opened anywhere a `.clip` opens.
pub const TEMPLATE_EXTENSION: &str = "clip";

mod own;
use own::{Art, OWN};

/// One material in the library.
#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    /// Its name.
    pub name: String,
    /// Its kind's id.
    pub kind: String,
    /// How it goes onto a canvas.
    pub placement: Placement,
    /// Where it comes from.
    pub source: Source,
}

impl Material {
    /// `true` for one the person added (a file), which they may delete.
    #[must_use]
    pub fn removable(&self) -> bool {
        matches!(self.source, Source::File(_))
    }

    /// What tells it apart from every other material, kept with its
    /// favorite and when it was used.
    #[must_use]
    pub fn key(&self) -> String {
        match &self.source {
            Source::Builtin(index) => {
                format!("builtin:{}", OWN.get(*index).map_or("", |(name, ..)| *name))
            }
            Source::File(path) => format!("file:{}", path.display()),
        }
    }
}

/// Where a material comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// One of Sue Paint's own, by number.
    Builtin(usize),
    /// A registered file (picture, template, or 3D model).
    File(PathBuf),
}

/// Every material of Sue Paint's own kinds found in `folder`, the
/// materials location.
#[must_use]
pub fn library(folder: Option<&Path>) -> Vec<Material> {
    MaterialKinds::builtin().scan(folder)
}

/// Sue Paint's own materials of `kind`.
fn scan_own(kind: &str, placement: Placement) -> Vec<Material> {
    OWN.iter()
        .enumerate()
        .filter(|(_, (_, of, _))| *of == kind)
        .map(|(index, (name, _, _))| Material {
            name: (*name).to_owned(),
            kind: kind.to_owned(),
            placement,
            source: Source::Builtin(index),
        })
        .collect()
}

fn scan_tones(_: Option<&Path>) -> Vec<Material> {
    scan_own(TONE, Placement::Cover)
}

fn scan_patterns(_: Option<&Path>) -> Vec<Material> {
    scan_own(PATTERN, Placement::Cover)
}

/// Sue Paint's frame templates, then the templates people registered:
/// the `.clip` files in `templates/`.
fn scan_templates(folder: Option<&Path>) -> Vec<Material> {
    let mut found = scan_own(TEMPLATE, Placement::Layers);
    found.extend(scan_files(folder, "templates", TEMPLATE_EXTENSION, TEMPLATE, Placement::Layers));
    found
}

fn scan_images(folder: Option<&Path>) -> Vec<Material> {
    scan_pngs(folder.map(|folder| folder.join("materials")), IMAGE)
}

fn scan_tips(folder: Option<&Path>) -> Vec<Material> {
    scan_pngs(folder.map(|folder| folder.join("tips")), TIP)
}

/// The 3D models people imported (kept in the `models` folder to use
/// again).
fn scan_models(folder: Option<&Path>) -> Vec<Material> {
    let mut found = Vec::new();
    for extension in crate::model3d::EXTENSIONS {
        found.extend(scan_files(folder, "models", extension, MODEL, Placement::Model));
    }
    found
}

/// Keeps the PNG picture at `from` in Sue Paint's `folder` as a material
/// of `kind`: a brush tip goes to `tips/`, any other picture to
/// `materials/`, where the scans find it. A file that is there already
/// (the same name) is left as it is; returns its file there.
///
/// # Errors
/// If it is not a PNG picture, or it will not copy.
pub fn add_file(folder: &Path, kind: &str, from: &Path) -> Result<PathBuf, String> {
    if !from
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
    {
        return Err(format!("{} is not a PNG picture", from.display()));
    }
    let name = from
        .file_name()
        .ok_or_else(|| format!("{} has no file name", from.display()))?;
    let dir = folder.join(if kind == TIP { "tips" } else { "materials" });
    let kept = dir.join(name);
    if kept.exists() {
        return Ok(kept);
    }
    sue_platform::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let bytes = sue_platform::fs::read(from).map_err(|error| error.to_string())?;
    sue_platform::write_atomic(&kept, &bytes).map_err(|error| error.to_string())?;
    Ok(kept)
}

/// Whether `path` is a 3D model file Sue Paint imports (glTF or GLB).
#[must_use]
pub fn is_model_file(path: &Path) -> bool {
    path.extension().is_some_and(|ext| {
        crate::model3d::EXTENSIONS
            .iter()
            .any(|known| ext.eq_ignore_ascii_case(known))
    })
}

/// Keeps the 3D model file at `path` in Sue Paint's `folder` as a 3D
/// model material, to use again; returns its file there.
///
/// The file is read as a model first, so one that is not a model is
/// refused before anything is copied. What is kept is the model as one
/// self-contained `.glb` (a `.gltf` with its buffers beside it is made
/// whole), so the material needs nothing beside it. A model already kept
/// under the same name is kept once; a different model with the same
/// name is kept beside it under a free name, never in its place.
///
/// # Errors
/// If the file is not a model, or it will not be kept.
pub fn register_model(folder: &Path, path: &Path) -> Result<PathBuf, String> {
    let dir = folder.join("models");
    // A model already in the models folder is one of them.
    if path.parent() == Some(dir.as_path()) {
        return Ok(path.to_path_buf());
    }
    let entity = model_file(path)?;
    let (glb, _) = crate::model3d::file_of(&entity).ok_or_else(|| tr!("file-has-no-model"))?;
    let stem = path.file_stem().map_or_else(
        || tr!("model"),
        |stem| safe_name(&stem.to_string_lossy()),
    );
    sue_platform::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let mut number = 1_u32;
    loop {
        let name = if number == 1 {
            format!("{stem}.glb")
        } else {
            format!("{stem} {number}.glb")
        };
        let kept = dir.join(name);
        if !kept.exists() {
            sue_platform::write_atomic(&kept, glb).map_err(|error| error.to_string())?;
            return Ok(kept);
        }
        if sue_platform::fs::read(&kept).is_ok_and(|bytes| bytes.as_slice() == glb) {
            return Ok(kept);
        }
        number += 1;
    }
}

/// The model in the 3D file at `path` (glTF, GLB or OBJ), named after
/// the file.
///
/// # Errors
/// If the file cannot be read as a model.
pub fn model_file(path: &Path) -> Result<Entity, String> {
    let name = path
        .file_stem()
        .map_or_else(|| tr!("model"), |stem| stem.to_string_lossy().into_owned());
    let extension = path
        .extension()
        .map(|extension| extension.to_string_lossy().into_owned())
        .unwrap_or_default();
    let bytes = sue_platform::fs::read(path).map_err(|error| error.to_string())?;
    // A .gltf may keep its buffers in files beside it.
    let beside = |file: &str| {
        let file = Path::new(file);
        // Only a plain file name beside the model, never a path out of
        // its folder.
        if file.components().count() != 1 {
            return None;
        }
        sue_platform::fs::read(path.parent()?.join(file)).ok()
    };
    crate::model3d::import(bytes, &name, &extension, &beside)
}

/// The files ending in `.<extension>` in `dir` of `folder` as materials of
/// `kind` with `placement`, by name.
fn scan_files(
    folder: Option<&Path>,
    dir: &str,
    extension: &str,
    kind: &str,
    placement: Placement,
) -> Vec<Material> {
    let Some(entries) = folder
        .map(|folder| folder.join(dir))
        .and_then(|dir| sue_platform::list_dir(&dir, true).ok())
    else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .into_iter()
        .map(|entry| entry.path)
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
        })
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|path| Material {
            name: path.file_stem().map_or_else(
                || tr!("material"),
                |stem| stem.to_string_lossy().into_owned(),
            ),
            kind: kind.to_owned(),
            placement,
            source: Source::File(path),
        })
        .collect()
}

/// The tags typed for a material, as the library keeps them: split at
/// commas, trimmed, with no empty tag and none twice (a tag that is the
/// same in another case is the same tag, and the first one typed stays).
#[must_use]
pub fn tags_of(typed: &str) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    for tag in typed.split(',').map(str::trim).filter(|tag| !tag.is_empty()) {
        if !tags.iter().any(|kept| kept.to_lowercase() == tag.to_lowercase()) {
            tags.push(tag.to_owned());
        }
    }
    tags
}

/// `name` made fit for a file name.
fn safe_name(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if safe.trim().is_empty() {
        tr!("material")
    } else {
        safe.trim().to_owned()
    }
}

/// The PNG files in `dir` as materials of `kind`, by name.
fn scan_pngs(dir: Option<PathBuf>, kind: &str) -> Vec<Material> {
    let Some(entries) = dir.and_then(|dir| sue_platform::list_dir(&dir, true).ok()) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .into_iter()
        .map(|entry| entry.path)
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
        })
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|path| Material {
            name: path.file_stem().map_or_else(
                || tr!("material"),
                |stem| stem.to_string_lossy().into_owned(),
            ),
            kind: kind.to_owned(),
            placement: Placement::Fit,
            source: Source::File(path),
        })
        .collect()
}

/// `ink` (0 to 1 a pixel) in `color` on clear, `size`.
fn draw(size: [u32; 2], color: [u8; 3], ink: fn(f32, f32) -> f32) -> RasterTile2D {
    let mut pixels = Vec::with_capacity((size[0] * size[1] * 4) as usize);
    for y in 0..size[1] {
        for x in 0..size[0] {
            let alpha = (ink(x as f32 + 0.5, y as f32 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            pixels.extend_from_slice(&[color[0], color[1], color[2], alpha]);
        }
    }
    RasterTile2D::from_bytes(size[0], size[1], PixelFormat::Rgba8, pixels)
        .unwrap_or_else(|_| RasterTile2D::new(1, 1, PixelFormat::Rgba8).expect("one pixel"))
}

/// A material drawn whole into a `size` box: its ink in `color` over
/// white paper, on clear.
fn draw_framed(
    size: [u32; 2],
    color: [u8; 3],
    ink: fn(f32, f32, f32, f32) -> [f32; 2],
) -> RasterTile2D {
    let (w, h) = (size[0].max(1), size[1].max(1));
    // The box runs from -1 to 1 down; a pixel is this wide.
    let px = 2.0 / h as f32;
    let aspect = w as f32 / h as f32;
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (u, v) = ((x as f32 + 0.5) * px - aspect, (y as f32 + 0.5) * px - 1.0);
            let [ink, paper] = ink(u, v, aspect, px);
            let (ink, paper) = (ink.clamp(0.0, 1.0), paper.clamp(0.0, 1.0));
            let alpha = ink + (1.0 - ink) * paper;
            let mut pixel = [0_u8; 4];
            if alpha > 0.0 {
                // Ink over white paper.
                let share = ink / alpha;
                for (out, of) in pixel.iter_mut().zip(color) {
                    *out = (f32::from(of) * share + 255.0 * (1.0 - share)).round() as u8;
                }
                pixel[3] = (alpha * 255.0).round() as u8;
            }
            pixels.extend_from_slice(&pixel);
        }
    }
    RasterTile2D::from_bytes(w, h, PixelFormat::Rgba8, pixels)
        .unwrap_or_else(|_| RasterTile2D::new(1, 1, PixelFormat::Rgba8).expect("one pixel"))
}

/// The largest box of `aspect` (width over height) inside `size`.
fn box_in(size: [u32; 2], aspect: f32) -> [u32; 2] {
    let (w, h) = (size[0].max(1) as f32, size[1].max(1) as f32);
    if w / h > aspect {
        [((h * aspect).round() as u32).max(1), size[1].max(1)]
    } else {
        [size[0].max(1), ((w / aspect).round() as u32).max(1)]
    }
}

/// The frame borders of layout `layout` on a `size` page, as a picture.
fn draw_frames(size: [u32; 2], layout: usize) -> Option<RasterTile2D> {
    let [w, h] = size;
    let rows = crate::manga::LAYOUTS.get(layout)?.1;
    let unit = w.min(h) as f32;
    let panels = crate::manga::layout(
        rows,
        w as f32,
        h as f32,
        unit * 0.06,
        unit * 0.025,
        unit * 0.04,
    );
    let pixels = crate::manga::render_frames(&panels, w, h, (unit * 0.008).max(1.0), [255; 3]);
    RasterTile2D::from_bytes(w, h, PixelFormat::Rgba8, pixels).ok()
}

/// The model of a 3D model material: a model entity imported from its file.
#[must_use]
pub fn model_of(material: &Material) -> Option<Entity> {
    let Source::File(path) = &material.source else {
        return None;
    };
    model_file(path).ok()
}

/// The frame layout of one of Sue Paint's frame templates.
#[must_use]
pub fn frames_of(material: &Material) -> Option<usize> {
    let Source::Builtin(index) = material.source else {
        return None;
    };
    match OWN.get(index)? {
        (_, _, Art::Frames(layout)) => Some(*layout),
        _ => None,
    }
}

/// The material as a picture: Sue Paint's own at `size` in `color`, a
/// registered one as it is.
#[must_use]
pub fn picture(material: &Material, size: [u32; 2], color: [u8; 3]) -> Option<RasterTile2D> {
    match &material.source {
        Source::Builtin(index) => match OWN.get(*index)?.2 {
            Art::Tiled(ink) => Some(draw(size, color, ink)),
            // Effect lines take the canvas's shape; balloons keep theirs.
            Art::Framed { ink, .. } if material.placement == Placement::Cover => {
                Some(draw_framed(size, color, ink))
            }
            Art::Framed { aspect, ink } => Some(draw_framed(box_in(size, aspect), color, ink)),
            Art::Frames(layout) => {
                draw_frames(box_in(size, std::f32::consts::FRAC_1_SQRT_2), layout)
            }
        },
        Source::File(path) if material.placement == Placement::Model => {
            // A model people imported, from a corner above.
            let model = model_file(path).ok()?;
            let view = crate::three::View3D {
                yaw: 28.0,
                pitch: 12.0,
                distance: 4.6,
                style: 0,
                ..crate::three::View3D::default()
            };
            let buffers = crate::three::render_model(
                &model,
                &view,
                size,
                &crate::three::Placement::default(),
            )?;
            crate::three::draw(&buffers, &view)
        }
        Source::File(path) if material.placement == Placement::Layers => {
            // A template: its layers flattened.
            let bytes = sue_platform::fs::read(path).ok()?;
            let (arena, picture) = crate::clip_io::picture_arena(&bytes)?;
            let flat = crate::composite::flatten(
                &arena,
                picture,
                crate::composite::RenderOptions::default(),
            )?;
            crate::doc::fitted(&flat, size)
        }
        Source::File(path) => {
            let bytes = sue_platform::fs::read(path).ok()?;
            sue_io::decode_png(&bytes).ok().map(|decoded| decoded.tile)
        }
    }
}

/// The layer that puts `material` on a `size` canvas: tones and patterns
/// cover it (in `color`), pictures sit in the middle, shrunk to fit.
#[must_use]
pub fn layer(material: &Material, size: [u32; 2], color: [u8; 3]) -> Option<RasterTile2D> {
    if material.placement == Placement::Cover {
        return picture(material, size, color);
    }
    // One of Sue Paint's own balloons is drawn at half the canvas, so it
    // is crisp at the size it lands at.
    let drawn = if matches!(material.source, Source::Builtin(_)) {
        [size[0] / 2, size[1] / 2]
    } else {
        size
    };
    let tile = picture(material, drawn, color)?;
    fitted(&tile, size)
}

/// `tile` (straight RGBA8) made to fit inside `size` keeping its shape,
/// never larger than it is, in the middle of a clear picture of `size`.
pub use crate::doc::fitted;

/// `tile` (straight RGBA8) repeated over a clear picture of `size` from
/// its top left corner (File, Import, Pattern from Image).
#[must_use]
pub fn tiled(tile: &RasterTile2D, size: [u32; 2]) -> Option<RasterTile2D> {
    let (w, h) = (tile.width(), tile.height());
    if w == 0 || h == 0 || tile.format() != PixelFormat::Rgba8 {
        return None;
    }
    let bytes = tile.bytes()?;
    let mut out = vec![0_u8; (size[0] * size[1] * 4) as usize];
    for y in 0..size[1] {
        for x in 0..size[0] {
            let from = (((y % h) * w + x % w) * 4) as usize;
            let to = ((y * size[0] + x) * 4) as usize;
            out[to..to + 4].copy_from_slice(&bytes[from..from + 4]);
        }
    }
    RasterTile2D::from_bytes(size[0], size[1], PixelFormat::Rgba8, out).ok()
}

/// Keeps `tile` (RGBA8) as a picture material named `name` in Sue Paint's
/// `folder`, cut to what it covers; returns its file.
///
/// # Errors
/// If it is empty, or will not encode or write.
pub fn register(folder: &Path, name: &str, tile: &RasterTile2D) -> Result<PathBuf, String> {
    let png = cut_png(tile)?;
    let safe = safe_name(name);
    let dir = folder.join("materials");
    sue_platform::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let path = dir.join(format!("{safe}.png"));
    sue_platform::write_atomic(&path, &png).map_err(|error| error.to_string())?;
    Ok(path)
}

/// `tile` (RGBA8) cut to what it covers, as a PNG file's bytes.
///
/// # Errors
/// If it is not RGBA8, is empty, or will not encode.
pub fn cut_png(tile: &RasterTile2D) -> Result<Vec<u8>, String> {
    let bytes = tile
        .bytes()
        .ok_or(tr!("only-rgba-layers-register-as-materials"))?;
    let (w, h) = (tile.width(), tile.height());
    let (mut min, mut max) = ([u32::MAX; 2], [0_u32; 2]);
    for y in 0..h {
        for x in 0..w {
            if bytes[((y * w + x) * 4 + 3) as usize] > 0 {
                min = [min[0].min(x), min[1].min(y)];
                max = [max[0].max(x), max[1].max(y)];
            }
        }
    }
    if min[0] > max[0] {
        return Err(tr!("layer-empty-draw-something-register-first"));
    }
    let (cw, ch) = (max[0] - min[0] + 1, max[1] - min[1] + 1);
    let mut cut = Vec::with_capacity((cw * ch * 4) as usize);
    for y in min[1]..=max[1] {
        let at = ((y * w + min[0]) * 4) as usize;
        cut.extend_from_slice(&bytes[at..at + (cw * 4) as usize]);
    }
    sue_io::encode_png_rgba(cw, ch, &cut)
}

/// `tile` (straight RGBA8) made to fit inside `size` keeping its shape,
/// never larger than it is, with its middle at the picture point `at`
/// (in the middle without one), on a clear picture of `size`: what a
/// picture dropped on the canvas becomes.
#[must_use]
pub fn placed(tile: &RasterTile2D, size: [u32; 2], at: Option<[f32; 2]>) -> Option<RasterTile2D> {
    let middle = fitted(tile, size)?;
    let Some(at) = at else {
        return Some(middle);
    };
    let bytes = middle.bytes()?;
    let shift = [
        (at[0] - size[0] as f32 / 2.0).round() as i64,
        (at[1] - size[1] as f32 / 2.0).round() as i64,
    ];
    let (w, h) = (i64::from(size[0]), i64::from(size[1]));
    let mut out = vec![0_u8; bytes.len()];
    for y in 0..h {
        let from_y = y - shift[1];
        if !(0..h).contains(&from_y) {
            continue;
        }
        for x in 0..w {
            let from_x = x - shift[0];
            if !(0..w).contains(&from_x) {
                continue;
            }
            let to = ((y * w + x) * 4) as usize;
            let from = ((from_y * w + from_x) * 4) as usize;
            out[to..to + 4].copy_from_slice(&bytes[from..from + 4]);
        }
    }
    RasterTile2D::from_bytes(size[0], size[1], PixelFormat::Rgba8, out).ok()
}

/// The class of a material entity in a [`Library`].
pub const CLASS: &str = "sue_paint.material";
/// A material's kind id (text).
pub const KIND_KEY: &str = "sue_paint.material.kind";
/// What tells a material apart ([`Material::key`], text).
pub const SOURCE_KEY: &str = "sue_paint.material.source";
/// `true` for a favorite.
pub const FAVORITE_KEY: &str = "sue_paint.material.favorite";
/// When it was last used, in seconds since 1970.
pub const USED_KEY: &str = "sue_paint.material.used";
/// When it was added, in seconds since 1970 (0 for Sue Paint's own).
pub const ADDED_KEY: &str = "sue_paint.material.added";
/// The words people tagged it with, separated by commas.
pub const TAGS_KEY: &str = "sue_paint.material.tags";
/// The file in the materials location keeping the library's entities.
const LIBRARY_FILE: &str = "library.sue";
/// The rice key of the materials location ("" is Sue Paint's folder).
pub const LOCATION_KEY: &str = "sue_paint.materials_dir";

/// Where the materials are kept: the folder Settings names, or Sue
/// Paint's own folder.
#[must_use]
pub fn location(cx: &sue_wm::AppletContext<'_>) -> Option<PathBuf> {
    let chosen = cx.rice().get_str(LOCATION_KEY).unwrap_or("").trim();
    if chosen.is_empty() {
        crate::colorsets::folder(cx)
    } else {
        Some(PathBuf::from(chosen))
    }
}

/// One material of a [`Library`], as its entity says.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// Its entity.
    pub id: EntityId,
    /// The material.
    pub material: Material,
    /// `true` for a favorite.
    pub favorite: bool,
    /// When it was last used (0: never).
    pub used: i64,
    /// When it was added (0 for Sue Paint's own).
    pub added: i64,
    /// The words people tagged it with.
    pub tags: Vec<String>,
}

/// The materials of every kind found in a folder, each kept with its
/// favorite, when it was used, when it was added and its tags. Each
/// material is an entity of the library's own arena, so those are its
/// properties.
#[derive(Debug, Default)]
pub struct Library {
    arena: Arena,
    items: Vec<(EntityId, Material)>,
}

impl Library {
    /// Finds the materials of every kind in `folder` (the materials
    /// location) and makes one entity for each.
    #[must_use]
    pub fn scan(kinds: &MaterialKinds, folder: Option<&Path>) -> Self {
        let mut library = Self::default();
        for material in kinds.scan(folder) {
            let entity = Entity::empty(material.name.clone(), CLASS)
                .with_property(FAVORITE_KEY, Value::Bool(false))
                .with_property(USED_KEY, Value::Int(0))
                .with_property(ADDED_KEY, Value::Int(0))
                .with_property(TAGS_KEY, Value::Text(String::new()));
            let handle = library.arena.insert(entity);
            if let Ok(entity) = library.arena.get(handle) {
                library.items.push((entity.id(), material));
            }
        }
        library
    }

    /// Every material of the library, in the order it was found.
    #[must_use]
    pub fn entries(&self) -> Vec<Entry> {
        self.items
            .iter()
            .filter_map(|(id, material)| {
                let entity = self.arena.get_by_id(*id).ok()?;
                Some(Entry {
                    id: *id,
                    material: material.clone(),
                    favorite: matches!(entity.property(FAVORITE_KEY), Some(Value::Bool(true))),
                    used: int_of(entity, USED_KEY),
                    added: int_of(entity, ADDED_KEY),
                    tags: text_of(entity, TAGS_KEY)
                        .split(", ")
                        .filter(|tag| !tag.is_empty())
                        .map(str::to_owned)
                        .collect(),
                })
            })
            .collect()
    }

    /// The material of the library with `id`.
    #[must_use]
    pub fn material(&self, id: EntityId) -> Option<&Material> {
        self.items
            .iter()
            .find(|(known, _)| *known == id)
            .map(|(_, material)| material)
    }

    /// Notes that the material with `id` was used at `now` (seconds since
    /// the Unix epoch).
    ///
    /// # Errors
    /// If there is no such material in the library.
    pub fn used(&mut self, id: EntityId, now: u64) -> Result<(), String> {
        let now = i64::try_from(now).unwrap_or(i64::MAX);
        self.write(id, USED_KEY, Value::Int(now))
    }

    /// Makes the material with `id` a favorite, or not.
    ///
    /// # Errors
    /// If there is no such material in the library.
    pub fn set_favorite(&mut self, id: EntityId, on: bool) -> Result<(), String> {
        self.write(id, FAVORITE_KEY, Value::Bool(on))
    }

    /// Sets the tags of the material with `id`.
    ///
    /// # Errors
    /// If there is no such material in the library.
    pub fn set_tags(&mut self, id: EntityId, tags: &[String]) -> Result<(), String> {
        self.write(id, TAGS_KEY, Value::Text(tags.join(", ")))
    }

    fn write(&mut self, id: EntityId, key: &str, value: Value) -> Result<(), String> {
        let entity = self
            .arena
            .get_by_id_mut(id)
            .map_err(|_| "the material is not in the library".to_owned())?;
        entity.properties_mut().set(key, value);
        Ok(())
    }
}

/// The whole number under `key` of `entity`, 0 when there is none.
fn int_of(entity: &Entity, key: &str) -> i64 {
    match entity.property(key) {
        Some(Value::Int(number)) => *number,
        _ => 0,
    }
}

/// The text under `key` of `entity`, empty when there is none.
fn text_of(entity: &Entity, key: &str) -> String {
    match entity.property(key) {
        Some(Value::Text(text)) => text.clone(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod model_import_tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sue-materials-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch folder");
        dir
    }

    #[test]
    fn a_skinned_gltf_is_kept_as_one_model_material_and_found_again() {
        let root = scratch("kept");
        let from = root.join("Post.gltf");
        std::fs::write(&from, crate::model3d::sample::post_gltf()).expect("writes the model");
        let kept = register_model(&root, &from).expect("kept");
        assert_eq!(kept, root.join("models").join("Post.glb"));
        // The same model again is kept once, not twice.
        assert_eq!(register_model(&root, &from).expect("again"), kept);
        let found = scan_models(Some(&root));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "Post");
        assert_eq!(found[0].placement, Placement::Model);
        assert!(model_of(&found[0]).is_some(), "the kept model reads back");
    }

    #[test]
    fn a_file_that_is_not_a_model_is_refused_before_anything_is_kept() {
        let root = scratch("refused");
        let from = root.join("notes.glb");
        std::fs::write(&from, b"not a model").expect("writes the file");
        assert!(register_model(&root, &from).is_err());
        assert!(!root.join("models").exists());
    }
}
