//! Ground of the bay and surface of the sea, from the functions of the simulation.

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    light::NotShadowCaster,
    mesh::{Indices, MeshTag, PrimitiveTopology},
    prelude::*,
};
use render_ink::{InkComposite, InkStyle, SeaMaterial, SeaUniform};
use sim::{Bay, SeaFrame, bay};

use crate::{shapes::Shape, simulation::View};

/// Side of the squares of the terrain, in metres.
const CELL: f32 = 4.0;
const WEST: f32 = -420.0;
const NORTH: f32 = -160.0;
const COLUMNS: i32 = 210;
const ROWS: i32 = 186;

/// Terrain cut along smooth borders, one mesh per kind of ground.
pub struct Grounds {
    pub sand: Mesh,
    pub grass: Mesh,
    pub street: Mesh,
}

#[derive(Clone, Copy)]
struct Corner {
    at: Vec2,
    grass: f32,
    street: f32,
}

impl Corner {
    fn new(at: Vec2) -> Self {
        let beyond = |center: Vec2, half: Vec2| {
            let d = (at - center).abs() - half;
            d.max_element()
        };
        Self {
            at,
            grass: bay::inland(at) - 21.0,
            // Negative inside the town, the port's back yard and the depot.
            street: beyond(Vec2::new(18.0, 218.0), Vec2::new(93.0, 84.0))
                .min(beyond(Vec2::new(132.0, 108.0), Vec2::new(20.0, 22.0))),
        }
    }

    fn mix(self, other: Self, t: f32) -> Self {
        Self {
            at: self.at.lerp(other.at, t),
            grass: self.grass.lerp(other.grass, t),
            street: self.street.lerp(other.street, t),
        }
    }
}

/// Splits a convex polygon where `field` changes sign: (positive part, negative part).
fn split(polygon: &[Corner], field: impl Fn(&Corner) -> f32) -> (Vec<Corner>, Vec<Corner>) {
    let (mut above, mut below) = (Vec::new(), Vec::new());
    for (i, a) in polygon.iter().enumerate() {
        let b = &polygon[(i + 1) % polygon.len()];
        let (fa, fb) = (field(a), field(b));
        if fa >= 0.0 {
            above.push(*a);
        } else {
            below.push(*a);
        }
        if (fa >= 0.0) != (fb >= 0.0) {
            let cut = a.mix(*b, fa / (fa - fb));
            above.push(cut);
            below.push(cut);
        }
    }
    (above, below)
}

pub fn grounds(bay: &Bay) -> Grounds {
    let mut shapes = [Shape::default(), Shape::default(), Shape::default()];
    let mut add = |index: usize, polygon: &[Corner]| {
        if polygon.len() < 3 {
            return;
        }
        let shape = &mut shapes[index];
        let corners: Vec<u32> = polygon
            .iter()
            .map(|corner| {
                let at = corner.at;
                let height = |d: Vec2| bay.terrain(at + d);
                let normal = Vec3::new(
                    height(-Vec2::X) - height(Vec2::X),
                    2.0,
                    height(-Vec2::Y) - height(Vec2::Y),
                )
                .normalize();
                // Strokes follow the slope of a hand, about 35 degrees.
                let flow = Vec2::new(0.819 * at.x + 0.574 * at.y, -0.574 * at.x + 0.819 * at.y);
                shape.vertex(Vec3::new(at.x, height(Vec2::ZERO), at.y), normal, flow)
            })
            .collect();
        for i in 1..corners.len() - 1 {
            shape.triangle([corners[0], corners[i], corners[i + 1]]);
        }
    };

    let corners: Vec<Corner> = (0..=ROWS)
        .flat_map(|row| {
            (0..=COLUMNS).map(move |column| {
                Corner::new(Vec2::new(
                    WEST + column as f32 * CELL,
                    NORTH + row as f32 * CELL,
                ))
            })
        })
        .collect();
    let corner = |column: i32, row: i32| corners[(row * (COLUMNS + 1) + column) as usize];
    for row in 0..ROWS {
        for column in 0..COLUMNS {
            let square = [
                corner(column, row),
                corner(column, row + 1),
                corner(column + 1, row + 1),
                corner(column + 1, row),
            ];
            // The bottom of the sea is never seen: the water is opaque.
            if square.iter().all(|corner| corner.grass < -50.0) {
                continue;
            }
            let (natural, street) = split(&square, |corner| corner.street);
            add(2, &street);
            let (grass, sand) = split(&natural, |corner| corner.grass);
            add(0, &sand);
            add(1, &grass);
        }
    }
    let [sand, grass, street] = shapes;
    Grounds {
        sand: sand.mesh(),
        grass: grass.mesh(),
        street: street.mesh(),
    }
}

