//! The bay, drawn from the description of the simulation.

use bevy::{
    camera::visibility::NoFrustumCulling,
    ecs::system::EntityCommands,
    light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap, NotShadowCaster},
    mesh::MeshTag,
    prelude::*,
};
use render_ink::{InkMaterial, InkStrokes};
use sim::{
    Bay, SimRng,
    bay::{DEEP, Footprint, LANDING, STREET, Solid, SolidKind},
};

use crate::{
    GameState, birds, blast, boat, creature, figure, furniture, ground, ruin,
    shapes::{self, Shape},
    simulation::{SimulationStart, View},
    tackle, water, winch,
};

/// Fixed viewpoints for captures: eye and target.
pub const VIEWS: [(Vec3, Vec3); 13] = [
    // The pier, the boat, the lighthouse: what the game begins with.
    (Vec3::new(-104.0, 4.2, 103.0), Vec3::new(-66.0, 2.6, 20.0)),
    // The bay from the quay.
    (Vec3::new(62.0, 4.2, 121.0), Vec3::new(-60.0, 4.0, 10.0)),
    // A street.
    (Vec3::new(35.5, 3.7, 149.0), Vec3::new(34.0, 12.0, 230.0)),
    // The town from the water.
    (Vec3::new(-6.0, 1.6, 40.0), Vec3::new(22.0, 17.0, 200.0)),
    // The breakwater.
    (Vec3::new(119.0, 4.9, -112.0), Vec3::new(38.0, 9.0, -216.0)),
    // The whole bay, from above.
    (Vec3::new(-190.0, 190.0, -330.0), Vec3::new(10.0, 0.0, 50.0)),
    // The open sea.
    (Vec3::new(-20.0, 2.0, -190.0), Vec3::new(45.0, 4.0, -420.0)),
    // The boat, close.
    (Vec3::new(-74.5, 2.6, 68.0), Vec3::new(-81.5, 0.5, 63.5)),
    // The glow, at the beginning of a game.
    (Vec3::new(-60.0, 3.5, 12.0), Vec3::new(-40.0, 0.0, -9.0)),
    // The creature at its first place, from the fourth act on: from the end of the pier,
    (Vec3::new(-84.0, 3.6, 56.0), Vec3::new(-8.0, 52.0, -470.0)),
    // from a boat beyond the breakwater,
    (Vec3::new(-20.0, 2.2, -290.0), Vec3::new(38.0, 62.0, -470.0)),
    // from its feet,
    (Vec3::new(78.0, 3.0, -372.0), Vec3::new(44.0, 70.0, -470.0)),
    // and from the side, whole.
    (
        Vec3::new(330.0, 60.0, -440.0),
        Vec3::new(40.0, 54.0, -470.0),
    ),
];

/// Where the colour wave starts: far out at sea, where the creature will rise.
pub const WAVE_ORIGIN: Vec3 = Vec3::new(DEEP.x, 90.0, DEEP.z);

/// Outline tag of the sea, and of what is drawn on it without an outline.
pub const SEA_TAG: u32 = 1;

#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct SceneSystems;

/// What the camera must not go through.
#[derive(Resource)]
pub struct Obstacles(pub Bay);

pub struct ScenePlugin;

impl Plugin for ScenePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(DirectionalLightShadowMap { size: 2048 })
            .insert_resource(Obstacles(Bay::new()))
            .add_systems(
                OnEnter(GameState::Playing),
                (
                    light,
                    ground::spawn_sea,
                    (spawn, figure::spawn).after(SimulationStart),
                ),
            )
            .add_systems(
                Update,
                (
                    boat::place,
                    boat::draw_wakes,
                    tackle::pose,
                    figure::animate,
                    tackle::draw,
                    water::live,
                    water::draw,
                    birds::fly,
                )
                    .chain()
                    .in_set(SceneSystems)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(
                Update,
                ground::move_sea
                    .after(crate::camera::CameraSystems)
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
            maximum_distance: if cascades == 1 { 80.0 } else { 260.0 },
            ..default()
        }
        .build(),
        // From the west, a little from the sea: lights the town's front and models everything else.
        Transform::from_xyz(-6.6, 6.0, -2.6).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

/// Spawns meshes, each with its own outline.
pub struct Stage<'w, 's, 'a> {
    pub commands: Commands<'w, 's>,
    meshes: &'a mut Assets<Mesh>,
    tag: u32,
}

