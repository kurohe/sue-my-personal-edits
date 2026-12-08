//! The rig every drawing figure is posed and drawn through: the joints,
//! how a surface follows them, and where they stand for a pose.
//!
//! Nothing here knows what a body is. A figure's armature (its joints,
//! their parents and bones) and its surface come from an imported model
//! ([`crate::model3d`]); this module only places the joints for a pose,
//! skins the surface to them and gives it back as a [`Surface`]. Sue
//! ships no body, hand or head of its own, so those kinds have no
//! armature until a model is imported.

use std::sync::Arc;

use super::skin::{self, Twist};
use super::{Body, IDENTITY, Joint, Kind, Mat3, Pose, Side, add, apply, euler, mul, transpose};
use crate::three::{Relief, Surface};

/// A helper: skin between two joints that turns part of the way from
/// the one to the other, about the place where the second starts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Helper {
    /// The joint it rests on.
    pub base: usize,
    /// The joint it follows part of the way.
    pub follow: usize,
    /// How far it follows, 0 to 1.
    pub share: f32,
}

/// A figure shaped and ready to pose: its points at rest as modeled, how
/// each follows the joints, its joints as poses turn them, and what lies
/// on its surface.
pub struct Shaped {
    /// The points as modeled (the bind stance), at scale 1.
    pub rest: Vec<[f32; 3]>,
    /// Up to four joints and weights a point.
    pub skin: Vec<[(u16, f32); 4]>,
    /// The triangles.
    pub tris: Vec<u32>,
    /// The joints, in the stance poses are measured from.
    pub joints: Vec<Joint>,
    /// Each joint as modeled: how it is turned from the stance poses are
    /// measured from, and where it is.
    pub bind: Vec<(Mat3, [f32; 3])>,
    /// The joints, parents first.
    pub order: Vec<usize>,
    /// Guide lines: each end a place along an edge between two points.
    pub guides: Vec<[(u32, u32, f32); 2]>,
    /// Where each point is on the hands' relief (see [`Surface::detail`]).
    pub detail: Vec<[f32; 4]>,
    /// The relief's axes as modeled, and the joint that carries them.
    pub axes: Vec<(usize, [[f32; 3]; 2])>,
    /// The hands' relief.
    pub relief: Option<Arc<Relief>>,
    /// For each of a body's hands: the hand figure's axes in the hand
    /// joint's own frame, which carries a hand pose onto the body.
    pub hands: [Mat3; 2],
    /// For each of a hand's three thumb joints: the axis it really bends
    /// about, in the hand's own axes at rest.
    pub thumb_axes: Vec<[f32; 3]>,
    /// The middle and size the figure is framed by, when it is not one
    /// of Sue's own (an imported model).
    pub frame: Option<([f32; 3], f32)>,
    /// The limbs that follow a dragged hand or foot: the upper joint,
    /// the lower one, and the hand or foot.
    pub limbs: Vec<[usize; 3]>,
    /// The parts whose twist is spread along their length.
    pub twists: Vec<Twist>,
    /// Where each point is along each twisting part it follows (see
    /// [`super::skin`]); empty when nothing twists.
    pub along: Vec<[f32; 4]>,
    /// For each joint, how much of the blend of what follows it is of
    /// dual quaternions (the rest is the plain blend, which rounds a
    /// joint's outside less); empty for dual quaternions throughout.
    pub dual: Vec<f32>,
    /// The helpers: numbered in the skin after the joints, each with
    /// its own entry in [`Self::bind`] (where it turns about).
    pub helpers: Vec<Helper>,
    /// The hinges (elbows and knees) whose point stands out as they
    /// fold, so the joint keeps its flesh.
    pub hinges: Vec<usize>,
    /// Each point's own color (empty for plain clay): the irises and
    /// pupils of the eyes, an imported model's colors.
    pub colors: Vec<[f32; 3]>,
    /// An imported model's place on its pictures at each point, which
    /// picture lies over each triangle, and the pictures (see
    /// [`Surface`]).
    pub uvs: Vec<[f32; 2]>,
    pub skins: Vec<u32>,
    pub textures: Vec<Arc<crate::three::Texture>>,
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: [f32; 3], by: f32) -> [f32; 3] {
    a.map(|value| value * by)
}

