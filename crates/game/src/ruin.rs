//! What the creature leaves behind: cracks, falling walls, rubble, dust, stones, and the warnings
//! one reads on the ground. Everything is drawn, nothing is blurred: dust is made of round shapes
//! with an outline.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::{light::NotShadowCaster, mesh::MeshTag, prelude::*};
use render_ink::InkStyle;
use sim::{
    Act, Building, Chunk, Phase, SimConfig, SimEvent, SimRng, Snapshot, TICK_RATE, TICK_SECONDS,
    bay::{Solid, SolidKind},
    havoc,
};

use crate::{
    GameState,
    camera::CameraSystems,
    config::Config,
    scene::{Obstacles, Paints, SceneSystems, Stage, extent},
    shapes::{self, Shape, redraw},
    simulation::{Happened, View},
};

/// Outline tags: one for each cloud, so that its puffs make one shape.
const CLOUDS: u32 = 20_000;
const PIECES: u32 = 30_000;
/// Puffs in the air, at most.
const MAX_PUFFS: usize = 230;
const MAX_SHARDS: usize = 260;
/// Burned lines that stay on the ground, at most.
const MAX_SCARS: usize = 14;
/// Seconds they stay.
const SCAR: f32 = 22.0;
/// Seconds between the cry and what it breaks next to it.
pub const GLASS_DELAY: f32 = 1.4;
/// How far windows break when it cries out, in metres.
const GLASS_REACH: f32 = 340.0;
/// Towers of the horizon: seconds between two falls, how long each lasts, how many fall.
const TOWERS: (f32, f32, u32) = (11.0, 9.0, 16);

/// Walls or windows of a building of the simulation: index of its solid.
#[derive(Component)]
pub struct Whole(pub u16);
#[derive(Component)]
pub struct Panes;
/// Tower of the horizon, by its number.
#[derive(Component)]
pub struct Tower {
    pub number: u32,
    pub height: f32,
    pub rest: Transform,
}
/// Cracks on the walls.
#[derive(Component)]
pub struct Cracks;
/// Shadows on the ground, and what light has burned.
#[derive(Component)]
pub struct Shadows;
/// Lines of light about to burn, and what shines.
#[derive(Component)]
pub struct Sparks;
/// Glass in the air.
#[derive(Component)]
pub struct Shards(Vec<(Vec3, Vec3, f32)>);
/// Lamp of the lighthouse.
#[derive(Component)]
pub struct Beacon;

/// Part of a building that falls.
#[derive(Component)]
struct Part {
    building: usize,
    crown: bool,
}
/// Rubble that comes out of the dust.
#[derive(Component)]
struct Rubble {
    building: usize,
}
#[derive(Component)]
struct Stone {
    key: (u64, u32),
}
#[derive(Component)]
struct Puff {
    velocity: Vec3,
    age: f32,
    life: f32,
    /// Radius when it appears, and the largest one.
    size: (f32, f32),
}

#[derive(Clone, Copy, PartialEq)]
pub enum Smoke {
    Dust,
    Dark,
    Fire,
}

struct Scar {
    points: Vec<Vec3>,
    /// Ticks of the beginning and of the end.
    ticks: (u64, u64),
}

/// What has been seen so far.
#[derive(Resource)]
pub struct Wreck {
    puff: Handle<Mesh>,
    /// Those whose fall is drawn, or over.
    opened: Vec<bool>,
    settled: Vec<bool>,
    scars: Vec<Scar>,
    /// Windows about to break: seconds left, building.
    glass: Vec<(f32, u16)>,
    random: SimRng,
    clouds: u32,
    pieces: u32,
    until_puff: f32,
    until_smoke: f32,
}

pub struct RuinPlugin;

impl Plugin for RuinPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (
                open,
                settle,
                fall,
                throw,
                burst,
                break_glass,
                smoulder,
                drift,
                crack,
                warn,
                topple,
                turn_beacon,
            )
                .chain()
                .after(SceneSystems)
                .before(CameraSystems)
                .run_if(in_state(GameState::Playing)),
        );
    }
}

pub fn spawn(stage: &mut Stage, paints: &Paints, buildings: usize) {
    stage.sheet(&paints.black, None).insert(Cracks);
    stage.sheet(&paints.black, None).insert(Shadows);
    stage.sheet(&paints.lit, None).insert(Sparks);
    stage.sheet(&paints.white, None).insert(Shards(Vec::new()));
    stage.sheet(&paints.lit, None).insert(Beacon);
    let puff = stage.mesh(billow().mesh());
    stage.commands.insert_resource(Wreck {
        puff,
        opened: vec![false; buildings],
        settled: vec![false; buildings],
        scars: Vec::new(),
        glass: Vec::new(),
        random: SimRng::new(4242),
        clouds: 0,
        pieces: 0,
        until_puff: 0.0,
        until_smoke: 0.0,
    });
}

