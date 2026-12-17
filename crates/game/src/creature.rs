//! THALGRUN: the model made by `tools/forge`, posed from the state of the simulation.
//!
//! Every bone is placed here, in world space: limbs reach for the feet of the simulation, the rest
//! breathes, sways and cries out. Like a drawing, it changes a few times per second only.

use std::f32::consts::{PI, TAU};

use bevy::{light::NotShadowCaster, mesh::MeshTag, prelude::*};
use render_ink::{InkMaterial, InkStrokes, InkStyle};
use sim::{
    Creature, Lance, Mood, Rake, STANCE, SeaFrame, SimEvent, SimRng, TICK_RATE, TICK_SECONDS,
};

use crate::{
    GameState,
    camera::CameraSystems,
    config::Config,
    rigged::{Models, Workshop},
    scene::{Obstacles, SceneSystems, Stage},
    shapes::{Shape, redraw},
    simulation::{Happened, View},
};

/// Outline tag of the whole body: its parts are told apart by their relief.
const TAG: u32 = 9001;
/// Hands, then feet: names of their bones.
const LIMBS: [[&str; 3]; 4] = [
    ["arm_l", "forearm_l", "hand_l"],
    ["arm_r", "forearm_r", "hand_r"],
    ["thigh_l", "shin_l", "foot_l"],
    ["thigh_r", "shin_r", "foot_r"],
];
/// Radius of the limbs at the surface of the sea, in metres.
const GIRTH: [f32; 4] = [21.0, 21.0, 11.0, 11.0];
/// When the cry bursts out and when it dies, in seconds. The sound follows the same times.
const BURST: (f32, f32) = (1.3, 6.2);
/// Speed of the tremor in the ground, in m/s.
const TREMOR_SPEED: f32 = 900.0;

/// Shakes the camera, in radians.
#[derive(Resource, Default)]
pub struct Tremor {
    /// Seconds before they arrive, and their strength.
    coming: Vec<(f32, f32)>,
    pub level: f32,
}

#[derive(Clone, Copy)]
enum Role {
    Root,
    Chest,
    Neck,
    Head,
    /// -1 left, 1 right.
    Jaw(f32),
    /// Base or tip of a horn, and the number of the horn.
    Horn(usize),
    /// Part of a filament: number of the horn, rank from the top.
    Lure(usize, f32),
    Limb(usize),
    /// Placed together with the top of the limb.
    Follower,
    Still,
}

struct Bone {
    entity: Entity,
    parent: Option<usize>,
    /// Joint in the bind pose, where no bone is turned.
    bind: Vec3,
    role: Role,
}

#[derive(Component)]
pub struct Rig {
    /// Parents come before their children.
    bones: Vec<Bone>,
    limbs: [[usize; 3]; 4],
    glow: Handle<InkMaterial>,
    /// Number of the drawing on screen.
    drawing: Option<u64>,
}

impl Rig {
    /// Bone of the trunk, where cables hold, and its joint in the bind pose.
    pub fn chest(&self) -> Option<(Entity, Vec3)> {
        (self.bones.iter())
            .find(|bone| matches!(bone.role, Role::Chest))
            .map(|bone| (bone.entity, bone.bind))
    }
}

#[derive(Component)]
pub struct Foam {
    /// Place, age, size.
    splashes: Vec<(Vec2, f32, f32)>,
    /// Seconds before the sea bursts again, while it rises.
    until_burst: f32,
    random: SimRng,
}

/// Lances of light, and the sparks at the tips of the horns.
#[derive(Component)]
pub struct Beams;

/// Once these have run, every bone is in place.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct CreatureSystems;

pub struct CreaturePlugin;

