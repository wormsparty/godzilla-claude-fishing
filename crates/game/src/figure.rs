//! The people of the bay: a dark oilskin, few gestures.

use bevy::prelude::*;
use render_ink::InkMaterial;
use std::f32::consts::FRAC_PI_2;

use crate::{
    scene::Stage,
    shapes::{self, Shape},
    simulation::View,
};

const HIP: f32 = 0.84;
const SHOULDER: f32 = 1.36;
/// How far the body goes down to sit on a bench.
const SEATED: f32 = 0.42;

/// Figure of the player at this index of the snapshots.
#[derive(Component)]
pub struct Figure {
    index: usize,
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
        stage
            .add(
                arm.mesh(),
                &cloth.coat,
                Transform::from_xyz(side * 0.205, SHOULDER - 0.05, 0.0),
            )
            .insert((ChildOf(root), Limb::Arm(side)));
    }
}

pub fn animate(
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    view: Res<View>,
    mut figures: Query<(&mut Figure, &mut Transform, &Children), Without<Limb>>,
    mut limbs: Query<(&Limb, &mut Transform)>,
) {
    let fraction = fixed.overstep_fraction();
    let dt = time.delta_secs();
    for (mut figure, mut transform, children) in &mut figures {
        let Some(player) = view.player(figure.index, fraction) else {
            continue;
        };
        let target = f32::from(u8::from(player.aboard.is_some()));
        figure.seated += (target - figure.seated) * (dt * 9.0).min(1.0);
        let seated = figure.seated;

        transform.translation = player.position;
        transform.rotation = Quat::from_rotation_y(player.yaw);
        let mut at_tiller = false;
        if let Some(aboard) = player.aboard
            && let Some(boat) = view.boat(aboard.boat, fraction)
        {
            transform.rotation = boat.rotation;
            at_tiller = aboard.seat == 0;
        }
        let down = transform.rotation * Vec3::Y * (SEATED * seated);
        transform.translation -= down;

        let speed = if player.aboard.is_some() {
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
            transform.rotation = standing.slerp(sitting, seated);
        }
    }
}
