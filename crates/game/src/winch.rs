//! Harpoon winches of the bay: foot, barrel, drum, harpoon, and the cable that goes to the
//! creature.

use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::prelude::*;
use sim::{Act, Cable, SimEvent, TICK_RATE, TICK_SECONDS, riposte};

use crate::{
    GameState,
    camera::CameraSystems,
    creature::Rig,
    scene::{Obstacles, Paints, SceneSystems, Stage},
    shapes::{Shape, redraw},
    simulation::{Happened, View},
};

/// Handles, from the axis of the barrel: aside, down, back.
const HANDLES: Vec3 = Vec3::new(0.21, -0.10, 0.56);
/// Place and radius of the drum, from the axis.
const DRUM: (Vec3, f32) = (Vec3::new(0.0, -0.42, 0.12), 0.24);
/// Seconds a broken cable is seen falling.
const WHIP: f32 = 0.8;

/// Part that turns with the barrel.
#[derive(Component)]
pub struct Head(usize);
#[derive(Component)]
pub struct Drum(usize);
/// Harpoon in the barrel, in the air, or in the creature.
#[derive(Component)]
pub struct Harpoon(usize);
#[derive(Component)]
pub struct Ropes {
    /// Both ends of each cable, as drawn last, and those that have just broken.
    last: [Option<(Vec3, Vec3)>; riposte::WINCHES],
    broken: Vec<(Vec3, Vec3, f32)>,
}
/// Lamp above the winch to use.
#[derive(Component)]
pub struct Signals;

pub struct WinchPlugin;

impl Plugin for WinchPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (turn, signal)
                .after(SceneSystems)
                .before(CameraSystems)
                .run_if(in_state(GameState::Playing)),
        )
        .add_systems(
            Update,
            pull.after(crate::creature::CreatureSystems)
                .run_if(in_state(GameState::Playing)),
        );
    }
}

/// Where hands hold it, in the frame of the one who serves it.
pub fn handle(pitch: f32, side: f32) -> (Vec3, Vec3) {
    let turn = Quat::from_rotation_x(pitch);
    let pivot = Vec3::new(0.0, riposte::BARREL.0, -riposte::STAND);
    let at = pivot + turn * (HANDLES * Vec3::new(side, 1.0, 1.0));
    (at, turn * Vec3::new(-0.15 * side, 1.0, 0.0).normalize())
}

