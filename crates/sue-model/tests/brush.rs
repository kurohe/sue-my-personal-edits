//! The brush model against files: its own version 1 fixtures.
//!
//! `tests/golden/brush-v1.bin` is one preset as [`BrushPreset::to_bytes`]
//! wrote it in format 1, and `tests/golden/brushes-v1.sue` a project with
//! a brush set of two. Both were written once and are never written
//! again: a test that fails here means the new code no longer reads a
//! version 1 brush the way version 1 wrote it, which is a bug in the new
//! code. The generator at the end shows how they were made; it writes to
//! a temporary folder only.

use std::fmt::Write as _;
use std::path::PathBuf;

use sue_core::txn::{SetExtension, SpawnEntity};
use sue_core::{Arena, CHILD, Entity, EntityId, Relation, SueFile, UndoStack};
use sue_model::brush::{
    AntiAlias, Binding, ColorJitter, EngineKind, InputSettings, Mixing, Pick, PictureRef,
    Spacing, Taper, TaperMode, Texture, TextureMode, TextureSource, TipSource, input, param,
};
use sue_model::{BlendMode, BrushPreset, Response, class};

/// Every committed fixture of this crate and its SHA-256. A fixture is
/// read, never rewritten (rule 12 of the 0.0.8 plan).
const LEDGER: &[(&str, &str)] = &[
    (
        "brush-v1.bin",
        "1ca5d0a52de06b4b01bececcb2429a2a5ecebafc0f4bf6309abbf37d312f1473",
    ),
    (
        "brushes-v1.sue",
        "7a4eb8f7ccc5daf0e5c9846006687d7615dbacff35be08318d7dabcabdf796b8",
    ),
];

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

fn golden(name: &str) -> Vec<u8> {
    let path = golden_dir().join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// SHA-256 of `data`, as lowercase hex.
fn sha256(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a_2f98,
        0x7137_4491,
        0xb5c0_fbcf,
        0xe9b5_dba5,
        0x3956_c25b,
        0x59f1_11f1,
        0x923f_82a4,
        0xab1c_5ed5,
        0xd807_aa98,
        0x1283_5b01,
        0x2431_85be,
        0x550c_7dc3,
        0x72be_5d74,
        0x80de_b1fe,
        0x9bdc_06a7,
        0xc19b_f174,
        0xe49b_69c1,
        0xefbe_4786,
        0x0fc1_9dc6,
        0x240c_a1cc,
        0x2de9_2c6f,
        0x4a74_84aa,
        0x5cb0_a9dc,
        0x76f9_88da,
        0x983e_5152,
        0xa831_c66d,
        0xb003_27c8,
        0xbf59_7fc7,
        0xc6e0_0bf3,
        0xd5a7_9147,
        0x06ca_6351,
        0x1429_2967,
        0x27b7_0a85,
        0x2e1b_2138,
        0x4d2c_6dfc,
        0x5338_0d13,
        0x650a_7354,
        0x766a_0abb,
        0x81c2_c92e,
        0x9272_2c85,
        0xa2bf_e8a1,
        0xa81a_664b,
        0xc24b_8b70,
        0xc76c_51a3,
        0xd192_e819,
        0xd699_0624,
        0xf40e_3585,
        0x106a_a070,
        0x19a4_c116,
        0x1e37_6c08,
        0x2748_774c,
        0x34b0_bcb5,
        0x391c_0cb3,
        0x4ed8_aa4a,
        0x5b9c_ca4f,
        0x682e_6ff3,
        0x748f_82ee,
        0x78a5_636f,
        0x84c8_7814,
        0x8cc7_0208,
        0x90be_fffa,
        0xa450_6ceb,
        0xbef9_a3f7,
        0xc671_78f2,
    ];
    let mut state: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];
    let mut message = data.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for block in message.as_chunks::<64>().0 {
        let mut words = [0_u32; 64];
        for (word, bytes) in words.iter_mut().zip(block.as_chunks::<4>().0) {
            *word = u32::from_be_bytes(*bytes);
        }
        for at in 16..64 {
            let (a, b) = (words[at - 15], words[at - 2]);
            let small = a.rotate_right(7) ^ a.rotate_right(18) ^ (a >> 3);
            let large = b.rotate_right(17) ^ b.rotate_right(19) ^ (b >> 10);
            words[at] = words[at - 16]
                .wrapping_add(small)
                .wrapping_add(words[at - 7])
                .wrapping_add(large);
        }
        let mut v = state;
        for (constant, word) in K.iter().zip(words) {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let choose = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7]
                .wrapping_add(s1)
                .wrapping_add(choose)
                .wrapping_add(*constant)
                .wrapping_add(word);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let majority = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(majority);
            v = [
                t1.wrapping_add(t2),
                v[0],
                v[1],
                v[2],
                v[3].wrapping_add(t1),
                v[4],
                v[5],
                v[6],
            ];
        }
        for (sum, value) in state.iter_mut().zip(v) {
            *sum = sum.wrapping_add(value);
        }
    }
    state.iter().fold(String::new(), |mut out, word| {
        let _ = write!(out, "{word:08x}");
        out
    })
}

