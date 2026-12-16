//! Style test scene (M1): quay, sphere, building, basalt block, water and a far shore.
//! The player is a plain block until M2.

use bevy::{
    light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap},
    mesh::MeshTag,
    prelude::*,
};
use render_ink::{InkMaterial, InkStrokes};

use crate::{
    GameState,
    shapes::{self, Shape},
    simulation::{SimulationStart, View},
};

/// Fixed viewpoints for captures: eye and target.
pub const VIEWS: [(Vec3, Vec3); 4] = [
    // The four subjects and the far shore.
    (Vec3::new(13.0, 1.9, 25.0), Vec3::new(-3.5, 7.2, -12.0)),
    // Strokes on the sphere and the block.
    (Vec3::new(9.5, 2.2, 11.5), Vec3::new(4.0, 2.2, 0.0)),
    // Foot of the building, for scale.
    (Vec3::new(-1.0, 0.5, 13.0), Vec3::new(-9.0, 9.0, -8.0)),
    // The bay.
    (Vec3::new(8.0, 4.0, 6.0), Vec3::new(40.0, 3.0, -60.0)),
];

/// Where the colour wave starts: far out in the bay, where the creature will rise.
pub const WAVE_ORIGIN: Vec3 = Vec3::new(160.0, 20.0, -420.0);

const WATER_LEVEL: f32 = -1.4;
const QUAY: f32 = 24.0;

#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct SceneSystems;

/// Figure of the player at this index of the snapshots.
#[derive(Component)]
struct Figure(usize);

pub struct ScenePlugin;