pub fn spawn(stage: &mut Stage, paints: &Paints, obstacles: &sim::Bay) {
    for (index, (foot, yaw)) in obstacles.winches.iter().enumerate() {
        let place = Transform::from_translation(*foot).with_rotation(Quat::from_rotation_y(*yaw));
        let mut base = Shape::default();
        base.column(Vec3::ZERO, 12, (0.56, 0.52), 0.08, Vec2::ZERO, 0.0)
            .column(Vec3::Y * 0.08, 10, (0.30, 0.17), 0.46, Vec2::ZERO, 0.0)
            .column(Vec3::Y * 0.54, 12, (0.25, 0.25), 0.09, Vec2::ZERO, 0.0);
        for i in 0..6 {
            let out = Vec2::from_angle(TAU * i as f32 / 6.0) * 0.44;
            let bolt = Vec3::new(out.x, 0.08, out.y);
            base.column(bolt, 6, (0.045, 0.045), 0.05, Vec2::ZERO, 0.0);
        }
        stage.add(base.mesh(), &paints.medium, place);

        let axis = place.with_translation(*foot + Vec3::Y * riposte::BARREL.0);
        let mut fork = Shape::default();
        for x in [-0.29f32, 0.24] {
            fork.block(Vec3::new(x, -0.70, -0.10), Vec3::new(0.05, 0.78, 0.28));
        }
        fork.block(Vec3::new(-0.29, -0.72, -0.16), Vec3::new(0.58, 0.06, 0.40));
        // It turns with the barrel, without its elevation.
        stage
            .add(fork.mesh(), &paints.plain, axis)
            .insert((Head(index), Level));

        let mut barrel = Shape::default();
        barrel.tube(
            10,
            &[
                (Vec3::new(0.0, 0.0, 0.46), 0.075),
                (Vec3::new(0.0, 0.0, 0.40), 0.13),
                (Vec3::new(0.0, 0.0, -0.22), 0.13),
                (Vec3::new(0.0, 0.0, -0.26), 0.085),
                (Vec3::new(0.0, 0.0, -1.02), 0.075),
                (Vec3::new(0.0, 0.0, -1.06), 0.105),
                (Vec3::new(0.0, 0.0, -1.14), 0.105),
            ],
        );
        barrel.tube(
            6,
            &[
                (Vec3::new(-0.27, 0.0, 0.05), 0.05),
                (Vec3::new(0.27, 0.0, 0.05), 0.05),
            ],
        );
        for side in [-1.0f32, 1.0] {
            let grip = HANDLES * Vec3::new(side, 1.0, 1.0);
            barrel.tube(
                6,
                &[
                    (Vec3::new(0.08 * side, 0.0, 0.40), 0.022),
                    (grip + Vec3::Y * 0.10, 0.022),
                    (grip - Vec3::Y * 0.10, 0.028),
                ],
            );
        }
        // Sight.
        barrel.block(Vec3::new(-0.008, 0.08, -0.98), Vec3::new(0.016, 0.11, 0.03));
        stage
            .add(barrel.mesh(), &paints.dark, axis)
            .insert(Head(index));

        let mut drum = Shape::default();
        let across = Quat::from_rotation_z(FRAC_PI_2);
        for (x, radius) in [(-0.22, DRUM.1 + 0.05), (0.19, DRUM.1 + 0.05)] {
            let sides: Vec<Vec3> = (0..14)
                .map(|i| {
                    let out = Vec2::from_angle(TAU * i as f32 / 14.0) * radius;
                    Vec3::new(x, out.x, out.y)
                })
                .collect();
            let other: Vec<Vec3> = sides.iter().map(|at| *at + Vec3::X * 0.03).collect();
            drum.face_towards(&sides, Vec3::NEG_X, Vec3::Y);
            drum.face_towards(&other, Vec3::X, Vec3::Y);
            for i in 0..14 {
                let j = (i + 1) % 14;
                let out = sides[i].with_x(0.0);
                drum.face_towards(&[sides[i], sides[j], other[j], other[i]], out, Vec3::X);
            }
        }
        // Turns of cable, and the crank.
        for i in 0..9 {
            let x = -0.17 + 0.042 * i as f32;
            let a = across * Vec3::new(0.0, -x, 0.0);
            drum.tube(
                14,
                &[
                    (a - Vec3::X * 0.019, DRUM.1 - 0.035),
                    (a, DRUM.1),
                    (a + Vec3::X * 0.019, DRUM.1 - 0.035),
                ],
            );
        }
        drum.tube(
            6,
            &[
                (Vec3::new(0.22, 0.0, 0.0), 0.03),
                (Vec3::new(0.33, 0.0, 0.0), 0.03),
                (Vec3::new(0.34, 0.2, 0.0), 0.022),
                (Vec3::new(0.46, 0.2, 0.0), 0.028),
            ],
        );
        stage
            .add(drum.mesh(), &paints.plain, axis)
            .insert(Drum(index));
        stage
            .add(harpoon(), &paints.black, axis)
            .insert(Harpoon(index));
    }
    stage.sheet(&paints.black, None).insert(Ropes {
        last: [None; riposte::WINCHES],
        broken: Vec::new(),
    });
    stage.sheet(&paints.lit, None).insert(Signals);
}

/// Follows the heading of the barrel only.
#[derive(Component)]
pub struct Level;

/// Looks along -Z, its tail at 0.
fn harpoon() -> Mesh {
    let mut shape = Shape::default();
    shape.tube(
        6,
        &[
            (Vec3::new(0.0, 0.0, 0.0), 0.03),
            (Vec3::new(0.0, 0.0, -1.5), 0.03),
            (Vec3::new(0.0, 0.0, -1.52), 0.075),
            (Vec3::new(0.0, 0.0, -1.95), 0.004),
        ],
    );
    for i in 0..4 {
        let out = Quat::from_rotation_z(TAU * i as f32 / 4.0 + 0.4) * Vec3::X;
        shape.leaf(
            &[
                out * 0.03 + Vec3::NEG_Z * 1.62,
                out * 0.26 + Vec3::NEG_Z * 1.30,
                out * 0.03 + Vec3::NEG_Z * 1.44,
            ],
            Vec3::Z,
        );
    }
    shape.mesh()
}

