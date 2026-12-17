//! Rod, line and float of each player, and the fish they hold up.

use bevy::prelude::*;
use sim::{Fight, Lure, PlayerState, Rod, Species};

use crate::{
    figure::Figure,
    fish,
    input::LocalPlayer,
    scene::{Paints, Stage},
    shapes::{Shape, redraw},
    simulation::View,
};

const LENGTH: f32 = 2.7;
/// Height of the float out of the water, in metres.
const FLOAT: f32 = 0.17;
/// From this distance on, the float keeps its size on screen.
const LEGIBLE: f32 = 6.5;

/// Rod of the player at this index, in the frame of the body.
#[derive(Component)]
pub struct Tackle {
    pub index: usize,
    pub grip: Vec3,
    pub direction: Vec3,
    /// Pull of the line at the tip: 0 straight, 1 about to break.
    bend: f32,
    /// World position of the tip, once drawn.
    tip: Vec3,
    /// Seconds since the last cast, for the follow-through.
    since_cast: f32,
    was_charging: bool,
}

#[derive(Component)]
pub struct RodMesh(usize);
#[derive(Component)]
pub struct LineMesh(usize);
#[derive(Component)]
pub struct FloatMesh(usize);
/// Fish in hand. One model per species: only the right one is visible.
#[derive(Component)]
pub struct Trophy {
    index: usize,
    species: Species,
}

pub fn spawn(stage: &mut Stage, paints: &Paints, index: usize) {
    stage.commands.spawn(Tackle {
        index,
        grip: Vec3::ZERO,
        direction: Vec3::Y,
        bend: 0.0,
        tip: Vec3::ZERO,
        since_cast: 10.0,
        was_charging: false,
    });
    stage.sheet(&paints.dark, None).insert(RodMesh(index));
    stage.sheet(&paints.black, None).insert(LineMesh(index));

    let mut body = Shape::default();
    body.lathe(
        12,
        &[
            (Vec3::new(0.0, -0.10, 0.0), Vec2::splat(0.012)),
            (Vec3::new(0.0, -0.04, 0.0), Vec2::splat(0.05)),
            (Vec3::new(0.0, 0.02, 0.0), Vec2::splat(0.058)),
            (Vec3::new(0.0, 0.07, 0.0), Vec2::splat(0.03)),
        ],
    );
    let root = stage
        .add(body.mesh(), &paints.plain, Transform::default())
        .insert((FloatMesh(index), Visibility::Hidden))
        .id();
    let mut top = Shape::default();
    top.column(
        Vec3::Y * 0.07,
        8,
        (0.028, 0.016),
        FLOAT - 0.07,
        Vec2::ZERO,
        0.0,
    );
    stage
        .add(top.mesh(), &paints.dark, Transform::default())
        .insert(ChildOf(root));

    for species in Species::ALL {
        let (body, ink) = fish::meshes(species);
        let root = stage
            .add(body, &paints.plain, Transform::default())
            .insert((Trophy { index, species }, Visibility::Hidden))
            .id();
        stage
            .add(ink, &paints.black, Transform::default())
            .insert(ChildOf(root));
    }
}

/// Grip and direction of the rod around the body, for each thing one does with it.
fn posture(player: &PlayerState, since_cast: f32) -> (Vec3, Vec3) {
    let at_tiller = player.aboard.is_some_and(|aboard| aboard.seat == 0);
    // Pitch from the horizon ahead, turn to the left.
    let aim = |pitch: f32, turn: f32| {
        Quat::from_rotation_y(turn) * Quat::from_rotation_x(pitch) * Vec3::NEG_Z
    };
    let seated = player.aboard.is_some() || player.seat.is_some();
    let hand = if seated {
        Vec3::new(0.16, 0.76, -0.36)
    } else {
        Vec3::new(0.17, 1.04, -0.36)
    };
    if player.post.is_some() {
        // Against the foot of the winch.
        return (
            Vec3::new(-0.62, 0.16, -0.72),
            Vec3::new(0.10, 1.0, -0.16).normalize(),
        );
    }
    match player.rod {
        // Laid on the benches of the boat.
        Rod::Idle if at_tiller => (Vec3::new(-0.5, 0.39, -0.1), Vec3::NEG_Z),
        // In hand, resting on the shoulder.
        Rod::Idle | Rod::Showing { .. } => (
            Vec3::new(0.215, 1.02, -0.27),
            Vec3::new(-0.02, 0.85, 0.50).normalize(),
        ),
        Rod::Charging { power } => (
            hand + Vec3::new(0.02, 0.12, 0.22) * power,
            aim(0.9 + 1.5 * power, -0.1),
        ),
        Rod::Flying { .. } => (hand, aim(0.25 + 0.4 * (since_cast * 1.5).min(1.0), 0.0)),
        Rod::Waiting {
            lure: Lure::Bite { .. },
            ..
        } => (hand, aim(0.45, 0.0)),
        Rod::Waiting { .. } => (hand, aim(0.62, 0.0)),
        Rod::Fighting(fight) => (
            hand + Vec3::new(-0.05, 0.06, 0.08),
            aim(1.12 - 0.35 * fight.lean.abs(), fight.lean * 0.95),
        ),
        // Pulled down, little by little.
        Rod::Snagged { tension, .. } => (
            hand + Vec3::new(-0.05, 0.06, 0.04),
            aim(1.1 - 0.7 * tension, 0.0),
        ),
    }
}

