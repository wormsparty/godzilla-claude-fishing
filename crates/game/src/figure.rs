//! The people of the bay: a dark oilskin, few gestures.

use bevy::prelude::*;
use render_ink::InkMaterial;
use sim::Rod;
use std::f32::consts::FRAC_PI_2;

use crate::{
    furniture,
    scene::Stage,
    shapes::{self, Shape},
    simulation::{View, heading},
};

const HIP: f32 = 0.84;
const SHOULDER: f32 = 1.36;
/// How far the body goes down to sit on a bench.
const SEATED: f32 = 0.42;

/// Figure of the player at this index of the snapshots.
#[derive(Component)]
pub struct Figure {
    pub index: usize,
    /// Position in the walk cycle, in radians.
    phase: f32,
    /// 0 standing, 1 seated.
    seated: f32,
}

#[derive(Component, Clone, Copy, PartialEq)]
pub enum Limb {
    Leg(f32),
    Arm(f32),
}

/// Cup of coffee in the left hand.
#[derive(Component)]
pub struct Cup;

/// Pitch of the right arm when the rod rests on the shoulder.
const CARRY: f32 = 0.55;
/// Left arm when drinking: raised, then turned inwards.
const SIP: (f32, f32) = (1.95, 0.32);

pub struct Cloth {
    pub coat: Handle<InkMaterial>,
    pub trousers: Handle<InkMaterial>,
    pub skin: Handle<InkMaterial>,
}

pub fn spawn(stage: &mut Stage, cloth: &Cloth, index: usize) {
    let root = stage
        .commands
        .spawn((
            Figure {
                index,
                phase: 0.0,
                seated: 0.0,
            },
            Transform::default(),
            Visibility::default(),
        ))
        .id();

    // Long coat, flared, shoulders sloping under the hood.
    let ring = |x: f32, y: f32, z: f32, rx: f32, rz: f32| (Vec3::new(x, y, z), Vec2::new(rx, rz));
    let mut coat = Shape::default();
    coat.lathe(
        18,
        &[
            ring(0.0, 0.50, 0.0, 0.27, 0.23),
            ring(0.0, 0.80, 0.0, 0.215, 0.175),
            ring(0.0, 1.02, 0.0, 0.195, 0.15),
            ring(0.0, 1.24, 0.0, 0.225, 0.15),
            ring(0.0, 1.35, 0.0, 0.20, 0.13),
            ring(0.0, 1.43, 0.0, 0.10, 0.09),
        ],
    );
    let mut hood = Shape::default();
    hood.lathe(
        16,
        &[
            ring(0.0, 1.39, 0.02, 0.15, 0.135),
            ring(0.0, 1.48, 0.025, 0.135, 0.14),
            ring(0.0, 1.58, 0.02, 0.145, 0.155),
            ring(0.0, 1.67, 0.02, 0.12, 0.135),
            ring(0.0, 1.735, 0.045, 0.05, 0.06),
        ],
    );
    for part in [coat, hood] {
        stage
            .add(part.mesh(), &cloth.coat, Transform::default())
            .insert(ChildOf(root));
    }
    // The face only shows from the front.
    stage
        .add(
            shapes::sphere(0.105),
            &cloth.skin,
            Transform::from_xyz(0.0, 1.55, -0.075),
        )
        .insert(ChildOf(root));

    for side in [-1.0f32, 1.0] {
        let mut leg = Shape::default();
        leg.lathe(
            10,
            &[
                ring(0.0, -0.70, 0.0, 0.07, 0.075),
                ring(0.0, -0.40, 0.0, 0.072, 0.08),
                ring(0.0, 0.0, 0.0, 0.095, 0.10),
            ],
        )
        // Rubber boot.
        .lathe(
            10,
            &[
                ring(0.0, -HIP, -0.05, 0.065, 0.145),
                ring(0.0, -0.77, -0.04, 0.065, 0.13),
                ring(0.0, -0.70, 0.0, 0.08, 0.085),
                ring(0.0, -0.46, 0.0, 0.085, 0.09),
            ],
        );
        stage
            .add(
                leg.mesh(),
                &cloth.trousers,
                Transform::from_xyz(side * 0.095, HIP, 0.0),
            )
            .insert((ChildOf(root), Limb::Leg(side)));
        let mut arm = Shape::default();
        arm.lathe(
            10,
            &[
                ring(0.0, -0.60, -0.03, 0.035, 0.045),
                ring(0.0, -0.53, -0.02, 0.06, 0.06),
                ring(0.0, -0.28, 0.0, 0.058, 0.062),
                ring(0.0, -0.03, 0.0, 0.068, 0.075),
                ring(0.0, 0.03, 0.0, 0.035, 0.04),
            ],
        );
        let arm = stage
            .add(
                arm.mesh(),
                &cloth.coat,
                Transform::from_xyz(side * 0.205, SHOULDER - 0.05, 0.0),
            )
            .insert((ChildOf(root), Limb::Arm(side)))
            .id();
        if side < 0.0 {
            // Upright when the arm is raised to the mouth.
            let at =
                Transform::from_xyz(0.02, -0.60, 0.05).with_rotation(Quat::from_rotation_x(-SIP.0));
            stage.add(furniture::cup(), &cloth.skin, at).insert((
                ChildOf(arm),
                Cup,
                Visibility::Hidden,
            ));
        }
    }
}

