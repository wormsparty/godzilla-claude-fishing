//! Body of a player: the model made by `tools/forge`, posed from a few intentions.

use bevy::{ecs::query::QueryFilter, mesh::MeshTag, prelude::*};
use render_ink::{InkMaterial, InkStrokes};

use crate::rigged::{Joint, Models, Workshop};

const SIDES: [&str; 2] = ["l", "r"];

pub struct Hand {
    /// Place of the wrist around the body.
    pub wrist: Vec3,
    /// Where the elbow points.
    pub elbow: Vec3,
    /// Direction of the fingers, and of the thumb. A fist closes around the second.
    pub along: Vec3,
    pub thumb: Vec3,
    /// 0 open, 1 closed.
    pub grip: f32,
}

pub struct Foot {
    pub ankle: Vec3,
    pub knee: Vec3,
    pub turn: Quat,
    /// Bend of the toes, in radians.
    pub toes: f32,
}

/// What the body does, in its own frame: feet on y = 0, looking towards -Z. Left, then right.
pub struct Posture {
    pub hips: Vec3,
    pub pelvis: Quat,
    pub spine: Quat,
    pub chest: Quat,
    pub head: Quat,
    pub hands: [Hand; 2],
    pub feet: [Foot; 2],
    /// How much of the coat is gathered on a seat, behind: 0 hanging, 1 all of it.
    pub gathered: f32,
    /// Where each panel of the coat drifts, to the right and behind, in radians.
    /// For each side: front, flank, back.
    pub cloth: [[Vec2; 3]; 2],
}

#[derive(Component)]
pub struct Angler {
    joints: Vec<Joint>,
    pelvis: usize,
    spine: usize,
    chest: usize,
    neck: usize,
    head: usize,
    limbs: [Limbs; 2],
}

struct Limbs {
    arm: [usize; 3],
    fingers: usize,
    tips: usize,
    thumb: usize,
    leg: [usize; 3],
    toes: usize,
    front: usize,
    flank: usize,
    back: usize,
}

/// Axes of a bone: along it, towards what it bends to, and across.
fn frame(along: Vec3, towards: Vec3) -> Quat {
    let x = along.normalize_or(Vec3::NEG_Y);
    let y = (towards - x * towards.dot(x)).normalize_or(x.any_orthonormal_vector());
    Quat::from_mat3(&Mat3::from_cols(x, y, x.cross(y)))
}

/// Middle joint of a limb of two bones.
fn bend(from: Vec3, to: Vec3, lengths: (f32, f32), towards: Vec3) -> Vec3 {
    let (a, b) = lengths;
    let axis = to - from;
    let distance = axis.length().clamp((a - b).abs() + 1e-3, a + b - 1e-3);
    let axis = axis.normalize_or(Vec3::NEG_Y);
    let along = (a * a - b * b + distance * distance) / (2.0 * distance);
    let side = (towards - axis * towards.dot(axis)).normalize_or(axis.any_orthonormal_vector());
    from + axis * along + side * (a * a - along * along).max(0.0).sqrt()
}

impl Angler {
    /// Spawns a body. Each part has its own outline, numbered from `tag`.
    pub fn spawn(
        commands: &mut Commands,
        models: &Models,
        workshop: &Workshop,
        strokes: &InkStrokes,
        materials: &mut Assets<InkMaterial>,
        tag: u32,
    ) -> Option<Entity> {
        let mut paint = |brightness, hatch| materials.add(strokes.solid(brightness, hatch));
        let oilskin = paint(0.40, 0.85);
        let trim = paint(0.46, 0.7);
        let wool = paint(0.62, 0.9);
        let rubber = paint(0.26, 0.6);
        let leather = paint(0.62, 0.9);
        let skin = paint(0.85, 0.6);
        // In the shade of the hood.
        let face = paint(0.42, 0.5);
        let metal = paint(1.0, 0.0);
        let mut next = tag;
        let joints = workshop.assemble(commands, &models.angler, |name, part| {
            part.insert(MeshTag::new(next));
            next += 1;
            match name.split_once(':').unwrap_or((name, "")) {
                ("oilskin", "trim") => &trim,
                ("oilskin", _) => &oilskin,
                ("wool", "trousers") => &rubber,
                ("wool", _) => &wool,
                ("rubber", _) => &rubber,
                ("leather", _) => &leather,
                ("skin", "face") => &face,
                ("skin", _) => &skin,
                _ => &metal,
            }
            .clone()
        })?;
        let find = |name: &str| {
            let found = joints.iter().position(|joint| joint.name == name);
            if found.is_none() {
                error_once!("the player's model has no bone named {name}");
            }
            found
        };
        let limbs = |side: &str| {
            let find = |name: &str| find(&format!("{name}_{side}"));
            Some(Limbs {
                arm: [find("arm")?, find("forearm")?, find("hand")?],
                fingers: find("fingers")?,
                tips: find("tips")?,
                thumb: find("thumb")?,
                leg: [find("thigh")?, find("shin")?, find("foot")?],
                toes: find("toes")?,
                front: find("front")?,
                flank: find("side")?,
                back: find("back")?,
            })
        };
        let angler = Self {
            pelvis: find("pelvis")?,
            spine: find("spine")?,
            chest: find("chest")?,
            neck: find("neck")?,
            head: find("head")?,
            limbs: [limbs(SIDES[0])?, limbs(SIDES[1])?],
            joints,
        };
        Some(commands.spawn(angler).id())
    }