/// A figure with nothing to it: what a figure with no armature (no
/// model imported, or one whose file can no longer be read) is.
fn shaped_nothing() -> Shaped {
    Shaped {
        order: Vec::new(),
        rest: Vec::new(),
        skin: Vec::new(),
        tris: Vec::new(),
        joints: Vec::new(),
        bind: Vec::new(),
        guides: Vec::new(),
        detail: Vec::new(),
        axes: Vec::new(),
        relief: None,
        hands: [IDENTITY; 2],
        thumb_axes: Vec::new(),
        frame: None,
        limbs: Vec::new(),
        twists: Vec::new(),
        along: Vec::new(),
        dual: Vec::new(),
        helpers: Vec::new(),
        hinges: Vec::new(),
        colors: Vec::new(),
        uvs: Vec::new(),
        skins: Vec::new(),
        textures: Vec::new(),
    }
}

/// `body` shaped: the imported model it carries, or nothing.
pub(crate) fn shaped(body: &Body) -> Arc<Shaped> {
    if body.kind == Kind::Imported {
        return crate::model3d::rig(body.rig).unwrap_or_else(|| Arc::new(shaped_nothing()));
    }
    Arc::new(shaped_nothing())
}

/// Where every joint is and how it is turned for `pose`, in the figure's
/// own space (not yet placed), at the body's own size.
pub(crate) fn solved(pose: &Pose, shaped: &Shaped, size: f32) -> Vec<([f32; 3], Mat3)> {
    let mut placed = vec![([0.0_f32; 3], IDENTITY); shaped.joints.len()];
    for &index in &shaped.order {
        let joint = &shaped.joints[index];
        let turn = euler(pose.0.get(index).copied().unwrap_or([0.0; 3]));
        placed[index] = match joint.parent {
            Some(parent) => {
                let (from, frame) = placed[parent];
                (
                    add(from, apply(&frame, scale(joint.offset, size))),
                    mul(&frame, &turn),
                )
            }
            None => (scale(joint.offset, size), turn),
        };
    }
    placed
}

/// [`solved`] for `body`, at its size.
pub(crate) fn posed(pose: &Pose, shaped: &Shaped, body: &Body) -> Vec<([f32; 3], Mat3)> {
    solved(pose, shaped, body.place.scale)
}

/// Whether `body` is drawn mirrored (a right hand is the left hand's
/// mirror image).
pub(crate) fn is_mirrored(body: &Body) -> bool {
    body.kind == Kind::Hand && body.side == Side::Right
}

/// `body` bent to `pose` and placed, as a surface to draw.
pub(crate) fn surface(pose: &Pose, body: &Body) -> Surface {
    let shaped = shaped(body);
    let size = body.place.scale;
    let placed = posed(pose, &shaped, body);
    // Each joint's turn and shift from where it was modeled.
    let moves: Vec<(Mat3, [f32; 3])> = placed
        .iter()
        .zip(&shaped.bind)
        .map(|((at, frame), (bound, from))| {
            let turn = mul(frame, &transpose(bound));
            (turn, sub(*at, apply(&turn, scale(*from, size))))
        })
        .collect();
    let stand = body.place.matrix();
    let flip = is_mirrored(body);
    let finish = |mut p: [f32; 3], place: bool| {
        if flip {
            p[0] = -p[0];
        }
        let turned = apply(&stand, p);
        if place {
            add(body.place.position, turned)
        } else {
            turned
        }
    };
    let positions: Vec<[f32; 3]> = skin::skinned(&shaped, pose, &placed, size)
        .into_iter()
        .map(|p| finish(p, true))
        .collect();
    let mut indices = shaped.tris.clone();
    if flip {
        for t in indices.as_chunks_mut::<3>().0 {
            t.swap(1, 2);
        }
    }
    let normals = crate::three::smooth_normals(&positions, &indices);
    let guides = if body.guides {
        shaped
            .guides
            .iter()
            .map(|ends| {
                ends.map(|(a, b, along)| {
                    let (a, b) = (positions[a as usize], positions[b as usize]);
                    add(a, scale(sub(b, a), along))
                })
            })
            .collect()
    } else {
        Vec::new()
    };
    let axes = shaped
        .axes
        .iter()
        .map(|(joint, pair)| pair.map(|axis| finish(apply(&moves[*joint].0, axis), false)))
        .collect();
    Surface {
        positions,
        normals,
        indices,
        guides,
        detail: shaped.detail.clone(),
        axes,
        relief: shaped.relief.clone(),
        colors: shaped.colors.clone(),
        uvs: shaped.uvs.clone(),
        skins: shaped.skins.clone(),
        textures: shaped.textures.clone(),
    }
}
