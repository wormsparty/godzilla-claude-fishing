//! Distance fields, and their conversion to a mesh (surface nets).

use bevy_math::{IVec3, UVec3, Vec3};
use std::collections::HashMap;

/// Deterministic random numbers: the same model comes out each time.
pub struct Random(u32);

impl Random {
    pub fn new(seed: u32) -> Self {
        Self(seed.wrapping_mul(2_654_435_761).max(1))
    }

    /// Uniform in `[0, 1)`.
    pub fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1 << 24) as f32
    }

    pub fn range(&mut self, min: f32, max: f32) -> f32 {
        min + (max - min) * self.unit()
    }
}

/// Capsule with a radius at each end.
pub fn cone(p: Vec3, a: Vec3, b: Vec3, ra: f32, rb: f32) -> f32 {
    let ba = b - a;
    let l2 = ba.length_squared();
    let rr = ra - rb;
    let a2 = l2 - rr * rr;
    let il2 = 1.0 / l2;
    let pa = p - a;
    let y = pa.dot(ba);
    let z = y - l2;
    let x2 = (pa * l2 - ba * y).length_squared();
    let y2 = y * y * l2;
    let z2 = z * z * l2;
    let k = rr.signum() * rr * rr * x2;
    if z.signum() * a2 * z2 > k {
        return (x2 + z2).sqrt() * il2 - rb;
    }
    if y.signum() * a2 * y2 < k {
        return (x2 + y2).sqrt() * il2 - ra;
    }
    ((x2 * a2 * il2).sqrt() + y * rr) * il2 - ra
}

pub fn ellipsoid(p: Vec3, center: Vec3, radii: Vec3) -> f32 {
    let q = p - center;
    let k0 = (q / radii).length();
    let k1 = (q / (radii * radii)).length();
    if k1 < 1e-6 {
        return -radii.min_element();
    }
    k0 * (k0 - 1.0) / k1
}

