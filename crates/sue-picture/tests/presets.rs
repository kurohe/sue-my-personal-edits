//! The brush sub tools are Sue's built-in presets (`sue_brush::presets`)
//! and paint as the sub tools of 0.0.75 did, but for those tuned in 0.0.8
//! (`sue_brush::presets::RETUNED`): the brush of each is the one that Sue
//! wrote (`crates/sue-paint/tests/golden/tips.txt`, package P0-4), which
//! this file only reads.

use sue_picture::tools::Tool;

const OLD: &str = include_str!("../../sue-paint/tests/golden/tips.txt");

#[test]
fn every_brush_sub_tool_paints_as_in_0_0_75() {
    let _english = sue_lang::scope(sue_lang::ENGLISH);
    let mut checked = 0;
    for tool in [
        Tool::Pen,
        Tool::Pencil,
        Tool::Brush,
        Tool::Airbrush,
        Tool::Decoration,
        Tool::Eraser,
    ] {
        let subs = tool.sub_tools();
        let old: Vec<(&str, &str)> = OLD
            .lines()
            .filter_map(|line| {
                let mut parts = line.splitn(3, '\t');
                (parts.next()? == tool.label()).then_some(())?;
                Some((parts.next()?, parts.next()?))
            })
            .collect();
        // The sub tools 0.0.8 adds (`sue_brush::presets::ADDED`) come
        // after those 0.0.75 had.
        let added: Vec<String> = sue_brush::presets::ADDED
            .iter()
            .filter_map(|(id, _)| sue_brush::presets::find(id))
            .map(|preset| preset.name)
            .collect();
        let names: Vec<&str> = subs
            .iter()
            .map(|sub| sub.name.as_str())
            .filter(|name| !added.iter().any(|new| new == name))
            .collect();
        // P3-5 renamed two pens after Clip Studio Paint Ver. 4; their
        // brushes are the same.
        let old_names: Vec<&str> = old
            .iter()
            .map(|(name, _)| match *name {
                "Real G-Pen" => "Grainy G-pen",
                "Milli pen" => "Fineliner",
                other => other,
            })
            .collect();
        assert_eq!(names, old_names, "{tool:?}: the same sub tools in order");
        let presets = sue_brush::presets::of_tool(match tool {
            Tool::Pen => "pen",
            Tool::Pencil => "pencil",
            Tool::Brush => "brush",
            Tool::Airbrush => "airbrush",
            Tool::Decoration => "decoration",
            _ => "eraser",
        });
        for ((sub, (name, text)), preset) in subs.iter().zip(&old).zip(&presets) {
            // The brushes tuned in 0.0.8 paint as their tuning says, on
            // purpose (`sue_brush::presets::RETUNED` says why).
            if sue_brush::presets::RETUNED
                .iter()
                .any(|(id, _)| *id == preset.id)
            {
                assert_ne!(sub.tip.to_text(), *text, "{name} was retuned");
            } else {
                assert_eq!(sub.tip.to_text(), *text, "{name}");
            }
            checked += 1;
        }
    }
    assert_eq!(
        checked + sue_brush::presets::ADDED.len(),
        sue_brush::presets::builtin().len()
    );
}

#[test]
fn sub_tools_take_their_preset_settings() {
    let _english = sue_lang::scope(sue_lang::ENGLISH);
    let pen = Tool::Pen.sub_tools();
    assert_eq!((pen[0].stabilization, pen[0].flick), (10, true));
    let dot = &pen[9];
    assert_eq!((dot.name.as_str(), dot.stabilization), ("Dot pen", 5));
    assert!(dot.adjust_by_speed && dot.smart_shape);
    let eraser = Tool::Eraser.sub_tools();
    assert_eq!(
        eraser[3].kind, 1,
        "the vector eraser erases up to intersection"
    );
    assert_eq!(eraser[0].kind, 0);
    let decoration = Tool::Decoration.sub_tools();
    let modes: Vec<u8> = decoration.iter().map(|sub| sub.mode).collect();
    assert_eq!(modes, (0..18).collect::<Vec<u8>>());
}
