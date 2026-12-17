//! Studio to judge the player's model: a few poses in the sky, without the rest of the game.

use std::f32::consts::{FRAC_PI_2, PI};

use bevy::{mesh::MeshTag, prelude::*};
use render_ink::{InkMaterial, InkStrokes};

use crate::{
    GameState,
    angler::{Angler, Foot, Hand, Posture},
    figure::fist,
    options::{Board, Options},
    rigged::{Models, Workshop},
    shapes::Shape,
};

/// Far above the bay: nothing but sky behind.
const STAGE: Vec3 = Vec3::new(0.0, 400.0, 0.0);
const SPACING: f32 = 1.12;
const COUNT: usize = 7;
/// Height of the seat.
const SEAT: f32 = 0.45;

pub struct BoardPlugin;

impl Plugin for BoardPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (spawn, pose)
                .chain()
                .run_if(in_state(GameState::Playing))
                .run_if(|options: Res<Options>| options.board.is_some()),
        );
    }
}

/// Number of a figure on the board.
#[derive(Component)]
struct Place(usize);

fn place(index: usize) -> Vec3 {
    // Seen from -Z, the first is on the left.
    STAGE - Vec3::X * SPACING * (index as f32 - (COUNT as f32 - 1.0) / 2.0)
}

/// Camera and its vertical field.
pub fn framing(board: Board) -> (Transform, f32) {
    let (eye, target, field) = match board {
        Board::Sheet => {
            let target = STAGE + Vec3::Y * 0.98;
            (
                target + Vec3::new(0.0, 0.5, -16.0),
                target,
                2.0 * (1.36f32 / 16.0).atan(),
            )
        }
        Board::Close => {
            let target = (place(0) + place(3)) * 0.5 + Vec3::Y * 1.2;
            (
                target + Vec3::new(0.0, 0.2, -9.0),
                target,
                2.0 * (0.72f32 / 9.0).atan(),
            )
        }
        // Behind the fourth: see `camera.rs`.
        Board::Play => {
            let target = place(3) + Vec3::new(-0.5, 1.5, 0.0);
            (
                target + Vec3::new(0.0, 0.33, -4.2),
                target,
                50f32.to_radians(),
            )
        }
    };
    (
        Transform::from_translation(eye).looking_at(target, Vec3::Y),
        field,
    )
}

/// Turn of each figure: 0 faces the camera.
const TURNS: [f32; COUNT] = [0.0, 0.75, FRAC_PI_2, PI, PI - 0.8, 0.7, PI + 0.65];

/// Rod in hand: grip and direction, around the body.
fn rod(index: usize) -> Option<(Vec3, Vec3)> {
    match index {
        3 | 4 => Some((Vec3::new(0.215, 1.02, -0.27), Vec3::new(-0.02, 0.85, 0.50))),
        5 | 6 => Some((Vec3::new(0.10, 0.76, -0.34), Vec3::new(-0.05, 0.60, -0.80))),
        _ => None,
    }
    .map(|(grip, direction)| (grip, direction.normalize()))
}

fn standing() -> Posture {
    let hang = |side: f32| Hand {
        wrist: Vec3::new(side * 0.262, 0.855, -0.005),
        elbow: Vec3::new(side * 0.35, 0.0, 1.0),
        along: Vec3::new(side * 0.02, -1.0, -0.12),
        thumb: Vec3::new(-side * 0.35, 0.0, -1.0),
        grip: 0.2,
    };
    let foot = |side: f32, z: f32, out: f32| Foot {
        ankle: Vec3::new(side * 0.125, 0.09, 0.025 + z),
        knee: Vec3::new(side * 0.15, 0.0, -1.0),
        turn: Quat::from_rotation_y(-side * out),
        toes: 0.0,
    };
    Posture {
        // Weight on one leg.
        hips: Vec3::new(0.018, -0.012, 0.0),
        pelvis: Quat::from_rotation_z(0.035),
        spine: Quat::from_rotation_z(-0.04),
        chest: Quat::from_rotation_x(-0.04) * Quat::from_rotation_z(-0.015),
        head: Quat::from_rotation_x(-0.04),
        hands: [hang(-1.0), hang(1.0)],
        feet: [foot(-1.0, -0.06, 0.28), foot(1.0, 0.03, 0.12)],
        gathered: 0.0,
        cloth: [[Vec2::ZERO; 3]; 2],
    }
}

