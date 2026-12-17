//! The eight fish: one outline each, for the one held in hand and for the drawing of the notebook.

use std::f32::consts::{PI, TAU};

use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use sim::{SimRng, Species};

use crate::shapes::Shape;

#[derive(Clone, Copy, PartialEq)]
enum Tail {
    Forked,
    Fan,
    /// The body ends in a point.
    None,
}

/// Every measure is a share of the length.
#[derive(Clone, Copy)]
struct Form {
    /// Half heights of the back and of the belly.
    back: f32,
    belly: f32,
    /// Where the body is highest, from the nose.
    summit: f32,
    /// Half thickness of the body, as a share of its half height.
    thickness: f32,
    /// Half height where the tail begins.
    wrist: f32,
    tail: Tail,
    /// Fins of the back: start, end, height.
    fins: [(f32, f32, f32); 2],
    /// Length of the fin behind the gills.
    wing: f32,
    /// Dark bars across the back.
    bars: u32,
}

fn form(species: Species) -> Form {
    let base = Form {
        back: 0.11,
        belly: 0.12,
        summit: 0.34,
        thickness: 0.55,
        wrist: 0.025,
        tail: Tail::Forked,
        fins: [(0.32, 0.48, 0.07), (0.52, 0.72, 0.05)],
        wing: 0.13,
        bars: 0,
    };
    match species {
        Species::Mackerel => Form {
            back: 0.085,
            belly: 0.095,
            wrist: 0.013,
            fins: [(0.32, 0.44, 0.06), (0.60, 0.72, 0.035)],
            bars: 11,
            ..base
        },
        Species::Bass => Form {
            back: 0.115,
            belly: 0.11,
            wrist: 0.034,
            fins: [(0.32, 0.50, 0.085), (0.54, 0.70, 0.06)],
            ..base
        },
        Species::Bream => Form {
            back: 0.21,
            belly: 0.16,
            summit: 0.36,
            thickness: 0.36,
            wrist: 0.03,
            fins: [(0.28, 0.50, 0.06), (0.50, 0.74, 0.05)],
            wing: 0.2,
            ..base
        },
        Species::Dab => Form {
            back: 0.22,
            belly: 0.22,
            summit: 0.44,
            thickness: 0.16,
            wrist: 0.04,
            tail: Tail::Fan,
            fins: [(0.14, 0.50, 0.07), (0.50, 0.80, 0.07)],
            wing: 0.1,
            ..base
        },
        Species::Pollack => Form {
            back: 0.10,
            belly: 0.13,
            summit: 0.32,
            wrist: 0.022,
            fins: [(0.28, 0.40, 0.075), (0.44, 0.60, 0.065)],
            ..base
        },
        Species::Conger => Form {
            back: 0.045,
            belly: 0.045,
            summit: 0.22,
            thickness: 0.85,
            wrist: 0.012,
            tail: Tail::None,
            fins: [(0.24, 0.60, 0.022), (0.60, 0.97, 0.022)],
            wing: 0.05,
            ..base
        },
        Species::Scabbard => Form {
            back: 0.036,
            belly: 0.036,
            summit: 0.25,
            thickness: 0.3,
            wrist: 0.006,
            tail: Tail::Forked,
            fins: [(0.13, 0.50, 0.03), (0.50, 0.86, 0.024)],
            wing: 0.05,
            ..base
        },
        Species::Gurnard => Form {
            back: 0.12,
            belly: 0.08,
            summit: 0.2,
            thickness: 0.8,
            wrist: 0.022,
            tail: Tail::Fan,
            fins: [(0.30, 0.42, 0.10), (0.48, 0.76, 0.05)],
            // Spread like a hand.
            wing: 0.26,
            ..base
        },
    }
}

impl Form {
    /// Where the body ends and the tail begins.
    fn body_end(&self) -> f32 {
        match self.tail {
            Tail::None => 1.0,
            _ if self.back < 0.05 => 0.93,
            _ => 0.82,
        }
    }

    /// 0 at both ends, 1 at the summit.
    fn swell(&self, x: f32) -> f32 {
        let t = (x / self.body_end()).clamp(0.0, 1.0);
        let top = self.summit / self.body_end();
        // Rounder towards the nose, slender towards the tail.
        if t < top {
            (t / top * PI / 2.0).sin().powf(0.62)
        } else {
            let s = (t - top) / (1.0 - top);
            (s * PI / 2.0).cos().powf(1.15)
        }
    }