fn now(view: &View, fixed: &Time<Fixed>) -> f64 {
    view.current.tick as f64 + f64::from(fixed.overstep_fraction()) - 1.0
}

#[allow(clippy::type_complexity)]
fn turn(
    time: Res<Time>,
    view: Res<View>,
    obstacles: Res<Obstacles>,
    mut spin: Local<[f32; riposte::WINCHES]>,
    mut heads: Query<(&Head, Has<Level>, &mut Transform), Without<Drum>>,
    mut drums: Query<(&Drum, &mut Transform), Without<Head>>,
) {
    let winches = &view.current.riposte.winches;
    for (Head(index), level, mut transform) in &mut heads {
        let winch = &winches[*index];
        let pitch = if level { 0.0 } else { winch.pitch };
        // It shivers when the cable is about to give way.
        let shiver = match winch.cable {
            Cable::Hooked { tension, .. } => {
                0.012 * (tension - 0.5).max(0.0) * (time.elapsed_secs() * 83.0).sin()
            }
            _ => 0.0,
        };
        let turn = Quat::from_rotation_y(winch.yaw + shiver) * Quat::from_rotation_x(pitch);
        if transform.rotation != turn {
            transform.rotation = turn;
        }
    }
    for (Drum(index), mut transform) in &mut drums {
        let winch = &winches[*index];
        let speed = match winch.cable {
            Cable::Flying { .. } => 26.0,
            Cable::Hooked {
                winding, pulling, ..
            } => match (winding, pulling) {
                (true, false) => -4.5,
                (true, true) => -0.6,
                (false, true) => 5.0,
                (false, false) => 0.4,
            },
            _ => 0.0,
        };
        let spin = &mut spin[*index];
        *spin = (*spin + speed * time.delta_secs()).rem_euclid(TAU);
        let level = Quat::from_rotation_y(winch.yaw);
        let pivot = obstacles.0.winches[*index].0 + Vec3::Y * riposte::BARREL.0;
        *transform = Transform::from_translation(pivot + level * DRUM.0)
            .with_rotation(level * Quat::from_rotation_x(*spin));
    }
}

