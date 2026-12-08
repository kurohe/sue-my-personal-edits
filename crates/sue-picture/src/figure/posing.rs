//! Posing a figure as people do it with the mouse: joint angle limits,
//! a limb that follows the handle being dragged (inverse kinematics,
//! FABRIK), and a part aimed at the pointer.
//!
//! Nothing here knows what a body is. Every function works on whatever
//! armature the figure has: joints, their parents and their bones. A
//! limb is found from the armature's own branching, never from names or
//! joint numbers.

use super::rig;
use super::{
    Body, IDENTITY, Mat3, Pose, apply, between, degrees, euler, mul, transpose, unit,
};

/// How far each of a joint's three turns may go, in degrees: least and
/// most about x, y and z.
pub type Limits = [[f32; 2]; 3];

const FREE: Limits = [[-180.0, 180.0]; 3];

/// How far joint `joint` of a figure like `body` may turn while Joint
/// angle limits is on. A file says nothing of how far its bones may
/// turn: when asked to keep to limits, every bone has the same wide
/// ones.
#[must_use]
pub fn limits(body: &Body, _joint: usize) -> Limits {
    if body.limits {
        [[-120.0, 120.0], [-90.0, 90.0], [-120.0, 120.0]]
    } else {
        FREE
    }
}

fn clamped(turn: [f32; 3], limits: &Limits) -> [f32; 3] {
    [0, 1, 2].map(|axis| {
        // An angle is the same a whole turn round.
        let mut value = turn[axis] % 360.0;
        if value > 180.0 {
            value -= 360.0;
        } else if value < -180.0 {
            value += 360.0;
        }
        if limits[axis][0] <= -180.0 && limits[axis][1] >= 180.0 {
            turn[axis]
        } else {
            value.clamp(limits[axis][0], limits[axis][1])
        }
    })
}

/// `pose` with every joint kept within its limits.
#[must_use]
pub fn limited(pose: &Pose, body: &Body) -> Pose {
    let mut out = pose.clone();
    for (joint, turn) in out.0.iter_mut().enumerate() {
        *turn = clamped(*turn, &limits(body, joint));
    }
    out
}

/// A point of the world in the figure's own space: before it is placed
/// (and, for a mirrored figure, mirrored).
fn own_space(body: &Body, p: [f32; 3]) -> [f32; 3] {
    let stand = body.place.matrix();
    let rel = [0, 1, 2].map(|axis| p[axis] - body.place.position[axis]);
    let mut local = apply(&transpose(&stand), rel);
    if rig::is_mirrored(body) {
        local[0] = -local[0];
    }
    local
}

/// A turn of the world as the figure's own space has it.
fn own_turn(body: &Body, world: &Mat3) -> Mat3 {
    let mut own = mul(&transpose(&body.place.matrix()), world);
    if rig::is_mirrored(body) {
        for (row, line) in own.iter_mut().enumerate() {
            for (column, value) in line.iter_mut().enumerate() {
                if (row == 0) != (column == 0) {
                    *value = -*value;
                }
            }
        }
    }
    own
}

fn minus(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn long(a: [f32; 3]) -> f32 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// `pose` with joint `joint` turned the least that points its bone from
/// where the joint is toward `target` (a point in the world).
#[must_use]
pub fn aimed_at(pose: &Pose, body: &Body, joint: usize, target: [f32; 3], keep: bool) -> Pose {
    let shaped = rig::shaped(body);
    let placed = rig::posed(pose, &shaped, body);
    let mut out = pose.clone();
    let Some(table) = shaped.joints.get(joint) else {
        return out;
    };
    if out.0.len() <= joint {
        out.0.resize(joint + 1, [0.0; 3]);
    }
    let (from, frame) = placed[joint];
    let parent = table.parent.map_or(IDENTITY, |parent| placed[parent].1);
    let (Some(toward), Some(now)) = (
        unit(minus(own_space(body, target), from)),
        unit(apply(&frame, table.bone)),
    ) else {
        return out;
    };
    let turned = mul(&between(now, toward), &frame);
    out.0[joint] = degrees(&mul(&transpose(&parent), &turned));
    if keep {
        out = limited(&out, body);
    }
    out
}

/// The most joints an inverse kinematics chain has: the dragged joint
/// and up to three above it.
pub const MOST_CHAIN: usize = 4;

/// The chain a dragged joint pulls, top joint first: the joint and the
/// joints above it along a run of single children, stopping at the
/// first branch, at the root, or after [`MOST_CHAIN`] joints. `None`
/// when there is no run to pull (the joint is aimed instead). Names are
/// never read: any skeleton, any depth. The chain's last joint is the
/// one that was dragged: it is the end that is pulled, never a joint
/// below it.
#[must_use]
pub fn limb_of(body: &Body, joint: usize) -> Option<Vec<usize>> {
    let joints = &rig::shaped(body).joints;
    if joint >= joints.len() {
        return None;
    }
    let mut children = vec![0_usize; joints.len()];
    for parent in joints.iter().filter_map(|j| j.parent) {
        children[parent] += 1;
    }
    let mut chain = vec![joint];
    let mut at = joint;
    while chain.len() < MOST_CHAIN {
        let Some(parent) = joints[at].parent else {
            break;
        };
        if children[parent] != 1 {
            break;
        }
        chain.insert(0, parent);
        at = parent;
    }
    (chain.len() >= 2).then_some(chain)
}

/// An invisible node that a limb is pulled to. It is not a bone and is
/// never drawn: dragging moves the node, the chain reaches for its
/// place, and the chain's end bone copies its turn. The bone that was
/// picked is only what the node was made from, never the handle itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Handle {
    /// Where it is, in the world.
    pub at: [f32; 3],
    /// How it is turned, in the world: the columns are where its own x,
    /// y and z go.
    pub turn: Mat3,
}