impl Stage<'_, '_, '_> {
    pub fn add(
        &mut self,
        mesh: Mesh,
        material: &Handle<InkMaterial>,
        at: Transform,
    ) -> EntityCommands<'_> {
        let mesh = self.meshes.add(mesh);
        self.copy(&mesh, material, at)
    }

    /// Mesh made anew at each image, in world space, given to [`shapes::redraw`].
    /// Without a tag of its own, it has its own outline.
    pub fn sheet(
        &mut self,
        material: &Handle<InkMaterial>,
        tag: Option<u32>,
    ) -> EntityCommands<'_> {
        let mut shape = Shape::default();
        shape.face(&[Vec3::ZERO; 3], Vec3::X);
        let mut sheet = self.add(shape.mesh(), material, Transform::default());
        sheet.insert((Visibility::Hidden, NoFrustumCulling, NotShadowCaster));
        if let Some(tag) = tag {
            sheet.insert(MeshTag::new(tag));
        }
        sheet
    }

    pub fn mesh(&mut self, mesh: impl Into<Mesh>) -> Handle<Mesh> {
        self.meshes.add(mesh)
    }

    /// Same mesh at another place: drawn together.
    fn copy(
        &mut self,
        mesh: &Handle<Mesh>,
        material: &Handle<InkMaterial>,
        at: Transform,
    ) -> EntityCommands<'_> {
        self.tag += 1;
        self.commands.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            MeshTag::new(self.tag),
            at,
        ))
    }
}

#[derive(Resource, Clone)]
pub struct Paints {
    pub plain: Handle<InkMaterial>,
    pub medium: Handle<InkMaterial>,
    grass: Handle<InkMaterial>,
    pub glass: Handle<InkMaterial>,
    pub dark: Handle<InkMaterial>,
    /// The lightest colour, even in the shade.
    pub white: Handle<InkMaterial>,
    /// Solid ink.
    pub black: Handle<InkMaterial>,
    /// Shines by itself.
    pub lit: Handle<InkMaterial>,
}

fn spawn(
    commands: Commands,
    view: Res<View>,
    strokes: Res<InkStrokes>,
    obstacles: Res<Obstacles>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<InkMaterial>>,
) {
    let mut lit = strokes.solid(1.0, 0.0);
    lit.shine(1.0);
    let lit = materials.add(lit);
    let mut paint = |brightness, hatch| materials.add(strokes.solid(brightness, hatch));
    let paints = Paints {
        plain: paint(1.0, 1.0),
        medium: paint(0.62, 1.0),
        grass: paint(0.5, 0.75),
        glass: paint(0.36, 0.8),
        dark: paint(0.3, 0.7),
        white: paint(8.0, 0.0),
        black: paint(0.0, 0.0),
        lit,
    };
    let bay = &obstacles.0;
    let mut stage = Stage {
        commands,
        meshes: &mut meshes,
        tag: SEA_TAG,
    };

    let grounds = ground::grounds(bay);
    stage.add(grounds.sand, &paints.plain, Transform::default());
    stage.add(grounds.grass, &paints.grass, Transform::default());
    stage.add(grounds.street, &paints.medium, Transform::default());

    draw_solids(&mut stage, &paints, bay);
    stage
        .add(street_marks(), &paints.plain, Transform::default())
        .insert(NotShadowCaster);
    draw_backdrop(&mut stage, &paints, bay);

    for index in 0..view.current.players.len() {
        tackle::spawn(&mut stage, &paints, index);
    }
    water::spawn(&mut stage, &paints);
    birds::spawn(&mut stage, &paints);
    creature::spawn_foam(&mut stage, &paints.white);
    stage.sheet(&paints.lit, None).insert(creature::Beams);
    ruin::spawn(&mut stage, &paints, view.current.havoc.buildings.len());
    furniture::spawn(&mut stage, &paints, &bay.comforts);
    winch::spawn(&mut stage, &paints, bay);
    blast::spawn(&mut stage, &paints, bay);
    for state in &view.current.boats {
        boat::spawn(
            &mut stage,
            &paints.plain,
            &paints.medium,
            &paints.dark,
            state.id,
        );
        boat::spawn_wake(&mut stage, &paints.plain, state.id);
    }
    stage.commands.insert_resource(paints);
}