/// The surface of the sea, which follows the camera.
#[derive(Component)]
pub struct SeaSurface;

/// Squares of half a metre near the centre, larger and larger up to the horizon.
fn sea_grid() -> Mesh {
    let mut half = vec![0.0f32];
    let (mut at, mut step) = (0.0, 0.5);
    while at < 7000.0 {
        at += step;
        half.push(at);
        if at > 18.0 {
            step *= 1.085;
        }
    }
    let line: Vec<f32> = half
        .iter()
        .skip(1)
        .rev()
        .map(|x| -x)
        .chain(half.iter().copied())
        .collect();
    let count = line.len() as u32;
    let positions: Vec<Vec3> = line
        .iter()
        .flat_map(|z| line.iter().map(move |x| Vec3::new(*x, 0.0, *z)))
        .collect();
    let mut indices = Vec::new();
    for row in 0..count - 1 {
        for column in 0..count - 1 {
            let a = row * count + column;
            let (b, c, d) = (a + count, a + count + 1, a + 1);
            indices.extend([a, b, c, a, c, d]);
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_indices(Indices::U32(indices))
}

pub fn spawn_sea(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<SeaMaterial>>,
) {
    commands.spawn((
        SeaSurface,
        Mesh3d(meshes.add(sea_grid())),
        MeshMaterial3d(materials.add(SeaMaterial::default())),
        MeshTag::new(crate::scene::SEA_TAG),
        NoFrustumCulling,
        NotShadowCaster,
    ));
}

/// The uniform of the shader is the very state the boat floats on.
pub fn sea_uniform(frame: &SeaFrame, clock: f32) -> SeaUniform {
    SeaUniform {
        waves: frame.waves,
        shocks: frame.shocks,
        shape: frame.shape.truncate().extend(clock),
        shelter: frame.shelter,
    }
}

pub fn move_sea(
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    style: Res<InkStyle>,
    view: Res<View>,
    camera: Query<&Transform, (With<InkComposite>, Without<SeaSurface>)>,
    mut sea: Query<(&mut Transform, &MeshMaterial3d<SeaMaterial>), With<SeaSurface>>,
    mut materials: ResMut<Assets<SeaMaterial>>,
) {
    let (Ok(camera), Ok((mut transform, material))) = (camera.single(), sea.single_mut()) else {
        return;
    };
    // Steps of one square: vertices stay in place near the camera.
    let at = camera.translation;
    transform.translation = Vec3::new((at.x * 2.0).round() / 2.0, 0.0, (at.z * 2.0).round() / 2.0);
    if let Some(mut material) = materials.get_mut(&material.0) {
        let frame = view.sea(fixed.overstep_fraction());
        let mut sea = sea_uniform(&frame, style.drawing_clock(&time));
        // While one fishes, what is dark in the water is a fish.
        sea.shelter.w = match view.current.act.act {
            sim::Act::Calm => 0.0,
            // Once they have fled, the water darkens.
            sim::Act::Omens => ((view.act_seconds() - 30.0) / 28.0).clamp(0.0, 1.0),
            _ => 1.0,
        };
        material.sea = sea;
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use bevy::{
        render::render_resource::encase::{StorageBuffer, UniformBuffer},
        tasks::block_on,
    };
    use sim::{SeaState, Shock, SimConfig};
    use wgpu::util::DeviceExt;

    const COUNT: usize = 512;

    /// Runs `waves.wesl` on the graphics card. `None` without one.
    fn shader_displacements(sea: &SeaUniform, points: &[Vec2]) -> Option<Vec<Vec4>> {
        let instance = wgpu::Instance::default();
        let adapter = block_on(instance.request_adapter(&Default::default())).ok()?;
        let (device, queue) = block_on(adapter.request_device(&Default::default())).ok()?;
        let source = format!(
            "{}
            @group(0) @binding(0) var<uniform> sea: Sea;
            @group(0) @binding(1) var<storage, read> points: array<vec2<f32>>;
            @group(0) @binding(2) var<storage, read_write> moved: array<vec4<f32>>;
            @compute @workgroup_size(64)
            fn main(@builtin(global_invocation_id) id: vec3<u32>) {{
                let rest = points[id.x];
                let height = sea.shape.x + shocks(sea, rest);
                moved[id.x] = vec4(swell(sea, rest) + vec3(0.0, height, 0.0), 0.0);
            }}",
            render_ink::WAVES_SHADER
        );
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let mut uniform = UniformBuffer::new(Vec::<u8>::new());
        uniform.write(sea).unwrap();
        let mut storage = StorageBuffer::new(Vec::<u8>::new());
        storage.write(&points.to_vec()).unwrap();
        let filled = |contents: &[u8], usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents,
                usage,
            })
        };
        let sea = filled(&uniform.into_inner(), wgpu::BufferUsages::UNIFORM);
        let input = filled(&storage.into_inner(), wgpu::BufferUsages::STORAGE);
        let size = (points.len() * 16) as u64;
        let empty = |usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let output = empty(wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC);
        let read = empty(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
        let entries = [&sea, &input, &output].map(|buffer| buffer.as_entire_binding());
        let entries: Vec<_> = entries
            .into_iter()
            .enumerate()
            .map(|(binding, resource)| wgpu::BindGroupEntry {
                binding: binding as u32,
                resource,
            })
            .collect();
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(points.len().div_ceil(64) as u32, 1, 1);
        }
        encoder.copy_buffer_to_buffer(&output, 0, &read, 0, size);
        queue.submit([encoder.finish()]);
        read.slice(..)
            .map_async(wgpu::MapMode::Read, |result| result.unwrap());
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let bytes = read.slice(..).get_mapped_range().unwrap();
        Some(
            bytes
                .as_chunks::<16>()
                .0
                .iter()
                .map(|chunk| {
                    let at = |i: usize| f32::from_le_bytes(chunk[i..i + 4].try_into().unwrap());
                    Vec4::new(at(0), at(4), at(8), at(12))
                })
                .collect(),
        )
    }

    /// The boat floats on the water that is drawn.
    #[test]
    fn shader_and_simulation_waves_agree() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/config/sim.ron");
        let config: SimConfig = ron::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let mut sea = SeaState {
            level: -0.4,
            ..default()
        };
        sea.strike(Shock {
            origin: Vec2::new(40.0, -470.0),
            start_tick: 71_000,
            amplitude: 9.0,
            speed: 24.0,
        });
        // Twenty minutes into the game.
        let frame = sea.frame(&config.sea, 72_000.5);
        let points: Vec<Vec2> = (0..COUNT)
            .map(|i| {
                Vec2::new(
                    (i % 32) as f32 * 21.7 - 340.0,
                    (i / 32) as f32 * 41.3 - 560.0,
                )
            })
            .collect();
        let Some(drawn) = shader_displacements(&sea_uniform(&frame, 3.0), &points) else {
            eprintln!("no graphics card: comparison skipped");
            return;
        };
        let mut highest = 0.0f32;
        for (point, drawn) in points.iter().zip(&drawn) {
            let expected = frame.displacement(*point);
            assert!(
                expected.distance(drawn.truncate()) < 2e-3,
                "{point}: {expected} in Rust, {drawn} in WGSL"
            );
            highest = highest.max(expected.y);
        }
        assert!(highest > 1.5, "the shock wave is not covered: {highest}");
    }
}