impl Handle {
    /// A node set on the end of `chain` as `pose` has it: at the end
    /// joint's place, turned as that joint is. `None` for a chain with
    /// no joints, or joints the figure lacks.
    #[must_use]
    pub fn on(pose: &Pose, body: &Body, chain: &[usize]) -> Option<Self> {
        let end = *chain.last()?;
        let (at, turn) = *super::solve(pose, body).get(end)?;
        Some(Self { at, turn })
    }

    /// This node moved to `at`, turned as it was.
    #[must_use]
    pub fn moved_to(self, at: [f32; 3]) -> Self {
        Self { at, ..self }
    }

    /// This node turned about its own axes by `turn` (degrees about x,
    /// y and z, as joints are turned).
    #[must_use]
    pub fn turned_by(self, turn: [f32; 3]) -> Self {
        Self {
            turn: mul(&self.turn, &euler(turn)),
            ..self
        }
    }
}

/// `pose` with the chain `chain` (top joint first, see [`limb_of`])
/// bent so its last joint comes to `handle`, or as near as the chain
/// reaches, and that last joint turned to copy the handle's turn.
#[must_use]
pub fn reached(pose: &Pose, body: &Body, chain: &[usize], handle: &Handle, keep: bool) -> Pose {
    let shaped = rig::shaped(body);
    let mut out = pose.clone();
    let Some(&most) = chain.iter().max() else {
        return out;
    };
    if chain.len() < 2 || most >= shaped.joints.len() {
        return out;
    }
    if out.0.len() <= most {
        out.0.resize(most + 1, [0.0; 3]);
    }
    let placed = rig::posed(&out, &shaped, body);
    let mut points: Vec<[f32; 3]> = chain.iter().map(|&joint| placed[joint].0).collect();
    let lengths: Vec<f32> = points.windows(2).map(|w| long(minus(w[1], w[0]))).collect();
    if lengths.iter().any(|&length| length < 1e-6) {
        return out;
    }
    fabrik(&mut points, &lengths, own_space(body, handle.at));
    // From the top down: each joint turns the least that points its bone
    // where the next joint now is.
    for i in 0..chain.len() - 1 {
        let (joint, next) = (chain[i], chain[i + 1]);
        let placed = rig::posed(&out, &shaped, body);
        let (Some(now), Some(want)) = (
            unit(minus(placed[next].0, placed[joint].0)),
            unit(minus(points[i + 1], points[i])),
        ) else {
            continue;
        };
        let parent = shaped.joints[joint]
            .parent
            .map_or(IDENTITY, |parent| placed[parent].1);
        let turned = mul(&between(now, want), &placed[joint].1);
        out.0[joint] = degrees(&mul(&transpose(&parent), &turned));
        if keep {
            out.0[joint] = clamped(out.0[joint], &limits(body, joint));
        }
    }
    // The end bone copies the handle's turn.
    let end = chain[chain.len() - 1];
    let placed = rig::posed(&out, &shaped, body);
    let parent = shaped.joints[end]
        .parent
        .map_or(IDENTITY, |parent| placed[parent].1);
    let copy = degrees(&mul(&transpose(&parent), &own_turn(body, &handle.turn)));
    out.0[end] = if keep {
        clamped(copy, &limits(body, end))
    } else {
        copy
    };
    out
}

const FABRIK_STEPS: usize = 16;