    /// Heights of the belly (negative) and of the back.
    fn profile(&self, x: f32) -> (f32, f32) {
        let s = self.swell(x);
        // The wrist keeps some flesh, up to the tail.
        let kept = self.wrist * (x / self.body_end()).min(1.0);
        (-(self.belly * s).max(kept), (self.back * s).max(kept))
    }

    fn tail(&self) -> Vec<Vec2> {
        let (x, w) = (self.body_end() - 0.02, self.wrist);
        let spread = (self.back + self.belly).clamp(0.06, 0.22) * 0.75;
        match self.tail {
            Tail::None => Vec::new(),
            Tail::Fan => vec![
                Vec2::new(x, w),
                Vec2::new(0.97, spread * 0.8),
                Vec2::new(1.0, 0.0),
                Vec2::new(0.97, -spread * 0.8),
                Vec2::new(x, -w),
            ],
            Tail::Forked => vec![
                Vec2::new(x, w),
                Vec2::new(1.0, spread),
                Vec2::new(0.93, 0.0),
                Vec2::new(1.0, -spread),
                Vec2::new(x, -w),
            ],
        }
    }

    /// Fins as polygons: x from the nose, y upwards.
    fn fins(&self) -> Vec<Vec<Vec2>> {
        let mut all = Vec::new();
        for (index, (start, end, height)) in self.fins.into_iter().enumerate() {
            let top = |x: f32| self.profile(x).1 - 0.01;
            all.push(vec![
                Vec2::new(start, top(start)),
                Vec2::new(start + (end - start) * 0.3, top(start) + height),
                Vec2::new(end, top(end) + height * 0.35),
                Vec2::new(end, top(end)),
            ]);
            // Its counterpart under the second half of the body.
            if index == 1 {
                let low = |x: f32| self.profile(x).0 + 0.01;
                all.push(vec![
                    Vec2::new(start, low(start)),
                    Vec2::new(start + (end - start) * 0.3, low(start) - height),
                    Vec2::new(end, low(end) - height * 0.35),
                    Vec2::new(end, low(end)),
                ]);
            }
        }
        all
    }

    fn wing(&self) -> Vec<Vec2> {
        let x = self.summit * 0.82;
        let w = self.wing;
        vec![
            Vec2::new(x, -0.01),
            Vec2::new(x + w * 0.8, -w * 0.15),
            Vec2::new(x + w, -w * 0.55),
            Vec2::new(x + w * 0.45, -w * 0.55),
        ]
    }
}

/// Burns: jagged patches along the flank. Position and size, as shares of the length.
const BURNS: [(f32, f32, f32); 4] = [
    (0.36, 0.2, 0.060),
    (0.50, -0.3, 0.085),
    (0.63, 0.3, 0.050),
    (0.73, -0.1, 0.035),
];

fn burn(index: usize, form: &Form) -> Vec<Vec2> {
    let (x, y, size) = BURNS[index];
    let mut random = SimRng::new(400 + index as u64);
    let height = form.profile(x).1;
    (0..9)
        .map(|i| {
            let (sin, cos) = (TAU * i as f32 / 9.0).sin_cos();
            let r = size * random.range(0.5, 1.15);
            Vec2::new(
                x + cos * r,
                (y * height + sin * r * 0.7).clamp(-height * 0.8, height * 0.8),
            )
        })
        .collect()
}

