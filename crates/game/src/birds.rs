//! Gulls: they circle where the fish are.

use std::f32::consts::TAU;

use bevy::prelude::*;

use crate::{
    scene::{Paints, Stage},
    shapes::Shape,
    simulation::View,
};

/// Shoals watched by the gulls, and how many for each.
const FLOCKS: [(usize, u32); 4] = [(0, 2), (5, 4), (2, 2), (3, 3)];

#[derive(Component)]
pub struct Gull {
    shoal: usize,
    seed: f32,
    /// Centre of its circles, which follows the shoal from afar.
    center: Option<Vec2>,
}

#[derive(Component)]
pub struct Wing(f32);

pub fn spawn(stage: &mut Stage, paints: &Paints) {
    let mut seed = 0.0;
    for (shoal, count) in FLOCKS {
        for _ in 0..count {
            seed += 1.0;
            let mut body = Shape::default();
            body.tube(
                6,
                &[
                    (Vec3::new(0.0, 0.02, -0.30), 0.012),
                    (Vec3::new(0.0, 0.03, -0.22), 0.05),
                    (Vec3::new(0.0, 0.0, -0.05), 0.085),
                    (Vec3::new(0.0, 0.0, 0.12), 0.06),
                    (Vec3::new(0.0, 0.01, 0.24), 0.02),
                ],
            )
            .leaf(
                &[
                    Vec3::new(0.0, 0.01, 0.16),
                    Vec3::new(0.09, 0.01, 0.36),
                    Vec3::new(-0.09, 0.01, 0.36),
                ],
                Vec3::Z,
            );
            let root = stage
                .add(body.mesh(), &paints.plain, Transform::default())
                .insert(Gull {
                    shoal,
                    seed,
                    center: None,
                })
                .id();
            for side in [-1.0f32, 1.0] {
                let mut wing = Shape::default();
                let at = |x: f32, y: f32, z: f32| Vec3::new(side * x, y, z);
                wing.leaf(
                    &[
                        at(0.04, 0.0, -0.10),
                        at(0.40, 0.09, -0.16),
                        at(0.40, 0.09, 0.04),
                        at(0.04, 0.0, 0.10),
                    ],
                    Vec3::X,
                )
                .leaf(
                    &[
                        at(0.40, 0.09, -0.16),
                        at(0.86, 0.02, 0.06),
                        at(0.40, 0.09, 0.04),
                    ],
                    Vec3::X,
                );
                stage
                    .add(wing.mesh(), &paints.plain, Transform::default())
                    .insert((ChildOf(root), Wing(side)));
            }
        }
    }
}

pub fn fly(
    time: Res<Time>,
    view: Res<View>,
    mut gulls: Query<(&mut Gull, &mut Transform, &Children), Without<Wing>>,
    mut wings: Query<(&Wing, &mut Transform), Without<Gull>>,
) {
    let (dt, seconds) = (time.delta_secs(), time.elapsed_secs());
    for (mut gull, mut transform, children) in &mut gulls {
        let Some(shoal) = view.current.shoals.get(gull.shoal) else {
            continue;
        };
        let center = gull.center.unwrap_or(shoal.at);
        let center = center + (shoal.at - center) * (0.25 * dt).min(1.0);
        gull.center = Some(center);
        let seed = gull.seed;
        let radius = 5.0 + 4.0 * (seed * 0.618).fract();
        let turn = if (seed as u32).is_multiple_of(2) {
            1.0
        } else {
            -1.0
        };
        let angle = seed * 2.1 + turn * seconds * (4.6 / radius);
        let height = 7.0 + 5.0 * (seed * 0.37).fract() + 1.3 * (seconds * 0.4 + seed).sin();
        let out = Vec2::from_angle(angle);
        let at = center + out * radius;
        let ahead = out.perp() * turn;
        transform.translation = Vec3::new(at.x, height, at.y);
        let heading = f32::atan2(-ahead.x, -ahead.y);
        // Leans into the circle.
        transform.rotation = Quat::from_euler(EulerRot::YXZ, heading, 0.0, -turn * 0.45);
        transform.scale = Vec3::splat(1.25);
        // A few beats, then a long glide.
        let effort = ((seconds * 0.31 + seed * 0.7).sin() * 3.0 - 1.2).clamp(0.0, 1.0);
        let beat = 0.12 + effort * 0.5 * (seconds * TAU * 2.6 + seed).sin();
        for child in children {
            if let Ok((Wing(side), mut wing)) = wings.get_mut(*child) {
                wing.rotation = Quat::from_rotation_z(side * beat);
            }
        }
    }
}
