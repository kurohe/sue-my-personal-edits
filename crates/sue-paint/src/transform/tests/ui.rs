//! The box, its handles, the modes, the lattice and `over`.

use egui::{Modifiers, pos2};
use crate::studio::{Gesture, SuePaint};
use crate::transform::{Lattice, Mode, Quad};
use super::super::session::over;
use super::super::*;

fn session(mode: Mode) -> TransformSession {
    let mut session = TransformSession {
        parts: Vec::new(),
        rect: [10.0, 10.0, 30.0, 20.0],
        mode,
        free: false,
        center: [0.0; 2],
        scale: [1.0, 1.0],
        angle: 0.0,
        corners: [[0.0; 2]; 4],
        pivot: Pivot::Middle,
        pivot_at: [20.0, 15.0],
        mesh: None,
        shown: None,
        selected: false,
        asked: None,
        prepared: None,
        cache: Vec::new(),
        lod: 0,
        quality: 0,
        cost: TARGET_MS,
        calm: 0,
        alone: Vec::new(),
    };
    session.reset();
    session
}

fn grab(paint: &mut SuePaint, handle: Handle, start: [f32; 2]) {
    let session = paint.transform.as_ref().unwrap();
    paint.gesture = Some(Gesture::Transform {
        handle,
        start,
        quad: session.quad(),
        center: session.center,
        scale: session.scale,
        angle: session.angle,
        grab: match handle {
            Handle::Point(index) => session.mesh.as_ref().unwrap().to[index],
            _ => session.pivot_point(),
        },
        points: session.points().unwrap_or_default(),
    });
}