impl Plugin for ScenePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(DirectionalLightShadowMap { size: 2048 })
            .add_systems(
                OnEnter(GameState::Playing),
                (light, spawn.after(SimulationStart)),
            )
            .add_systems(
                Update,
                move_figures
                    .in_set(SceneSystems)
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

fn light(mut commands: Commands) {
    // WebGL2 only offers one cascade.
    let cascades = if cfg!(feature = "webgl2") { 1 } else { 3 };
    commands.spawn((
        DirectionalLight {
            shadow_maps_enabled: true,
            shadow_normal_bias: 2.5,
            ..default()
        },
        CascadeShadowConfigBuilder {
            num_cascades: cascades,
            first_cascade_far_bound: 25.0,
            maximum_distance: if cascades == 1 { 80.0 } else { 180.0 },
            ..default()
        }
        .build(),
        Transform::from_xyz(-5.0, 6.5, 6.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

/// Spawns meshes, each with its own outline.
struct Stage<'w, 's, 'a> {
    commands: Commands<'w, 's>,
    meshes: &'a mut Assets<Mesh>,
    tag: u32,
}

impl Stage<'_, '_, '_> {
    fn add(
        &mut self,
        mesh: Mesh,
        material: &Handle<InkMaterial>,
        at: Transform,
    ) -> EntityCommands<'_> {
        self.tag += 1;
        self.commands.spawn((
            Mesh3d(self.meshes.add(mesh)),
            MeshMaterial3d(material.clone()),
            MeshTag::new(self.tag),
            at,
        ))
    }
}

fn spawn(
    commands: Commands,
    view: Res<View>,
    strokes: Res<InkStrokes>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<InkMaterial>>,
) {
    let plain = materials.add(strokes.solid(1.0, 1.0));
    let rock = materials.add(strokes.solid(0.62, 1.0));
    let glass = materials.add(strokes.solid(0.36, 0.8));
    let coat = materials.add(strokes.solid(0.45, 1.0));
    let water = materials.add(strokes.water());
    let mut stage = Stage {
        commands,
        meshes: &mut meshes,
        tag: 0,
    };

    // Water and quay.
    stage.add(
        Plane3d::default().mesh().size(8000.0, 8000.0).build(),
        &water,
        Transform::from_xyz(0.0, WATER_LEVEL, 0.0),
    );
    let mut quay = Shape::default();
    quay.block(
        Vec3::new(-QUAY, -6.0, -QUAY),
        Vec3::new(2.0 * QUAY, 5.98, 2.0 * QUAY),
    );
    stage.add(quay.mesh(), &plain, Transform::default());
    // Alternate slabs are separate objects: outlines draw the joints, as thin far away as up close.
    let mut slabs = [Shape::default(), Shape::default()];
    const SLAB: f32 = QUAY / 5.0;
    for row in -5i32..5 {
        for column in -5i32..5 {
            let min = Vec3::new(column as f32, 0.0, row as f32) * SLAB;
            let corner = |x: f32, z: f32| min + Vec3::new(x, 0.0, z) * SLAB;
            slabs[((row + column) & 1) as usize].face(
                &[
                    corner(0., 1.),
                    corner(1., 1.),
                    corner(1., 0.),
                    corner(0., 0.),
                ],
                Vec3::new(1.0, 0.0, 0.4),
            );
        }
    }
    for slab in slabs {
        stage.add(slab.mesh(), &plain, Transform::default());
    }
    let mut kerb = Shape::default();
    kerb.block(
        Vec3::new(QUAY - 0.5, 0.0, -QUAY),
        Vec3::new(0.5, 0.22, 2.0 * QUAY),
    )
    .block(
        Vec3::new(-QUAY, 0.0, -QUAY),
        Vec3::new(2.0 * QUAY - 0.5, 0.22, 0.5),
    );
    for i in 0..5 {
        let z = -18.0 + 9.0 * i as f32;
        kerb.column(
            Vec3::new(QUAY - 1.3, 0.0, z),
            10,
            (0.22, 0.18),
            0.5,
            Vec2::ZERO,
            0.0,
        )
        .column(
            Vec3::new(QUAY - 1.3, 0.5, z),
            10,
            (0.32, 0.28),
            0.14,
            Vec2::ZERO,
            0.0,
        );
    }
    stage.add(kerb.mesh(), &plain, Transform::default());

    // The four subjects.
    stage.add(
        shapes::sphere(2.0),
        &plain,
        Transform::from_xyz(5.5, 2.0, 2.0),
    );
    let (walls, panes) = shapes::office(Vec3::new(14.0, 19.0, 10.0), UVec2::new(5, 4), 6);
    let place = Transform::from_xyz(-10.0, 0.0, -9.0);
    stage.add(walls, &plain, place);
    stage.add(panes, &glass, place);
    stage.add(
        basalt(7, 4.4, 7.5),
        &rock,
        Transform::from_xyz(8.5, -0.2, -7.5),
    );
    stage.add(
        basalt(23, 9.0, 15.0),
        &rock,
        Transform::from_xyz(48.0, WATER_LEVEL - 1.0, -42.0),
    );

    // Far shore: one outline per building, so that haze flattens them into planes.
    let mut random = sim::SimRng::new(11);
    for row in 0..3 {
        let distance = [210.0, 420.0, 800.0][row];
        for i in 0..16 {
            let width = random.range(0.05, 0.085) * distance;
            let height = random.range(0.05, 0.2) * distance * if row == 2 { 1.25 } else { 0.8 };
            let angle = -1.25 + 0.105 * i as f32 + random.range(-0.03, 0.03);
            let mut tower = Shape::default();
            tower.block(
                Vec3::new(-width / 2.0, -8.0, -width / 2.0),
                Vec3::new(width, height, width * 0.8),
            );
            if random.unit() > 0.5 {
                let top = Vec3::new(-width * 0.2, height - 8.0, -width * 0.2);
                tower.block(top, Vec3::new(width * 0.4, height * 0.12, width * 0.3));
            }
            let at = Vec3::new(angle.sin(), 0.0, -angle.cos()) * distance;
            let turn = Quat::from_rotation_y(-angle + random.range(-0.4, 0.4));
            stage.add(
                tower.mesh(),
                &plain,
                Transform::from_translation(at).with_rotation(turn),
            );
        }
    }
    stage.add(
        lighthouse(),
        &plain,
        Transform::from_xyz(118.0, WATER_LEVEL, -190.0),
    );

    for index in 0..view.current.players.len() {
        let mut figure = Shape::default();
        figure
            .column(Vec3::ZERO, 8, (0.34, 0.2), 1.45, Vec2::ZERO, 0.0)
            .column(Vec3::Y * 1.45, 8, (0.17, 0.12), 0.3, Vec2::ZERO, 0.0);
        stage
            .add(figure.mesh(), &coat, Transform::default())
            .insert(Figure(index));
    }
}

/// Cluster of broken basalt columns.
fn basalt(seed: u64, radius: f32, height: f32) -> Mesh {
    let mut random = sim::SimRng::new(seed);
    let mut shape = Shape::default();
    let cell = radius * 0.26;
    for row in -4i32..=4 {
        for column in -4i32..=4 {
            let x = (column as f32 + 0.5 * (row & 1) as f32) * cell * 3f32.sqrt();
            let z = row as f32 * cell * 1.5;
            let edge = Vec2::new(x, z * 1.25).length() / radius;
            if edge > 1.0 {
                continue;
            }
            let top = height * (1.0 - edge * edge * 0.75) * random.range(0.72, 1.05);
            let tilt = Vec2::new(random.range(-0.35, 0.35), random.range(-0.1, 0.5));
            shape.column(
                Vec3::new(x, -1.0, z),
                6,
                (cell * 1.0, cell * 0.97),
                top + 1.0,
                tilt,
                std::f32::consts::FRAC_PI_6,
            );
        }
    }
    shape.mesh()
}

fn lighthouse() -> Mesh {
    let mut shape = Shape::default();
    shape
        .column(
            Vec3::new(0.0, -2.0, 0.0),
            9,
            (17.0, 11.0),
            6.0,
            Vec2::ZERO,
            0.2,
        )
        .column(
            Vec3::new(0.0, 4.0, 0.0),
            14,
            (3.6, 2.3),
            24.0,
            Vec2::ZERO,
            0.0,
        )
        .column(
            Vec3::new(0.0, 28.0, 0.0),
            14,
            (3.4, 3.4),
            0.8,
            Vec2::ZERO,
            0.0,
        )
        .column(
            Vec3::new(0.0, 28.8, 0.0),
            10,
            (1.7, 1.7),
            3.2,
            Vec2::ZERO,
            0.0,
        )
        .column(
            Vec3::new(0.0, 32.0, 0.0),
            10,
            (2.3, 0.1),
            2.0,
            Vec2::ZERO,
            0.0,
        );
    shape.mesh()
}

fn move_figures(
    fixed: Res<Time<Fixed>>,
    view: Res<View>,
    mut figures: Query<(&Figure, &mut Transform)>,
) {
    for (figure, mut transform) in &mut figures {
        if let Some(player) = view.player(figure.0, fixed.overstep_fraction()) {
            transform.translation = player.position;
            transform.rotation = Quat::from_rotation_y(player.yaw);
        }
    }
}