fn standing(solid: &Solid, height: f32) -> Transform {
    Transform::from_xyz(solid.center.x, height, solid.center.y)
        .with_rotation(Quat::from_rotation_y(solid.yaw))
}

/// Half sizes along local x and z.
pub fn extent(solid: &Solid) -> Vec2 {
    match solid.footprint {
        Footprint::Box(half) => half,
        Footprint::Disc(radius) => Vec2::splat(radius),
    }
}

fn draw_solids(stage: &mut Stage, paints: &Paints, bay: &Bay) {
    let trees: Vec<_> = (0..3).map(|seed| stage.meshes.add(tree(seed))).collect();
    let mut breakwater = Shape::default();
    let mut tanks = 0;
    for (index, solid) in bay.solids.iter().enumerate() {
        let half = extent(solid);
        let seed = index as u64;
        match solid.kind {
            SolidKind::Pier => draw_pier(stage, paints, solid),
            SolidKind::Quay => draw_quay(stage, paints, solid),
            SolidKind::Breakwater => match solid.footprint {
                Footprint::Box(_) => {
                    add_breakwater(&mut breakwater, solid);
                    stage.add(riprap(solid, seed), &paints.medium, Transform::default());
                }
                Footprint::Disc(radius) => {
                    breakwater.column(
                        Vec3::new(solid.center.x, solid.bottom, solid.center.y),
                        18,
                        (radius, radius),
                        solid.top - solid.bottom,
                        Vec2::ZERO,
                        0.0,
                    );
                }
            },
            SolidKind::Stairs | SolidKind::Pavement | SolidKind::Crate => {
                let mut shape = Shape::default();
                let height = solid.top - solid.bottom;
                shape.block(
                    Vec3::new(-half.x, 0.0, -half.y),
                    Vec3::new(2.0 * half.x, height, 2.0 * half.y),
                );
                let paint = if solid.kind == SolidKind::Crate {
                    // Lid and straps.
                    shape.block(
                        Vec3::new(-half.x - 0.04, height - 0.14, -half.y - 0.04),
                        Vec3::new(2.0 * half.x + 0.08, 0.1, 2.0 * half.y + 0.08),
                    );
                    &paints.medium
                } else {
                    &paints.plain
                };
                stage.add(shape.mesh(), paint, standing(solid, solid.bottom));
            }
            SolidKind::LighthouseBase => {
                let mut shape = Shape::default();
                shape.column(
                    Vec3::ZERO,
                    24,
                    (half.x * 1.15, half.x),
                    solid.top - solid.bottom,
                    Vec2::ZERO,
                    0.0,
                );
                stage.add(shape.mesh(), &paints.plain, standing(solid, solid.bottom));
                stage.add(riprap(solid, seed), &paints.medium, Transform::default());
            }
            SolidKind::Lighthouse => {
                stage.add(
                    lighthouse(),
                    &paints.plain,
                    standing(solid, solid.top - 34.0),
                );
            }
            SolidKind::Building { floors } => {
                let size = Vec3::new(2.0 * half.x, solid.top - STREET - 0.16, 2.0 * half.y);
                let (walls, panes) = shapes::office(size, shapes::windows(size), floors, true);
                let at = standing(solid, STREET + 0.16);
                let paint = if seed.is_multiple_of(3) {
                    &paints.medium
                } else {
                    &paints.plain
                };
                let whole = || ruin::Whole(index as u16);
                stage.add(walls.mesh(), paint, at).insert(whole());
                stage
                    .add(panes.mesh(), &paints.glass, at)
                    .insert((whole(), ruin::Panes));
            }
            // After a fall only: see `ruin.rs`; and `winch.rs`.
            SolidKind::Debris { .. } | SolidKind::Winch => {}
            SolidKind::Shed => draw_shed(stage, paints, solid),
            SolidKind::Tank => {
                let base = bay.terrain(solid.center);
                let mut shape = Shape::default();
                shape
                    .column(
                        Vec3::Y * -0.5,
                        28,
                        (half.x, half.x),
                        solid.top - base,
                        Vec2::ZERO,
                        0.0,
                    )
                    .column(
                        Vec3::Y * (solid.top - base - 0.5),
                        28,
                        (half.x + 0.15, 0.6),
                        1.1,
                        Vec2::ZERO,
                        0.0,
                    );
                stage
                    .add(shape.mesh(), &paints.plain, standing(solid, base))
                    .insert(blast::Tank(tanks));
                tanks += 1;
            }
            SolidKind::Bench => {
                let bench = furniture::bench(half, solid.top - solid.bottom);
                stage.add(bench, &paints.medium, standing(solid, solid.bottom));
            }
            SolidKind::Tree => {
                let ground = solid.bottom + 1.0;
                let height = solid.top - ground;
                stage.copy(
                    &trees[index % trees.len()],
                    &paints.glass,
                    Transform::from_xyz(solid.center.x, ground, solid.center.y)
                        .with_rotation(Quat::from_rotation_y(index as f32 * 2.4))
                        .with_scale(Vec3::splat(height / 8.0)),
                );
            }
            SolidKind::Rock { seed } => {
                stage.add(
                    shapes::basalt(seed, half.x * 1.1, solid.top - solid.bottom),
                    &paints.medium,
                    standing(solid, solid.bottom),
                );
            }
        }
    }
    stage.add(breakwater.mesh(), &paints.plain, Transform::default());
}