/// Body, and what is drawn on it in ink. One metre long, nose towards -X, back towards +Y.
pub fn meshes(species: Species) -> (Mesh, Mesh) {
    let form = form(species);
    let at = |p: Vec2, z: f32| Vec3::new(p.x - 0.5, p.y, z);
    let half = |x: f32| {
        let (low, high) = form.profile(x);
        (high - low) / 2.0 * form.thickness
    };
    let mut body = Shape::default();
    const RINGS: u32 = 26;
    const SIDES: u32 = 14;
    let mut previous: Vec<u32> = Vec::new();
    for ring in 0..=RINGS {
        // Closer rings near the nose, which is round.
        let x = (ring as f32 / RINGS as f32).powf(1.35) * form.body_end();
        let (low, high) = form.profile(x);
        let middle = (low + high) / 2.0;
        let ring: Vec<u32> = (0..=SIDES)
            .map(|side| {
                let turn = TAU * side as f32 / SIDES as f32;
                let (sin, cos) = turn.sin_cos();
                let radius = Vec2::new(half(x), (high - low) / 2.0);
                let normal = Vec3::new(0.0, sin * radius.x, cos * radius.y);
                body.vertex(
                    at(Vec2::new(x, middle + sin * radius.y), cos * radius.x),
                    normal.normalize_or(Vec3::NEG_X),
                    Vec2::new(turn * 0.1, x),
                )
            })
            .collect();
        for (a, b) in previous.windows(2).zip(ring.windows(2)) {
            body.triangle([a[0], b[0], a[1]]);
            body.triangle([a[1], b[0], b[1]]);
        }
        previous = ring;
    }
    for fin in form.fins().into_iter().chain([form.tail()]) {
        fan(
            &mut body,
            &fin.iter().map(|p| at(*p, 0.0)).collect::<Vec<_>>(),
        );
    }
    let mut ink = Shape::default();
    for side in [-1.0f32, 1.0] {
        let surface = |p: Vec2, above: f32| {
            let (low, high) = form.profile(p.x);
            let y = ((p.y - (low + high) / 2.0) / ((high - low) / 2.0)).clamp(-1.0, 1.0);
            at(p, side * (half(p.x) * (1.0 - y * y).sqrt() + above))
        };
        let wing: Vec<_> = form.wing().iter().map(|p| surface(*p, 0.022)).collect();
        fan(&mut body, &wing);
        // Eye.
        let x = form.summit * 0.36;
        let eye = Vec2::new(x, form.profile(x).1 * 0.35);
        let radius = (form.back * 0.13).max(0.009);
        let ring: Vec<_> = (0..8)
            .map(|i| surface(eye + Vec2::from_angle(TAU * i as f32 / 8.0) * radius, 0.004))
            .collect();
        ink.leaf(&ring, Vec3::X);
        // Gill.
        let x = form.summit * 0.68;
        let gill = |y: f32, dx: f32| {
            let height = form.profile(x).1 * y;
            surface(Vec2::new(x + 0.03 * (1.0 - y * y) + dx, height), 0.004)
        };
        for pair in [-0.7f32, -0.25, 0.25, 0.7].windows(2) {
            ink.leaf(
                &[
                    gill(pair[0], 0.0),
                    gill(pair[0], 0.008),
                    gill(pair[1], 0.008),
                    gill(pair[1], 0.0),
                ],
                Vec3::X,
            );
        }
        for bar in 0..form.bars {
            let x = 0.28 + 0.5 * bar as f32 / form.bars as f32;
            let top = form.profile(x).1;
            let mark = |y: f32, dx: f32| surface(Vec2::new(x + dx, top * y), 0.004);
            ink.leaf(
                &[
                    mark(0.95, 0.0),
                    mark(0.95, 0.014),
                    mark(0.3, 0.022),
                    mark(0.3, 0.012),
                ],
                Vec3::X,
            );
        }
        if species.is_burned() {
            for index in 0..BURNS.len() {
                let patch: Vec<_> = burn(index, &form)
                    .iter()
                    .map(|p| surface(*p, 0.005))
                    .collect();
                fan(&mut ink, &patch);
            }
        }
    }
    (body.mesh(), ink.mesh())
}

/// Polygon that may be slightly concave, around its centre.
fn fan(shape: &mut Shape, corners: &[Vec3]) {
    if corners.is_empty() {
        return;
    }
    let center = corners.iter().sum::<Vec3>() / corners.len() as f32;
    for (i, corner) in corners.iter().enumerate() {
        let next = corners[(i + 1) % corners.len()];
        shape.leaf(&[center, *corner, next], Vec3::new(1.0, 0.3, 0.0));
    }
}

const WIDTH: u32 = 512;
const HEIGHT: u32 = 208;

