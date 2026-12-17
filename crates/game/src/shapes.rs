//! Meshes built by code, with the surface coordinates that hatching follows.

use std::f32::consts::{PI, TAU};

use bevy::{asset::RenderAssetUsages, mesh::Indices, mesh::PrimitiveTopology, prelude::*};
use render_ink::ATTRIBUTE_FLOW;

/// Replaces the content of a mesh made anew at each image; hides it when there is nothing to draw.
pub fn redraw(
    shape: Shape,
    mesh: &Mesh3d,
    visibility: &mut Mut<Visibility>,
    meshes: &mut Assets<Mesh>,
) {
    let shown = !shape.is_empty();
    visibility.set_if_neq(if shown {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    // Never empty: a mesh without vertices cannot be drawn.
    if shown && let Some(mut mesh) = meshes.get_mut(&mesh.0) {
        *mesh = shape.mesh();
    }
}

/// Accumulates flat faces, then becomes a [`Mesh`].
#[derive(Default)]
pub struct Shape {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    flow: Vec<Vec2>,
    indices: Vec<u32>,
}

impl Shape {
    /// Convex face, counter-clockwise. Strokes run along `grain`, projected on the face.
    pub fn face(&mut self, corners: &[Vec3], grain: Vec3) -> &mut Self {
        let normal = (corners[1] - corners[0])
            .cross(corners[2] - corners[0])
            .normalize_or(Vec3::Y);
        let along = (grain - normal * grain.dot(normal))
            .try_normalize()
            .unwrap_or_else(|| normal.any_orthonormal_vector());
        let across = normal.cross(along);
        let first = self.positions.len() as u32;
        for corner in corners {
            self.positions.push(*corner);
            self.normals.push(normal);
            self.flow
                .push(Vec2::new(corner.dot(along), corner.dot(across)));
        }
        for i in 1..corners.len() as u32 - 1 {
            self.indices.extend([first, first + i, first + i + 1]);
        }
        self
    }

    /// Face seen from the side `outwards` points to, whatever the order of its corners.
    pub fn face_towards(&mut self, corners: &[Vec3], outwards: Vec3, grain: Vec3) -> &mut Self {
        let normal = (corners[1] - corners[0]).cross(corners[2] - corners[0]);
        if normal.dot(outwards) >= 0.0 {
            self.face(corners, grain)
        } else {
            let reversed: Vec<_> = corners.iter().rev().copied().collect();
            self.face(&reversed, grain)
        }
    }

    /// Single vertex of a smooth surface, joined to others by [`Shape::triangle`].
    pub fn vertex(&mut self, position: Vec3, normal: Vec3, flow: Vec2) -> u32 {
        self.positions.push(position);
        self.normals.push(normal);
        self.flow.push(flow);
        self.positions.len() as u32 - 1
    }

    pub fn triangle(&mut self, corners: [u32; 3]) {
        self.indices.extend(corners);
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    /// Axis-aligned box from its lowest corner.
    pub fn block(&mut self, min: Vec3, size: Vec3) -> &mut Self {
        let corner = |x: f32, y: f32, z: f32| min + size * Vec3::new(x, y, z);
        let slant = Vec3::new(0.5, 0.8, 0.5);
        self.face(
            &[
                corner(0., 0., 1.),
                corner(1., 0., 1.),
                corner(1., 1., 1.),
                corner(0., 1., 1.),
            ],
            slant,
        )
        .face(
            &[
                corner(1., 0., 0.),
                corner(0., 0., 0.),
                corner(0., 1., 0.),
                corner(1., 1., 0.),
            ],
            slant,
        )
        .face(
            &[
                corner(1., 0., 1.),
                corner(1., 0., 0.),
                corner(1., 1., 0.),
                corner(1., 1., 1.),
            ],
            slant,
        )
        .face(
            &[
                corner(0., 0., 0.),
                corner(0., 0., 1.),
                corner(0., 1., 1.),
                corner(0., 1., 0.),
            ],
            slant,
        )
        .face(
            &[
                corner(0., 1., 1.),
                corner(1., 1., 1.),
                corner(1., 1., 0.),
                corner(0., 1., 0.),
            ],
            Vec3::new(1., 0., 0.4),
        )
        .face(
            &[
                corner(0., 0., 0.),
                corner(1., 0., 0.),
                corner(1., 0., 1.),
                corner(0., 0., 1.),
            ],
            Vec3::X,
        )
    }

    /// Thin face seen from both sides.
    pub fn leaf(&mut self, corners: &[Vec3], grain: Vec3) -> &mut Self {
        let reversed: Vec<_> = corners.iter().rev().copied().collect();
        self.face(corners, grain).face(&reversed, grain)
    }

    /// Round bar along a curve, given by its points and radii.
    pub fn tube(&mut self, sides: u32, points: &[(Vec3, f32)]) -> &mut Self {
        for pair in points.windows(2) {
            let [(a, from), (b, to)] = pair else { continue };
            let Some(axis) = (*b - *a).try_normalize() else {
                continue;
            };
            let u = axis.any_orthonormal_vector();
            let v = axis.cross(u);
            let out = |i: u32| {
                let (sin, cos) = (TAU * i as f32 / sides as f32).sin_cos();
                u * cos + v * sin
            };
            for i in 0..sides {
                let (p, q) = (out(i), out(i + 1));
                self.face_towards(
                    &[*a + p * *from, *a + q * *from, *b + q * *to, *b + p * *to],
                    p + q,
                    axis,
                );
            }
        }
        self
    }

    /// Small diamond: a drop of water.
    pub fn diamond(&mut self, center: Vec3, radius: f32) -> &mut Self {
        for x in [-1.0, 1.0] {
            for y in [-1.5, 1.5] {
                for z in [-1.0, 1.0] {
                    let out = Vec3::new(x, y, z);
                    self.face_towards(
                        &[
                            center + Vec3::X * x * radius,
                            center + Vec3::Y * y * radius,
                            center + Vec3::Z * z * radius,
                        ],
                        out,
                        Vec3::Y,
                    );
                }
            }
        }
        self
    }

    /// Vertical prism or cone frustum with a tilted top.
    pub fn column(
        &mut self,
        base: Vec3,
        sides: u32,
        radii: (f32, f32),
        height: f32,
        tilt: Vec2,
        spin: f32,
    ) -> &mut Self {
        let ring = |radius: f32, y: f32, tilt: Vec2| -> Vec<Vec3> {
            (0..sides)
                .map(|i| {
                    let (sin, cos) = (spin + TAU * i as f32 / sides as f32).sin_cos();
                    let offset = Vec2::new(cos, -sin) * radius;
                    base + Vec3::new(offset.x, y + offset.dot(tilt), offset.y)
                })
                .collect()
        };
        let (bottom, top) = (ring(radii.0, 0.0, Vec2::ZERO), ring(radii.1, height, tilt));
        for i in 0..sides as usize {
            let j = (i + 1) % sides as usize;
            self.face(
                &[bottom[i], bottom[j], top[j], top[i]],
                Vec3::new(0.25, 1.0, 0.25),
            );
        }
        self.face(&top, Vec3::new(1.0, 0.0, 0.3))
    }

    /// Smooth surface around a vertical axis, from sections (centre, radii along x and z), bottom
    /// to top, closed at both ends.
    pub fn lathe(&mut self, sides: u32, sections: &[(Vec3, Vec2)]) -> &mut Self {
        let first = self.positions.len() as u32;
        let count = sections.len();
        for (i, (center, radii)) in sections.iter().enumerate() {
            let (low, high) = (
                &sections[i.saturating_sub(1)],
                &sections[(i + 1).min(count - 1)],
            );
            let rise = (high.0.y - low.0.y).max(1e-3);
            let flare = (high.1 - low.1) / rise;
            for side in 0..=sides {
                let turn = TAU * side as f32 / sides as f32;
                let (sin, cos) = turn.sin_cos();
                let out = Vec2::new(cos, -sin);
                let normal = Vec3::new(out.x, -flare.dot(out.abs()), out.y).normalize();
                let offset = out * *radii;
                // Strokes go down the cloth.
                self.vertex(
                    *center + Vec3::new(offset.x, 0.0, offset.y),
                    normal,
                    Vec2::new(center.y, turn * radii.max_element()),
                );
            }
        }
        let stride = sides + 1;
        for i in 0..count as u32 - 1 {
            for side in 0..sides {
                let a = first + i * stride + side;
                self.triangle([a, a + 1, a + stride]);
                self.triangle([a + 1, a + stride + 1, a + stride]);
            }
        }
        for (ring, up) in [(0, false), (count as u32 - 1, true)] {
            let start = (first + ring * stride) as usize;
            let rim: Vec<Vec3> = self.positions[start..start + sides as usize].to_vec();
            let outwards = if up { Vec3::Y } else { Vec3::NEG_Y };
            self.face_towards(&rim, outwards, Vec3::X);
        }
        self
    }

    pub fn mesh(self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(ATTRIBUTE_FLOW, self.flow)
        .with_inserted_indices(Indices::U32(self.indices))
    }
}

/// Sphere whose strokes follow the parallels.
pub fn sphere(radius: f32) -> Mesh {
    const RINGS: u32 = 12;
    const SEGMENTS: u32 = 20;
    let mut shape = Shape::default();
    for ring in 0..=RINGS {
        let latitude = PI * (ring as f32 / RINGS as f32 - 0.5);
        for segment in 0..=SEGMENTS {
            let longitude = TAU * segment as f32 / SEGMENTS as f32;
            let normal = Vec3::new(
                latitude.cos() * longitude.sin(),
                latitude.sin(),
                latitude.cos() * longitude.cos(),
            );
            shape.positions.push(normal * radius);
            shape.normals.push(normal);
            shape.flow.push(Vec2::new(longitude, latitude) * radius);
        }
    }
    let stride = SEGMENTS + 1;
    for ring in 0..RINGS {
        for segment in 0..SEGMENTS {
            let a = ring * stride + segment;
            shape
                .indices
                .extend([a, a + 1, a + stride, a + 1, a + stride + 1, a + stride]);
        }
    }
    // Tilted axis: parallels read as curves, not as horizontal lines.
    shape
        .mesh()
        .rotated_by(Quat::from_euler(EulerRot::XYZ, 0.5, 0.0, 0.55))
}

/// Office building standing on y = 0, centred. Returns its walls and its window panes.
pub fn office(size: Vec3, columns: UVec2, floors: u32) -> (Mesh, Mesh) {
    const RECESS: f32 = 0.35;
    let (mut walls, mut panes) = (Shape::default(), Shape::default());
    let slant = Vec3::new(0.5, 0.8, 0.5);
    let floor_height = size.y / floors as f32;

    for side in 0..4 {
        let turn = Quat::from_rotation_y(side as f32 * PI / 2.0);
        let (width, depth, count) = if side % 2 == 0 {
            (size.x, size.z, columns.x)
        } else {
            (size.z, size.x, columns.y)
        };
        let at = |x: f32, y: f32, inwards: f32| {
            turn * Vec3::new(x - width / 2.0, y, depth / 2.0 - inwards)
        };
        let cell = width / count as f32;
        for floor in 0..floors {
            for column in 0..count {
                let (x0, x1) = (column as f32 * cell, (column + 1) as f32 * cell);
                let (y0, y1) = (
                    floor as f32 * floor_height,
                    (floor + 1) as f32 * floor_height,
                );
                let (l, r) = (x0 + cell * 0.16, x1 - cell * 0.16);
                let (b, t) = if floor == 0 {
                    (y0 + 0.15, y1 - floor_height * 0.22)
                } else {
                    (y0 + floor_height * 0.28, y1 - floor_height * 0.16)
                };
                let mut wall = |x0: f32, x1: f32, y0: f32, y1: f32| {
                    walls.face(
                        &[
                            at(x0, y0, 0.),
                            at(x1, y0, 0.),
                            at(x1, y1, 0.),
                            at(x0, y1, 0.),
                        ],
                        slant,
                    );
                };
                // A full grid: no vertex falls in the middle of a neighbour's edge, hence no cracks.
                for (x0, x1) in [(x0, l), (l, r), (r, x1)] {
                    wall(x0, x1, y0, b);
                    wall(x0, x1, t, y1);
                }
                wall(x0, l, b, t);
                wall(r, x1, b, t);
                let (front, back) = (0.0, RECESS);
                walls
                    .face(
                        &[
                            at(l, b, front),
                            at(r, b, front),
                            at(r, b, back),
                            at(l, b, back),
                        ],
                        Vec3::Y,
                    )
                    .face(
                        &[
                            at(l, t, back),
                            at(r, t, back),
                            at(r, t, front),
                            at(l, t, front),
                        ],
                        Vec3::Y,
                    )
                    .face(
                        &[
                            at(l, b, front),
                            at(l, b, back),
                            at(l, t, back),
                            at(l, t, front),
                        ],
                        Vec3::Y,
                    )
                    .face(
                        &[
                            at(r, b, back),
                            at(r, b, front),
                            at(r, t, front),
                            at(r, t, back),
                        ],
                        Vec3::Y,
                    );
                panes.face(
                    &[
                        at(l, b, back),
                        at(r, b, back),
                        at(r, t, back),
                        at(l, t, back),
                    ],
                    slant,
                );
                // Mullion, just in front of the pane.
                let middle = (l + r) / 2.0;
                walls.face(
                    &[
                        at(middle - 0.05, b, back - 0.06),
                        at(middle + 0.05, b, back - 0.06),
                        at(middle + 0.05, t, back - 0.06),
                        at(middle - 0.05, t, back - 0.06),
                    ],
                    Vec3::Y,
                );
            }
        }
    }

    // Cornice, parapet, stairwell, water tank and air conditioning.
    let half = Vec3::new(size.x / 2.0, 0.0, size.z / 2.0);
    let top = size.y;
    walls
        .block(
            Vec3::new(-half.x - 0.3, top, -half.z - 0.3),
            Vec3::new(size.x + 0.6, 0.35, size.z + 0.6),
        )
        .block(
            Vec3::new(-half.x, top + 0.35, half.z - 0.3),
            Vec3::new(size.x, 0.7, 0.3),
        )
        .block(
            Vec3::new(-half.x, top + 0.35, -half.z),
            Vec3::new(size.x, 0.7, 0.3),
        )
        .block(
            Vec3::new(-half.x, top + 0.35, -half.z),
            Vec3::new(0.3, 0.7, size.z),
        )
        .block(
            Vec3::new(half.x - 0.3, top + 0.35, -half.z),
            Vec3::new(0.3, 0.7, size.z),
        )
        .block(
            Vec3::new(-half.x * 0.7, top + 0.35, -half.z * 0.5),
            Vec3::new(3.2, 2.6, 2.8),
        )
        .block(
            Vec3::new(half.x * 0.1, top + 0.35, 0.5),
            Vec3::new(1.6, 1.1, 1.2),
        )
        .column(
            Vec3::new(half.x * 0.55, top + 1.6, -half.z * 0.35),
            14,
            (1.3, 1.3),
            2.1,
            Vec2::ZERO,
            0.0,
        )
        .column(
            Vec3::new(half.x * 0.55, top + 3.7, -half.z * 0.35),
            14,
            (1.45, 0.1),
            0.7,
            Vec2::ZERO,
            0.0,
        );
    for (x, z) in [(-0.8, -0.8), (0.8, -0.8), (-0.8, 0.8), (0.8, 0.8)] {
        let foot = Vec3::new(half.x * 0.55 + x, top, -half.z * 0.35 + z);
        walls.block(
            foot - Vec3::new(0.06, 0.0, 0.06),
            Vec3::new(0.12, 1.7, 0.12),
        );
    }
    (walls.mesh(), panes.mesh())
}

/// Cluster of broken basalt columns.
pub fn basalt(seed: u64, radius: f32, height: f32) -> Mesh {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_faces_point_outwards() {
        let mut shape = Shape::default();
        shape.block(Vec3::splat(-1.0), Vec3::splat(2.0));
        shape.column(Vec3::ZERO, 6, (1.0, 0.5), 2.0, Vec2::ZERO, 0.0);
        for (position, normal) in shape.positions.iter().zip(&shape.normals) {
            assert!(position.dot(*normal) > 0.0, "{position} {normal}");
        }
    }
}
