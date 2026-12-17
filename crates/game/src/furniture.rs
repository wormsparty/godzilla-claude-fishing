//! The end of the pier: bench, radio, coffee.

use bevy::prelude::*;
use sim::bay::Comforts;

use crate::{
    scene::{Paints, Stage},
    shapes::Shape,
};

/// Two planks for the seat, one to lean on, four legs. Faces -Z.
pub fn bench(half: Vec2, height: f32) -> Mesh {
    let mut shape = Shape::default();
    let seat = height - 0.1;
    for z in [-half.y, 0.03] {
        shape.block(
            Vec3::new(-half.x, seat - 0.04, z),
            Vec3::new(2.0 * half.x, 0.04, half.y - 0.03),
        );
    }
    shape.block(
        Vec3::new(-half.x, seat + 0.26, half.y + 0.03),
        Vec3::new(2.0 * half.x, 0.16, 0.035),
    );
    for x in [-half.x + 0.1, half.x - 0.16] {
        shape
            .block(
                Vec3::new(x, 0.0, -half.y + 0.03),
                Vec3::new(0.06, seat, 0.06),
            )
            .block(
                Vec3::new(x, 0.0, half.y - 0.02),
                Vec3::new(0.06, seat + 0.42, 0.05),
            );
    }
    shape.mesh()
}

/// Steel cup, also held while drinking.
pub fn cup() -> Mesh {
    let mut shape = Shape::default();
    shape.column(Vec3::ZERO, 10, (0.032, 0.04), 0.08, Vec2::ZERO, 0.0);
    shape.mesh()
}

pub fn spawn(stage: &mut Stage, paints: &Paints, comforts: &Comforts) {
    let turned = |at: Vec3, yaw: f32| {
        Transform::from_translation(at).with_rotation(Quat::from_rotation_y(
            comforts.yaw + std::f32::consts::PI + yaw,
        ))
    };
    // Radio: its front faces the bench, the aerial is up.
    let at = turned(comforts.radio, 0.35);
    let mut case = Shape::default();
    case.block(Vec3::new(-0.17, 0.0, -0.05), Vec3::new(0.34, 0.2, 0.1))
        .block(Vec3::new(-0.13, 0.2, -0.015), Vec3::new(0.03, 0.04, 0.03))
        .block(Vec3::new(0.10, 0.2, -0.015), Vec3::new(0.03, 0.04, 0.03))
        .block(Vec3::new(-0.13, 0.235, -0.015), Vec3::new(0.26, 0.02, 0.03));
    stage.add(case.mesh(), &paints.plain, at);
    let mut front = Shape::default();
    for i in 0..5 {
        front.block(
            Vec3::new(-0.145, 0.035 + 0.028 * i as f32, 0.05),
            Vec3::new(0.15, 0.014, 0.006),
        );
    }
    front
        .block(Vec3::new(0.035, 0.125, 0.05), Vec3::new(0.11, 0.04, 0.006))
        .block(Vec3::new(0.045, 0.045, 0.05), Vec3::new(0.035, 0.035, 0.02))
        .block(Vec3::new(0.10, 0.045, 0.05), Vec3::new(0.035, 0.035, 0.02))
        .tube(
            4,
            &[
                (Vec3::new(0.15, 0.2, -0.03), 0.006),
                (Vec3::new(0.36, 0.72, -0.10), 0.004),
            ],
        );
    stage.add(front.mesh(), &paints.dark, at);

    // Vacuum flask and its cup.
    let at = turned(comforts.coffee, 0.0);
    let mut flask = Shape::default();
    flask
        .column(
            Vec3::new(-0.06, 0.0, 0.0),
            12,
            (0.05, 0.05),
            0.22,
            Vec2::ZERO,
            0.0,
        )
        .column(
            Vec3::new(-0.06, 0.22, 0.0),
            12,
            (0.05, 0.034),
            0.03,
            Vec2::ZERO,
            0.0,
        );
    stage.add(flask.mesh(), &paints.plain, at);
    let mut cap = Shape::default();
    cap.column(
        Vec3::new(-0.06, 0.25, 0.0),
        12,
        (0.036, 0.034),
        0.06,
        Vec2::ZERO,
        0.0,
    )
    .column(
        Vec3::new(-0.06, 0.07, 0.0),
        12,
        (0.052, 0.052),
        0.03,
        Vec2::ZERO,
        0.0,
    );
    stage.add(cap.mesh(), &paints.dark, at);
    stage.add(
        cup(),
        &paints.plain,
        at * Transform::from_xyz(0.1, 0.0, 0.02),
    );
}