/// Cloud of smoke as one draws it: round lobes of several sizes, in one skin of radius 1.
fn billow() -> Shape {
    const ROWS: u32 = 22;
    const SIDES: u32 = 36;
    let mut random = SimRng::new(77);
    // Centre and radius, all around the middle.
    let mut lobes = vec![(Vec3::ZERO, 0.55)];
    for i in 0..15 {
        let y = 1.0 - 2.0 * (i as f32 + 0.5) / 15.0;
        let around = Vec2::from_angle(i as f32 * 2.4) * (1.0 - y * y).sqrt();
        let radius = random.range(0.24, 0.46);
        let out = Vec3::new(around.x, y, around.y);
        lobes.push((out * (1.0 - radius) * random.range(0.85, 1.0), radius));
    }
    let mut shape = Shape::default();
    for row in 0..=ROWS {
        let (y, flat) = (PI * row as f32 / ROWS as f32).sin_cos();
        let (height, flat) = (flat, y);
        for side in 0..=SIDES {
            let out = Vec2::from_angle(TAU * side as f32 / SIDES as f32) * flat;
            let way = Vec3::new(out.x, height, out.y);
            // Where the ray leaves the last lobe.
            let (far, normal) = lobes
                .iter()
                .filter_map(|(center, radius)| {
                    let along = way.dot(*center);
                    let inside = radius * radius - center.length_squared() + along * along;
                    (inside >= 0.0).then(|| {
                        let far = along + inside.sqrt();
                        (far, (way * far - *center) / *radius)
                    })
                })
                .fold((0.0, way), |a, b| if b.0 > a.0 { b } else { a });
            let grain = Vec2::new(side as f32 / SIDES as f32 * 6.0, height * 2.0);
            shape.vertex(way * far, normal, grain * 2.0);
        }
    }
    for row in 0..ROWS {
        for side in 0..SIDES {
            let a = row * (SIDES + 1) + side;
            let b = a + SIDES + 1;
            shape.triangle([a, a + 1, b]);
            shape.triangle([a + 1, b + 1, b]);
        }
    }
    shape
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Wreck {
    /// Puffs of the same cloud merge into one outline.
    pub fn cloud(&mut self) -> u32 {
        self.clouds += 1;
        CLOUDS + self.clouds % 4000
    }

    #[allow(clippy::too_many_arguments)]
    pub fn puff(
        &mut self,
        commands: &mut Commands,
        paints: &Paints,
        cloud: u32,
        smoke: Smoke,
        at: Vec3,
        velocity: Vec3,
        size: f32,
        life: f32,
    ) {
        let paint = match smoke {
            Smoke::Dust => &paints.plain,
            Smoke::Dark => &paints.dark,
            Smoke::Fire => &paints.lit,
        };
        let size = size * self.random.range(0.75, 1.25);
        let turn = Quat::from_euler(
            EulerRot::YXZ,
            self.random.range(0.0, TAU),
            self.random.range(-0.6, 0.6),
            0.0,
        );
        commands.spawn((
            Puff {
                velocity,
                age: 0.0,
                life: life * self.random.range(0.8, 1.2),
                size: (size * 0.35, size),
            },
            Mesh3d(self.puff.clone()),
            MeshMaterial3d(paint.clone()),
            MeshTag::new(cloud),
            NotShadowCaster,
            Transform::from_translation(at)
                .with_rotation(turn)
                .with_scale(Vec3::ZERO),
        ));
    }
}

/// Seconds since this building entered its phase, between two ticks.
fn since(building: &Building, tick: f64) -> f32 {
    (tick - building.since_tick as f64).max(0.0) as f32 * TICK_SECONDS
}

fn now(view: &View, fixed: &Time<Fixed>) -> f64 {
    view.current.tick as f64 + f64::from(fixed.overstep_fraction()) - 1.0
}

/// Replaces a building by what it breaks into, when it begins to fall.
fn open(
    mut commands: Commands,
    view: Res<View>,
    obstacles: Res<Obstacles>,
    paints: Res<Paints>,
    mut wreck: ResMut<Wreck>,
    mut meshes: ResMut<Assets<Mesh>>,
    whole: Query<(Entity, &Whole)>,
) {
    for (index, building) in view.current.havoc.buildings.iter().enumerate() {
        if wreck.opened[index] || !matches!(building.phase, Phase::Falling | Phase::Ruin) {
            continue;
        }
        wreck.opened[index] = true;
        let Some(solid) = obstacles.0.solids.get(usize::from(building.solid)) else {
            continue;
        };
        for (entity, Whole(number)) in &whole {
            if *number == building.solid {
                commands.entity(entity).despawn();
            }
        }
        let half = extent(solid);
        let floors = havoc::floors(solid);
        let (crown, _) = havoc::shares(floors);
        let parts = [(floors - crown, false), (crown, true)];
        for (count, crown) in parts {
            if count == 0 {
                continue;
            }
            let size = Vec3::new(2.0 * half.x, count as f32 * havoc::FLOOR, 2.0 * half.y);
            let mut walls = shapes::office(size, shapes::windows(size), count, crown);
            add_fracture(&mut walls.0, size, crown, u64::from(building.solid));
            for (shape, paint) in [(walls.0, &paints.plain), (walls.1, &paints.black)] {
                wreck.pieces += 1;
                commands.spawn((
                    Part {
                        building: index,
                        crown,
                    },
                    Mesh3d(meshes.add(shape.mesh())),
                    MeshMaterial3d(paint.clone()),
                    MeshTag::new(PIECES + wreck.pieces),
                    Transform::default(),
                ));
            }
        }
        for (shape, paint) in [
            (rubble(building, solid, 1), &paints.plain),
            (rubble(building, solid, 2), &paints.medium),
            (blocks(building, solid), &paints.plain),
        ] {
            wreck.pieces += 1;
            commands.spawn((
                Rubble { building: index },
                Mesh3d(meshes.add(shape.mesh())),
                MeshMaterial3d(paint.clone()),
                MeshTag::new(PIECES + wreck.pieces),
                Transform::from_scale(Vec3::new(1.0, 0.01, 1.0)),
            ));
        }
    }
}

/// Torn floor: a slab, and uneven teeth of wall above or under it.
fn add_fracture(shape: &mut Shape, size: Vec3, crown: bool, seed: u64) {
    let mut random = SimRng::new(seed * 31 + u64::from(crown));
    let (w, d) = (size.x / 2.0, size.z / 2.0);
    let level = if crown { -0.3 } else { size.y };
    shape.block(Vec3::new(-w, level, -d), Vec3::new(2.0 * w, 0.3, 2.0 * d));
    for side in 0..4 {
        let turn = Quat::from_rotation_y(side as f32 * FRAC_PI_2);
        let (long, deep) = if side % 2 == 0 { (w, d) } else { (d, w) };
        let mut x = -long;
        while x < long - 0.2 {
            let wide = random.range(0.7, 2.6).min(long - x);
            let tall = random.range(0.0, 1.0).powi(2) * 3.0;
            let sign = if crown { -1.0 } else { 1.0 };
            let base = if crown { -0.3 } else { size.y + 0.3 };
            let at =
                |x: f32, y: f32, inner: f32| turn * Vec3::new(x, base + sign * y, deep - inner);
            let (a, b) = (tall, tall * random.range(0.3, 1.0));
            let front = [
                at(x, 0., 0.),
                at(x + wide, 0., 0.),
                at(x + wide, b, 0.),
                at(x, a, 0.),
            ];
            let back = front.map(|p| p - turn * Vec3::Z * 0.35);
            shape.face_towards(&front, turn * Vec3::Z, Vec3::Y);
            shape.face_towards(&back, turn * Vec3::NEG_Z, Vec3::Y);
            let top = [front[3], front[2], back[2], back[3]];
            shape.face_towards(&top, Vec3::Y * sign, Vec3::X);
            x += wide;
        }
    }
}

/// Broken slabs, low enough to be climbed, where the top falls and around the foot.
fn rubble(building: &Building, solid: &Solid, seed: u64) -> Shape {
    let mut random = SimRng::new(u64::from(building.solid) * 7 + seed);
    let mut shape = Shape::default();
    let zone = building.zone(solid);
    let half = extent(solid);
    for i in 0..46 {
        let at = if i % 3 == 0 {
            // Around the foot.
            let out = Vec2::from_angle(random.range(0.0, TAU));
            let edge = out / (out.abs() / (half + random.range(0.3, 2.2))).max_element();
            solid.center + edge
        } else {
            zone.center
                + zone.half * Vec2::new(random.range(-1.0, 1.0), random.range(-1.0, 1.0)) * 0.97
        };
        let size = random.range(0.5, 1.7);
        let tilt = Vec2::new(random.range(-0.22, 0.22), random.range(-0.22, 0.22));
        shape.column(
            Vec3::new(at.x, 1.2, at.y),
            random.range(3.0, 5.99) as u32,
            (size * 1.1, size),
            random.range(0.85, 1.35),
            tilt,
            random.range(0.0, 3.0),
        );
    }
    shape
}

/// Great blocks one has to go around: those of the simulation.
fn blocks(building: &Building, solid: &Solid) -> Shape {
    let mut shape = Shape::default();
    for piece in building.pieces(solid) {
        add_block(&mut shape, &piece);
    }
    shape
}

fn add_block(shape: &mut Shape, piece: &Solid) {
    let SolidKind::Debris { seed } = piece.kind else {
        return;
    };
    let mut random = SimRng::new(seed);
    let half = extent(piece);
    let turn = Quat::from_rotation_y(piece.yaw);
    let mut corner = |x: f32, z: f32, top: bool| {
        let high = if top {
            piece.top - random.range(0.0, 0.9)
        } else {
            1.0
        };
        let wide = if top { random.range(0.75, 1.0) } else { 1.0 };
        let flat = turn * Vec3::new(x * half.x * wide, 0.0, z * half.y * wide);
        Vec3::new(piece.center.x, high, piece.center.y) + flat
    };
    let ring = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let low = ring.map(|(x, z)| corner(x, z, false));
    let high = ring.map(|(x, z)| corner(x, z, true));
    let middle = (low.iter().chain(&high)).sum::<Vec3>() / 8.0;
    for i in 0..4 {
        let j = (i + 1) % 4;
        let out = (low[i] + low[j]) / 2.0 - middle;
        shape.face_towards(&[low[i], low[j], high[j]], out, Vec3::new(0.3, 1.0, 0.3));
        shape.face_towards(&[low[i], high[j], high[i]], out, Vec3::new(0.3, 1.0, 0.3));
        // Steel bars come out of it.
        let bar = high[i] + (high[i] - middle).with_y(0.6).normalize_or(Vec3::Y) * 1.1;
        shape.tube(4, &[(high[i] - Vec3::Y * 0.3, 0.035), (bar, 0.03)]);
    }
    shape.face_towards(&[high[0], high[1], high[2]], Vec3::Y, Vec3::X);
    shape.face_towards(&[high[0], high[2], high[3]], Vec3::Y, Vec3::X);
}

/// The bay of the camera and of the interface loses what the simulation has lost.
fn settle(view: Res<View>, mut obstacles: ResMut<Obstacles>, mut wreck: ResMut<Wreck>) {
    for (index, building) in view.current.havoc.buildings.iter().enumerate() {
        if building.phase == Phase::Ruin && !wreck.settled[index] {
            wreck.settled[index] = true;
            building.settle(&mut obstacles.0);
        }
    }
}

/// How far the fall has gone, 0 to 1.
fn fallen(building: &Building, config: &SimConfig, tick: f64) -> f32 {
    match building.phase {
        Phase::Falling => (since(building, tick) / config.havoc.fall_seconds).clamp(0.0, 1.0),
        Phase::Ruin => 1.0,
        _ => 0.0,
    }
}

/// Place of the top, which tips over the street, or of what stands under it, which sinks.
fn part_pose(building: &Building, solid: &Solid, crown: bool, t: f32) -> Transform {
    let floors = havoc::floors(solid);
    let (torn, standing) = havoc::shares(floors);
    let body = (floors - torn) as f32 * havoc::FLOOR;
    let left = (standing as f32 * havoc::FLOOR).min(body);
    let ground = Vec3::new(solid.center.x, sim::bay::STREET + 0.16, solid.center.y);
    let towards = Vec3::new(building.towards.x, 0.0, building.towards.y);
    let axis = Vec3::Y.cross(towards);
    let sink = (body - left) * smooth((t - 0.12) / 0.8);
    let shiver = 0.12 * (t * 130.0).sin() * smooth(t * 8.0) * (1.0 - smooth((t - 0.7) * 4.0));
    if !crown {
        let lean = -0.05 * smooth((t - 0.1) / 0.6);
        return Transform::from_translation(ground - Vec3::Y * sink + axis * shiver)
            .with_rotation(Quat::from_axis_angle(axis, lean));
    }
    // Around the lower edge of the top, on the side of the street.
    let u = (t / havoc::IMPACT).min(1.0);
    let depth = extent(solid).dot(building.towards.abs());
    let edge = towards * depth;
    let height = (body - sink * 0.6) * (1.0 - u.powf(2.4)) + 0.3;
    let turn = Quat::from_axis_angle(axis, FRAC_PI_2 * u.powf(1.7));
    let pivot = ground + edge + towards * (1.2 * u * u) + Vec3::Y * height;
    // Then it goes to pieces, under the dust.
    let crushed = smooth((t - havoc::IMPACT) / 0.36);
    let at = pivot - turn * edge - Vec3::Y * (crushed * (2.0 * depth + 2.0)) + axis * shiver;
    Transform::from_translation(at).with_rotation(turn)
}

#[allow(clippy::type_complexity)]
fn fall(
    fixed: Res<Time<Fixed>>,
    view: Res<View>,
    config: Res<Config>,
    obstacles: Res<Obstacles>,
    style: Res<InkStyle>,
    mut parts: Query<(&Part, &mut Transform, &mut Visibility), Without<Rubble>>,
    mut rubbles: Query<(&Rubble, &mut Transform), Without<Part>>,
) {
    // A drawing at a time, like the creature.
    let hold = f64::from((TICK_RATE as f32 / style.drawing_rate.max(1.0)).max(1.0) / 2.0);
    let tick = (now(&view, &fixed) / hold).floor() * hold;
    let buildings = &view.current.havoc.buildings;
    for (part, mut transform, mut visibility) in &mut parts {
        let building = &buildings[part.building];
        let t = fallen(building, &config.sim, tick);
        let Some(solid) = obstacles.0.solids.get(usize::from(building.solid)) else {
            continue;
        };
        transform.set_if_neq(part_pose(building, solid, part.crown, t));
        if part.crown && t > havoc::IMPACT + 0.36 {
            visibility.set_if_neq(Visibility::Hidden);
        }
    }
    for (rubble, mut transform) in &mut rubbles {
        let t = fallen(&buildings[rubble.building], &config.sim, tick);
        let out = smooth((t - havoc::IMPACT) / 0.3).max(0.01);
        // Comes out of the ground.
        transform.set_if_neq(Transform::from_xyz(0.0, 3.5 * (out - 1.0), 0.0));
    }
}

/// Stones of the hide, or pieces of old wrecks.
fn stone(chunk: &Chunk) -> Shape {
    let mut random = SimRng::new(u64::from(chunk.seed));
    let mut shape = Shape::default();
    let r = chunk.radius;
    if chunk.floats() {
        // Piece of a hull: planks on ribs.
        for i in 0..7 {
            let z = (i as f32 / 6.0 - 0.5) * 1.7 * r;
            let long = r * random.range(1.1, 1.9);
            shape.block(
                Vec3::new(-long * random.range(0.6, 1.0), -0.12 * r, z),
                Vec3::new(long * 1.7, 0.22 * r, 0.25 * r),
            );
        }
        for x in [-0.6, 0.1, 0.7] {
            shape.block(
                Vec3::new(x * r, 0.1 * r, -0.95 * r),
                Vec3::new(0.16 * r, 0.3 * r, 1.9 * r),
            );
        }
        shape.tube(
            6,
            &[
                (Vec3::new(0.2 * r, 0.0, 0.1 * r), 0.1 * r),
                (Vec3::new(0.6 * r, 1.6 * r, 0.3 * r), 0.06 * r),
            ],
        );
        return shape;
    }
    for _ in 0..4 {
        let at = Vec3::new(random.range(-0.4, 0.4), -0.9, random.range(-0.4, 0.4)) * r;
        shape.column(
            at,
            6,
            (r * 0.5, r * 0.55),
            r * random.range(1.3, 2.0),
            Vec2::new(random.range(-0.4, 0.4), random.range(-0.4, 0.4)),
            random.range(0.0, 1.0),
        );
    }
    shape
}

fn throw(
    mut commands: Commands,
    fixed: Res<Time<Fixed>>,
    view: Res<View>,
    paints: Res<Paints>,
    mut wreck: ResMut<Wreck>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut stones: Query<(Entity, &Stone, &mut Transform)>,
) {
    let tick = now(&view, &fixed);
    let sea = view.sea(fixed.overstep_fraction());
    let chunks = &view.current.havoc.chunks;
    let key = |chunk: &Chunk| (chunk.start_tick, chunk.seed);
    for (entity, stone, mut transform) in &mut stones {
        let Some(chunk) = chunks.iter().find(|chunk| key(chunk) == stone.key) else {
            commands.entity(entity).despawn();
            continue;
        };
        let mut at = chunk.at(tick);
        let spin = (chunk.seed % 7) as f32 * 0.4 + 1.5;
        let flown = (tick.min(chunk.end_tick as f64) - chunk.start_tick as f64) as f32;
        let axis = Vec3::new(1.0, 0.3, (chunk.seed % 5) as f32 * 0.4 - 0.8).normalize();
        let mut turn = Quat::from_axis_angle(axis, spin * flown * TICK_SECONDS);
        if tick > chunk.end_tick as f64 {
            // Floats, then goes down.
            let float = (tick - chunk.end_tick as f64) as f32 * TICK_SECONDS;
            let left = (chunk.until_tick as f64 - tick) as f32 * TICK_SECONDS;
            let dive = 3.0 * (-float * 1.6).exp() * (float * 3.0).cos();
            let sinking = 4.0 * (1.0 - smooth(left / 3.0));
            at.y = sea.height(at.xz()) + 0.2 - dive - sinking;
            let flat = Quat::from_rotation_y(spin * 9.0)
                * Quat::from_rotation_x(0.12 * (float * 0.9 + spin).sin())
                * Quat::from_rotation_z(0.10 * (float * 0.7).sin());
            turn = turn.slerp(flat, smooth(float / 1.2));
        }
        *transform = Transform::from_translation(at).with_rotation(turn);
    }
    for chunk in chunks {
        if stones.iter().any(|(_, stone, _)| stone.key == key(chunk)) {
            continue;
        }
        wreck.pieces += 1;
        commands.spawn((
            Stone { key: key(chunk) },
            Mesh3d(meshes.add(stone(chunk).mesh())),
            MeshMaterial3d(if chunk.floats() {
                paints.medium.clone()
            } else {
                paints.dark.clone()
            }),
            MeshTag::new(PIECES + wreck.pieces),
            Transform::from_translation(chunk.at(tick)),
        ));
    }
}

/// Dust and fire of each blow.
#[allow(clippy::too_many_arguments)]
fn burst(
    mut commands: Commands,
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    view: Res<View>,
    config: Res<Config>,
    obstacles: Res<Obstacles>,
    paints: Res<Paints>,
    camera: Query<&Transform, With<Camera3d>>,
    mut events: MessageReader<Happened>,
    mut wreck: ResMut<Wreck>,
) {
    let wreck = &mut *wreck;
    let eye = camera.single().map_or(Vec3::ZERO, |at| at.translation);
    let sea = view.sea(fixed.overstep_fraction());
    let around = |random: &mut SimRng| Vec2::from_angle(random.range(0.0, TAU));
    for Happened(event) in events.read() {
        match event {
            SimEvent::Crashed { at, afloat: false } => {
                let cloud = wreck.cloud();
                for i in 0..9 {
                    let out = around(&mut wreck.random);
                    let speed = wreck.random.range(1.5, 6.0);
                    let up = wreck.random.range(1.0, 5.0);
                    let smoke = if i == 0 { Smoke::Fire } else { Smoke::Dust };
                    let life = if i == 0 { 0.3 } else { 1.9 };
                    let velocity = Vec3::new(out.x * speed, up, out.y * speed);
                    wreck.puff(
                        &mut commands,
                        &paints,
                        cloud,
                        smoke,
                        *at + Vec3::Y * 0.5,
                        velocity,
                        1.9,
                        life,
                    );
                }
            }
            SimEvent::Cracked(solid) | SimEvent::Toppled(solid) => {
                let Some(solid) = obstacles.0.solids.get(usize::from(*solid)) else {
                    continue;
                };
                // Where the light went through, then along the break.
                let half = extent(solid);
                let floors = havoc::floors(solid);
                let body = (floors - havoc::shares(floors).0) as f32 * havoc::FLOOR;
                let toppled = matches!(event, SimEvent::Toppled(_));
                let cloud = wreck.cloud();
                for i in 0..14 {
                    let out = around(&mut wreck.random);
                    let edge = solid.center + out / (out.abs() / half).max_element();
                    let height = if toppled {
                        body
                    } else {
                        wreck.random.range(1.0, solid.top)
                    };
                    let at = Vec3::new(edge.x, 2.2 + height, edge.y);
                    let smoke = if !toppled && i < 4 {
                        Smoke::Fire
                    } else {
                        Smoke::Dust
                    };
                    let life = if smoke == Smoke::Fire { 0.4 } else { 2.2 };
                    let velocity = Vec3::new(out.x * 5.0, 0.5, out.y * 5.0);
                    wreck.puff(
                        &mut commands,
                        &paints,
                        cloud,
                        smoke,
                        at,
                        velocity,
                        2.6,
                        life,
                    );
                }
            }
            SimEvent::Crumbled { solid, at } => {
                let Some(building) =
                    (view.current.havoc.buildings.iter()).find(|building| building.solid == *solid)
                else {
                    continue;
                };
                let Some(body) = obstacles.0.solids.get(usize::from(*solid)) else {
                    continue;
                };
                let zone = building.zone(body);
                let cloud = wreck.cloud();
                // Low and wide: the street fills with dust.
                for i in 0..34 {
                    let spot =
                        Vec2::new(wreck.random.range(-1.0, 1.0), wreck.random.range(-1.0, 1.0));
                    let ground = zone.center + zone.half * spot;
                    let out = (ground - body.center).normalize_or(building.towards);
                    let speed = wreck.random.range(1.0, 8.5);
                    let up = wreck.random.range(0.3, 4.5);
                    let height = wreck.random.range(0.0, 5.0);
                    let size = if i % 3 == 0 { 7.0 } else { 4.2 };
                    wreck.puff(
                        &mut commands,
                        &paints,
                        cloud,
                        Smoke::Dust,
                        Vec3::new(ground.x, at.y + height, ground.y),
                        Vec3::new(out.x * speed, up, out.y * speed),
                        size,
                        4.6,
                    );
                }
            }
            _ => {}
        }
    }

    // What burns while the light goes by, and what comes from under a wall that sinks.
    wreck.until_puff -= time.delta_secs();
    if wreck.until_puff > 0.0 {
        return;
    }
    wreck.until_puff = 0.045;
    let tick = now(&view, &fixed);
    if let Some(creature) = &view.current.creature {
        for rake in &creature.rakes {
            let Some(at) = rake.at(tick) else { continue };
            let wet = obstacles.0.is_water(at, 0.0);
            let ground = if wet {
                sea.height(at)
            } else {
                obstacles.0.ground(at, 4.0, 0.0)
            };
            let at = Vec3::new(at.x, ground, at.y);
            let cloud = CLOUDS + (rake.start_tick % 4000) as u32;
            let near = (1.0 + at.distance(eye) / 160.0).min(2.4);
            let velocity = Vec3::new(0.0, wreck.random.range(9.0, 19.0), 0.0);
            let smoke = if wet { Smoke::Dust } else { Smoke::Dark };
            wreck.puff(
                &mut commands,
                &paints,
                cloud,
                smoke,
                at,
                velocity,
                3.2 * near,
                2.3,
            );
            let flash = Vec3::Y * 4.0;
            wreck.puff(
                &mut commands,
                &paints,
                cloud + 1,
                Smoke::Fire,
                at,
                flash,
                3.4,
                0.45,
            );
        }
    }
    for building in &view.current.havoc.buildings {
        let t = fallen(building, &config.sim, tick);
        if !(0.08..0.95).contains(&t) {
            continue;
        }
        let Some(solid) = obstacles.0.solids.get(usize::from(building.solid)) else {
            continue;
        };
        let out = around(&mut wreck.random);
        let edge = solid.center + out / (out.abs() / extent(solid)).max_element();
        let at = Vec3::new(edge.x, 2.5, edge.y);
        let velocity = Vec3::new(out.x * 5.5, wreck.random.range(0.5, 3.0), out.y * 5.5);
        let cloud = CLOUDS + 5000 + u32::from(building.solid);
        wreck.puff(
            &mut commands,
            &paints,
            cloud,
            Smoke::Dust,
            at,
            velocity,
            4.4,
            3.2,
        );
    }
}

/// A cry breaks windows, one street after the other: glass falls, and behind it there is only
/// darkness.
#[allow(clippy::too_many_arguments)]
fn break_glass(
    mut commands: Commands,
    time: Res<Time>,
    view: Res<View>,
    obstacles: Res<Obstacles>,
    paints: Res<Paints>,
    mut events: MessageReader<Happened>,
    mut wreck: ResMut<Wreck>,
    panes: Query<(Entity, &Whole), With<Panes>>,
    mut sheets: Query<(&mut Shards, &Mesh3d, &mut Visibility)>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Ok((mut shards, mesh, mut visibility)) = sheets.single_mut() else {
        return;
    };
    let dt = time.delta_secs();
    for Happened(event) in events.read() {
        let SimEvent::CriedOut(from) = event else {
            continue;
        };
        if view.current.act.act < Act::Devastation {
            continue;
        }
        for (_, Whole(solid)) in &panes {
            let Some(place) = obstacles.0.solids.get(usize::from(*solid)) else {
                continue;
            };
            let distance = place.center.distance(from.xz());
            if distance < GLASS_REACH {
                // After the mouth has opened, as fast as sound.
                wreck.glass.push((GLASS_DELAY + distance / 343.0, *solid));
            }
        }
    }
    let mut broken = Vec::new();
    wreck.glass.retain_mut(|(left, solid)| {
        *left -= dt;
        if *left <= 0.0 {
            broken.push(*solid);
        }
        *left > 0.0
    });
    for solid in broken {
        for (entity, Whole(number)) in &panes {
            if *number == solid {
                (commands.entity(entity))
                    .remove::<Panes>()
                    .insert(MeshMaterial3d(paints.black.clone()));
            }
        }
        let Some(place) = obstacles.0.solids.get(usize::from(solid)) else {
            continue;
        };
        let half = extent(place);
        for _ in 0..44 {
            if shards.0.len() >= MAX_SHARDS {
                break;
            }
            let random = &mut wreck.random;
            let out = Vec2::from_angle(random.range(0.0, TAU));
            let edge = place.center + out / (out.abs() / (half + 0.3)).max_element();
            let height = random.range(4.0, place.top.max(5.0));
            let speed = random.range(2.0, 7.0);
            shards.0.push((
                Vec3::new(edge.x, height, edge.y),
                Vec3::new(out.x * speed, random.range(0.0, 3.0), out.y * speed),
                random.range(0.10, 0.30),
            ));
        }
    }
    let mut shape = Shape::default();
    shards.0.retain_mut(|(at, velocity, size)| {
        velocity.y -= 9.81 * dt;
        *at += *velocity * dt;
        let tip = velocity.normalize_or(Vec3::Y) * *size * 1.8;
        let side = velocity.any_orthonormal_vector() * *size;
        shape.leaf(&[*at + tip, *at + side, *at - tip], Vec3::Y);
        at.y > 2.0
    });
    redraw(shape, mesh, &mut visibility, &mut meshes);
}

/// Dark smoke above the closest ruins.
fn smoulder(
    mut commands: Commands,
    time: Res<Time>,
    view: Res<View>,
    obstacles: Res<Obstacles>,
    paints: Res<Paints>,
    camera: Query<&Transform, With<Camera3d>>,
    mut wreck: ResMut<Wreck>,
) {
    const COLUMNS: usize = 5;
    wreck.until_smoke -= time.delta_secs();
    if wreck.until_smoke > 0.0 {
        return;
    }
    wreck.until_smoke = 0.55;
    let eye = camera.single().map_or(Vec2::ZERO, |at| at.translation.xz());
    let mut ruins: Vec<_> = (view.current.havoc.buildings.iter())
        .filter(|building| building.phase == Phase::Ruin)
        .filter_map(|building| obstacles.0.solids.get(usize::from(building.solid)))
        .map(|solid| (solid.center, solid.top))
        .collect();
    ruins.sort_by(|a, b| a.0.distance(eye).total_cmp(&b.0.distance(eye)));
    for (at, top) in ruins.into_iter().take(COLUMNS) {
        let cloud = CLOUDS + 6000 + (at.x * 3.0 + at.y * 5.0) as i32 as u32 % 900;
        let aside = Vec2::from_angle(wreck.random.range(0.0, TAU)) * 2.0;
        let from = Vec3::new(at.x + aside.x, top, at.y + aside.y);
        let wind = Vec3::new(2.2, wreck.random.range(4.5, 6.0), 1.4);
        wreck.puff(
            &mut commands,
            &paints,
            cloud,
            Smoke::Dark,
            from,
            wind,
            4.2,
            6.5,
        );
    }
}

/// Puffs swell, slow down, then shrink to nothing: no transparency.
fn drift(
    mut commands: Commands,
    time: Res<Time>,
    camera: Query<&Transform, (With<Camera3d>, Without<Puff>)>,
    mut puffs: Query<(Entity, &mut Puff, &mut Transform)>,
) {
    let eye = camera.single().map_or(Vec3::INFINITY, |at| at.translation);
    let dt = time.delta_secs();
    let spare = puffs.iter().count().saturating_sub(MAX_PUFFS);
    for (index, (entity, mut puff, mut transform)) in puffs.iter_mut().enumerate() {
        puff.age += dt;
        let t = puff.age / puff.life;
        if t >= 1.0 || index < spare {
            commands.entity(entity).despawn();
            continue;
        }
        let slow = (-1.1 * dt).exp();
        puff.velocity.x *= slow;
        puff.velocity.z *= slow;
        puff.velocity.y = 0.9 + (puff.velocity.y - 0.9) * slow;
        transform.translation += puff.velocity * dt;
        let (small, large) = puff.size;
        let grown = small + (large - small) * (1.0 - (1.0 - t.min(0.5) * 2.0).powi(3));
        let size = grown * (1.0 - smooth((t - 0.55) / 0.45)).max(0.0);
        // Never over the eye.
        let room = (transform.translation.distance(eye) - 2.5).max(0.0) * 0.6;
        transform.scale = Vec3::splat(size.min(room));
    }
}

/// Ink lines that run up the walls, longer and longer, until everything gives way.
fn crack(
    fixed: Res<Time<Fixed>>,
    view: Res<View>,
    config: Res<Config>,
    obstacles: Res<Obstacles>,
    mut sheets: Query<(&Mesh3d, &mut Visibility), With<Cracks>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    const LINES: u32 = 5;
    const STEPS: u32 = 16;
    let Ok((mesh, mut visibility)) = sheets.single_mut() else {
        return;
    };
    let tick = now(&view, &fixed);
    let mut shape = Shape::default();
    for building in &view.current.havoc.buildings {
        if building.phase != Phase::Cracked {
            continue;
        }
        let Some(solid) = obstacles.0.solids.get(usize::from(building.solid)) else {
            continue;
        };
        let progress = since(building, tick) / config.sim.havoc.crack_seconds;
        let grown = (0.35 + 0.65 * progress).min(1.0) * STEPS as f32;
        let half = extent(solid);
        let floors = havoc::floors(solid);
        let body = (floors - havoc::shares(floors).0) as f32 * havoc::FLOOR;
        for side in 0..4 {
            let turn = Quat::from_rotation_y(side as f32 * FRAC_PI_2);
            let (long, deep) = if side % 2 == 0 {
                (half.x, half.y)
            } else {
                (half.y, half.x)
            };
            for line in 0..LINES {
                let seed = u64::from(building.solid) * 64 + u64::from(side * LINES + line);
                let mut random = SimRng::new(seed);
                // Most follow the break, under the top.
                let mut at = if line < 3 {
                    Vec2::new(random.range(-0.9, 0.2) * long, body)
                } else {
                    Vec2::new(random.range(-0.8, 0.8) * long, 0.5)
                };
                let run = if line < 3 {
                    Vec2::new(2.0 * long / STEPS as f32, 0.0)
                } else {
                    Vec2::new(0.0, body / STEPS as f32)
                };
                for step in 0..STEPS {
                    if step as f32 > grown {
                        break;
                    }
                    let zigzag = Vec2::new(random.range(-1.0, 1.0), random.range(-1.0, 1.0));
                    let next = at + run + zigzag * 1.1;
                    let next = Vec2::new(next.x.clamp(-long, long), next.y.max(0.0));
                    let wide = 0.10 + 0.30 * progress * random.range(0.3, 1.0);
                    let across = (next - at).perp().normalize_or(Vec2::X) * wide;
                    let on = |p: Vec2| {
                        Vec3::new(solid.center.x, sim::bay::STREET + 0.16, solid.center.y)
                            + turn * Vec3::new(p.x, p.y, deep + 0.06)
                    };
                    let corners = [on(at), on(next + across), on(next), on(at - across)];
                    shape.face_towards(&corners, turn * Vec3::Z, Vec3::Y);
                    at = next;
                }
            }
        }
    }
    redraw(shape, mesh, &mut visibility, &mut meshes);
}

/// Surface of the street or of the sea, a little above it.
struct Surface<'a> {
    obstacles: &'a Obstacles,
    sea: sim::SeaFrame,
}