impl Plugin for CreaturePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Tremor>()
            .add_systems(
                Update,
                (assemble, pose, shoot, foam, blow_mist)
                    .chain()
                    .in_set(CreatureSystems)
                    .after(SceneSystems)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(
                Update,
                tremble
                    .before(CameraSystems)
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

pub fn spawn_foam(stage: &mut Stage, white: &Handle<InkMaterial>) {
    stage.sheet(white, None).insert(Foam {
        splashes: Vec::new(),
        until_burst: 0.0,
        random: SimRng::new(83),
    });
}

fn assemble(
    mut commands: Commands,
    view: Res<View>,
    models: Res<Models>,
    workshop: Workshop,
    strokes: Res<InkStrokes>,
    rigs: Query<(), With<Rig>>,
    mut materials: ResMut<Assets<InkMaterial>>,
) {
    if view.current.creature.is_none() || !rigs.is_empty() {
        return;
    }
    let mut paint = |brightness, hatch| materials.add(strokes.solid(brightness, hatch).looming());
    let hide = paint(0.24, 0.0);
    let basalt = paint(0.5, 0.7);
    let horn = paint(0.85, 0.6);
    let wreck = paint(0.75, 0.8);
    let glow = paint(1.0, 0.0);
    let joints = workshop.assemble(&mut commands, &models.creature, |name, part| {
        part.insert(MeshTag::new(TAG));
        if name == "glow" {
            part.insert(NotShadowCaster);
        }
        match name {
            "hide" => &hide,
            "basalt" => &basalt,
            "horn" => &horn,
            "glow" => &glow,
            _ => &wreck,
        }
        .clone()
    });
    let Some(joints) = joints else {
        return;
    };
    let mut limbs = [[0; 3]; 4];
    for (limb, names) in limbs.iter_mut().zip(LIMBS) {
        for (bone, name) in limb.iter_mut().zip(names) {
            let Some(found) = joints.iter().position(|joint| joint.name == name) else {
                error_once!("the creature has no bone named {name}");
                continue;
            };
            *bone = found;
        }
    }
    let bones = (joints.into_iter())
        .map(|joint| Bone {
            entity: joint.entity,
            parent: joint.parent,
            bind: joint.bind,
            role: role(&joint.name),
        })
        .collect();
    commands.spawn(Rig {
        bones,
        limbs,
        glow,
        drawing: None,
    });
}

fn role(name: &str) -> Role {
    if let Some(limb) = LIMBS.iter().position(|names| names[0] == name) {
        return Role::Limb(limb);
    }
    if LIMBS.iter().any(|names| names.contains(&name)) {
        return Role::Follower;
    }
    let number = |text: &str| text.parse::<usize>().unwrap_or(1);
    let mut words = name.split('_');
    match (words.next(), words.next(), words.next()) {
        (Some("root"), ..) => Role::Root,
        (Some("chest"), ..) => Role::Chest,
        (Some("neck"), ..) => Role::Neck,
        (Some("head"), ..) => Role::Head,
        (Some("jaw"), Some(side), _) => Role::Jaw(if side == "l" { -1.0 } else { 1.0 }),
        (Some("horn"), Some(n), _) => Role::Horn(number(n)),
        (Some("lure"), Some(n), Some(part)) => Role::Lure(number(n), number(part) as f32),
        _ => Role::Still,
    }
}

/// How far the crown is loaded: 0 at rest, 1 when the lances leave.
fn load(creature: &Creature, tick: f64) -> f32 {
    let aiming = (creature.rakes.iter())
        .map(|rake| charge(rake, tick))
        .fold(0.0, f32::max);
    aiming.max(volley(creature, tick))
}

/// Light gathered in the horn of a lance that comes down, 0 to 1 and back.
fn charge(rake: &Rake, tick: f64) -> f32 {
    let length = (rake.start_tick - rake.mark_tick).max(1) as f64;
    let rise = ((tick - rake.mark_tick as f64) / length).clamp(0.0, 1.0) as f32;
    let since = ((tick - rake.end_tick as f64) as f32 * TICK_SECONDS).max(0.0);
    smooth(rise) * (1.0 - since * 3.0).max(0.0)
}

fn volley(creature: &Creature, tick: f64) -> f32 {
    if creature.mood != Mood::Lancing {
        return 0.0;
    }
    let length = (creature.volley_tick - creature.since_tick).max(1) as f64;
    let rise = ((tick - creature.since_tick as f64) / length).clamp(0.0, 1.0) as f32;
    let left = (creature.until_tick as f64 - tick) as f32 * TICK_SECONDS;
    smooth(rise) * smooth((left / 0.8).clamp(0.0, 1.0))
}

/// Kick of the lance that has just left this horn, 1 to 0.
fn kick(creature: &Creature, horn: usize, tick: f64) -> f32 {
    (creature.lances.iter())
        .filter(|lance| usize::from(lance.horn) + 1 == horn)
        .map(|lance| (-5.0 * age(lance, tick)).exp())
        .fold(0.0, f32::max)
}

/// Seconds since a lance left.
fn age(lance: &Lance, tick: f64) -> f32 {
    (tick - lance.start_tick as f64).max(0.0) as f32 * TICK_SECONDS
}

/// 0 to 1 and back: how much of the cry is heard and seen.
fn cry(seconds: f32) -> f32 {
    let rise = ((seconds - BURST.0) / 0.5).clamp(0.0, 1.0);
    let fall = ((BURST.1 + 1.2 - seconds) / 1.6).clamp(0.0, 1.0);
    smooth(rise) * smooth(fall)
}

fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// Rotation that takes one pair of directions to another: no twist left to chance.
fn turn(from: (Vec3, Vec3), to: (Vec3, Vec3)) -> Quat {
    let frame = |(along, towards): (Vec3, Vec3)| {
        let x = along.normalize_or(Vec3::NEG_Y);
        let z = x
            .cross(towards)
            .try_normalize()
            .unwrap_or_else(|| x.any_orthonormal_vector());
        Quat::from_mat3(&Mat3::from_cols(x, z.cross(x), z))
    };
    frame(to) * frame(from).inverse()
}

struct Limb {
    upper: Quat,
    lower: Quat,
    elbow: Vec3,
    end: Vec3,
}

/// Bends a limb of two bones so that its end reaches a target, the joint staying on its side.
fn reach(root: Vec3, target: Vec3, bind: [Vec3; 3]) -> Limb {
    let (upper, lower) = (bind[1] - bind[0], bind[2] - bind[1]);
    let (a, b) = (upper.length(), lower.length());
    let aside = |line: Vec3| {
        let line = line.normalize_or(Vec3::NEG_Y);
        (upper - line * upper.dot(line)).normalize_or(Vec3::X)
    };
    let pole = aside(bind[2] - bind[0]);
    let d = target - root;
    let length = d.length().clamp((a - b).abs() + 0.5, (a + b) * 0.998);
    let line = d.normalize_or(Vec3::NEG_Y);
    let bend = (pole - line * pole.dot(line)).normalize_or(Vec3::X);
    let cos = ((a * a + length * length - b * b) / (2.0 * a * length)).clamp(-1.0, 1.0);
    let elbow = root + (line * cos + bend * (1.0 - cos * cos).sqrt()) * a;
    let end = root + line * length;
    Limb {
        upper: turn((upper, pole), (elbow - root, bend)),
        lower: turn((lower, pole), (end - elbow, bend)),
        elbow,
        end,
    }
}

/// Places every bone, in the space of the creature: feet at 0, looking towards -Z.
fn bones(rig: &Rig, creature: &Creature, tick: u64) -> Vec<(Quat, Vec3)> {
    let t = tick as f32 * TICK_SECONDS;
    let wave = |period: f32, phase: f32| (TAU * t / period + phase).sin();
    let since = (tick.saturating_sub(creature.since_tick)) as f32 * TICK_SECONDS;
    let crying = creature.mood == Mood::Crying;
    let cry = if crying { cry(since) } else { 0.0 };
    // Head down first, to fill its lungs.
    let inhale = if crying {
        smooth((since / 1.1).min(1.0)) * smooth(((BURST.0 + 0.4 - since) / 0.5).clamp(0.0, 1.0))
    } else {
        0.0
    };
    let breath = wave(8.0, 0.0);
    let now = tick as f64;
    // Bent under the weight of the sea, it unfolds as it comes out.
    let sunk = creature.sunk(now);
    let bow = smooth((sunk / 110.0).min(1.0));
    let load = load(creature, now);

    let back = Quat::from_rotation_y(-creature.yaw);
    let floor = creature.feet.iter().map(|foot| foot.to.y).sum::<f32>() / 4.0;
    let soles = creature.feet.map(|foot| {
        let at = foot.at(tick as f64);
        back * (at - Vec3::new(creature.position.x, floor, creature.position.y))
    });
    let raised: [f32; 4] = std::array::from_fn(|i| {
        let foot = &creature.feet[i];
        let ground = foot.from.lerp(foot.to, 0.5).y;
        ((soles[i].y + floor - ground) / 20.0).clamp(0.0, 1.0)
    });
    // The weight goes to the feet that stay on the ground.
    let mut lean = Vec3::ZERO;
    for (sole, rest) in soles.iter().zip(STANCE) {
        lean += Vec3::new(sole.x - rest.x, 0.0, sole.z - rest.y) * 0.09;
    }
    let shift = raised[0] - raised[1] + 0.5 * (raised[2] - raised[3]);
    lean.x += 6.0 * shift;
    lean.y = 0.9 * breath - 2.5 * (raised[0] + raised[1]) - 1.5 * inhale + 2.0 * cry;
    lean.z += 4.0 * inhale - 5.0 * cry;
    // Its whole height goes with the hand that rises, then falls with it.
    let rear = if creature.mood == Mood::Striking {
        smooth(((raised_height(&soles, floor, creature) - 14.0) / 34.0).clamp(0.0, 1.0))
    } else {
        0.0
    };
    lean.y += 7.0 * rear;
    lean.z += 8.0 * rear;
    let swing = (soles[0].z - soles[1].z) * 0.0035;
    // Against the cables: it throws its whole weight from one side to the other.
    let fight = creature.struggle;
    let pull = Vec2::new(wave(3.7, 0.0), wave(2.3, 1.1)) * fight;
    lean.x += 5.0 * pull.x;
    lean.z += 4.0 * pull.y;
    // Struck down: thrown back, then it folds.
    let fallen = if creature.mood == Mood::Sinking {
        smooth((since / 0.7).min(1.0))
    } else {
        0.0
    };
    let fold = fallen * smooth(((since - 1.2) / 4.0).clamp(0.0, 1.0));
    lean.z += 11.0 * fallen - 5.0 * fold;
    lean.y -= 13.0 * fold;

    let mut placed: Vec<(Quat, Vec3)> = vec![(Quat::IDENTITY, Vec3::ZERO); rig.bones.len()];
    for (index, bone) in rig.bones.iter().enumerate() {
        let (parent, at) = bone.parent.map_or((Quat::IDENTITY, bone.bind), |parent| {
            let (turn, from) = placed[parent];
            (turn, from + turn * (bone.bind - rig.bones[parent].bind))
        });
        placed[index] = match bone.role {
            Role::Root => (
                Quat::from_rotation_z(-0.03 * shift + 0.05 * pull.x - 0.12 * fold),
                at + lean,
            ),
            Role::Chest => {
                let pitch = 0.015 * breath - 0.05 * inhale + 0.05 * cry - 0.12 * bow
                    + 0.03 * load
                    + 0.14 * rear
                    + 0.06 * pull.y
                    + 0.20 * fallen
                    - 0.22 * fold;
                (
                    parent * Quat::from_euler(EulerRot::YXZ, swing + 0.10 * pull.x, pitch, 0.0),
                    at,
                )
            }
            Role::Neck => {
                let yaw = 0.16 * wave(23.0, 0.0) + 0.05 * wave(9.7, 1.0) - swing;
                let pitch =
                    0.04 * wave(8.0, -0.8) - 0.16 * inhale + 0.10 * cry - 0.28 * bow + 0.07 * load;
                let yaw = yaw * (1.0 - cry) * (1.0 - bow) * (1.0 - 0.8 * load) - 0.26 * pull.x;
                let pitch = pitch + 0.10 * pull.y + 0.22 * fallen - 0.4 * fold;
                (
                    parent * Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0),
                    at,
                )
            }
            Role::Head => {
                let pitch =
                    0.05 * wave(8.0, -1.4) - 0.2 * inhale + 0.06 * cry - 0.3 * bow - 0.05 * load;
                let shake = cry * 0.035 * wave(0.43, 0.0) + 0.14 * fight * wave(1.9, 0.6);
                let roll = 0.05 * wave(17.0, 2.0) + shake;
                (
                    parent * Quat::from_euler(EulerRot::YXZ, shake, pitch, roll),
                    at,
                )
            }
            Role::Jaw(side) => {
                let effort = fight * (0.5 + 0.5 * wave(2.3, 0.0));
                let open = 0.07
                    + 0.04 * breath.max(0.0)
                    + 0.5 * cry.max(fallen * (1.0 - 0.7 * fold))
                    + 0.22 * effort;
                (parent * Quat::from_rotation_y(-side * open), at)
            }
            Role::Horn(n) => {
                // Spreads like a hand.
                let out = (bone.bind - Vec3::new(0.0, 90.0, bone.bind.z)).normalize_or(Vec3::Y);
                let angle = 0.02 * wave(11.0, n as f32 * 1.3) - 0.06 * inhale + 0.13 * cry
                    - 0.10 * bow
                    + 0.11 * load
                    - 0.16 * kick(creature, n, now);
                (
                    parent * Quat::from_axis_angle(out.cross(Vec3::Z).normalize_or(Vec3::X), angle),
                    at,
                )
            }
            Role::Lure(n, part) => {
                // Hangs, whatever the head does; each part follows the one above.
                let phase = n as f32 * 2.1 - part * 0.8;
                let wide = (0.05 + 0.03 * part) * (1.0 + 3.0 * cry);
                let trail = creature.velocity.length() * 0.012 * part;
                let quick = if crying { 1.7 } else { 5.3 };
                let turn = Quat::from_euler(
                    EulerRot::XZY,
                    wide * wave(quick, phase) - trail,
                    wide * wave(quick * 1.37, phase * 1.7),
                    0.0,
                );
                (turn, at)
            }
            Role::Limb(limb) => {
                let [top, middle, end] = rig.limbs[limb];
                let bind = [top, middle, end].map(|i| rig.bones[i].bind);
                let posed = reach(at, soles[limb] + Vec3::Y * bind[2].y, bind);
                placed[middle] = (posed.lower, posed.elbow);
                // Hangs when it is raised.
                let droop = Quat::from_rotation_x(-0.75 * raised[limb]);
                placed[end] = (droop, posed.end);
                (posed.upper, at)
            }
            Role::Follower => placed[index],
            Role::Still => (parent, at),
        };
    }
    // Into the world.
    let turn = Quat::from_rotation_y(creature.yaw);
    let foot = Vec3::new(creature.position.x, floor - sunk, creature.position.y);
    for (rotation, at) in &mut placed {
        *rotation = turn * *rotation;
        *at = foot + turn * *at;
    }
    placed
}

/// Height of the hand that strikes, above the ground.
fn raised_height(soles: &[Vec3; 4], floor: f32, creature: &Creature) -> f32 {
    creature.striker.map_or(0.0, |hand| {
        let hand = usize::from(hand) % 4;
        soles[hand].y + floor - creature.feet[hand].to.y
    })
}

fn pose(
    view: Res<View>,
    style: Res<InkStyle>,
    mut rigs: Query<&mut Rig>,
    mut joints: Query<&mut Transform>,
    mut materials: ResMut<Assets<InkMaterial>>,
) {
    // Gone: it stays as it was, under the sea.
    let (Some(creature), Ok(mut rig)) = (&view.current.creature, rigs.single_mut()) else {
        return;
    };
    let tick = view.current.tick;
    let hold = if style.drawing_rate > 0.0 {
        (TICK_RATE as f32 / style.drawing_rate).max(1.0) as u64
    } else {
        1
    };
    if rig.drawing == Some(tick / hold) {
        return;
    }
    rig.drawing = Some(tick / hold);
    for (bone, (rotation, at)) in rig.bones.iter().zip(bones(&rig, creature, tick)) {
        if let Ok(mut transform) = joints.get_mut(bone.entity) {
            *transform = Transform::from_translation(at).with_rotation(rotation);
        }
    }
    let t = tick as f32 * TICK_SECONDS;
    let since = (tick.saturating_sub(creature.since_tick)) as f32 * TICK_SECONDS;
    // Follows the breath.
    let calm = 0.5 + 0.3 * (TAU * t / 8.0).sin();
    let shine = match creature.mood {
        Mood::Crying => 0.5 + 0.5 * cry(since),
        Mood::Rising => 0.9,
        // The light leaves it.
        Mood::Sinking => (1.0 - since / 9.0).max(0.0),
        Mood::Lancing => calm + (1.0 - calm) * load(creature, tick as f64),
        _ => calm,
    };
    if let Some(mut glow) = materials.get_mut(&rig.glow) {
        glow.shine(shine);
    }
}

/// Draws the lances. They keep their own pace: light does not wait for the next drawing.
fn shoot(
    fixed: Res<Time<Fixed>>,
    view: Res<View>,
    camera: Query<&Transform, With<Camera3d>>,
    rigs: Query<&Rig>,
    joints: Query<&Transform, Without<Camera3d>>,
    mut sheets: Query<(&Mesh3d, &mut Visibility), With<Beams>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    /// m/s: slow enough to be seen crossing the sky.
    const SPEED: f32 = 1500.0;
    /// Seconds during which light leaves the horn.
    const FLOW: f32 = 0.42;
    const PARTS: u32 = 14;
    let Ok((mesh, mut visibility)) = sheets.single_mut() else {
        return;
    };
    let mut shape = Shape::default();
    if let (Some(creature), Ok(rig), Ok(camera)) =
        (&view.current.creature, rigs.single(), camera.single())
    {
        let tick = view.current.tick as f64 + f64::from(fixed.overstep_fraction()) - 1.0;
        let eye = camera.translation;
        // Filaments hang from the tips.
        let tip = |horn: usize| {
            (rig.bones.iter())
                .find(|bone| matches!(bone.role, Role::Lure(n, part) if n == horn && part == 1.0))
                .and_then(|bone| joints.get(bone.entity).ok())
                .map(|joint| joint.translation)
        };
        let load = load(creature, tick);
        for horn in 1..=6 {
            let Some(at) = tip(horn) else { continue };
            let flash = kick(creature, horn, tick);
            let aim = (creature.rakes.iter())
                .filter(|rake| usize::from(rake.horn) + 1 == horn)
                .map(|rake| charge(rake, tick))
                .fold(0.0, f32::max);
            // The horn that aims shines more than the others.
            let load = load * 0.35 + 1.3 * aim + 0.65 * volley(creature, tick);
            let size =
                3.4 * load * (1.0 + 0.25 * (tick as f32 * 0.9 + horn as f32).sin()) + 9.0 * flash;
            if size > 0.1 {
                shape.diamond(at, size);
            }
        }
        for rake in &creature.rakes {
            let (Some(at), Some(from)) = (rake.at(tick), tip(usize::from(rake.horn) + 1)) else {
                continue;
            };
            let to = Vec3::new(at.x, 0.0, at.y);
            let age = (tick - rake.start_tick as f64) as f32 * TICK_SECONDS;
            let left = (rake.end_tick as f64 - tick) as f32 * TICK_SECONDS;
            let wide = (age * 14.0).min(1.0) * (left * 9.0).min(1.0);
            let wide = wide * (1.0 + 0.16 * (tick as f32 * 1.7).sin());
            let near = |at: Vec3| 1.0f32.max(0.0022 * at.distance(eye)) * wide;
            shape.tube(8, &[(from, 1.6 * near(from)), (to, 1.1 * near(to))]);
            shape.diamond(to + Vec3::Y * 1.5, 3.2 * wide);
        }
        for lance in &creature.lances {
            let Some(from) = tip(usize::from(lance.horn) + 1) else {
                continue;
            };
            let age = age(lance, tick);
            let (head, tail) = (age * SPEED, (age - FLOW).max(0.0) * SPEED);
            let points: Vec<(Vec3, f32)> = (0..=PARTS)
                .map(|i| {
                    let t = i as f32 / PARTS as f32;
                    let at = from + lance.towards * (tail + (head - tail) * t);
                    // Sharp in front, thinner behind once it has left the horn.
                    let front = ((1.0 - t) * 5.0).min(1.0);
                    let back = if tail > 0.0 { (t * 2.0).min(1.0) } else { 1.0 };
                    let width = 1.9f32.max(0.0026 * at.distance(eye));
                    (at, width * front * back)
                })
                .collect();
            shape.tube(6, &points);
        }
    }
    redraw(shape, mesh, &mut visibility, &mut meshes);
}

/// Ragged ring on the sea.
fn add_ring(
    shape: &mut Shape,
    sea: &SeaFrame,
    at: Vec2,
    inner: f32,
    outer: f32,
    random: &mut SimRng,
) {
    const PARTS: usize = 30;
    let rim: Vec<(Vec3, Vec3)> = (0..PARTS)
        .map(|i| {
            let out = Vec2::from_angle(TAU * i as f32 / PARTS as f32);
            let on = |radius: f32| {
                let p = at + out * radius;
                Vec3::new(p.x, sea.height(p) + 0.8, p.y)
            };
            let width = (outer - inner) * random.range(0.15, 1.0);
            (on(inner), on(inner + width))
        })
        .collect();
    for i in 0..PARTS {
        let (a, b) = (rim[i], rim[(i + 1) % PARTS]);
        shape.face_towards(&[a.0, b.0, b.1, a.1], Vec3::Y, Vec3::X);
    }
}

/// White water around what comes out, and falling from it.
fn add_cataracts(shape: &mut Shape, sea: &SeaFrame, creature: &Creature, sunk: f32, tick: u64) {
    const STRIPS: u32 = 22;
    let mut random = SimRng::new(tick / 6);
    let out = (1.0 - sunk / 128.0).clamp(0.0, 1.0);
    if out <= 0.0 {
        return;
    }
    let at = creature.position;
    let girth = 16.0 + 40.0 * smooth((out * 1.6).min(1.0));
    add_ring(shape, sea, at, girth - 4.0, girth + 13.0, &mut random);
    // Less and less water as it ends.
    let flow = smooth((sunk / 26.0).min(1.0)) * smooth(((out - 0.12) / 0.25).clamp(0.0, 1.0));
    if flow <= 0.0 {
        return;
    }
    for i in 0..STRIPS {
        // The same places from one drawing to the next, with ragged edges.
        let seed = (i as f32 * 0.618).fract();
        let angle = TAU * (i as f32 + 0.6 * seed) / STRIPS as f32;
        let away = Vec2::from_angle(angle) * Vec2::new(1.0, 0.8);
        let top = (58.0 * out) * (0.45 + 0.55 * (seed * 7.0).fract()) * flow;
        let foot = at + away * girth;
        let high = at + away * (girth - 5.0 - 0.18 * top);
        let side = away.perp().normalize_or(Vec2::X);
        let wide = (1.2 + 2.6 * (seed * 3.0).fract()) * flow;
        let base = sea.height(foot) - 0.5;
        let mut point = |p: Vec2, width: f32, height: f32| {
            let p = p + side * width * random.range(0.6, 1.2);
            Vec3::new(p.x, height, p.y)
        };
        let middle = high.lerp(foot, 0.75);
        let corners = [
            point(high, -0.3 * wide, base + top),
            point(high, 0.3 * wide, base + top * 0.94),
            point(middle, wide, base + top * 0.4),
            point(foot, 1.7 * wide, base),
            point(foot, -1.7 * wide, base),
            point(middle, -wide, base + top * 0.4),
        ];
        shape.leaf(&corners, Vec3::Y);
    }
}

/// Water around the limbs, and thrown up by the hands.
fn foam(
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    view: Res<View>,
    mut events: MessageReader<Happened>,
    mut sheets: Query<(&mut Foam, &Mesh3d, &mut Visibility)>,
    mut meshes: ResMut<Assets<Mesh>>,
    camera: Query<&Transform, With<Camera3d>>,
) {
    let eye = (camera.single()).map_or(Vec2::INFINITY, |camera| camera.translation.xz());
    const LIFE: f32 = 3.4;
    const SPIKES: usize = 13;
    let Ok((mut foam, mesh, mut visibility)) = sheets.single_mut() else {
        return;
    };
    for Happened(event) in events.read() {
        match event {
            SimEvent::FootFell { foot: 0 | 1, at } => foam.splashes.push((at.xz(), 0.0, 1.0)),
            SimEvent::Struck(at) => {
                foam.splashes.push((at.xz(), 0.0, 1.5));
                foam.splashes.push((at.xz(), -0.35, 1.15));
            }
            SimEvent::Crashed { at, afloat: true } => foam.splashes.push((at.xz(), 0.0, 0.24)),
            _ => {}
        }
    }
    let rising = (view.current.creature.as_ref())
        .filter(|creature| matches!(creature.mood, Mood::Rising | Mood::Sinking));
    if let Some(creature) = rising {
        let sunk = creature.sunk(view.current.tick as f64);
        foam.until_burst -= time.delta_secs();
        // The horns only part the water; the shoulders tear it.
        if foam.until_burst <= 0.0 && sunk > 0.0 && sunk < 120.0 {
            foam.until_burst = foam.random.range(0.45, 0.8);
            let out = Vec2::from_angle(foam.random.range(0.0, TAU));
            let reach = foam
                .random
                .range(14.0, 18.0 + 30.0 * smooth(1.0 - sunk / 152.0));
            foam.splashes
                .push((creature.position + out * reach, 0.0, 1.0));
        }
    }
    for (_, age, _) in &mut foam.splashes {
        *age += time.delta_secs();
    }
    foam.splashes
        .retain(|(_, age, size)| *age < LIFE * size.clamp(0.5, 1.0));

    let mut shape = Shape::default();
    if let Some(creature) = &view.current.creature {
        let sea = view.sea(fixed.overstep_fraction());
        let tick = view.current.tick;
        let turn = Quat::from_rotation_y(creature.yaw);
        let sunk = creature.sunk(tick as f64);
        if sunk > 0.0 {
            add_cataracts(&mut shape, &sea, creature, sunk, tick);
        }
        for (index, foot) in creature.feet.iter().enumerate() {
            let sole = foot.at(tick as f64);
            // Under the sea with the rest.
            if sunk > 40.0 {
                continue;
            }
            // Shins lean forward under the water.
            let lean = if index < 2 {
                Vec3::ZERO
            } else {
                turn * Vec3::NEG_Z * 4.0
            };
            let at = (sole + lean).xz();
            if sole.y > sea.height(at) {
                continue;
            }
            let mut random = SimRng::new(tick / 6 + 1000 * index as u64);
            let width = if foot.is_down(tick) { 4.0 } else { 9.0 };
            let girth = GIRTH[index];
            add_ring(
                &mut shape,
                &sea,
                at,
                girth - 3.0,
                girth + width,
                &mut random,
            );
        }
        for (number, (at, age, scale)) in foam.splashes.iter().enumerate() {
            if *age < 0.0 {
                continue;
            }
            let t = age / (LIFE * scale.clamp(0.5, 1.0));
            let mut random = SimRng::new((at.x * 7.0 + at.y) as i64 as u64 + number as u64);
            let front = scale * (17.0 + 11.0 * age);
            add_ring(
                &mut shape,
                &sea,
                *at,
                front,
                front + scale * 7.0 * (1.0 - t),
                &mut random,
            );
            // Crown of water: up at once, then falling back.
            let rise = (PI * t.powf(0.6)).sin().max(0.0);
            for (reach, size) in [(1.0, 1.0), (0.72, 1.5)] {
                let points: Vec<(Vec3, Vec3)> = (0..2 * SPIKES)
                    .map(|i| {
                        let angle =
                            TAU * (i as f32 + random.range(-0.3, 0.3)) / (2 * SPIKES) as f32;
                        let out = Vec2::from_angle(angle);
                        let high = size
                            * scale
                            * rise
                            * if i % 2 == 0 {
                                random.range(15.0, 30.0)
                            } else {
                                random.range(3.0, 9.0)
                            };
                        let foot = *at + out * reach * *scale * (19.0 + 9.0 * t);
                        let tip = foot + out * (2.0 * scale + 0.45 * high);
                        let base = sea.height(foot) - 1.0;
                        (foot.extend(base).xzy(), tip.extend(base + high).xzy())
                    })
                    .collect();
                for i in 0..points.len() {
                    let (a, b) = (points[i], points[(i + 1) % points.len()]);
                    // Nothing right in front of the eye.
                    if a.0.xz().distance(eye) < 9.0 {
                        continue;
                    }
                    shape.leaf(&[a.0, b.0, b.1, a.1], Vec3::Y);
                }
            }
        }
    }
    redraw(shape, mesh, &mut visibility, &mut meshes);
}

/// Strength left at some distance, for what is not immense.
fn close(at: Vec2, ear: Vec3, strength: f32, near: f32) -> f32 {
    strength / (1.0 + (at.distance(ear.xz()) / near).powi(2))
}

/// Its cry blows the mist away, which comes back slowly.
fn blow_mist(config: Res<Config>, view: Res<View>, mut style: ResMut<InkStyle>) {
    let blown = (view.current.creature.as_ref())
        .filter(|_| view.current.act.act >= sim::Act::Devastation)
        .filter(|creature| creature.mood == Mood::Crying)
        .map_or(0.0, |creature| {
            cry((view.current.tick - creature.since_tick) as f32 * TICK_SECONDS)
        });
    let haze = config.ink.style.haze * (1.0 + 0.9 * blown);
    if style.haze != haze {
        style.haze = haze;
    }
}

fn tremble(
    time: Res<Time>,
    obstacles: Res<Obstacles>,
    view: Res<View>,
    mut tremor: ResMut<Tremor>,
    mut events: MessageReader<Happened>,
    camera: Query<&Transform, With<Camera3d>>,
) {
    let ear = camera
        .single()
        .map_or(Vec3::ZERO, |camera| camera.translation);
    for Happened(event) in events.read() {
        let (at, strength) = match event {
            SimEvent::FootFell { foot, at } => (*at, if *foot < 2 { 0.011 } else { 0.005 }),
            SimEvent::CriedOut(at) => (*at, 0.008),
            SimEvent::Unleashed => (crate::scene::WAVE_ORIGIN, 0.012),
            SimEvent::Struck(at) => (*at, 0.026),
            SimEvent::Burst { at, great } => (*at, if *great { 0.06 } else { 0.022 }),
            // Through the floor one stands on.
            SimEvent::Fired(index) => {
                let at = obstacles.0.winches[usize::from(*index) % obstacles.0.winches.len()].0;
                (at, close(at.xz(), ear, 0.010, 12.0))
            }
            SimEvent::Raked { from, to } => {
                let at = from.lerp(*to, 0.5);
                // Only felt from close.
                (Vec3::new(at.x, 0.0, at.y), close(at, ear, 0.012, 40.0))
            }
            SimEvent::Cracked(solid) | SimEvent::Crumbled { solid, .. } => {
                let Some(solid) = obstacles.0.solids.get(usize::from(*solid)) else {
                    continue;
                };
                let strong = matches!(event, SimEvent::Crumbled { .. });
                let strength = if strong { 0.022 } else { 0.006 };
                let at = solid.center;
                (Vec3::new(at.x, 2.0, at.y), close(at, ear, strength, 45.0))
            }
            SimEvent::Crashed { at, .. } => (*at, close(at.xz(), ear, 0.016, 14.0)),
            _ => continue,
        };
        let distance = at.distance(ear);
        let late = match event {
            // With the sound, which does not wait either.
            SimEvent::CriedOut(_) => BURST.0,
            SimEvent::Unleashed => 0.0,
            _ => distance / TREMOR_SPEED,
        };
        let strength = strength / (1.0 + distance / 260.0);
        tremor.coming.push((late, strength));
    }
    let dt = time.delta_secs();
    tremor.level *= (-2.2 * dt).exp();
    let mut arrived = 0.0f32;
    tremor.coming.retain_mut(|(late, strength)| {
        *late -= dt;
        if *late <= 0.0 {
            arrived = arrived.max(*strength);
        }
        *late > 0.0
    });
    // The ground rumbles as long as it rises.
    if let Some(creature) = &view.current.creature
        && matches!(creature.mood, Mood::Rising | Mood::Sinking)
    {
        let moved = 1.0 - creature.sunk(view.current.tick as f64) / 152.0;
        let distance = creature.position.distance(ear.xz());
        let strength = 0.0055 * (PI * moved).sin().max(0.15);
        arrived = arrived.max(strength / (1.0 + distance / 400.0));
    }
    tremor.level = tremor.level.max(arrived);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limbs_reach_their_target_and_keep_their_length() {
        let bind = [
            Vec3::new(30.0, 86.0, -2.0),
            Vec3::new(60.0, 55.0, 9.0),
            Vec3::new(55.0, 16.0, -14.0),
        ];
        // At rest, nothing turns.
        let still = reach(bind[0], bind[2], bind);
        assert!(still.upper.angle_between(Quat::IDENTITY) < 1e-2);
        assert!(still.lower.angle_between(Quat::IDENTITY) < 1e-2);
        assert!(still.elbow.distance(bind[1]) < 0.1);
        for offset in [Vec3::new(5.0, 20.0, -20.0), Vec3::new(-12.0, 0.0, 22.0)] {
            let target = bind[2] + offset;
            let limb = reach(bind[0], target, bind);
            assert!(limb.end.distance(target) < 0.01);
            assert!((bind[0] + limb.upper * (bind[1] - bind[0])).distance(limb.elbow) < 0.01);
            assert!((limb.elbow + limb.lower * (bind[2] - bind[1])).distance(limb.end) < 0.01);
        }
    }

    #[test]
    fn the_model_has_every_bone() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/models/thalgrun.glb"
        );
        let bytes = std::fs::read(path).unwrap();
        let text = String::from_utf8_lossy(&bytes[..60_000]);
        for name in LIMBS.iter().flatten().chain(&["jaw_l", "head", "lure_6_3"]) {
            assert!(text.contains(&format!("\"{name}\"")), "{name}");
        }
    }
}