/// Deck boards, beams and piles. Neighbouring boards are different objects: outlines draw the gaps.
fn draw_pier(stage: &mut Stage, paints: &Paints, solid: &Solid) {
    const BOARD: f32 = 0.42;
    let half = extent(solid);
    let mut boards = [Shape::default(), Shape::default()];
    let count = (2.0 * half.y / BOARD).round().max(1.0);
    let length = 2.0 * half.y / count;
    let mut random = SimRng::new(17);
    for i in 0..count as u32 {
        let spare = random.range(0.0, 0.14);
        boards[(i & 1) as usize].block(
            Vec3::new(-half.x - spare, -0.09, -half.y + i as f32 * length),
            Vec3::new(2.0 * half.x + spare + random.range(0.0, 0.14), 0.09, length),
        );
    }
    let at = standing(solid, solid.top);
    for boards in boards {
        stage.add(boards.mesh(), &paints.plain, at);
    }
    let mut frame = Shape::default();
    for side in [-1.0, 1.0] {
        let x = side * (half.x - 0.3);
        frame.block(
            Vec3::new(x - 0.1, -0.36, -half.y),
            Vec3::new(0.2, 0.26, 2.0 * half.y),
        );
        let piles = (2.0 * half.y / 4.4).ceil();
        for i in 0..=piles as u32 {
            let z = -half.y + 0.25 + (2.0 * half.y - 0.5) * i as f32 / piles;
            // Every other pile goes above the deck, to moor boats.
            let top = if i % 2 == 0 { 0.75 } else { -0.1 };
            frame.column(
                Vec3::new(side * (half.x + 0.12), -10.0, z),
                8,
                (0.16, 0.14),
                10.0 + top,
                Vec2::ZERO,
                0.3,
            );
        }
    }
    stage.add(frame.mesh(), &paints.medium, at);
}