impl Surface<'_> {
    fn on(&self, at: Vec2, above: f32) -> Vec3 {
        let ground = self.obstacles.0.ground(at, 3.2, 0.0);
        let height = ground.max(self.sea.height(at));
        Vec3::new(at.x, height + above, at.y)
    }
}

fn add_strip(shape: &mut Shape, points: &[Vec3], width: impl Fn(usize) -> f32) {
    for (i, pair) in points.windows(2).enumerate() {
        // From the edge of a pier to the water: nothing hangs in between.
        if (pair[1].y - pair[0].y).abs() > 0.9 {
            continue;
        }
        let side = (pair[1] - pair[0]).xz().perp().normalize_or(Vec2::X);
        let side = Vec3::new(side.x, 0.0, side.y);
        let (a, b) = (side * width(i), side * width(i + 1));
        shape.face_towards(
            &[pair[0] - a, pair[0] + a, pair[1] + b, pair[1] - b],
            Vec3::Y,
            side,
        );
    }
}

/// What is about to happen is written on the ground.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn warn(
    fixed: Res<Time<Fixed>>,
    view: Res<View>,
    config: Res<Config>,
    obstacles: Res<Obstacles>,
    mut wreck: ResMut<Wreck>,
    mut shadows: Query<(&Mesh3d, &mut Visibility), (With<Shadows>, Without<Sparks>)>,
    mut sparks: Query<(&Mesh3d, &mut Visibility), (With<Sparks>, Without<Shadows>)>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    const PARTS: usize = 26;
    let (Ok((dark_mesh, mut dark_seen)), Ok((lit_mesh, mut lit_seen))) =
        (shadows.single_mut(), sparks.single_mut())
    else {
        return;
    };
    let tick = now(&view, &fixed);
    let surface = Surface {
        obstacles: &obstacles,
        sea: view.sea(fixed.overstep_fraction()),
    };
    let (mut dark, mut lit) = (Shape::default(), Shape::default());
    let rules = &config.sim.havoc;
    let flicker = (tick / 5.0) as u64;

    let rakes = (view.current.creature.as_ref()).map_or(&[][..], |creature| &creature.rakes);
    for rake in rakes {
        let points: Vec<Vec3> = (0..=PARTS)
            .map(|i| surface.on(rake.from.lerp(rake.to, i as f32 / PARTS as f32), 0.16))
            .collect();
        let left = (rake.start_tick as f64 - tick) as f32 * TICK_SECONDS;
        if left > 0.0 {
            // Runs along its whole length first, then swells until it burns.
            let shown = (1.0 - left / rules.warning).clamp(0.0, 1.0);
            let count = ((shown * 4.0).min(1.0) * PARTS as f32) as usize + 1;
            let wide = 0.22 + 0.75 * shown * shown;
            let mut random = SimRng::new(flicker * 7 + rake.start_tick);
            let ragged: Vec<f32> = (0..=PARTS).map(|_| random.range(0.55, 1.2)).collect();
            let points = &points[..count.clamp(2, PARTS + 1)];
            add_strip(&mut dark, points, |i| wide * ragged[i] + 0.30);
            let above: Vec<Vec3> = points.iter().map(|at| *at + Vec3::Y * 0.1).collect();
            add_strip(&mut lit, &above, |i| wide * ragged[i] * 0.55);
        } else if !wreck
            .scars
            .iter()
            .any(|scar| scar.ticks.0 == rake.start_tick && scar.points[0].distance(points[0]) < 4.0)
        {
            if wreck.scars.len() >= MAX_SCARS {
                wreck.scars.remove(0);
            }
            let (middle, wet) = (rake.from.lerp(rake.to, 0.5), |at| {
                obstacles.0.is_water(at, 0.0)
            });
            // The sea heals.
            if !(wet(middle) && wet(rake.from) && wet(rake.to)) {
                wreck.scars.push(Scar {
                    points,
                    ticks: (rake.start_tick, rake.end_tick),
                });
            }
        }
    }
    (wreck.scars).retain(|scar| (tick - scar.ticks.1 as f64) as f32 * TICK_SECONDS < SCAR);
    for scar in &wreck.scars {
        let (from, to) = scar.ticks;
        let done = ((tick - from as f64) / (to - from).max(1) as f64).clamp(0.0, 1.0) as f32;
        // Ash is blown away.
        let age = (tick - to as f64) as f32 * TICK_SECONDS;
        let left = 1.0 - smooth((age - SCAR * 0.6) / (SCAR * 0.4));
        let count = (done * PARTS as f32) as usize + 1;
        let dry: Vec<Vec3> = (scar.points[..count.min(PARTS + 1)].iter())
            .filter(|at| at.y > 0.9)
            .copied()
            .collect();
        add_strip(&mut dark, &dry, |i| {
            let end = (i as f32 * (PARTS - i.min(PARTS)) as f32 * 0.1).min(1.0);
            end * left * (0.42 + 0.3 * ((i as f32 * 2.7 + from as f32).sin()))
        });
    }

    for chunk in &view.current.havoc.chunks {
        let left = (chunk.end_tick as f64 - tick) as f32;
        if left < 0.0 {
            continue;
        }
        let shown = 1.0 - left / (chunk.end_tick - chunk.start_tick).max(1) as f32;
        let mut random = SimRng::new(u64::from(chunk.seed) + flicker / 2);
        let radius = chunk.radius * (0.25 + 0.95 * shown);
        let rim: Vec<Vec3> = (0..14)
            .map(|i| {
                let out = Vec2::from_angle(TAU * i as f32 / 14.0);
                surface.on(
                    chunk.to.xz() + out * radius * random.range(0.82, 1.12),
                    0.18,
                )
            })
            .collect();
        let middle = surface.on(chunk.to.xz(), 0.18);
        for i in 0..14 {
            dark.face_towards(&[middle, rim[i], rim[(i + 1) % 14]], Vec3::Y, Vec3::X);
        }
    }

    // The shadow of a wall, hatched: closer and closer strokes, then night.
    for building in &view.current.havoc.buildings {
        let since = since(building, tick);
        let impact = rules.fall_seconds * havoc::IMPACT;
        let left = match building.phase {
            Phase::Cracked => rules.crack_seconds - since + impact,
            Phase::Falling => impact - since,
            _ => continue,
        };
        let Some(solid) = obstacles.0.solids.get(usize::from(building.solid)) else {
            continue;
        };
        let shown = (1.0 - left / (rules.crack_seconds + impact)).clamp(0.0, 1.0);
        if left < 0.0 {
            continue;
        }
        let zone = building.zone(solid);
        let along = building.towards;
        let aside = along.perp();
        let (deep, wide) = (zone.half.dot(along.abs()), zone.half.dot(aside.abs()));
        const STROKES: usize = 13;
        for i in 0..STROKES {
            let mut random = SimRng::new(i as u64 + u64::from(building.solid) * 50);
            let x = ((i as f32 + 0.5) / STROKES as f32 * 2.0 - 1.0) * wide;
            let reach = deep * 2.0 * (0.25 + 0.75 * smooth(shown * 1.5)) * random.range(0.85, 1.0);
            let points: Vec<Vec3> = (0..=5)
                .map(|step| {
                    let way = reach * step as f32 / 5.0 - deep;
                    surface.on(zone.center + aside * x + along * way, 0.14)
                })
                .collect();
            let full = wide / STROKES as f32 * 1.02;
            add_strip(&mut dark, &points, |step| {
                full * (0.12 + 0.9 * shown.powi(2)) * if step == 5 { 0.2 } else { 1.0 }
            });
        }
    }
    redraw(dark, dark_mesh, &mut dark_seen, &mut meshes);
    redraw(lit, lit_mesh, &mut lit_seen, &mut meshes);
}

