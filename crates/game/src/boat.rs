//! The motor boat and the foam it leaves behind.

use std::collections::VecDeque;

use bevy::{
    camera::visibility::NoFrustumCulling, light::NotShadowCaster, mesh::MeshTag, prelude::*,
};
use render_ink::InkMaterial;
use sim::{BoatId, SeaFrame};

use crate::{scene::Stage, shapes::Shape, simulation::View};

/// Hull sections from bow to stern: z, half beam at the bottom and at the top, heights of both.
const SECTIONS: [(f32, f32, f32, f32, f32); 6] = [
    (-2.75, 0.02, 0.05, 0.10, 0.86),
    (-2.2, 0.28, 0.52, -0.16, 0.74),
    (-1.3, 0.56, 0.83, -0.27, 0.62),
    (0.0, 0.70, 0.95, -0.30, 0.54),
    (1.4, 0.70, 0.95, -0.30, 0.52),
    (2.45, 0.62, 0.86, -0.28, 0.54),
];
const FLOOR: f32 = 0.12;
/// Thickness of the planking.
const PLANK: f32 = 0.07;

#[derive(Component)]
pub struct BoatHull(BoatId);

#[derive(Component)]
pub struct Motor(BoatId);

fn hull() -> Mesh {
    let mut shape = Shape::default();
    let grain = Vec3::Z;
    for pair in SECTIONS.windows(2) {
        let [a, b] = pair else { continue };
        for side in [-1.0, 1.0] {
            let keel = |s: &(f32, f32, f32, f32, f32)| Vec3::new(0.0, s.3 - 0.06, s.0);
            let chine = |s: &(f32, f32, f32, f32, f32)| Vec3::new(side * s.1, s.3, s.0);
            let top = |s: &(f32, f32, f32, f32, f32)| Vec3::new(side * s.2, s.4, s.0);
            // Rubbing strake: the upper third stands out and catches the light.
            let strake = |s: &(f32, f32, f32, f32, f32)| chine(s).lerp(top(s), 0.72);
            let out = Vec3::X * side;
            let edge = Vec3::X * side * 0.05;
            shape
                .face_towards(&[keel(a), keel(b), chine(b), chine(a)], Vec3::NEG_Y, grain)
                .face_towards(&[chine(a), chine(b), strake(b), strake(a)], out, grain)
                .face_towards(
                    &[strake(a), strake(b), strake(b) + edge, strake(a) + edge],
                    Vec3::NEG_Y,
                    grain,
                )
                .face_towards(
                    &[
                        strake(a) + edge,
                        strake(b) + edge,
                        top(b) + edge,
                        top(a) + edge,
                    ],
                    out,
                    grain,
                );
            let inner =
                |s: &(f32, f32, f32, f32, f32)| Vec3::new(side * (s.2 - PLANK).max(0.0), s.4, s.0);
            let low = |s: &(f32, f32, f32, f32, f32)| {
                Vec3::new(
                    side * (s.1 + 0.02 - PLANK).max(0.0),
                    FLOOR.max(s.3 + 0.05),
                    s.0,
                )
            };
            let middle = |s: &(f32, f32, f32, f32, f32)| Vec3::new(0.0, FLOOR.max(s.3 + 0.05), s.0);
            shape
                .face_towards(
                    &[top(a) + edge, top(b) + edge, inner(b), inner(a)],
                    Vec3::Y,
                    grain,
                )
                .face_towards(&[inner(a), inner(b), low(b), low(a)], -out, grain)
                .face_towards(&[low(a), low(b), middle(b), middle(a)], Vec3::Y, grain);
        }
    }
    // Transom.
    let (z, low, high, bottom, top) = SECTIONS[5];
    for (z, outwards) in [(z, Vec3::Z), (z - PLANK, Vec3::NEG_Z)] {
        shape.face_towards(
            &[
                Vec3::new(-low, bottom, z),
                Vec3::new(low, bottom, z),
                Vec3::new(high + 0.05, top, z),
                Vec3::new(-high - 0.05, top, z),
            ],
            outwards,
            Vec3::X,
        );
    }
    shape.face(
        &[
            Vec3::new(-high, top, z),
            Vec3::new(high, top, z),
            Vec3::new(high, top, z - PLANK),
            Vec3::new(-high, top, z - PLANK),
        ],
        Vec3::X,
    );
    shape.mesh()
}