fn close(a: [f32; 2], b: [f32; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3
}

#[test]
fn handles_scale_stretch_turn_and_bend_the_box() {
    let mut paint = SuePaint {
        transform: Some(session(Mode::ScaleRotate)),
        ..SuePaint::default()
    };
    // The bottom right corner out to twice the size: the top left stays.
    grab(&mut paint, Handle::Corner(2), [30.0, 20.0]);
    paint.transform_drag([50.0, 30.0], Modifiers::NONE);
    let quad = paint.transform.as_ref().unwrap().quad();
    assert!(close(quad[0], [10.0, 10.0]) && close(quad[2], [50.0, 30.0]));
    // With Shift, the aspect is free.
    paint.transform = Some(session(Mode::ScaleRotate));
    grab(&mut paint, Handle::Corner(2), [30.0, 20.0]);
    paint.transform_drag([50.0, 20.0], Modifiers::SHIFT);
    assert_eq!(paint.transform.as_ref().unwrap().scale, [2.0, 1.0]);
    // With Keep aspect ratio off, a plain drag is free and Shift keeps.
    paint.transform_prefs.keep_aspect = false;
    paint.transform = Some(session(Mode::ScaleRotate));
    grab(&mut paint, Handle::Corner(2), [30.0, 20.0]);
    paint.transform_drag([50.0, 20.0], Modifiers::NONE);
    assert_eq!(paint.transform.as_ref().unwrap().scale, [2.0, 1.0]);
    paint.transform_prefs.keep_aspect = true;
    // Outside the box turns it around its middle.
    paint.transform = Some(session(Mode::ScaleRotate));
    grab(&mut paint, Handle::Rotate, [40.0, 15.0]);
    paint.transform_drag([20.0, 35.0], Modifiers::NONE);
    let angle = paint.transform.as_ref().unwrap().angle;
    assert!(
        (angle - std::f32::consts::FRAC_PI_2).abs() < 1e-3,
        "{angle}"
    );
    // The launcher's flips mirror the box; a quarter turn turns it.
    let mut flipped = session(Mode::ScaleRotate);
    flipped.flip(true);
    assert!(
        (flipped.quad()[0][0] - 30.0).abs() < 1e-3,
        "the left edge went right"
    );
    flipped.flip(true);
    assert_eq!(flipped.scale, [1.0, 1.0]);
    let mut turned = session(Mode::ScaleRotate);
    turned.quarter_turn(true);
    assert!((turned.angle - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
    let mut free = session(Mode::Free);
    free.flip(false);
    assert!(
        (free.corners[0][1] - 20.0).abs() < 1e-3,
        "the top went down"
    );
    // Free Transform moves one corner alone.
    paint.transform = Some(session(Mode::Free));
    grab(&mut paint, Handle::Corner(1), [30.0, 10.0]);
    paint.transform_drag([40.0, 0.0], Modifiers::NONE);
    let quad = paint.transform.as_ref().unwrap().quad();
    assert_eq!(quad[1], [40.0, 0.0]);
    assert_eq!(quad[0], [10.0, 10.0]);
}

#[test]
fn ctrl_on_a_corner_distorts_in_scale_rotate() {
    let mut paint = SuePaint {
        transform: Some(session(Mode::ScaleRotate)),
        ..SuePaint::default()
    };
    grab(&mut paint, Handle::Corner(2), [30.0, 20.0]);
    paint.transform_drag([36.0, 28.0], Modifiers::COMMAND);
    let distorted = paint.transform.as_ref().unwrap();
    assert!(distorted.free, "the corners are free now");
    let quad = distorted.quad();
    assert_eq!(quad[2], [36.0, 28.0]);
    assert_eq!(quad[0], [10.0, 10.0]);
    assert_eq!(quad[1], [30.0, 10.0]);
}

#[test]
fn the_rotation_centre_moves_and_the_box_turns_round_it() {
    let mut paint = SuePaint {
        transform: Some(session(Mode::ScaleRotate)),
        ..SuePaint::default()
    };
    // Its middle at first; dragged onto the top left corner.
    assert_eq!(
        paint.transform.as_ref().unwrap().pivot_point(),
        [20.0, 15.0]
    );
    grab(&mut paint, Handle::Pivot, [20.0, 15.0]);
    paint.transform_drag([10.0, 10.0], Modifiers::NONE);
    let moved = paint.transform.as_ref().unwrap();
    assert_eq!(moved.pivot, Pivot::Free);
    assert_eq!(moved.pivot_point(), [10.0, 10.0]);
    // A quarter turn about it keeps that corner where it is.
    grab(&mut paint, Handle::Rotate, [30.0, 10.0]);
    paint.transform_drag([10.0, 30.0], Modifiers::NONE);
    let quad = paint.transform.as_ref().unwrap().quad();
    assert!(close(quad[0], [10.0, 10.0]), "{quad:?}");
    assert!(close(quad[1], [10.0, 30.0]), "{quad:?}");
    // A named point of the box: the bottom right corner.
    let mut corner = session(Mode::ScaleRotate);
    corner.pivot = Pivot::Point(2, 2);
    assert!(close(corner.pivot_point(), [30.0, 20.0]));
    corner.quarter_turn(true);
    assert!(close(corner.quad()[2], [30.0, 20.0]), "{:?}", corner.quad());
    // Shift turns in steps of 15 degrees.
    paint.transform = Some(session(Mode::ScaleRotate));
    grab(&mut paint, Handle::Rotate, [40.0, 15.0]);
    paint.transform_drag([40.0, 20.0], Modifiers::SHIFT);
    let angle = paint.transform.as_ref().unwrap().angle;
    assert!(
        (angle.to_degrees() - 15.0).abs() < 1e-3,
        "{}",
        angle.to_degrees()
    );
}

#[test]
fn a_dragged_centre_moves_with_a_distorted_box() {
    let mut paint = SuePaint {
        transform: Some(session(Mode::ScaleRotate)),
        ..SuePaint::default()
    };
    grab(&mut paint, Handle::Pivot, [20.0, 15.0]);
    paint.transform_drag([12.0, 12.0], Modifiers::NONE);
    grab(&mut paint, Handle::Corner(2), [30.0, 20.0]);
    paint.transform_drag([36.0, 28.0], Modifiers::COMMAND);
    assert!(paint.transform.as_ref().unwrap().free);
    // Moved whole by (5, 3): the centre goes along.
    grab(&mut paint, Handle::Move, [20.0, 15.0]);
    paint.transform_drag([25.0, 18.0], Modifiers::NONE);
    let moved = paint.transform.as_ref().unwrap();
    assert!(
        close(moved.pivot_point(), [17.0, 15.0]),
        "{:?}",
        moved.pivot_point()
    );
    assert!(close(moved.quad()[0], [15.0, 13.0]), "{:?}", moved.quad());
}

#[test]
fn each_mode_drags_its_corner_its_own_way() {
    let mut paint = SuePaint {
        transform: Some(session(Mode::Skew)),
        ..SuePaint::default()
    };
    // Skew: the top edge slides along itself.
    grab(&mut paint, Handle::Corner(0), [10.0, 10.0]);
    paint.transform_drag([14.0, 13.0], Modifiers::NONE);
    let quad = paint.transform.as_ref().unwrap().quad();
    assert!(
        close(quad[0], [14.0, 10.0]) && close(quad[1], [34.0, 10.0]),
        "{quad:?}"
    );
    // Perspective: the corners of the top edge move apart.
    paint.transform = Some(session(Mode::Perspective));
    grab(&mut paint, Handle::Corner(0), [10.0, 10.0]);
    paint.transform_drag([6.0, 10.0], Modifiers::NONE);
    let quad = paint.transform.as_ref().unwrap().quad();
    assert!(
        close(quad[0], [6.0, 10.0]) && close(quad[1], [34.0, 10.0]),
        "{quad:?}"
    );
    // Rotate: a corner turns the box about its middle.
    paint.transform = Some(session(Mode::Rotate));
    grab(&mut paint, Handle::Corner(1), [30.0, 10.0]);
    paint.transform_drag([30.0, 20.0], Modifiers::NONE);
    assert!(paint.transform.as_ref().unwrap().angle.abs() > 0.1);
    // Mode names come from the commands.
    assert_eq!(mode_of("edit.transform.skew"), Mode::Skew);
    assert_eq!(mode_of("edit.transform.scale"), Mode::ScaleRotate);
}

#[test]
fn a_mesh_of_any_grid_moves_point_by_point() {
    let mut mesh = session(Mode::ScaleRotate);
    mesh.mesh = Some(Lattice::over(mesh.rect, 5, 3));
    let mut paint = SuePaint {
        transform: Some(mesh),
        ..SuePaint::default()
    };
    assert_eq!(
        paint.transform.as_ref().unwrap().points().unwrap().len(),
        15
    );
    grab(&mut paint, Handle::Point(7), [20.0, 15.0]);
    paint.transform_drag([22.0, 19.0], Modifiers::NONE);
    let points = paint.transform.as_ref().unwrap().points().unwrap();
    assert_eq!(points[7], [22.0, 19.0]);
    assert_eq!(points[0], [10.0, 10.0]);
    // Inside, away from the points, moves them all.
    grab(&mut paint, Handle::Move, [12.0, 12.0]);
    paint.transform_drag([13.0, 12.0], Modifiers::NONE);
    let moved = paint.transform.as_ref().unwrap().points().unwrap();
    assert_eq!(moved[0], [11.0, 10.0]);
    paint.transform.as_mut().unwrap().reset();
    assert_eq!(
        paint.transform.as_ref().unwrap().points().unwrap()[7],
        [20.0, 15.0]
    );
}

#[test]
fn frames_are_grabbed_by_their_handles_and_scale_about_the_other_side() {
    let quad = [
        pos2(0.0, 0.0),
        pos2(100.0, 0.0),
        pos2(100.0, 50.0),
        pos2(0.0, 50.0),
    ];
    let (from, stalk) = stalk_of(&quad, 30.0);
    assert_eq!(from, pos2(50.0, 0.0));
    assert!((stalk.y + 30.0).abs() < 1e-3, "up from the top: {stalk:?}");
    assert_eq!(frame_grip(&quad, stalk, stalk, false), FrameGrip::Turn);
    assert_eq!(
        frame_grip(&quad, stalk, pos2(99.0, 49.0), false),
        FrameGrip::Corner(2)
    );
    assert_eq!(
        frame_grip(&quad, stalk, pos2(100.0, 26.0), false),
        FrameGrip::Edge(1)
    );
    assert_eq!(
        frame_grip(&quad, stalk, pos2(30.0, 30.0), true),
        FrameGrip::Inside
    );
    assert_eq!(
        frame_grip(&quad, stalk, pos2(300.0, 30.0), true),
        FrameGrip::Turn
    );
    assert_eq!(
        frame_grip(&quad, stalk, pos2(300.0, 30.0), false),
        FrameGrip::Inside
    );
    let box_: Quad = [[0.0, 0.0], [100.0, 0.0], [100.0, 50.0], [0.0, 50.0]];
    let (held, anchor) = grip_points(&box_, FrameGrip::Corner(2), false).unwrap();
    assert_eq!((held, anchor), ([100.0, 50.0], [0.0, 0.0]));
    assert!((scale_ratio(anchor, held, [200.0, 100.0]) - 2.0).abs() < 1e-5);
    let (_, middle) = grip_points(&box_, FrameGrip::Edge(1), true).unwrap();
    assert_eq!(middle, [50.0, 25.0]);
    assert_eq!(constrained([5.0, 2.0], true), [5.0, 0.0]);
    assert_eq!(constrained([1.0, -3.0], true), [0.0, -3.0]);
    assert_eq!(constrained([1.0, -3.0], false), [1.0, -3.0]);
}

#[test]
fn laying_over_mixes_straight_alpha() {
    let under = [0, 0, 255, 255, 0, 0, 0, 0];
    let top = [255, 0, 0, 255, 255, 0, 0, 0];
    assert_eq!(over(&under, &top), [255, 0, 0, 255, 0, 0, 0, 0]);
    let half = [255, 0, 0, 128, 0, 0, 0, 0];
    let mixed = over(&under, &half);
    assert_eq!(mixed[3], 255);
    assert!(mixed[0] > 120 && mixed[2] > 120);
}
