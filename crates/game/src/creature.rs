//! THALGRUN: the model made by `tools/forge`, posed from the state of the simulation.
//!
//! Every bone is placed here, in world space: limbs reach for the feet of the simulation, the rest
//! breathes, sways and cries out. Like a drawing, it changes a few times per second only.

use std::{
    collections::HashMap,
    f32::consts::{PI, TAU},
};

use bevy::{
    camera::visibility::NoFrustumCulling,
    gltf::{Gltf, GltfMesh, GltfNode, GltfSkin},
    light::NotShadowCaster,
    math::Affine3A,
    mesh::{
        MeshTag,
        skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
    },
    prelude::*,
};
use render_ink::{InkMaterial, InkStrokes, InkStyle};
use sim::{Creature, Mood, STANCE, SeaFrame, SimEvent, SimRng, TICK_RATE, TICK_SECONDS};

use crate::{
    GameState,
    camera::CameraSystems,
    scene::{SceneSystems, Stage},
    shapes::{Shape, redraw},
    simulation::{Happened, View},
};

const FILE: &str = "models/thalgrun.glb";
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

/// Loaded before the game starts, so that nothing interrupts it later.
#[derive(Resource)]
pub struct Model(Handle<Gltf>);

impl Model {
    /// A missing model is reported, and the game starts without it.
    pub fn is_ready(&self, assets: &AssetServer) -> bool {
        assets.is_loaded_with_dependencies(&self.0) || assets.load_state(&self.0).is_failed()
    }
}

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

#[derive(Component)]
pub struct Foam {
    splashes: Vec<(Vec2, f32)>,
}

pub struct CreaturePlugin;

impl Plugin for CreaturePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Tremor>()
            .add_systems(
                Startup,
                |mut commands: Commands, assets: Res<AssetServer>| {
                    commands.insert_resource(Model(assets.load(FILE)));
                },
            )
            .add_systems(
                Update,
                (assemble, pose, foam)
                    .chain()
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
    });
}