/// The preset of `brush-v1.bin`: something in every field, a parameter
/// and an input of a feature no build has, and a brush picture of each
/// kind.
fn fixture() -> BrushPreset {
    let mut preset = BrushPreset::new("Dry bristle");
    preset.id = "fixture.dry_bristle".to_owned();
    preset.group = "Paint".to_owned();
    preset.notes = "Leans, drags and breaks up.".to_owned();
    preset.engine = EngineKind::Dab;
    preset.tip = TipSource::Images {
        pictures: vec![
            PictureRef::Hash([7; 32]),
            PictureRef::Named("Bristle".to_owned()),
        ],
        pick: Pick::Sequence,
        keep_colors: true,
    };
    preset
        .set(param::SIZE, 42.5)
        .set(param::OPACITY, 0.8)
        .set(param::FLOW, 0.5)
        .set(param::DENSITY, 0.9)
        .set(param::HARDNESS, 0.7)
        .set(param::ASPECT, 0.4)
        .set(param::ANGLE, 30.0)
        .set(param::SPACING, 3.0)
        .set(param::SCATTER, 0.25)
        .set(param::TEXTURE_STRENGTH, 0.6)
        .set("vendor.bristles", 12.0);
    preset.spacing = Spacing::Fixed;
    preset.antialias = AntiAlias::Strong;
    preset.min_width = 1.0;
    preset.size_on_screen = true;
    preset.texture = Some(Texture {
        source: TextureSource::Picture([9; 32]),
        scale: 2.0,
        rotation: 30.0,
        mode: TextureMode::Subtract,
    });
    preset.dynamics = vec![
        Binding::new(param::SIZE, input::PRESSURE)
            .range(0.15, 1.0)
            .curve(Response::new(&[[0.0, 0.05], [0.4, 0.2], [1.0, 1.0]])),
        Binding::new(param::ANGLE, input::TILT_DIRECTION)
            .range(0.0, 360.0)
            .added(),
        Binding::new(param::HARDNESS, input::SPEED).range(1.0, 0.5),
        Binding::new("vendor.bristles", "vendor.barrel_button").switched(false),
    ];
    preset.taper = Taper {
        start: 20.0,
        end: 35.0,
        mode: TaperMode::Percent,
        size: false,
        opacity: true,
        by_speed: true,
    };
    preset.color = ColorJitter {
        tip: true,
        hue: 0.1,
        saturation: 0.2,
        luminosity: 0.3,
        sub: 0.4,
        stroke: true,
        stroke_hue: 0.5,
        stroke_saturation: 0.6,
        stroke_luminosity: 0.7,
    };
    preset.mix = Some(Mixing {
        amount: 0.6,
        load: 0.5,
        pull: 0.25,
        blur: 0.125,
    });
    preset.blend = BlendMode::Multiply;
    preset.erase = true;
    preset.build_up = true;
    preset.input = InputSettings {
        stabilization: 15,
        by_speed: true,
        post_correction: 4,
        flick: true,
        smart_shape: true,
    };
    preset
        .extra
        .push(("vendor.fibre".to_owned(), vec![0, 1, 2, 255]));
    preset
}