/// Wall, slabs whose joints are outlines, kerb and bollards.
fn draw_quay(stage: &mut Stage, paints: &Paints, solid: &Solid) {
    let half = extent(solid);
    let at = standing(solid, solid.top);
    let depth = solid.top - solid.bottom;
    let mut wall = Shape::default();
    wall.block(
        Vec3::new(-half.x, -depth, -half.y),
        Vec3::new(2.0 * half.x, depth - 0.02, 2.0 * half.y),
    );
    // Fenders.
    let mut fenders = Shape::default();
    let count = (half.x / 4.0) as i32;
    for i in -count..=count {
        fenders.block(
            Vec3::new(i as f32 * 4.0 - 0.15, -2.2, -half.y - 0.16),
            Vec3::new(0.3, 2.0, 0.16),
        );
    }
    stage.add(wall.mesh(), &paints.plain, at);
    stage.add(fenders.mesh(), &paints.dark, at);

    let cells = (2.0 * half / 5.0).round();
    let cell = 2.0 * half / cells;
    let mut slabs = [Shape::default(), Shape::default()];
    for row in 0..cells.y as u32 {
        for column in 0..cells.x as u32 {
            let min = Vec2::new(column as f32, row as f32) * cell - half;
            let corner = |x: f32, z: f32| Vec3::new(min.x + x * cell.x, 0.0, min.y + z * cell.y);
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
        stage.add(slab.mesh(), &paints.plain, at);
    }

    let mut edge = Shape::default();
    edge.block(
        Vec3::new(-half.x, 0.0, -half.y),
        Vec3::new(2.0 * half.x, 0.14, 0.4),
    );
    let mut x = -half.x + 5.0;
    while x < half.x {
        let foot = Vec3::new(x, 0.14, -half.y + 0.2);
        edge.column(foot, 10, (0.2, 0.16), 0.36, Vec2::ZERO, 0.0)
            .column(
                foot + Vec3::Y * 0.36,
                10,
                (0.27, 0.24),
                0.12,
                Vec2::ZERO,
                0.0,
            );
        x += 11.0;
    }
    stage.add(edge.mesh(), &paints.plain, at);
}

/// Section of the breakwater, in world space: all sections make one object.
fn add_breakwater(shape: &mut Shape, solid: &Solid) {
    let half = extent(solid);
    let turn = Quat::from_rotation_y(solid.yaw);
    let at = |x: f32, y: f32, z: f32| {
        Vec3::new(solid.center.x, y, solid.center.y) + turn * Vec3::new(x * half.x, 0.0, z * half.y)
    };
    let along = turn * Vec3::Z;
    let (top, bottom) = (solid.top, solid.bottom);
    shape.face_towards(
        &[
            at(-1., top, -1.),
            at(-1., top, 1.),
            at(1., top, 1.),
            at(1., top, -1.),
        ],
        Vec3::Y,
        along,
    );
    for side in [-1.0, 1.0] {
        shape.face_towards(
            &[
                at(side, bottom, -1.),
                at(side, bottom, 1.),
                at(side, top, 1.),
                at(side, top, -1.),
            ],
            turn * Vec3::X * side,
            Vec3::new(0.4, 0.8, 0.4),
        );
    }
}

/// Tumbled blocks at the foot of a wall, in world space.
fn riprap(solid: &Solid, seed: u64) -> Mesh {
    let mut random = SimRng::new(seed);
    let mut shape = Shape::default();
    let mut block = |at: Vec2, random: &mut SimRng| {
        let size = random.range(0.8, 1.7);
        let top = random.range(0.2, 1.5);
        shape.column(
            Vec3::new(at.x, -3.0, at.y),
            random.range(4.0, 6.99) as u32,
            (size * 1.25, size),
            3.0 + top,
            Vec2::new(random.range(-0.5, 0.5), random.range(-0.5, 0.5)),
            random.range(0.0, 3.0),
        );
    };
    match solid.footprint {
        Footprint::Box(half) => {
            let turn = Quat::from_rotation_y(solid.yaw);
            for side in [-1.0, 1.0] {
                let mut z = -half.y;
                while z < half.y {
                    let x = side * (half.x + random.range(0.2, 2.0));
                    let offset = turn * Vec3::new(x, 0.0, z);
                    block(solid.center + offset.xz(), &mut random);
                    z += random.range(0.9, 1.8);
                }
            }
        }
        Footprint::Disc(radius) => {
            let mut angle = 0.0;
            while angle < std::f32::consts::TAU {
                let out = radius * 1.08 + random.range(0.2, 2.0);
                let side = Vec2::from_angle(angle);
                // Nothing under the landing stage.
                if side.dot(LANDING) < 0.94 {
                    block(solid.center + side * out, &mut random);
                }
                angle += random.range(0.9, 1.8) / out;
            }
        }
    }
    shape.mesh()
}

/// Gabled warehouse with a large door towards the sea.
fn draw_shed(stage: &mut Stage, paints: &Paints, solid: &Solid) {
    let half = extent(solid);
    let height = solid.top - STREET;
    let ridge = height + 2.2;
    let at = |x: f32, y: f32, z: f32| Vec3::new(x * half.x, y, z * half.y);
    let mut walls = Shape::default();
    walls.block(
        Vec3::new(-half.x, 0.0, -half.y),
        Vec3::new(2.0 * half.x, height, 2.0 * half.y),
    );
    for x in [-1.0, 1.0] {
        walls.face_towards(
            &[at(x, height, -1.), at(x, height, 1.), at(x, ridge, 0.)],
            Vec3::X * x,
            Vec3::Y,
        );
    }
    let mut roof = Shape::default();
    for z in [-1.0, 1.0] {
        let eave = height - 0.25;
        roof.face_towards(
            &[
                at(-1.04, eave, 1.1 * z),
                at(1.04, eave, 1.1 * z),
                at(1.04, ridge + 0.05, 0.),
                at(-1.04, ridge + 0.05, 0.),
            ],
            Vec3::new(0.0, 1.0, z),
            Vec3::new(0.0, -1.0, z),
        );
    }
    let mut doors = Shape::default();
    for x in [-0.55, 0.1] {
        doors.block(
            Vec3::new(x * half.x, 0.0, -half.y - 0.08),
            Vec3::new(0.45 * half.x, height * 0.72, 0.08),
        );
    }
    let place = standing(solid, STREET);
    stage.add(walls.mesh(), &paints.plain, place);
    stage.add(roof.mesh(), &paints.medium, place);
    stage.add(doors.mesh(), &paints.glass, place);
}

/// Dashes in the middle of the streets, crossings at the corners.
fn street_marks() -> Mesh {
    let mut shape = Shape::default();
    let mut mark = |center: Vec2, half: Vec2| {
        let at =
            |x: f32, z: f32| Vec3::new(center.x + x * half.x, STREET - 0.03, center.y + z * half.y);
        shape.face(
            &[at(-1., 1.), at(1., 1.), at(1., -1.), at(-1., -1.)],
            Vec3::X,
        );
    };
    // Streets run between the plots: every 35 m eastwards, every 33 m inland.
    for column in 0..4 {
        let x = -34.5 + 35.0 * column as f32;
        for i in 0..32 {
            let z = 150.0 + 4.5 * i as f32;
            // Nothing in the middle of crossroads.
            let crossroads = (z - 186.5).rem_euclid(33.0);
            if (6.5..26.5).contains(&crossroads) {
                mark(Vec2::new(x, z), Vec2::new(0.09, 1.1));
            }
        }
        for row in 0..4 {
            let z = 157.5 + 33.0 * row as f32;
            for stripe in -3..=3 {
                mark(Vec2::new(x + stripe as f32 * 1.05, z), Vec2::new(0.26, 1.5));
            }
        }
    }
    shape.mesh()
}

/// Conifer, 8 m high.
fn tree(seed: u64) -> Mesh {
    let mut random = SimRng::new(seed);
    let mut shape = Shape::default();
    shape.column(Vec3::Y * -0.5, 6, (0.24, 0.16), 2.4, Vec2::ZERO, 0.0);
    let mut height = 1.3;
    for (radius, rise) in [(2.0, 3.0), (1.6, 2.8), (1.1, 2.9)] {
        let lean = Vec3::new(random.range(-0.15, 0.15), height, random.range(-0.15, 0.15));
        shape.column(
            lean,
            7,
            (radius * random.range(0.9, 1.1), 0.05),
            rise,
            Vec2::ZERO,
            random.range(0.0, 1.0),
        );
        height += 1.9;
    }
    shape.mesh()
}

/// Towers behind the town and islands at sea: one outline each, flattened by the haze.
fn draw_backdrop(stage: &mut Stage, paints: &Paints, bay: &Bay) {
    let mut random = SimRng::new(11);
    for row in 0..3 {
        let distance = [345.0, 430.0, 540.0][row];
        for i in 0..13 {
            let width = random.range(20.0, 34.0);
            let height = random.range(45.0, 100.0) + 22.0 * row as f32;
            let x = (i as f32 - 6.0) * 40.0 + 18.0 + random.range(-9.0, 9.0);
            let z = distance + random.range(-14.0, 14.0);
            // Hills are steep: foundations go below the lowest corner, wherever it is.
            const DEPTH: f32 = 60.0;
            let base = bay.terrain(Vec2::new(x, z)).max(0.0) - 4.0;
            let mut tower = Shape::default();
            tower.block(
                Vec3::new(-width / 2.0, -DEPTH, -width / 2.0),
                Vec3::new(width, height + DEPTH, width * 0.8),
            );
            if random.unit() > 0.4 {
                tower.block(
                    Vec3::new(-width * 0.2, height, -width * 0.2),
                    Vec3::new(width * 0.4, height * 0.1, width * 0.3),
                );
            }
            let rest = Transform::from_xyz(x, base, z)
                .with_rotation(Quat::from_rotation_y(random.range(-0.3, 0.3)));
            stage
                .add(tower.mesh(), &paints.plain, rest)
                .insert(ruin::Tower {
                    number: (row * 13 + i) as u32,
                    height,
                    rest,
                });
        }
    }
    for (x, z, radius, height) in [
        (-900.0, -1300.0, 260.0, 95.0),
        (-640.0, -1650.0, 300.0, 60.0),
        (980.0, -1500.0, 340.0, 120.0),
    ] {
        let mut island = Shape::default();
        island
            .column(
                Vec3::Y * -20.0,
                11,
                (radius, radius * 0.45),
                20.0 + height * 0.7,
                Vec2::new(0.05, 0.0),
                0.4,
            )
            .column(
                Vec3::new(-radius * 0.1, height * 0.6, 0.0),
                9,
                (radius * 0.45, radius * 0.1),
                height * 0.4,
                Vec2::ZERO,
                0.0,
            );
        stage.add(island.mesh(), &paints.plain, Transform::from_xyz(x, 0.0, z));
    }
}

fn lighthouse() -> Mesh {
    let mut shape = Shape::default();
    shape
        .column(
            Vec3::new(0.0, 4.0, 0.0),
            14,
            (3.4, 2.2),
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