/// Seconds since a tower of the horizon began to fall.
fn tower_fall(now: &Snapshot, tick: f64, number: u32) -> Option<f32> {
    let drop = now.story.drop_tick?;
    // In disorder, from the first lances on.
    let rank = number * 17 % 39;
    if rank >= TOWERS.2 {
        return None;
    }
    let since = (tick - drop as f64) as f32 * TICK_SECONDS;
    let start = 9.0 + rank as f32 * TOWERS.0;
    (since > start).then_some(since - start)
}

/// The city behind falls too, slowly, far away.
#[allow(clippy::too_many_arguments)]
fn topple(
    mut commands: Commands,
    fixed: Res<Time<Fixed>>,
    time: Res<Time>,
    view: Res<View>,
    paints: Res<Paints>,
    mut wreck: ResMut<Wreck>,
    mut towers: Query<(&Tower, &mut Transform)>,
    mut until: Local<f32>,
) {
    if view.current.story.drop_tick.is_none() {
        return;
    }
    let tick = now(&view, &fixed);
    *until -= time.delta_secs();
    let puffs = *until <= 0.0;
    if puffs {
        *until = 0.22;
    }
    for (tower, mut transform) in &mut towers {
        let Some(since) = tower_fall(&view.current, tick, tower.number) else {
            continue;
        };
        let t = (since / TOWERS.1).min(1.0);
        let side = if tower.number.is_multiple_of(2) {
            1.0
        } else {
            -1.0
        };
        let mut pose = tower.rest;
        pose.rotation *= Quat::from_rotation_z(side * 0.16 * smooth(t * 1.2));
        pose.translation.y -= tower.height * 0.8 * t * t;
        transform.set_if_neq(pose);
        if puffs && t < 1.0 {
            let cloud = CLOUDS + 8000 + tower.number;
            let out = Vec2::from_angle(wreck.random.range(0.0, TAU));
            let foot = tower.rest.translation
                + Vec3::new(
                    out.x * 14.0,
                    wreck.random.range(4.0, 24.0),
                    out.y * 14.0 - 12.0,
                );
            let velocity = Vec3::new(out.x * 8.0, 5.0, out.y * 4.0);
            wreck.puff(
                &mut commands,
                &paints,
                cloud,
                Smoke::Dust,
                foot,
                velocity,
                15.0,
                6.0,
            );
        }
    }
}

