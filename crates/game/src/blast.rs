//! The end of the depot: tanks that burst one after the other, then everything at once.
//! Drawn like the rest: great round shapes, light then ink, and a ring that runs on the water.

use std::f32::consts::TAU;

use bevy::prelude::*;
use sim::{SimEvent, SimRng, TICK_SECONDS, bay::TANKS, riposte};

use crate::{
    GameState,
    camera::CameraSystems,
    ruin::{Smoke, Wreck},
    scene::{Obstacles, Paints, SceneSystems, Stage},
    shapes::{Shape, redraw},
    simulation::{Happened, View},
};

/// Outline tags of these clouds.
const CLOUDS: u32 = 40_000;
const DEPOT: Vec3 = Vec3::new(132.0, 2.0, 106.0);
/// Pieces of steel thrown by the last blast.
const SPLINTERS: usize = 22;

#[derive(Component)]
pub struct Tank(pub usize);
/// What is left of one.
#[derive(Component)]
pub struct Shell(usize);
/// Ring and trails of the last blast.
#[derive(Component)]
pub struct Front;

pub struct BlastPlugin;

impl Plugin for BlastPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (empty, burst, smoke, spread)
                .chain()
                .after(SceneSystems)
                .before(CameraSystems)
                .run_if(in_state(GameState::Playing)),
        );
    }
}

pub fn spawn(stage: &mut Stage, paints: &Paints, bay: &sim::Bay) {
    for (index, at) in TANKS.into_iter().enumerate() {
        let mut shape = Shape::default();
        let mut random = SimRng::new(300 + index as u64);
        const PARTS: usize = 24;
        // Steel opened like a flower.
        let rim: Vec<(Vec3, Vec3)> = (0..PARTS)
            .map(|i| {
                let out = Vec2::from_angle(TAU * i as f32 / PARTS as f32);
                let high = random.range(1.0, 4.8);
                let wide = 6.0 + 0.35 * high * random.range(0.2, 1.0);
                (
                    Vec3::new(out.x * 6.0, -0.5, out.y * 6.0),
                    Vec3::new(out.x * wide, high, out.y * wide),
                )
            })
            .collect();
        for i in 0..PARTS {
            let (a, b) = (rim[i], rim[(i + 1) % PARTS]);
            shape.leaf(&[a.0, b.0, b.1, a.1], Vec3::Y);
        }
        let ground = bay.terrain(at);
        stage
            .add(
                shape.mesh(),
                &paints.dark,
                Transform::from_xyz(at.x, ground, at.y),
            )
            .insert((Shell(index), Visibility::Hidden));
    }
    stage.sheet(&paints.lit, None).insert(Front);
}

#[allow(clippy::type_complexity)]
fn empty(
    view: Res<View>,
    mut tanks: Query<(&Tank, &mut Visibility), Without<Shell>>,
    mut shells: Query<(&Shell, &mut Visibility), Without<Tank>>,
) {
    let gone = riposte::burst_tanks(&view.current.story, view.current.tick);
    let seen = |shown: bool| {
        if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        }
    };
    for (Tank(index), mut visibility) in &mut tanks {
        visibility.set_if_neq(seen(*index >= gone));
    }
    for (Shell(index), mut visibility) in &mut shells {
        visibility.set_if_neq(seen(*index < gone));
    }
}

fn burst(
    mut commands: Commands,
    paints: Res<Paints>,
    mut events: MessageReader<Happened>,
    mut wreck: ResMut<Wreck>,
    mut random: Local<Option<SimRng>>,
) {
    let random = random.get_or_insert_with(|| SimRng::new(808));
    for Happened(event) in events.read() {
        let SimEvent::Burst { at, great } = *event else {
            continue;
        };
        // How many, how large, how fast, how long: fire first, then what it leaves.
        let layers: &[(Smoke, u32, f32, f32, f32)] = if great {
            &[
                (Smoke::Fire, 26, 34.0, 62.0, 2.6),
                (Smoke::Fire, 10, 20.0, 110.0, 1.9),
                (Smoke::Dark, 34, 40.0, 74.0, 11.0),
                (Smoke::Dust, 26, 24.0, 92.0, 7.0),
            ]
        } else {
            &[
                (Smoke::Fire, 12, 12.0, 26.0, 1.2),
                (Smoke::Dark, 13, 14.0, 30.0, 5.0),
            ]
        };
        for (layer, (smoke, count, size, speed, life)) in layers.iter().enumerate() {
            let cloud = CLOUDS + layer as u32 + 10 * wreck.cloud();
            for i in 0..*count {
                let out = Vec2::from_angle(random.range(0.0, TAU));
                // Dust runs on the ground, fire goes up.
                let low = *smoke == Smoke::Dust;
                let up = if low { 0.06 } else { random.range(0.25, 1.3) };
                let flat = if low { 1.0 } else { random.range(0.1, 0.75) };
                let way = Vec3::new(out.x * flat, up, out.y * flat) * *speed;
                let way = way * random.range(0.55, 1.0);
                // Ink comes out of the light, not before it.
                let from = at + way * if *smoke == Smoke::Dark { 0.05 } else { 0.02 };
                let life = life * if i % 3 == 0 { 0.7 } else { 1.0 };
                wreck.puff(
                    &mut commands,
                    &paints,
                    cloud,
                    *smoke,
                    from,
                    way,
                    *size,
                    life,
                );
            }
        }
    }
}