/// Drawing of the notebook: coverage in alpha, to be tinted with the ink of the palette.
pub fn drawing(species: Species) -> Image {
    let form = form(species);
    let scale = WIDTH as f32 * 0.94;
    let wing = form.wing();
    let edges: Vec<Vec<Vec2>> = form.fins().into_iter().chain([form.tail()]).collect();
    let burns: Vec<_> = (0..BURNS.len())
        .filter(|_| species.is_burned())
        .map(|index| burn(index, &form))
        .collect();
    let eye_x = form.summit * 0.36;
    let eye = Vec2::new(eye_x, form.profile(eye_x).1 * 0.35);
    let eye_radius = (form.back * 0.13).max(0.009);
    let line = 1.6 / scale;

    let ink = |p: Vec2| -> bool {
        // The hand trembles a little.
        let p = p + Vec2::new((p.y * 60.0).sin(), (p.x * 43.0).sin()) * 0.0012;
        let in_body = (0.0..form.body_end()).contains(&p.x);
        let (low, high) = form.profile(p.x);
        let body = in_body && p.y > low && p.y < high;
        if body {
            if p.distance(eye) < eye_radius || burns.iter().any(|patch| inside(patch, p)) {
                return true;
            }
            let near = (p.y - low).min(high - p.y);
            let gill_x = form.summit * 0.68 + 0.03 * (1.0 - (p.y / high).powi(2));
            let gill = (p.x - gill_x).abs() < line && p.y.abs() < high * 0.7;
            let middle = (p.y - high * 0.12).abs() < line * 0.6
                && p.x > form.summit * 0.8
                && (p.x * 60.0).fract() < 0.7;
            // Hatching under the belly and along the back.
            let depth = (p.y - low) / (high - low);
            let stroke = ((p.x * 1.0 + p.y * 0.7) * 62.0).fract();
            let hatched = (depth < 0.30 && stroke < 0.55 * (1.0 - depth / 0.30))
                || (depth > 0.74 && stroke < 0.75 * (depth - 0.74) / 0.26);
            let bar = form.bars > 0
                && depth > 0.6
                && (0.28..0.78).contains(&p.x)
                && ((p.x + (depth - 0.6) * 0.04) * form.bars as f32 * 2.0).fract() < 0.42;
            let rib = inside(&wing, p) && (border(&wing, p) < line || (p.x * 90.0).fract() < 0.3);
            return near < line * 1.6 || gill || middle || hatched || bar || rib;
        }
        edges.iter().filter(|fin| !fin.is_empty()).any(|fin| {
            inside(fin, p)
                && (border(fin, p) < line * 1.3 || ((p.x - p.y * 0.5) * 70.0).fract() < 0.28)
        }) || (inside(&wing, p) && border(&wing, p) < line * 1.3)
    };
    let mut data = Vec::with_capacity((WIDTH * HEIGHT * 4) as usize);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let mut covered = 0;
            for (dx, dy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let at = Vec2::new(
                    (x as f32 + dx) / scale - 0.03,
                    (HEIGHT as f32 * 0.5 - y as f32 - dy) / scale,
                );
                covered += u32::from(ink(at));
            }
            data.extend([255, 255, 255, (covered * 255 / 4) as u8]);
        }
    }
    Image::new(
        Extent3d {
            width: WIDTH,
            height: HEIGHT,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

fn inside(polygon: &[Vec2], p: Vec2) -> bool {
    let mut odd = false;
    for (i, a) in polygon.iter().enumerate() {
        let b = polygon[(i + 1) % polygon.len()];
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            odd = !odd;
        }
    }
    odd
}

fn border(polygon: &[Vec2], p: Vec2) -> f32 {
    (0..polygon.len())
        .map(|i| {
            let (a, b) = (polygon[i], polygon[(i + 1) % polygon.len()]);
            let along = ((p - a).dot(b - a) / (b - a).length_squared().max(1e-9)).clamp(0.0, 1.0);
            p.distance(a.lerp(b, along))
        })
        .fold(f32::MAX, f32::min)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_fish_has_a_body_and_a_drawing() {
        for species in Species::ALL {
            let (body, ink) = meshes(species);
            assert!(body.count_vertices() > 100 && ink.count_vertices() > 10);
            let image = drawing(species);
            let data = image.data.unwrap();
            let covered = data.chunks(4).filter(|pixel| pixel[3] > 127).count();
            let share = covered as f32 / (WIDTH * HEIGHT) as f32;
            assert!((0.01..0.4).contains(&share), "{species:?}: {share}");
        }
    }
}