/// When everything else goes dark, one light turns: that is where to go.
fn turn_beacon(
    fixed: Res<Time<Fixed>>,
    view: Res<View>,
    obstacles: Res<Obstacles>,
    camera: Query<&Transform, With<Camera3d>>,
    mut sheets: Query<(&Mesh3d, &mut Visibility), With<Beacon>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    const TURN: f32 = 7.0;
    const REACH: f32 = 150.0;
    let Ok((mesh, mut visibility)) = sheets.single_mut() else {
        return;
    };
    let mut shape = Shape::default();
    let tower = (obstacles.0.solids.iter()).find(|solid| solid.kind == SolidKind::Lighthouse);
    if view.current.act.act >= Act::Devastation
        && let Some(tower) = tower
    {
        let lamp = Vec3::new(tower.center.x, tower.top - 3.6, tower.center.y);
        let eye = camera.single().map_or(Vec3::ZERO, |at| at.translation);
        let angle = (now(&view, &fixed) / f64::from(TICK_RATE) / f64::from(TURN)).fract() as f32;
        let towards = (eye - lamp).normalize_or(Vec3::Z);
        let mut flare = 0.0f32;
        for half in [0.0, PI] {
            let out = Vec2::from_angle(angle * TAU + half);
            let out = Vec3::new(out.x, -0.015, out.y).normalize();
            flare = flare.max(smooth((out.dot(towards) - 0.93) / 0.07));
            shape.tube(
                8,
                &[
                    (lamp + out * 2.0, 0.4),
                    (lamp + out * REACH * 0.5, 1.1),
                    (lamp + out * REACH, 0.05),
                ],
            );
        }
        let far = (lamp.distance(eye) / 120.0).clamp(1.0, 4.0);
        shape.diamond(lamp, 1.7 + far * (0.4 + 0.9 * flare));
    }
    redraw(shape, mesh, &mut visibility, &mut meshes);
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::Bay;

    /// The top of a building ends in the street it falls on, at the moment the simulation says.
    #[test]
    fn the_top_lands_where_the_simulation_says() {
        let bay = Bay::new();
        for (index, solid) in bay.solids.iter().enumerate() {
            if havoc::floors(solid) == 0 {
                continue;
            }
            for towards in [Vec2::X, Vec2::NEG_Y] {
                let building = Building {
                    solid: index as u16,
                    phase: Phase::Falling,
                    since_tick: 0,
                    towards,
                };
                let zone = building.zone(solid);
                let (torn, _) = havoc::shares(havoc::floors(solid));
                let tall = torn as f32 * havoc::FLOOR;
                let pose = part_pose(&building, solid, true, havoc::IMPACT);
                let out = Vec3::new(towards.x, 0.0, towards.y) * extent(solid).dot(towards.abs());
                for height in [0.5, tall] {
                    let corner = pose.transform_point(out + Vec3::Y * height);
                    assert!(zone.contains(corner.xz(), 1.5), "{corner} {zone:?}");
                    assert!((corner.y - 2.4).abs() < 0.8, "{corner}");
                }
                let start = part_pose(&building, solid, true, 0.0);
                assert!(start.rotation.angle_between(Quat::IDENTITY) < 1e-3);
            }
        }
    }
}