/// Moves a chain's points, base fixed, so its last point reaches `goal`
/// with every link keeping its length. Starts from where the chain is,
/// so it keeps the bend it has.
fn fabrik(points: &mut [[f32; 3]], lengths: &[f32], goal: [f32; 3]) {
    let n = points.len();
    let base = points[0];
    let total: f32 = lengths.iter().sum();
    if long(minus(goal, base)) >= total {
        // Out of reach: straight toward the goal.
        let dir = unit(minus(goal, base)).unwrap_or([0.0, 1.0, 0.0]);
        let mut along = 0.0;
        for i in 1..n {
            along += lengths[i - 1];
            points[i] = [0, 1, 2].map(|axis| base[axis] + dir[axis] * along);
        }
        return;
    }
    for _ in 0..FABRIK_STEPS {
        points[n - 1] = goal;
        for i in (0..n - 1).rev() {
            points[i] = toward(points[i + 1], points[i], lengths[i]);
        }
        points[0] = base;
        for i in 0..n - 1 {
            points[i + 1] = toward(points[i], points[i + 1], lengths[i]);
        }
        if long(minus(points[n - 1], goal)) < 1e-4 {
            break;
        }
    }
}

/// `at` moved onto the line from `anchor` through it, `length` from `anchor`.
fn toward(anchor: [f32; 3], at: [f32; 3], length: f32) -> [f32; 3] {
    let d = minus(at, anchor);
    let len = long(d);
    if len < 1e-9 {
        return [anchor[0], anchor[1] - length, anchor[2]];
    }
    [0, 1, 2].map(|axis| anchor[axis] + d[axis] / len * length)
}

/// `pose` with every limb whose end is in `pins` (by joint) bent back to
/// where that end was in `before`, and turned as it was: what keeps a
/// pinned end in place while the rest of the figure is posed.
#[must_use]
pub fn held(pose: &Pose, before: &Pose, body: &Body, pins: &[usize], keep: bool) -> Pose {
    if pins.is_empty() {
        return pose.clone();
    }
    let mut out = pose.clone();
    for &pin in pins {
        if let Some(limb) = limb_of(body, pin)
            && let Some(handle) = Handle::on(before, body, &limb)
        {
            out = reached(&out, body, &limb, &handle, keep);
        }
    }
    out
}

/// The figure moved whole by `shift` (in the world), its pinned ends
/// staying where they are: the pose its limbs take and where the figure
/// then stands. With nothing pinned the figure just moves.
#[must_use]
pub fn moved(
    pose: &Pose,
    body: &Body,
    shift: [f32; 3],
    pins: &[usize],
    keep: bool,
) -> (Pose, [f32; 3]) {
    let before = super::solve(pose, body);
    let stood = body.place.position;
    let position = [0, 1, 2].map(|axis| stood[axis] + shift[axis]);
    let mut placed = *body;
    placed.place.position = position;
    let mut out = pose.clone();
    for &pin in pins {
        if let Some(limb) = limb_of(&placed, pin)
            && let Some(&(at, turn)) = before.get(pin)
        {
            out = reached(&out, &placed, &limb, &Handle { at, turn }, keep);
        }
    }
    (out, position)
}

/// A joint's turn with `by` degrees more about its own axis `axis` (0
/// x, 1 y, 2 z): what a ring of the rotation manipulator does.
#[must_use]
pub fn turned(turn: [f32; 3], axis: usize, by: f32) -> [f32; 3] {
    let mut step = [0.0; 3];
    step[axis.min(2)] = by;
    degrees(&mul(&euler(turn), &euler(step)))
}

/// `pose` (made on a figure with the joints `from`) as it lies on a
/// figure with the joints `to`: every joint takes the turn of the joint
/// of the same name (whatever its case); a joint with no namesake keeps
/// `base`'s turn. `None` when no name is shared.
#[must_use]
pub fn retargeted(
    pose: &Pose,
    from: &[super::Joint],
    to: &[super::Joint],
    base: &Pose,
) -> Option<Pose> {
    let mut out = Pose(
        (0..to.len())
            .map(|joint| base.0.get(joint).copied().unwrap_or([0.0; 3]))
            .collect(),
    );
    let mut shared = false;
    for (at, joint) in to.iter().enumerate() {
        if let Some(same) = from
            .iter()
            .position(|other| other.name.eq_ignore_ascii_case(joint.name))
            && let Some(turn) = pose.0.get(same)
        {
            out.0[at] = *turn;
            shared = true;
        }
    }
    shared.then_some(out)
}

/// The joint `joint` and every joint hanging from it.
#[must_use]
pub fn hanging(joints: &[super::Joint], joint: usize) -> Vec<usize> {
    let mut found = vec![joint];
    let mut at = 0;
    while at < found.len() {
        for (index, other) in joints.iter().enumerate() {
            if other.parent == Some(found[at]) && !found.contains(&index) {
                found.push(index);
            }
        }
        at += 1;
    }
    found
}