pub fn spawn(
    stage: &mut Stage,
    paint: &Handle<InkMaterial>,
    wood: &Handle<InkMaterial>,
    dark: &Handle<InkMaterial>,
    id: BoatId,
) {
    let root = stage
        .add(hull(), paint, Transform::default())
        .insert(BoatHull(id))
        .id();
    // Benches, bow locker.
    let mut wooden = Shape::default();
    for (z, half) in [(-0.75, 0.78), (0.45, 0.88), (1.65, 0.82)] {
        wooden.block(
            Vec3::new(-half, 0.42, z - 0.15),
            Vec3::new(2.0 * half, 0.05, 0.34),
        );
    }
    stage
        .add(wooden.mesh(), wood, Transform::default())
        .insert(ChildOf(root));
    let mut gear = Shape::default();
    gear.block(Vec3::new(-0.3, FLOOR, -1.75), Vec3::new(0.6, 0.28, 0.42))
        .column(
            Vec3::new(0.45, FLOOR, 0.95),
            10,
            (0.13, 0.16),
            0.3,
            Vec2::ZERO,
            0.0,
        );
    stage
        .add(gear.mesh(), paint, Transform::default())
        .insert(ChildOf(root));

    // Outboard motor and its tiller, turning around the transom.
    let mut motor = Shape::default();
    motor
        .block(Vec3::new(-0.15, 0.14, 0.0), Vec3::new(0.3, 0.36, 0.42))
        .block(Vec3::new(-0.11, 0.5, 0.04), Vec3::new(0.22, 0.07, 0.32))
        .block(Vec3::new(-0.06, -0.85, 0.12), Vec3::new(0.12, 1.0, 0.18))
        .block(Vec3::new(-0.025, 0.24, -0.72), Vec3::new(0.05, 0.05, 0.75));
    stage
        .add(motor.mesh(), dark, Transform::from_xyz(0.0, 0.42, 2.5))
        .insert((ChildOf(root), Motor(id)));
}

pub fn place(
    fixed: Res<Time<Fixed>>,
    view: Res<View>,
    mut hulls: Query<(&BoatHull, &mut Transform), Without<Motor>>,
    mut motors: Query<(&Motor, &mut Transform), Without<BoatHull>>,
) {
    let fraction = fixed.overstep_fraction();
    for (hull, mut transform) in &mut hulls {
        if let Some(boat) = view.boat(hull.0, fraction) {
            transform.translation = boat.position;
            transform.rotation = boat.rotation;
        }
    }
    for (motor, mut transform) in &mut motors {
        if let Some(boat) = view.boat(motor.0, fraction) {
            transform.rotation = Quat::from_rotation_y((-boat.spin.y * 0.6).clamp(-0.6, 0.6));
        }
    }
}

/// Seconds before the foam has vanished.
const FOAM_LIFE: f32 = 5.5;
/// Distance between two points of the trail, in metres.
const FOAM_STEP: f32 = 0.4;

struct Foam {
    at: Vec2,
    /// Unit vector to starboard.
    side: Vec2,
    /// 0 to 1, with the speed of the boat.
    strength: f32,
    age: f32,
    /// Rank since the boat started, for gaps that stay in place.
    rank: u32,
}

/// Trail of one boat, drawn as flat shapes on the waves.
#[derive(Component)]
pub struct Wake {
    boat: BoatId,
    trail: VecDeque<Foam>,
    rank: u32,
}

pub fn spawn_wake(stage: &mut Stage, foam: &Handle<InkMaterial>, boat: BoatId) {
    // Never empty: a mesh without vertices cannot be drawn.
    let mut shape = Shape::default();
    shape.face(&[Vec3::ZERO; 3], Vec3::X);
    stage.add(shape.mesh(), foam, Transform::default()).insert((
        Wake {
            boat,
            trail: VecDeque::new(),
            rank: 0,
        },
        Visibility::Hidden,
        NoFrustumCulling,
        NotShadowCaster,
        // Same tag as the sea: foam has no outline.
        MeshTag::new(1),
    ));
}

