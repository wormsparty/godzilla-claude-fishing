//! Gulls: they circle where the fish are, until something makes them leave.

use std::f32::consts::TAU;

use bevy::prelude::*;
use sim::Act;

use crate::{
    scene::{Paints, Stage},
    shapes::Shape,
    simulation::View,
};

/// Shoals watched by the gulls, and how many for each.
const FLOCKS: [(Option<usize>, u32); 5] = [
    (Some(0), 2),
    (Some(5), 4),
    (Some(2), 2),
    (Some(3), 3),
    // Only seen when they cross the bay.
    (None, 26),
];

#[derive(Component)]
pub struct Gull {
    shoal: Option<usize>,
    seed: f32,
    /// Centre of its circles, which follows the shoal from afar.
    center: Option<Vec2>,
    /// Where it was when it left.
    left: Option<Vec3>,
    heading: f32,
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
                .insert((
                    Gull {
                        shoal,
                        seed,
                        center: None,
                        left: None,
                        heading: 0.0,
                    },
                    Visibility::Hidden,
                ))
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

/// Away from the deep, faster than the fish.
const FLIGHT: Vec2 = Vec2::new(-0.3, 1.0);
const FLIGHT_SPEED: f32 = 12.5;
/// Nothing is left of them after this time, in seconds.
const GONE: f32 = 60.0;

struct Pose {
    at: Vec3,
    ahead: Vec2,
    /// Positive leans to the left.
    bank: f32,
    effort: f32,
}

impl Gull {
    /// Follows its shoal, in circles.
    fn circling(&self, center: Vec2, seconds: f32) -> Pose {
        let seed = self.seed;
        let radius = 5.0 + 4.0 * (seed * 0.618).fract();
        let turn = if (seed as u32).is_multiple_of(2) {
            1.0
        } else {
            -1.0
        };
        let angle = seed * 2.1 + turn * seconds * (4.6 / radius);
        let height = 7.0 + 5.0 * (seed * 0.37).fract() + 1.3 * (seconds * 0.4 + seed).sin();
        let out = Vec2::from_angle(angle);
        Pose {
            at: (center + out * radius).extend(height).xzy(),
            ahead: out.perp() * turn,
            bank: turn * 0.45,
            // A few beats, then a long glide.
            effort: ((seconds * 0.31 + seed * 0.7).sin() * 3.0 - 1.2).clamp(0.0, 1.0),
        }
    }

    /// Crosses the bay without a circle. `t`: seconds since it left.
    fn leaving(&self, from: Vec3, t: f32) -> Pose {
        let seed = self.seed;
        let aside = (seed * 0.618).fract() - 0.5;
        let ahead = (FLIGHT.normalize() + FLIGHT.perp().normalize() * aside * 0.25).normalize();
        let way = ahead * FLIGHT_SPEED * (0.9 + 0.2 * (seed * 0.37).fract()) * t;
        let climb = 26.0 * (1.0 - (-t / 14.0).exp()) + 0.8 * (t * 1.3 + seed).sin();
        Pose {
            at: from + Vec3::new(way.x, climb, way.y),
            ahead,
            bank: 0.12 * (t * 0.9 + seed).sin(),
            effort: 1.0,
        }
    }
}

pub fn fly(
    time: Res<Time>,
    view: Res<View>,
    mut gulls: Query<(&mut Gull, &mut Transform, &mut Visibility, &Children), Without<Wing>>,
    mut wings: Query<(&Wing, &mut Transform), Without<Gull>>,
) {
    let (dt, seconds) = (time.delta_secs(), time.elapsed_secs());
    let act = view.current.act.act;
    let since = view.act_seconds();
    for (mut gull, mut transform, mut visibility, children) in &mut gulls {
        let seed = gull.seed;
        // They do not all understand at the same time.
        let late = 5.0 * (seed * 0.77).fract() * if gull.shoal.is_some() { 1.0 } else { 3.5 };
        let pose = match (act, gull.shoal) {
            (Act::Calm, Some(shoal)) => {
                let Some(shoal) = view.current.shoals.get(shoal) else {
                    continue;
                };
                let center = gull.center.unwrap_or(shoal.at);
                let center = center + (shoal.at - center) * (0.25 * dt).min(1.0);
                gull.center = Some(center);
                Some(gull.circling(center, seconds))
            }
            (Act::Omens, Some(shoal)) => {
                let center = *gull.center.get_or_insert_with(|| {
                    let shoal = view.current.shoals.get(shoal);
                    shoal.map_or(Vec2::ZERO, |shoal| shoal.at)
                });
                if since < late {
                    Some(gull.circling(center, seconds))
                } else {
                    let from = *gull.left.get_or_insert_with(|| transform.translation);
                    Some(gull.leaving(from, since - late))
                }
            }
            // Those of the open sea, that one had never seen.
            (Act::Omens, None) if since > late => {
                let from = Vec3::new(
                    -105.0 + 150.0 * (seed * 0.381).fract(),
                    6.0 + 13.0 * (seed * 0.53).fract(),
                    -190.0 - 60.0 * (seed * 0.29).fract(),
                );
                Some(gull.leaving(from, since - late))
            }
            _ => None,
        };
        let pose = pose.filter(|_| act == Act::Calm || since - late < GONE);
        visibility.set_if_neq(if pose.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        let Some(pose) = pose else { continue };
        let wanted = f32::atan2(-pose.ahead.x, -pose.ahead.y);
        // Turns round when it leaves, rather than at once.
        let turned = Rot2::radians(gull.heading).slerp(
            Rot2::radians(wanted),
            if gull.left.is_some() {
                (4.0 * dt).min(1.0)
            } else {
                1.0
            },
        );
        gull.heading = turned.as_radians();
        transform.translation = pose.at;
        transform.rotation = Quat::from_euler(EulerRot::YXZ, gull.heading, 0.0, -pose.bank);
        transform.scale = Vec3::splat(1.25);
        let beat = 0.12 + pose.effort * 0.5 * (seconds * TAU * 2.6 + seed).sin();
        for child in children {
            if let Ok((Wing(side), mut wing)) = wings.get_mut(*child) {
                wing.rotation = Quat::from_rotation_z(side * beat);
            }
        }
    }
}