fn posture(index: usize) -> Posture {
    let mut posture = standing();
    let rod = rod(index);
    match index {
        4 => {
            // Walks, the rod on the shoulder.
            posture.hips = Vec3::new(0.0, -0.035, -0.02);
            posture.pelvis = Quat::from_rotation_y(0.12);
            posture.spine = Quat::from_rotation_x(-0.06);
            posture.chest = Quat::from_rotation_y(-0.2);
            let [left, right] = &mut posture.feet;
            left.ankle = Vec3::new(-0.10, 0.115, -0.33);
            left.turn = Quat::from_rotation_x(0.28);
            right.ankle = Vec3::new(0.10, 0.185, 0.36);
            right.turn = Quat::from_rotation_x(-0.75);
            right.toes = 0.55;
            posture.hands[0].wrist = Vec3::new(-0.29, 0.89, 0.15);
            posture.hands[0].elbow = Vec3::Z;
        }
        5 | 6 => {
            // The pelvis is ten centimetres above the seat.
            posture.hips = Vec3::new(0.0, SEAT + 0.12 - 0.92, 0.0);
            posture.pelvis = Quat::from_rotation_x(0.10);
            posture.spine = Quat::from_rotation_x(-0.22);
            posture.chest = Quat::from_rotation_x(-0.12);
            posture.head = Quat::from_rotation_x(-0.14);
            posture.gathered = 1.0;
            for (side, foot) in [-1.0f32, 1.0].into_iter().zip(&mut posture.feet) {
                foot.ankle = Vec3::new(side * 0.17, 0.09, -0.44 - 0.07 * side);
                foot.turn = Quat::from_rotation_y(-side * 0.2);
                foot.knee = Vec3::new(side * 0.25, 0.5, -1.0);
            }
        }
        _ => {}
    }
    if let Some((at, bar)) = rod {
        let seated = index >= 5;
        // Seated, both hands carry the rod from below.
        let along = if seated {
            Vec3::new(-0.80, -0.15, -0.45)
        } else {
            Vec3::new(-0.15, 0.5, -0.85)
        };
        posture.hands[1] = fist(at, bar, along, 1.0);
        if seated {
            let along = Vec3::new(0.75, -0.15, -0.55);
            posture.hands[0] = fist(at + bar * 0.20, bar, along, -1.0);
        }
    }
    posture
}

#[allow(clippy::too_many_arguments)]
fn spawn(
    mut commands: Commands,
    models: Res<Models>,
    workshop: Workshop,
    strokes: Res<InkStrokes>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<InkMaterial>>,
    known: Query<(), With<Place>>,
) {
    if !known.is_empty() {
        return;
    }
    let plain = materials.add(strokes.solid(1.0, 1.0));
    let dark = materials.add(strokes.solid(0.3, 0.7));
    let mut add = |shape: Shape, material: &Handle<InkMaterial>, tag: u32, at: Transform| {
        commands.spawn((
            Mesh3d(meshes.add(shape.mesh())),
            MeshMaterial3d(material.clone()),
            MeshTag::new(tag),
            at,
        ));
    };
    let mut floor = Shape::default();
    floor.block(Vec3::new(-6.0, -0.12, -1.1), Vec3::new(12.0, 0.12, 2.2));
    add(floor, &plain, 8001, Transform::from_translation(STAGE));
    for (index, turn) in TURNS.into_iter().enumerate() {
        let at =
            Transform::from_translation(place(index)).with_rotation(Quat::from_rotation_y(turn));
        if index >= 5 {
            let mut seat = Shape::default();
            seat.block(Vec3::new(-0.28, 0.0, -0.16), Vec3::new(0.56, SEAT, 0.40));
            add(seat, &plain, 8010 + index as u32, at);
        }
        if let Some((grip, direction)) = rod(index) {
            let mut bar = Shape::default();
            let on = |t: f32| grip + direction * t;
            bar.tube(8, &[(on(-0.32), 0.017), (on(0.18), 0.015)]);
            bar.tube(6, &[(on(0.18), 0.009), (on(1.5), 0.006), (on(2.38), 0.003)]);
            add(bar, &dark, 8030 + index as u32, at);
        }
    }
    for index in 0..COUNT {
        let tag = 8100 + 20 * index as u32;
        let figure = Angler::spawn(
            &mut commands,
            &models,
            &workshop,
            &strokes,
            &mut materials,
            tag,
        );
        if let Some(figure) = figure {
            commands.entity(figure).insert(Place(index));
        }
    }
}

fn pose(figures: Query<(&Angler, &Place)>, mut joints: Query<&mut Transform>) {
    for (angler, Place(index)) in &figures {
        let root = Transform::from_translation(place(*index))
            .with_rotation(Quat::from_rotation_y(TURNS[*index]));
        angler.pose(root, &posture(*index), &mut joints);
    }
}