/// Union whose joint is filled over a width `k`.
pub fn blend(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

/// Intersection with a rounded edge.
pub fn cut(a: f32, b: f32, k: f32) -> f32 {
    -blend(-a, -b, k)
}

/// Value noise, 0 to 1.
pub fn noise(p: Vec3) -> f32 {
    let cell = p.floor();
    let f = p - cell;
    let u = f * f * (Vec3::splat(3.0) - 2.0 * f);
    let corner = |x: i32, y: i32, z: i32| {
        let mut h = (cell.x as i32 + x).wrapping_mul(0x27D4_EB2D) as u32
            ^ ((cell.y as i32 + y).wrapping_mul(0x1656_67B1) as u32).rotate_left(15)
            ^ ((cell.z as i32 + z).wrapping_mul(0x5F35_6495) as u32).rotate_left(7);
        h = (h ^ (h >> 15)).wrapping_mul(0x85EB_CA77);
        h = (h ^ (h >> 13)).wrapping_mul(0xC2B2_AE3D);
        (h >> 16) as f32 / 65535.0
    };
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let plane = |z: i32| {
        mix(
            mix(corner(0, 0, z), corner(1, 0, z), u.x),
            mix(corner(0, 1, z), corner(1, 1, z), u.x),
            u.y,
        )
    };
    mix(plane(0), plane(1), u.z)
}

pub fn gradient(field: &impl Fn(Vec3) -> f32, p: Vec3) -> Vec3 {
    const H: f32 = 0.25;
    let along = |axis: Vec3| field(p + axis * H) - field(p - axis * H);
    Vec3::new(along(Vec3::X), along(Vec3::Y), along(Vec3::Z)).normalize_or(Vec3::Y)
}

/// Moves a point onto the surface.
pub fn project(field: &impl Fn(Vec3) -> f32, mut p: Vec3) -> Vec3 {
    for _ in 0..4 {
        p -= gradient(field, p) * field(p);
    }
    p
}

/// Points and triangles of the surface where the field is null.
pub fn surface(
    field: &(impl Fn(Vec3) -> f32 + Sync),
    min: Vec3,
    max: Vec3,
    cell: f32,
) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let size: UVec3 = ((max - min) / cell).ceil().as_uvec3() + 1;
    let index = |c: UVec3| (c.x + size.x * (c.y + size.y * c.z)) as usize;
    let at = |c: UVec3| min + c.as_vec3() * cell;
    let mut values = vec![0.0f32; (size.x * size.y * size.z) as usize];
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let slab = (size.x * size.y) as usize;
    let per = (size.z as usize).div_ceil(threads);
    std::thread::scope(|scope| {
        for (part, chunk) in values.chunks_mut(slab * per).enumerate() {
            scope.spawn(move || {
                for (i, value) in chunk.iter_mut().enumerate() {
                    let i = i + part * slab * per;
                    let c = UVec3::new(
                        i as u32 % size.x,
                        (i as u32 / size.x) % size.y,
                        i as u32 / (size.x * size.y),
                    );
                    *value = field(at(c));
                }
            });
        }
    });

    let mut points = Vec::new();
    let mut places: HashMap<UVec3, u32> = HashMap::new();
    let corners = |c: UVec3| {
        std::array::from_fn::<_, 8, _>(|i| {
            c + UVec3::new(i as u32 & 1, i as u32 >> 1 & 1, i as u32 >> 2)
        })
    };
    for z in 0..size.z - 1 {
        for y in 0..size.y - 1 {
            for x in 0..size.x - 1 {
                let c = UVec3::new(x, y, z);
                let corners = corners(c);
                let v = corners.map(|c| values[index(c)]);
                if v.iter().all(|v| *v < 0.0) || v.iter().all(|v| *v >= 0.0) {
                    continue;
                }
                let (mut sum, mut count) = (Vec3::ZERO, 0.0);
                for a in 0..8usize {
                    for bit in [1, 2, 4] {
                        let b = a | bit;
                        if b != a && (v[a] < 0.0) != (v[b] < 0.0) {
                            sum += at(corners[a]).lerp(at(corners[b]), v[a] / (v[a] - v[b]));
                            count += 1.0;
                        }
                    }
                }
                places.insert(c, points.len() as u32);
                let mean = sum / count;
                // Back onto the surface, without leaving the cell by much.
                let exact = project(field, mean);
                points.push(mean + (exact - mean).clamp_length_max(cell * 0.5));
            }
        }
    }

    let mut triangles = Vec::new();
    for z in 1..size.z - 1 {
        for y in 1..size.y - 1 {
            for x in 1..size.x - 1 {
                let c = UVec3::new(x, y, z);
                let here = values[index(c)] < 0.0;
                for (axis, u, v) in [
                    (IVec3::X, IVec3::Y, IVec3::Z),
                    (IVec3::Y, IVec3::Z, IVec3::X),
                    (IVec3::Z, IVec3::X, IVec3::Y),
                ] {
                    let next = (c.as_ivec3() + axis).as_uvec3();
                    if here == (values[index(next)] < 0.0) {
                        continue;
                    }
                    let place = |d: IVec3| places[&(c.as_ivec3() + d).as_uvec3()];
                    let quad = [place(-u - v), place(-v), place(IVec3::ZERO), place(-u)];
                    let quad = if here {
                        quad
                    } else {
                        [quad[3], quad[2], quad[1], quad[0]]
                    };
                    // The shorter diagonal bends less.
                    let p = quad.map(|i| points[i as usize]);
                    if p[0].distance_squared(p[2]) < p[1].distance_squared(p[3]) {
                        triangles.push([quad[0], quad[1], quad[2]]);
                        triangles.push([quad[0], quad[2], quad[3]]);
                    } else {
                        triangles.push([quad[0], quad[1], quad[3]]);
                        triangles.push([quad[1], quad[2], quad[3]]);
                    }
                }
            }
        }
    }
    (points, triangles)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mesh_of_a_ball_is_closed_and_faces_outwards() {
        let ball = |p: Vec3| p.length() - 5.0;
        let (points, triangles) = surface(&ball, Vec3::splat(-7.0), Vec3::splat(7.0), 0.8);
        let mut edges: HashMap<(u32, u32), i32> = HashMap::new();
        for [a, b, c] in &triangles {
            for (from, to) in [(a, b), (b, c), (c, a)] {
                *edges.entry((*from.min(to), *from.max(to))).or_default() +=
                    if from < to { 1 } else { -1 };
            }
            let [a, b, c] = [a, b, c].map(|i| points[*i as usize]);
            assert!((b - a).cross(c - a).dot(a + b + c) > 0.0);
        }
        assert!(edges.values().all(|balance| *balance == 0));
        assert!(points.iter().all(|p| (p.length() - 5.0).abs() < 0.05));
    }
}