/// The second brush of `brushes-v1.sue`: a plain pen that leaves every
/// parameter at its default.
fn plain_pen() -> BrushPreset {
    let mut preset = BrushPreset::new("Plain pen");
    preset.id = "fixture.plain_pen".to_owned();
    preset.dynamics = vec![Binding::new(param::SIZE, input::PRESSURE).range(0.15, 1.0)];
    preset
}

const SET: EntityId = EntityId::from_u128(0x0b5e_0000_0000_4000_8000_0000_0000_0001);
const FIRST: EntityId = EntityId::from_u128(0x0b5e_0000_0000_4000_8000_0000_0000_0002);
const SECOND: EntityId = EntityId::from_u128(0x0b5e_0000_0000_4000_8000_0000_0000_0003);

/// The arena of `brushes-v1.sue`: a brush set with two brushes.
fn brush_set() -> Arena {
    let mut arena = Arena::new();
    arena
        .insert_keep_id(Entity::empty("Fixture brushes", class::FOLDER).with_id(SET))
        .unwrap();
    for (id, preset) in [(FIRST, fixture()), (SECOND, plain_pen())] {
        let entity = Entity::empty(preset.name.clone(), class::BRUSH)
            .with_id(id)
            .with_ext(preset);
        arena.insert_keep_id(entity).unwrap();
        let order = arena.relations().next_order(SET, CHILD);
        arena
            .relate(Relation::new(SET, CHILD, id).ordered(order))
            .unwrap();
    }
    arena
}

/// `true` if both arenas hold the same entities under the same ids.
fn same(a: &Arena, b: &Arena) -> bool {
    a.len() == b.len()
        && a.iter()
            .all(|(_, entity)| b.get_by_id(entity.id()).ok() == Some(entity))
}