pub fn draw_wakes(
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    view: Res<View>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut wakes: Query<(&mut Wake, &Mesh3d, &mut Visibility)>,
) {
    let fraction = fixed.overstep_fraction();
    for (mut wake, mesh, mut visibility) in &mut wakes {
        let Some(boat) = view.boat(wake.boat, fraction) else {
            continue;
        };
        for foam in &mut wake.trail {
            foam.age += time.delta_secs();
        }
        while wake.trail.back().is_some_and(|foam| foam.age > FOAM_LIFE) {
            wake.trail.pop_back();
        }
        let side = (boat.rotation * Vec3::X).xz().normalize_or(Vec2::X);
        let stern = (boat.position + boat.rotation * Vec3::new(0.0, 0.0, 1.9)).xz();
        let speed = boat.velocity.xz().length();
        let strength = ((speed - 1.2) / 5.0).clamp(0.0, 1.0);
        let far = wake
            .trail
            .front()
            .is_none_or(|foam| foam.at.distance(stern) > FOAM_STEP);
        if far && speed > 0.5 {
            wake.rank += 1;
            let rank = wake.rank;
            wake.trail.push_front(Foam {
                at: stern,
                side,
                strength,
                age: 0.0,
                rank,
            });
        }

        let shape = foam_shape(&wake.trail, &view.sea(fraction));
        let shown = !shape.is_empty();
        visibility.set_if_neq(if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        if shown && let Some(mut mesh) = meshes.get_mut(&mesh.0) {
            *mesh = shape.mesh();
        }
    }
}

/// Strokes of foam: distance from the middle when it leaves the boat, speed at which it spreads,
/// width, length of its dashes, seconds it lasts.
const STRANDS: [(f32, f32, f32, f32, f32); 5] = [
    (0.80, 0.95, 0.42, 0.37, FOAM_LIFE),
    (0.62, 0.72, 0.22, 0.61, FOAM_LIFE * 0.7),
    (0.45, 0.40, 0.18, 0.83, FOAM_LIFE * 0.45),
    (0.22, 0.10, 0.34, 0.71, FOAM_LIFE * 0.3),
    (0.05, 0.02, 0.30, 0.53, FOAM_LIFE * 0.35),
];

/// Two diverging crests and a churned middle, in strokes that swell and thin out.
fn foam_shape(trail: &VecDeque<Foam>, sea: &SeaFrame) -> Shape {
    let mut shape = Shape::default();
    for (near, far) in trail.iter().zip(trail.iter().skip(1)) {
        if near.strength <= 0.0 || far.strength <= 0.0 || near.at.distance(far.at) > 3.0 {
            continue;
        }
        for (index, (start, spread, width, pace, life)) in STRANDS.into_iter().enumerate() {
            for side in [-1.0f32, 1.0] {
                // Attached to the rank: dashes stay in place while the boat goes away.
                let phase = index as f32 * 2.1 + side;
                let width = |foam: &Foam| {
                    let rank = foam.rank as f32;
                    let dash =
                        (rank * pace + phase).sin() + 0.6 * (rank * 0.23 + phase * 3.0).sin();
                    width * foam.strength * (1.0 - foam.age / life).max(0.0) * dash.clamp(0.0, 1.0)
                };
                let (a, b) = (width(near), width(far));
                if a.max(b) < 0.02 {
                    continue;
                }
                let point = |foam: &Foam, shift: f32| {
                    let offset = side * (start + foam.age * spread) + shift;
                    let at = foam.at + foam.side * offset;
                    Vec3::new(at.x, sea.height(at) + 0.05, at.y)
                };
                shape.face_towards(
                    &[
                        point(near, -a / 2.0),
                        point(near, a / 2.0),
                        point(far, b / 2.0),
                        point(far, -b / 2.0),
                    ],
                    Vec3::Y,
                    Vec3::X,
                );
            }
        }
    }
    shape
}