pub fn animate(
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    view: Res<View>,
    mut figures: Query<(&mut Figure, &mut Transform, &Children), Without<Limb>>,
    mut limbs: Query<(&Limb, &mut Transform)>,
    mut cups: Query<(&Cup, &ChildOf, &mut Visibility)>,
) {
    let fraction = fixed.overstep_fraction();
    let dt = time.delta_secs();
    for (mut figure, mut transform, children) in &mut figures {
        let Some(player) = view.player(figure.index, fraction) else {
            continue;
        };
        // One stands up to show a catch.
        let showing = matches!(player.rod, Rod::Showing { .. });
        let on_seat = player.aboard.is_some() || player.seat.is_some();
        let target = f32::from(u8::from(on_seat && !showing));
        figure.seated += (target - figure.seated) * (dt * 9.0).min(1.0);
        let seated = figure.seated;

        transform.translation = player.position;
        transform.rotation = Quat::from_rotation_y(player.yaw);
        let mut at_tiller = false;
        if let Some(aboard) = player.aboard
            && let Some(boat) = view.boat(aboard.boat, fraction)
        {
            let turn = player.yaw - heading(boat.rotation);
            transform.rotation = boat.rotation * Quat::from_rotation_y(turn);
            at_tiller = aboard.seat == 0 && player.rod.is_idle();
        }
        let down = transform.rotation * Vec3::Y * (SEATED * seated);
        transform.translation -= down;

        // The cup goes up and down.
        let sip = if player.sip > 0.0 {
            (player.sip * 1.5).sin().max(0.0).sqrt()
        } else {
            0.0
        };
        for (_, arm, mut visibility) in &mut cups {
            if children.contains(&arm.parent()) {
                visibility.set_if_neq(if player.sip > 0.0 {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
            }
        }

        let speed = if on_seat {
            0.0
        } else {
            player.velocity.with_y(0.0).length()
        };
        // Longer strides when running, not only faster ones.
        figure.phase += speed * dt * (4.4 - 0.35 * speed.min(5.0));
        let swing = (speed * 0.28).min(0.85) * figure.phase.sin();
        transform.translation.y += (speed * 0.012).min(0.05) * (figure.phase * 2.0).cos();

        for child in children {
            let Ok((limb, mut transform)) = limbs.get_mut(*child) else {
                continue;
            };
            let (standing, sitting) = match *limb {
                Limb::Leg(side) => (
                    Quat::from_rotation_x(swing * side),
                    Quat::from_rotation_x(FRAC_PI_2 * 0.82) * Quat::from_rotation_z(side * 0.1),
                ),
                // One hand behind, on the tiller.
                Limb::Arm(side) if at_tiller && side > 0.0 => (
                    Quat::IDENTITY,
                    Quat::from_euler(EulerRot::XYZ, -0.75, 0.0, 0.15),
                ),
                Limb::Arm(side) => (
                    Quat::from_rotation_x(-swing * 0.75 * side) * Quat::from_rotation_z(side * 0.1),
                    Quat::from_rotation_x(0.75) * Quat::from_rotation_z(-side * 0.12),
                ),
            };
            let idle = standing.slerp(sitting, seated);
            let inwards = |pitch: f32, side: f32, turn: f32| {
                Quat::from_rotation_x(pitch) * Quat::from_rotation_z(-side * turn)
            };
            let busy = match *limb {
                Limb::Arm(side) if showing => Some(inwards(1.2, side, 0.12)),
                // Carries the rod, without swinging.
                Limb::Arm(side) if side > 0.0 && player.rod.is_idle() && !at_tiller => {
                    Some(inwards(CARRY, side, 0.0))
                }
                Limb::Arm(side) if side < 0.0 && player.sip > 0.0 => {
                    Some(inwards(0.9 + (SIP.0 - 0.9) * sip, side, SIP.1))
                }
                Limb::Arm(side) if !player.rod.is_idle() => Some(match player.rod {
                    Rod::Charging { power } => inwards(0.9 + 0.5 * power, side, 0.05),
                    // The left hand is on the reel.
                    Rod::Fighting(_) => inwards(1.05, side, if side < 0.0 { 0.45 } else { 0.1 }),
                    _ => inwards(0.9, side, if side < 0.0 { 0.5 } else { 0.0 }),
                }),
                _ => None,
            };
            match busy {
                Some(busy) => {
                    let share = (dt * 12.0).min(1.0);
                    transform.rotation = transform.rotation.slerp(busy, share);
                }
                None => {
                    // Back to walking without a jump, then without any lag.
                    let gap = transform.rotation.angle_between(idle);
                    let share = if gap > 0.5 { (dt * 10.0).min(1.0) } else { 1.0 };
                    transform.rotation = transform.rotation.slerp(idle, share);
                }
            }
        }
    }
}