#[test]
fn sha256_is_the_real_one() {
    assert_eq!(
        sha256(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256(&[b'a'; 119]),
        "31eba51c313a5c08226adf18d4a359cfdfd8d2e816b13f4af952f7ea6584dcfb"
    );
}

#[test]
fn every_golden_file_is_the_one_committed() {
    let mut found: Vec<String> = std::fs::read_dir(golden_dir())
        .expect("tests/golden is there")
        .map(|entry| {
            entry
                .expect("a readable entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    found.sort();
    let mut listed: Vec<&str> = LEDGER.iter().map(|(name, _)| *name).collect();
    listed.sort_unstable();
    assert_eq!(found, listed, "tests/golden and the ledger hold the same");
    for (name, sum) in LEDGER {
        assert_eq!(
            sha256(&golden(name)),
            *sum,
            "{name} changed: golden files are read, never rewritten"
        );
    }
}

#[test]
fn the_version_1_brush_loads() {
    let bytes = golden("brush-v1.bin");
    assert_eq!(bytes[0], 1, "it leads with its format");
    let preset = BrushPreset::from_bytes(&bytes).expect("a version 1 brush reads");
    assert_eq!(preset, fixture());
    // Its unknown field came through, and comes through again.
    assert_eq!(preset.extra("vendor.fibre"), Some(&[0, 1, 2, 255][..]));
    let again = BrushPreset::from_bytes(&preset.to_bytes()).unwrap();
    assert_eq!(again, preset);
}

#[test]
fn the_version_1_brush_set_loads_from_its_project() {
    let file = SueFile::from_bytes(&golden("brushes-v1.sue")).expect("a project reads");
    let arena = file.arena(&sue_model::registry()).expect("its arena reads");
    assert!(same(&arena, &brush_set()));
    assert_eq!(arena.relations().children(SET), vec![FIRST, SECOND]);
    let brushes: Vec<&BrushPreset> = arena
        .relations()
        .children(SET)
        .into_iter()
        .map(|id| {
            let entity = arena.get_by_id(id).unwrap();
            assert_eq!(entity.class(), class::BRUSH);
            entity.ext::<BrushPreset>().expect("a brush, not bytes")
        })
        .collect();
    assert_eq!(brushes, vec![&fixture(), &plain_pen()]);

    // Saved and loaded again it is the same, ids and all.
    let mut saved = SueFile::new();
    saved.set_arena(&arena);
    let again = SueFile::from_bytes(&saved.to_bytes())
        .unwrap()
        .arena(&sue_model::registry())
        .unwrap();
    assert!(same(&again, &arena));

    // A build without the brush model keeps the brushes byte for byte.
    let blind = file.arena(&sue_core::ComponentRegistry::new()).unwrap();
    let mut kept = SueFile::new();
    kept.set_arena(&blind);
    let mut known = SueFile::new();
    known.set_arena(&arena);
    assert_eq!(kept.to_bytes(), known.to_bytes());
}

#[test]
fn brush_edits_undo_and_redo_exactly() {
    let mut arena = Arena::new();
    let mut stack = UndoStack::new();
    let empty = arena.clone();

    // A new brush.
    let entity = Entity::empty("Plain pen", class::BRUSH).with_ext(plain_pen());
    let id = entity.id();
    stack.apply(&mut arena, SpawnEntity::new(entity)).unwrap();
    let made = arena.clone();
    assert_eq!(
        arena.get_by_id(id).unwrap().ext::<BrushPreset>(),
        Some(&plain_pen())
    );

    // Edited: a size, a second binding and a texture.
    let mut edited = plain_pen();
    edited.set(param::SIZE, 30.0);
    edited
        .dynamics
        .push(Binding::new(param::OPACITY, input::TILT).range(0.5, 1.0));
    edited.texture = Some(Texture::new(TextureSource::Grain));
    stack
        .apply(&mut arena, SetExtension::set(id, edited.clone()))
        .unwrap();
    let changed = arena.clone();
    assert_eq!(
        arena.get_by_id(id).unwrap().ext::<BrushPreset>(),
        Some(&edited)
    );
    assert!(!same(&changed, &made));

    // The brush taken off the entity.
    stack
        .apply(&mut arena, SetExtension::remove(id, "sue.brush"))
        .unwrap();
    let bare = arena.clone();
    assert_eq!(arena.get_by_id(id).unwrap().ext::<BrushPreset>(), None);

    for before in [&changed, &made, &empty] {
        assert!(stack.undo(&mut arena).unwrap());
        assert!(same(&arena, before));
    }
    assert!(!stack.undo(&mut arena).unwrap());
    for after in [&made, &changed, &bare] {
        assert!(stack.redo(&mut arena).unwrap());
        assert!(same(&arena, after));
    }
    assert!(!stack.redo(&mut arena).unwrap());
    assert_eq!(arena.get_by_id(id).unwrap().id(), id);
}

/// How the fixtures were made. It writes to a temporary folder; the files
/// in `tests/golden` were copied from there once. When the encoding moves
/// to a format 2, delete this generator: its files are made.
#[test]
#[ignore = "generator: the golden files are committed and never rewritten"]
fn generate_the_version_1_fixtures() {
    let dir = std::env::temp_dir().join("sue-golden").join("sue-model");
    std::fs::create_dir_all(&dir).expect("the temporary folder can be made");
    let mut file = SueFile::new();
    file.set_arena(&brush_set());
    for (name, bytes) in [
        ("brush-v1.bin", fixture().to_bytes()),
        ("brushes-v1.sue", file.to_bytes()),
    ] {
        let path = dir.join(name);
        std::fs::write(&path, &bytes).expect("the file can be written");
        println!(
            "wrote {} ({} bytes, {})",
            path.display(),
            bytes.len(),
            sha256(&bytes)
        );
    }
}
