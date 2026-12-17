//! Skinned surfaces, with the coordinates that hatching follows.

use crate::rig::{Binding, Rig};
use bevy_math::{Vec2, Vec3};
use std::f32::consts::TAU;

pub struct Model {
    /// Name of the file, without its extension.
    pub name: &'static str,
    pub rig: Rig,
    pub skins: Vec<Skin>,
}

/// One material of the model.
#[derive(Default)]
pub struct Skin {
    pub name: &'static str,
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    /// Metres on the surface; strokes run along `x`.
    pub flow: Vec<Vec2>,
    pub bindings: Vec<Binding>,
    pub triangles: Vec<[u32; 3]>,
}

impl Skin {
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            ..Default::default()
        }
    }

    pub fn vertex(&mut self, position: Vec3, normal: Vec3, flow: Vec2, binding: Binding) -> u32 {
        self.positions.push(position);
        self.normals.push(normal);
        self.flow.push(flow);
        self.bindings.push(binding);
        self.positions.len() as u32 - 1
    }

    /// Flat convex face, seen from the side `outwards` points to. Strokes run along `grain`.
    pub fn face(&mut self, corners: &[Vec3], outwards: Vec3, grain: Vec3, binding: Binding) {
        let mut normal = Vec3::ZERO;
        for i in 1..corners.len() - 1 {
            normal += (corners[i] - corners[0]).cross(corners[i + 1] - corners[0]);
        }
        let Some(mut normal) = normal.try_normalize() else {
            return;
        };
        let turned = normal.dot(outwards) < 0.0;
        if turned {
            normal = -normal;
        }
        let along = (grain - normal * grain.dot(normal))
            .try_normalize()
            .unwrap_or_else(|| normal.any_orthonormal_vector());
        let across = normal.cross(along);
        let first = self.positions.len() as u32;
        for corner in corners {
            let flow = Vec2::new(corner.dot(along), corner.dot(across));
            self.vertex(*corner, normal, flow, binding);
        }
        for i in 1..corners.len() as u32 - 1 {
            self.triangles.push(if turned {
                [first, first + i + 1, first + i]
            } else {
                [first, first + i, first + i + 1]
            });
        }
    }

    /// Round bar along a curve. `bind` gives the binding of each point.
    pub fn tube(&mut self, points: &[(Vec3, f32)], sides: u32, bind: impl Fn(usize) -> Binding) {
        let count = points.len();
        let tangent = |i: usize| {
            (points[(i + 1).min(count - 1)].0 - points[i.saturating_sub(1)].0).normalize_or(Vec3::Y)
        };
        let mut side = tangent(0).any_orthonormal_vector();
        let mut length = 0.0;
        let first = self.positions.len() as u32;
        for (i, (at, radius)) in points.iter().enumerate() {
            let axis = tangent(i);
            side = (side - axis * side.dot(axis)).normalize_or(axis.any_orthonormal_vector());
            let other = axis.cross(side);
            if i > 0 {
                length += at.distance(points[i - 1].0);
            }
            for k in 0..=sides {
                let angle = TAU * k as f32 / sides as f32;
                let out = side * angle.cos() + other * angle.sin();
                let flow = Vec2::new(angle * radius.max(0.6), length);
                self.vertex(*at + out * *radius, out, flow, bind(i));
            }
        }
        let ring = sides + 1;
        for i in 0..count as u32 - 1 {
            for k in 0..sides {
                let a = first + i * ring + k;
                self.triangles.push([a, a + 1, a + ring + 1]);
                self.triangles.push([a, a + ring + 1, a + ring]);
            }
        }
    }
}