pub fn pose(
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    view: Res<View>,
    mut tackles: Query<&mut Tackle>,
) {
    let dt = time.delta_secs();
    for mut tackle in &mut tackles {
        let Some(player) = view.player(tackle.index, fixed.overstep_fraction()) else {
            continue;
        };
        let charging = matches!(player.rod, Rod::Charging { .. });
        if tackle.was_charging && !charging {
            tackle.since_cast = 0.0;
        }
        tackle.was_charging = charging;
        tackle.since_cast += dt;
        let (grip, direction) = posture(&player, tackle.since_cast);
        // The throw is quick, everything else unhurried.
        let rate = if tackle.since_cast < 0.4 { 26.0 } else { 9.0 };
        let share = (rate * dt).min(1.0);
        tackle.grip = tackle.grip.lerp(grip, share);
        tackle.direction =
            (tackle.direction + (direction - tackle.direction) * share).normalize_or(direction);
        let bend = match player.rod {
            Rod::Fighting(fight) => 0.15 + 0.85 * fight.tension.min(1.1),
            Rod::Snagged { tension, .. } => 0.2 + 1.1 * tension,
            Rod::Waiting {
                lure: Lure::Bite { .. },
                ..
            } => 0.35,
            Rod::Waiting { reeling: true, .. } => 0.14,
            Rod::Waiting { .. } => 0.04,
            Rod::Charging { power } => -0.12 * power,
            _ => 0.0,
        };
        tackle.bend += (bend - tackle.bend) * (14.0 * dt).min(1.0);
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn draw(
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    view: Res<View>,
    mut meshes: ResMut<Assets<Mesh>>,
    camera: Query<&Transform, (With<Camera3d>, Without<Figure>)>,
    local: Res<LocalPlayer>,
    figures: Query<(&Figure, &Transform)>,
    mut tackles: Query<&mut Tackle>,
    mut rods: Query<(&RodMesh, &Mesh3d, &mut Visibility), Without<LineMesh>>,
    mut lines: Query<(&LineMesh, &Mesh3d, &mut Visibility), Without<RodMesh>>,
    mut floats: Query<
        (&FloatMesh, &mut Transform, &mut Visibility),
        (
            Without<RodMesh>,
            Without<LineMesh>,
            Without<Figure>,
            Without<Camera3d>,
        ),
    >,
    mut trophies: Query<
        (&Trophy, &mut Transform, &mut Visibility),
        (
            Without<RodMesh>,
            Without<LineMesh>,
            Without<FloatMesh>,
            Without<Figure>,
            Without<Camera3d>,
        ),
    >,
) {
    let fraction = fixed.overstep_fraction();
    let sea = view.sea(fraction);
    let seconds = time.elapsed_secs();
    let eye = camera
        .single()
        .map_or(Vec3::ZERO, |camera| camera.translation);
    for mut tackle in &mut tackles {
        let index = tackle.index;
        let Some(player) = view.player(index, fraction) else {
            continue;
        };
        let Some((figure, body)) = figures.iter().find(|(figure, _)| figure.index == index) else {
            continue;
        };
        let grip = body.transform_point(tackle.grip + figure.sway);
        let direction = body.rotation * tackle.direction;

        // Where the line ends.
        let float = match player.rod {
            Rod::Flying { at, .. } => Some(at),
            Rod::Waiting { at, lure, .. } => {
                let size = (eye.distance(Vec3::new(at.x, 0.0, at.y)) / LEGIBLE).max(1.0);
                let (shiver, dip) = match lure {
                    Lure::Quiet { .. } => (0.0, 0.012 * (seconds * 2.1).sin()),
                    Lure::Nibble { touching: true, .. } => (
                        0.035 * (seconds * 47.0).sin(),
                        -0.06 - 0.03 * (seconds * 31.0).sin(),
                    ),
                    Lure::Nibble { .. } => (0.0, 0.0),
                    Lure::Bite { .. } => (0.0, -0.45),
                };
                let side = Vec2::new(shiver, shiver * 0.6) * size;
                let at = at + side;
                Some(Vec3::new(at.x, sea.height(at) + dip * size, at.y))
            }
            Rod::Fighting(Fight { at, .. }) | Rod::Snagged { at, .. } => {
                Some(Vec3::new(at.x, sea.height(at) - 0.1, at.y))
            }
            _ => None,
        };

        // The rod bends towards what pulls on it.
        let straight = grip + direction * LENGTH;
        let pull = float.map_or(Vec3::NEG_Y, |float| {
            (float - straight).normalize_or(Vec3::NEG_Y)
        });
        let curve = |t: f32| {
            let stiff = t * t * (0.35 + 0.65 * t);
            let reach = (direction * t * LENGTH + pull * stiff * tackle.bend * 1.25)
                .clamp_length_max(t * LENGTH);
            grip + reach
        };
        const JOINTS: usize = 9;
        let points: Vec<(Vec3, f32)> = (0..=JOINTS)
            .map(|i| {
                let t = i as f32 / JOINTS as f32;
                (curve(t), 0.016 - 0.0125 * t)
            })
            .collect();
        tackle.tip = points[JOINTS].0;
        let mut rod = Shape::default();
        // Handle, then reel under it.
        rod.tube(
            6,
            &[
                (grip - direction * 0.28, 0.022),
                (grip + direction * 0.12, 0.022),
            ],
        )
        .tube(5, &points);
        let (reel, axle) = reel(tackle.grip + figure.sway, tackle.direction);
        let (reel, axle) = (body.transform_point(reel), body.rotation * axle);
        let reeling = match player.rod {
            Rod::Waiting { reeling, .. } => reeling,
            Rod::Fighting(_) => {
                index == usize::from(local.id.0)
                    && local.command.buttons.contains(sim::Buttons::PRIMARY)
            }
            _ => false,
        };
        let turning = if reeling { seconds } else { 0.0 };
        let (handle, _) = crank(tackle.grip + figure.sway, tackle.direction, turning);
        let handle = body.transform_point(handle);
        rod.tube(
            8,
            &[(reel - axle * 0.035, 0.045), (reel + axle * 0.035, 0.045)],
        )
        .tube(4, &[(reel + axle * 0.04, 0.007), (handle, 0.007)])
        .tube(
            5,
            &[(handle - axle * 0.02, 0.011), (handle + axle * 0.03, 0.011)],
        )
        .leaf(&ring(reel + axle * 0.036, axle, 0.045), direction)
        .leaf(&ring(reel - axle * 0.036, axle, 0.045), direction);
        // Both hands hold the fish.
        if matches!(player.rod, Rod::Showing { .. }) {
            rod = Shape::default();
        }
        for (RodMesh(owner), mesh, mut visibility) in &mut rods {
            if *owner == index {
                redraw(std::mem::take(&mut rod), mesh, &mut visibility, &mut meshes);
            }
        }

        let hanging = matches!(player.rod, Rod::Charging { .. });
        let end = float.or(hanging.then_some(tackle.tip - Vec3::Y * 0.45));
        let mut line = Shape::default();
        if let Some(end) = end {
            // Slack when nothing pulls, straight as a ruler in a fight.
            let sag = match player.rod {
                Rod::Fighting(fight) => 0.9 * (1.0 - fight.tension * 1.6).max(0.0),
                Rod::Waiting { reeling: true, .. } => 0.2,
                Rod::Waiting { .. } => 0.035 * tackle.tip.distance(end).min(20.0),
                Rod::Flying { .. } => -0.5,
                _ => 0.0,
            };
            let trembling = match player.rod {
                Rod::Fighting(fight) => 0.02 * (fight.tension - 0.75).max(0.0),
                Rod::Snagged { tension, .. } => 0.03 * tension,
                _ => 0.0,
            };
            let at = |t: f32| {
                let wave = (seconds * 90.0 + t * 20.0).sin() * trembling;
                let mut point = tackle.tip.lerp(end, t);
                point.y += wave - 4.0 * sag * t * (1.0 - t);
                // It floats on the water instead of going under.
                if t < 0.98 && player.rod.float().is_some() {
                    point.y = point.y.max(sea.height(point.xz()) + 0.015);
                }
                point
            };
            const PIECES: u32 = 20;
            for i in 0..PIECES {
                let (a, b) = (
                    at(i as f32 / PIECES as f32),
                    at((i + 1) as f32 / PIECES as f32),
                );
                let toward = eye - (a + b) / 2.0;
                // A constant width on screen: about a pixel of a 1080-line image.
                let width = (toward.length() * 0.00048).max(0.0012);
                let side = (b - a).cross(toward).normalize_or_zero() * width;
                line.face_towards(&[a - side, a + side, b + side, b - side], toward, b - a);
            }
        }
        for (LineMesh(owner), mesh, mut visibility) in &mut lines {
            if *owner == index {
                redraw(
                    std::mem::take(&mut line),
                    mesh,
                    &mut visibility,
                    &mut meshes,
                );
            }
        }

        for (FloatMesh(owner), mut transform, mut visibility) in &mut floats {
            if *owner != index {
                continue;
            }
            let shown =
                end.filter(|_| !matches!(player.rod, Rod::Fighting(_) | Rod::Snagged { .. }));
            visibility.set_if_neq(if shown.is_some() {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
            if let Some(at) = shown {
                let size = (eye.distance(at) / LEGIBLE).max(1.0);
                // Leans towards the rod when it is pulled.
                let lean = if matches!(player.rod, Rod::Waiting { reeling: true, .. }) {
                    let home = (tackle.tip - at).with_y(0.0).normalize_or_zero();
                    Quat::from_rotation_arc(Vec3::Y, (Vec3::Y + home * 0.8).normalize())
                } else {
                    Quat::from_rotation_z(0.12 * (seconds * 1.3).sin())
                };
                *transform = Transform::from_translation(at)
                    .with_rotation(lean)
                    .with_scale(Vec3::splat(size));
            }
        }

        for (trophy, mut transform, mut visibility) in &mut trophies {
            if trophy.index != index {
                continue;
            }
            let held = match player.rod {
                Rod::Showing {
                    species, length, ..
                } if species == trophy.species => Some(length / 100.0),
                _ => None,
            };
            visibility.set_if_neq(if held.is_some() {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
            if let Some(length) = held {
                // It still moves a little.
                let twitch = 0.05 * (seconds * 9.0).sin() * (seconds * 1.7).sin().max(0.0);
                *transform = Transform::from_translation(
                    body.transform_point(Vec3::new(0.0, 1.21, -0.50) + figure.sway),
                )
                .with_rotation(
                    body.rotation * Quat::from_euler(EulerRot::YZX, twitch, -0.07 + twitch, 0.15),
                )
                // Small ones are drawn a little larger than life, to be recognized.
                .with_scale(Vec3::splat(length.max(0.62 * length + 0.24)));
            }
        }
    }
}

/// Place of the reel under the rod and direction of its axle, to the left.
fn reel(grip: Vec3, direction: Vec3) -> (Vec3, Vec3) {
    let under = (Vec3::NEG_Y - direction * direction.dot(Vec3::NEG_Y)).normalize_or(Vec3::NEG_Z);
    (
        grip + direction * 0.16 + under * 0.075,
        direction.cross(under),
    )
}

/// Handle of the reel, and its axis. `turning`: for how long one has been winding, in seconds.
pub fn crank(grip: Vec3, direction: Vec3, turning: f32) -> (Vec3, Vec3) {
    let (center, axle) = reel(grip, direction);
    let turn = Quat::from_axis_angle(axle, turning * 9.0);
    (center + axle * 0.075 + turn * direction * 0.045, axle)
}

fn ring(center: Vec3, axis: Vec3, radius: f32) -> Vec<Vec3> {
    let u = axis.any_orthonormal_vector();
    let v = axis.cross(u);
    (0..8)
        .map(|i| {
            let (sin, cos) = (std::f32::consts::TAU * i as f32 / 8.0).sin_cos();
            center + (u * cos + v * sin) * radius
        })
        .collect()
}