    /// Places every bone in the world.
    pub fn pose<F: QueryFilter>(
        &self,
        root: Transform,
        posture: &Posture,
        joints: &mut Query<&mut Transform, F>,
    ) {
        for (index, (joint, (turn, at))) in self.joints.iter().zip(self.solve(posture)).enumerate()
        {
            if let Ok(mut transform) = joints.get_mut(joint.entity) {
                // Cloth folds up instead of going through the seat.
                let short = |limbs: &Limbs| match index {
                    _ if index == limbs.back => 0.70f32,
                    _ if index == limbs.flank => 0.25,
                    _ => 0.0,
                };
                let short = short(&self.limbs[0]).max(short(&self.limbs[1]));
                *transform = Transform::from_translation(root.transform_point(at))
                    .with_rotation(root.rotation * turn)
                    .with_scale(Vec3::new(1.0, 1.0 - short * posture.gathered, 1.0));
            }
        }
    }

    /// Rotation from the bind pose and place of each bone, in the frame of the body.
    fn solve(&self, posture: &Posture) -> Vec<(Quat, Vec3)> {
        let bind = |bone: usize| self.joints[bone].bind;
        // Turns chosen here; the others follow their parent.
        let mut turns: Vec<Option<Quat>> = vec![None; self.joints.len()];
        let mut places: Vec<Option<Vec3>> = vec![None; self.joints.len()];
        turns[self.pelvis] = Some(posture.pelvis);
        turns[self.spine] = Some(posture.pelvis * posture.spine);
        let chest = posture.pelvis * posture.spine * posture.chest;
        turns[self.chest] = Some(chest);
        // The neck shares what the head does.
        turns[self.neck] = Some(chest.slerp(posture.head, 0.5));
        turns[self.head] = Some(posture.head);
        let hips = bind(self.pelvis) + posture.hips;
        let spine = hips + posture.pelvis * (bind(self.spine) - bind(self.pelvis));
        let ribs = spine + posture.pelvis * posture.spine * (bind(self.chest) - bind(self.spine));

        let bones = |from: Vec3, joint: Vec3, to: Vec3, bones: [usize; 3], pole: Vec3| {
            // Frames of the bind pose, with the same idea of what "bent" means.
            let [a, b, c] = bones.map(bind);
            let first = frame(joint - from, pole) * frame(b - a, pole_of(pole)).inverse();
            let second = frame(to - joint, pole) * frame(c - b, pole_of(pole)).inverse();
            (first, second)
        };
        for (side, limbs) in self.limbs.iter().enumerate() {
            let s = side as f32 * 2.0 - 1.0;
            let hand = &posture.hands[side];
            let [a, b, c] = limbs.arm.map(bind);
            let from = ribs + chest * (a - bind(self.chest));
            let lengths = (a.distance(b), b.distance(c));
            let reach = (hand.wrist - from).clamp_length_max(lengths.0 + lengths.1 - 2e-3);
            let wrist = from + reach;
            let elbow = bend(from, wrist, lengths, hand.elbow);
            let (first, second) = bones(from, elbow, wrist, limbs.arm, hand.elbow);
            turns[limbs.arm[0]] = Some(first);
            turns[limbs.arm[1]] = Some(second);
            // The palm of the bind pose faces the body, the thumb ahead.
            let along = bind(limbs.fingers) - bind(limbs.arm[2]);
            let turn = frame(hand.along, hand.thumb) * frame(along, Vec3::NEG_Z).inverse();
            turns[limbs.arm[2]] = Some(turn);
            let thumb = turn * frame(along, Vec3::NEG_Z) * Vec3::Y;
            let curl = |angle: f32| Quat::from_axis_angle(thumb, s * angle * hand.grip);
            turns[limbs.fingers] = Some(curl(1.25) * turn);
            turns[limbs.tips] = Some(curl(2.6) * turn);
            turns[limbs.thumb] = Some(
                Quat::from_axis_angle(turn * along.normalize(), -s * 0.9 * hand.grip)
                    * curl(0.5)
                    * turn,
            );

            let foot = &posture.feet[side];
            let [a, b, c] = limbs.leg.map(bind);
            let from = hips + posture.pelvis * (a - bind(self.pelvis));
            let lengths = (a.distance(b), b.distance(c));
            let reach = (foot.ankle - from).clamp_length_max(lengths.0 + lengths.1 - 2e-3);
            let ankle = from + reach;
            let knee = bend(from, ankle, lengths, foot.knee);
            let (first, second) = bones(from, knee, ankle, limbs.leg, foot.knee);
            turns[limbs.leg[0]] = Some(first);
            turns[limbs.leg[1]] = Some(second);
            turns[limbs.leg[2]] = Some(foot.turn);
            turns[limbs.toes] = Some(foot.turn * Quat::from_rotation_x(foot.toes));

            // The coat lies on the thighs, and hangs otherwise.
            let thigh = posture.pelvis.inverse() * first;
            let raised = (thigh * Vec3::NEG_Y).z;
            let lifted = (-raised / 0.35).clamp(0.0, 1.0);
            let front = 0.25 + 0.75 * lifted;
            let flank = 0.12 + 0.60 * lifted;
            let back = if raised > 0.0 { 0.75 } else { 0.0 };
            let drift = |part: usize| {
                let Vec2 { x, y } = posture.cloth[side][part];
                Quat::from_rotation_z(x) * Quat::from_rotation_x(-y)
            };
            // Weighed down by the cloth.
            let lay = Quat::from_rotation_x(-0.14 * lifted) * Quat::IDENTITY.slerp(thigh, front);
            turns[limbs.front] = Some(posture.pelvis * drift(0) * lay);
            // Lifted from the hip like the thigh, or the knee would go through.
            let carried = |panel: usize, lay: Quat| {
                let arm = bind(panel) - a;
                let moved = (lay * arm - arm) * 0.65 * lifted;
                Some(hips + posture.pelvis * (bind(panel) - bind(self.pelvis) + moved))
            };
            places[limbs.front] = carried(limbs.front, lay);
            let lay = Quat::IDENTITY.slerp(thigh, flank);
            places[limbs.flank] = carried(limbs.flank, lay);
            turns[limbs.flank] = Some(
                posture.pelvis
                    * drift(1)
                    * Quat::from_rotation_z(-s * 0.12 * posture.gathered)
                    * lay,
            );
            turns[limbs.back] = Some(
                posture.pelvis
                    * drift(2)
                    * Quat::from_rotation_x(-0.5 * posture.gathered)
                    * Quat::IDENTITY.slerp(thigh, back),
            );
        }

        let mut placed: Vec<(Quat, Vec3)> = Vec::with_capacity(self.joints.len());
        for (index, joint) in self.joints.iter().enumerate() {
            let (parent, mut at) = joint.parent.map_or((Quat::IDENTITY, joint.bind), |parent| {
                let (turn, at) = placed[parent];
                (turn, at + turn * (joint.bind - bind(parent)))
            });
            if index == self.pelvis {
                at = hips;
            }
            at = places[index].unwrap_or(at);
            placed.push((turns[index].unwrap_or(parent), at));
        }
        placed
    }
}

/// Knees bend ahead and elbows behind, whatever the pose asks for.
fn pole_of(pole: Vec3) -> Vec3 {
    if pole.z < 0.0 { Vec3::NEG_Z } else { Vec3::Z }
}