/// A cable that hangs between two ends: the tighter, the straighter.
fn add_rope(shape: &mut Shape, (a, b): (Vec3, Vec3), slack: f32, eye: Vec3) {
    const PARTS: usize = 26;
    let sag = a.distance(b) * slack;
    let points: Vec<(Vec3, f32)> = (0..=PARTS)
        .map(|i| {
            let t = i as f32 / PARTS as f32;
            let at = a.lerp(b, t) - Vec3::Y * (sag * 4.0 * t * (1.0 - t));
            // Still a line when it is far.
            (at, 0.022f32.max(0.0011 * at.distance(eye)))
        })
        .collect();
    shape.tube(4, &points);
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn pull(
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    view: Res<View>,
    obstacles: Res<Obstacles>,
    camera: Query<&Transform, With<Camera3d>>,
    rigs: Query<&Rig>,
    joints: Query<&Transform, (Without<Camera3d>, Without<Harpoon>)>,
    mut harpoons: Query<(&Harpoon, &mut Transform, &mut Visibility), Without<Camera3d>>,
    mut events: MessageReader<Happened>,
    mut sheets: Query<(&mut Ropes, &Mesh3d, &mut Visibility), Without<Harpoon>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Ok((mut ropes, mesh, mut visibility)) = sheets.single_mut() else {
        return;
    };
    let eye = camera.single().map_or(Vec3::ZERO, |at| at.translation);
    let tick = now(&view, &fixed);
    for Happened(event) in events.read() {
        match event {
            SimEvent::CableBroke(index) => {
                let end = ropes.last[usize::from(*index)].take();
                ropes.broken.extend(end.map(|(a, b)| (a, b, 0.0)));
            }
            SimEvent::Burst { great: true, .. } => {
                for index in 0..riposte::WINCHES {
                    let end = ropes.last[index].take();
                    ropes.broken.extend(end.map(|(a, b)| (a, b, 0.0)));
                }
            }
            _ => {}
        }
    }
    let mut shape = Shape::default();
    for (Harpoon(index), mut transform, mut seen) in &mut harpoons {
        let winch = &view.current.riposte.winches[*index];
        let (foot, _) = obstacles.0.winches[*index];
        let muzzle = winch.muzzle(foot);
        let aim = |way: Vec3| Quat::from_rotation_arc(Vec3::NEG_Z, way.normalize_or(Vec3::NEG_Z));
        // Nose out of the barrel while it waits.
        let (at, turn, shown) = if let Some((at, velocity)) = winch.cable.flight(tick) {
            let way = velocity.normalize_or(Vec3::NEG_Z);
            add_rope(&mut shape, (muzzle, at), 0.015, eye);
            (at, aim(way), true)
        } else if let Some(hold) = winch.cable.hold() {
            let end = rigs.single().ok().and_then(|rig| {
                let (chest, bind) = rig.chest()?;
                let chest = joints.get(chest).ok()?;
                Some(chest.translation + chest.rotation * (hold - bind))
            });
            let Some(end) = end else { continue };
            let slack = match winch.cable {
                Cable::Hooked { tension, .. } => 0.10 * (1.0 - tension).max(0.0).powi(2),
                _ => 0.006,
            };
            // It trembles, more and more.
            let shake = match winch.cable {
                Cable::Hooked { tension, .. } => (tension - 0.55).max(0.0) * 0.5,
                _ => 0.08,
            };
            let t = view.current.tick as f32 * TICK_SECONDS;
            let end = end + Vec3::Y * shake * (t * 47.0).sin();
            add_rope(&mut shape, (muzzle, end), slack, eye);
            ropes.last[*index] = Some((muzzle, end));
            let way = (end - muzzle).normalize_or(Vec3::NEG_Z);
            (end - way * 1.2, aim(way), true)
        } else {
            let loaded = winch.cable == Cable::Idle && tick >= winch.ready_tick as f64;
            let way = winch.direction();
            (muzzle - way * 1.35, aim(way), loaded)
        };
        *transform = Transform::from_translation(at).with_rotation(turn);
        seen.set_if_neq(if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    // What is left of a broken one falls in the sea.
    let dt = time.delta_secs();
    ropes.broken.retain_mut(|(a, b, age)| {
        *age += dt;
        let t = (*age / WHIP).min(1.0);
        let end = a.lerp(*b, (1.0 - t).powi(2)) - Vec3::Y * 14.0 * t * t;
        add_rope(&mut shape, (*a, end), 0.05 + 0.15 * t, eye);
        t < 1.0
    });
    redraw(shape, mesh, &mut visibility, &mut meshes);
}

/// A lamp blinks above the winch that waits for someone.
fn signal(
    view: Res<View>,
    obstacles: Res<Obstacles>,
    camera: Query<&Transform, With<Camera3d>>,
    mut sheets: Query<(&Mesh3d, &mut Visibility), With<Signals>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Ok((mesh, mut visibility)) = sheets.single_mut() else {
        return;
    };
    let mut shape = Shape::default();
    let next = (view.current.riposte.next()).filter(|_| view.current.act.act == Act::Counterattack);
    if let Some(index) = next
        && view.current.riposte.winches[index].gunner.is_none()
    {
        let eye = camera.single().map_or(Vec3::ZERO, |at| at.translation);
        let lamp = obstacles.0.winches[index].0 + Vec3::Y * 2.5;
        let distance = lamp.distance(eye);
        let turn = (view.current.tick % u64::from(TICK_RATE)) as f32 / TICK_RATE as f32;
        let blink = if turn < 0.5 { 1.0 } else { 0.35 };
        // As large on screen from anywhere, and higher from afar.
        let lamp = lamp + Vec3::Y * (distance * 0.02).min(6.0);
        shape.diamond(lamp, (0.12 + 0.013 * distance) * blink);
    }
    redraw(shape, mesh, &mut visibility, &mut meshes);
}