#[allow(clippy::too_many_arguments)]
fn assemble(
    mut commands: Commands,
    view: Res<View>,
    model: Res<Model>,
    strokes: Res<InkStrokes>,
    rigs: Query<(), With<Rig>>,
    files: Res<Assets<Gltf>>,
    nodes: Res<Assets<GltfNode>>,
    meshes: Res<Assets<GltfMesh>>,
    skins: Res<Assets<GltfSkin>>,
    poses: Res<Assets<SkinnedMeshInverseBindposes>>,
    mut materials: ResMut<Assets<InkMaterial>>,
) {
    if view.current.creature.is_none() || !rigs.is_empty() {
        return;
    }
    let Some(file) = files.get(&model.0) else {
        return;
    };
    let body = (file.nodes.iter())
        .filter_map(|node| nodes.get(node))
        .find_map(|node| {
            let skin = skins.get(node.skin.as_ref()?)?;
            let mesh = meshes.get(node.mesh.as_ref()?)?;
            Some((mesh, skin, poses.get(&skin.inverse_bind_matrices)?))
        });
    let Some((mesh, skin, inverse)) = body else {
        error_once!("{FILE} has no skinned mesh");
        return;
    };

    // Bones in the order of the file, then sorted from the root.
    let joints: Vec<_> = (skin.joints.iter())
        .map(|joint| nodes.get(joint).map_or("", |node| node.name.as_str()))
        .collect();
    let mut parents = vec![None; joints.len()];
    for (index, joint) in skin.joints.iter().enumerate() {
        for child in nodes.get(joint).iter().flat_map(|node| &node.children) {
            let child = skin
                .joints
                .iter()
                .position(|other| other.id() == child.id());
            if let Some(child) = child {
                parents[child] = Some(index);
            }
        }
    }
    let depth = |mut index: usize| {
        let mut depth = 0;
        while let Some(parent) = parents[index] {
            index = parent;
            depth += 1;
        }
        depth
    };
    let mut order: Vec<usize> = (0..joints.len()).collect();
    order.sort_by_key(|index| depth(*index));
    let rank: HashMap<usize, usize> = order.iter().enumerate().map(|(i, j)| (*j, i)).collect();

    let entities: Vec<Entity> = (joints.iter())
        .map(|_| commands.spawn(Transform::default()).id())
        .collect();
    let bones: Vec<Bone> = order
        .iter()
        .map(|joint| Bone {
            entity: entities[*joint],
            parent: parents[*joint].map(|parent| rank[&parent]),
            bind: Vec3::from(Affine3A::from_mat4(inverse[*joint]).inverse().translation),
            role: role(joints[*joint]),
        })
        .collect();
    let find = |name: &str| {
        let joint = joints.iter().position(|joint| *joint == name)?;
        Some(rank[&joint])
    };
    let mut limbs = [[0; 3]; 4];
    for (limb, names) in limbs.iter_mut().zip(LIMBS) {
        for (bone, name) in limb.iter_mut().zip(names) {
            let Some(found) = find(name) else {
                error_once!("{FILE} has no bone named {name}");
                return;
            };
            *bone = found;
        }
    }

    let mut paint = |brightness, hatch| materials.add(strokes.solid(brightness, hatch).looming());
    let hide = paint(0.24, 0.0);
    let basalt = paint(0.5, 0.7);
    let horn = paint(0.85, 0.6);
    let wreck = paint(0.75, 0.8);
    let glow = paint(1.0, 0.0);
    for primitive in &mesh.primitives {
        let name = (file.named_materials.iter())
            .find(|(_, material)| primitive.material.as_ref() == Some(*material))
            .map_or("", |(name, _)| &**name);
        let material = match name {
            "hide" => &hide,
            "basalt" => &basalt,
            "horn" => &horn,
            "glow" => &glow,
            _ => &wreck,
        };
        let mut part = commands.spawn((
            Mesh3d(primitive.mesh.clone()),
            MeshMaterial3d(material.clone()),
            MeshTag::new(TAG),
            SkinnedMesh {
                inverse_bindposes: skin.inverse_bind_matrices.clone(),
                joints: entities.clone(),
            },
            NoFrustumCulling,
        ));
        if name == "glow" {
            part.insert(NotShadowCaster);
        }
    }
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
    let swing = (soles[0].z - soles[1].z) * 0.0035;

    let mut placed: Vec<(Quat, Vec3)> = vec![(Quat::IDENTITY, Vec3::ZERO); rig.bones.len()];
    for (index, bone) in rig.bones.iter().enumerate() {
        let (parent, at) = bone.parent.map_or((Quat::IDENTITY, bone.bind), |parent| {
            let (turn, from) = placed[parent];
            (turn, from + turn * (bone.bind - rig.bones[parent].bind))
        });
        placed[index] = match bone.role {
            Role::Root => (Quat::from_rotation_z(-0.03 * shift), at + lean),
            Role::Chest => {
                let pitch = 0.015 * breath - 0.05 * inhale + 0.05 * cry;
                (
                    parent * Quat::from_euler(EulerRot::YXZ, swing, pitch, 0.0),
                    at,
                )
            }
            Role::Neck => {
                let yaw = 0.16 * wave(23.0, 0.0) + 0.05 * wave(9.7, 1.0) - swing;
                let pitch = 0.04 * wave(8.0, -0.8) - 0.16 * inhale + 0.10 * cry;
                let yaw = yaw * (1.0 - cry);
                (
                    parent * Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0),
                    at,
                )
            }
            Role::Head => {
                let pitch = 0.05 * wave(8.0, -1.4) - 0.2 * inhale + 0.06 * cry;
                let shake = cry * 0.035 * wave(0.43, 0.0);
                let roll = 0.05 * wave(17.0, 2.0) + shake;
                (
                    parent * Quat::from_euler(EulerRot::YXZ, shake, pitch, roll),
                    at,
                )
            }
            Role::Jaw(side) => {
                let open = 0.07 + 0.04 * breath.max(0.0) + 0.5 * cry;
                (parent * Quat::from_rotation_y(-side * open), at)
            }
            Role::Horn(n) => {
                // Spreads like a hand.
                let out = (bone.bind - Vec3::new(0.0, 90.0, bone.bind.z)).normalize_or(Vec3::Y);
                let angle = 0.02 * wave(11.0, n as f32 * 1.3) - 0.06 * inhale + 0.13 * cry;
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
    let foot = Vec3::new(creature.position.x, floor, creature.position.y);
    for (rotation, at) in &mut placed {
        *rotation = turn * *rotation;
        *at = foot + turn * *at;
    }
    placed
}

fn pose(
    view: Res<View>,
    style: Res<InkStyle>,
    mut rigs: Query<&mut Rig>,
    mut joints: Query<&mut Transform>,
    mut materials: ResMut<Assets<InkMaterial>>,
) {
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
    let shine = if creature.mood == Mood::Crying {
        0.5 + 0.5 * cry(since)
    } else {
        // Follows the breath.
        0.5 + 0.3 * (TAU * t / 8.0).sin()
    };
    if let Some(mut glow) = materials.get_mut(&rig.glow) {
        glow.shine(shine);
    }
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

/// Water around the limbs, and thrown up by the hands.
fn foam(
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    view: Res<View>,
    mut events: MessageReader<Happened>,
    mut sheets: Query<(&mut Foam, &Mesh3d, &mut Visibility)>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    const LIFE: f32 = 3.4;
    const SPIKES: usize = 13;
    let Ok((mut foam, mesh, mut visibility)) = sheets.single_mut() else {
        return;
    };
    for Happened(event) in events.read() {
        if let SimEvent::FootFell { foot: 0 | 1, at } = event {
            foam.splashes.push((at.xz(), 0.0));
        }
    }
    for (_, age) in &mut foam.splashes {
        *age += time.delta_secs();
    }
    foam.splashes.retain(|(_, age)| *age < LIFE);

    let mut shape = Shape::default();
    if let Some(creature) = &view.current.creature {
        let sea = view.sea(fixed.overstep_fraction());
        let tick = view.current.tick;
        let turn = Quat::from_rotation_y(creature.yaw);
        for (index, foot) in creature.feet.iter().enumerate() {
            let sole = foot.at(tick as f64);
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
        for (number, (at, age)) in foam.splashes.iter().enumerate() {
            let t = age / LIFE;
            let mut random = SimRng::new((at.x * 7.0 + at.y) as i64 as u64 + number as u64);
            let front = 17.0 + 11.0 * age;
            add_ring(
                &mut shape,
                &sea,
                *at,
                front,
                front + 7.0 * (1.0 - t),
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
                            * rise
                            * if i % 2 == 0 {
                                random.range(15.0, 30.0)
                            } else {
                                random.range(3.0, 9.0)
                            };
                        let foot = *at + out * reach * (19.0 + 9.0 * t);
                        let tip = foot + out * (2.0 + 0.45 * high);
                        let base = sea.height(foot) - 1.0;
                        (foot.extend(base).xzy(), tip.extend(base + high).xzy())
                    })
                    .collect();
                for i in 0..points.len() {
                    let (a, b) = (points[i], points[(i + 1) % points.len()]);
                    shape.leaf(&[a.0, b.0, b.1, a.1], Vec3::Y);
                }
            }
        }
    }
    redraw(shape, mesh, &mut visibility, &mut meshes);
}

fn tremble(
    time: Res<Time>,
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
            _ => continue,
        };
        let distance = at.distance(ear);
        let late = match event {
            SimEvent::CriedOut(_) => BURST.0 + distance / 343.0,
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