/// It burns for a long time afterwards.
fn smoke(
    mut commands: Commands,
    time: Res<Time>,
    view: Res<View>,
    paints: Res<Paints>,
    mut wreck: ResMut<Wreck>,
    mut random: Local<Option<SimRng>>,
    mut until: Local<f32>,
) {
    let gone = riposte::burst_tanks(&view.current.story, view.current.tick);
    *until -= time.delta_secs();
    if gone == 0 || *until > 0.0 {
        return;
    }
    let random = random.get_or_insert_with(|| SimRng::new(809));
    *until = 0.42;
    let great = view.current.story.blast_tick.is_some();
    let size = if great { 15.0 } else { 7.0 };
    let aside = Vec2::from_angle(random.range(0.0, TAU)) * size * 0.5;
    let from = DEPOT + Vec3::new(aside.x, 4.0, aside.y);
    let wind = Vec3::new(9.0, random.range(26.0, 38.0), 6.0) * (size / 15.0);
    wreck.puff(
        &mut commands,
        &paints,
        CLOUDS + 7,
        Smoke::Dark,
        from,
        wind,
        size,
        9.0,
    );
    let flame = from.with_y(4.0);
    wreck.puff(
        &mut commands,
        &paints,
        CLOUDS + 8,
        Smoke::Fire,
        flame,
        Vec3::Y * 7.0,
        size * 0.5,
        0.9,
    );
}

/// The ring on the ground, and splinters that draw arcs in the sky.
fn spread(
    fixed: Res<Time<Fixed>>,
    view: Res<View>,
    obstacles: Res<Obstacles>,
    camera: Query<&Transform, With<Camera3d>>,
    mut sheets: Query<(&Mesh3d, &mut Visibility), With<Front>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    const PARTS: usize = 72;
    let Ok((mesh, mut visibility)) = sheets.single_mut() else {
        return;
    };
    let mut shape = Shape::default();
    let tick = view.current.tick as f64 + f64::from(fixed.overstep_fraction()) - 1.0;
    if let Some(blast) = view.current.story.blast_tick {
        let t = (tick - blast as f64).max(0.0) as f32 * TICK_SECONDS;
        let eye = camera.single().map_or(Vec3::ZERO, |at| at.translation);
        let sea = view.sea(fixed.overstep_fraction());
        if t < 3.2 {
            // As fast as the blow itself seems to go.
            let radius = 12.0 + 96.0 * t;
            let wide = 9.0 * (1.0 - t / 3.2) + 0.4;
            let mut random = SimRng::new(view.current.tick / 5);
            let rim: Vec<(Vec3, Vec3)> = (0..PARTS)
                .map(|i| {
                    let out = Vec2::from_angle(TAU * i as f32 / PARTS as f32);
                    let on = |radius: f32| {
                        let at = DEPOT.xz() + out * radius;
                        let ground = obstacles.0.terrain(at).max(sea.height(at));
                        Vec3::new(at.x, ground + 0.9, at.y)
                    };
                    (on(radius), on(radius + wide * random.range(0.3, 1.0)))
                })
                .collect();
            for i in 0..PARTS {
                let (a, b) = (rim[i], rim[(i + 1) % PARTS]);
                shape.face_towards(&[a.0, b.0, b.1, a.1], Vec3::Y, Vec3::X);
            }
        }
        for i in 0..SPLINTERS {
            let mut random = SimRng::new(900 + i as u64);
            let out = Vec2::from_angle(random.range(0.0, TAU)) * random.range(18.0, 46.0);
            let speed = Vec3::new(out.x, random.range(34.0, 72.0), out.y);
            let place = |t: f32| DEPOT + speed * t - Vec3::Y * 4.9 * t * t;
            let points: Vec<(Vec3, f32)> = (0..8)
                .filter_map(|step| {
                    let at = t - 0.09 * step as f32;
                    let at = (at > 0.0).then(|| place(at))?;
                    let near = 1.0f32.max(at.distance(eye) * 0.004);
                    (at.y > 0.0).then_some((at, 0.75 * near * (1.0 - step as f32 / 7.6)))
                })
                .collect();
            if points.len() > 1 {
                shape.tube(5, &points);
            }
        }
    }
    redraw(shape, mesh, &mut visibility, &mut meshes);
}
