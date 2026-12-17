//! THALGRUN: 140 m of basalt and abyssal flesh, leaning on two enormous arms.
//!
//! Metres, feet at y = 0, looking towards -Z like everything else in the game.

use crate::{
    field::{Random, blend, cone, cut, ellipsoid, gradient, noise, project, surface},
    mesh::Skin,
    rig::{Binding, CHEST, HEAD, HORNS, LOINS, NECK, PELVIS, Rig, SNOUT, arm, leg, rigid},
};
use bevy_math::{Quat, Vec2, Vec3};
use std::{
    collections::HashMap,
    f32::consts::{PI, TAU},
};

/// Side of the cells of the flesh, in metres.
const CELL: f32 = 1.35;

pub struct Model {
    pub rig: Rig,
    pub skins: Vec<Skin>,
}

/// Flesh of the whole body, except the jaws.
fn body(p: Vec3) -> f32 {
    // Limbs are symmetrical; the noise added at the end is not.
    let q = Vec3::new(p.x.abs(), p.y, p.z);
    let mut d = ellipsoid(
        q,
        CHEST + Vec3::new(0.0, 2.0, 0.0),
        Vec3::new(30.0, 24.0, 25.0),
    );
    d = blend(
        d,
        ellipsoid(q, Vec3::new(0.0, 63.0, 20.0), Vec3::new(16.0, 14.0, 21.0)),
        12.0,
    );
    d = blend(d, cone(q, LOINS, PELVIS, 14.0, 11.5), 10.0);
    d = blend(
        d,
        ellipsoid(q, PELVIS + Vec3::Z * 7.0, Vec3::new(13.5, 10.5, 10.0)),
        8.0,
    );
    d = blend(
        d,
        cone(q, NECK, HEAD + Vec3::new(0.0, 1.0, 5.0), 17.0, 11.0),
        10.0,
    );

    let [shoulder, elbow, wrist, knuckles] = arm(1.0);
    d = blend(
        d,
        ellipsoid(q, shoulder + Vec3::Y * 2.0, Vec3::new(16.0, 18.0, 17.0)),
        8.0,
    );
    let mut limb = cone(q, shoulder, elbow, 14.5, 9.5);
    limb = blend(
        limb,
        ellipsoid(q, elbow + Vec3::new(1.0, 1.0, 4.0), Vec3::splat(10.0)),
        4.0,
    );
    // Forearms swell towards the ground, like pillars.
    limb = blend(
        limb,
        cone(q, elbow.lerp(wrist, 0.4), wrist, 11.0, 14.0),
        7.0,
    );
    limb = blend(
        limb,
        ellipsoid(
            q,
            wrist.lerp(knuckles, 0.6) - Vec3::Y * 1.5,
            Vec3::new(14.0, 8.5, 14.0),
        ),
        5.0,
    );
    for (x, length) in [(-9.0, 13.0), (0.0, 17.0), (9.0, 13.0)] {
        let from = knuckles + Vec3::new(x * 0.8, -0.3, -2.0);
        let to = knuckles + Vec3::new(x * 1.15, -1.6, -length);
        limb = blend(limb, cone(q, from, to, 4.8, 3.2), 2.0);
    }
    d = blend(d, limb, 7.0);

    let [hip, knee, ankle, toes] = leg(1.0);
    let mut limb = cone(q, hip, knee, 11.0, 7.0);
    limb = blend(limb, cone(q, knee, ankle, 7.0, 4.6), 4.0);
    limb = blend(
        limb,
        ellipsoid(
            q,
            ankle.lerp(toes, 0.6) - Vec3::Y * 1.5,
            Vec3::new(8.0, 5.5, 11.0),
        ),
        4.0,
    );
    for x in [-4.5, 4.5] {
        let to = toes + Vec3::new(x * 1.2, -1.2, -9.0);
        limb = blend(limb, cone(q, toes + Vec3::X * x * 0.7, to, 3.2, 2.2), 1.5);
    }
    d = blend(d, limb, 7.0);

    // Sinews: long grooves, deeper where the body is thick.
    let grain = noise(Vec3::new(p.x / 7.0, p.y / 15.0, p.z / 7.0) + 40.0) - 0.5;
    let knots = noise(p / 17.0 + 11.0) - 0.5;
    let rough = d + 2.4 * grain + 4.0 * knots;
    // Flat soles.
    cut(rough, -p.y, 1.5)
}

/// Both jaws closed: a blade, higher than wide.
fn muzzle(p: Vec3) -> f32 {
    let q = Vec3::new(p.x * 1.15, p.y, p.z);
    let mut d = cone(q, HEAD + Vec3::new(0.0, 1.0, 1.0), SNOUT, 12.5, 6.0);
    d = blend(
        d,
        cone(
            q,
            HEAD + Vec3::new(0.0, 11.0, -3.0),
            SNOUT + Vec3::new(0.0, 9.0, 3.0),
            6.5,
            2.6,
        ),
        6.0,
    );
    d = blend(
        d,
        cone(
            q,
            HEAD + Vec3::new(0.0, -9.0, -4.0),
            SNOUT + Vec3::new(0.0, -10.0, 7.0),
            6.5,
            3.4,
        ),
        6.0,
    );
    (d + 1.6 * (noise(p / 6.0 + 3.0) - 0.5)) / 1.15
}

fn jaw(p: Vec3, s: f32) -> f32 {
    let mut d = cut(muzzle(p), 0.45 - p.x * s, 1.2);
    // Hollow.
    d = cut(d, -(muzzle(p) + 3.4), 1.0);
    cut(d, p.z - HEAD.z - 4.0, 1.0)
}

/// The six horns, from the skull to their tip, clockwise from the top left seen from the front.
fn horns() -> [Vec<Vec3>; HORNS] {
    let center = HEAD + Vec3::new(0.0, 7.0, 8.0);
    let shapes = [
        // Angle from the top, length, sweep towards the front at the tip.
        (-23.0f32, 54.0, 24.0),
        (27.0, 57.0, 21.0),
        (64.0, 72.0, 24.0),
        (108.0, 52.0, 32.0),
        (-110.0, 56.0, 29.0),
        (-61.0, 68.0, 28.0),
    ];
    shapes.map(|(angle, length, sweep)| {
        let angle = angle.to_radians();
        let out = Vec3::new(angle.sin(), angle.cos(), 0.0);
        // Bends towards the top, like flames.
        let bend = Vec3::Y * 9.0 * angle.sin().abs();
        (0..=14)
            .map(|i| {
                let t = i as f32 / 14.0;
                center
                    + out * (7.0 + (length - 7.0) * (t * 1.75).sin() / 1.75f32.sin().max(0.98))
                    + bend * t * t
                    + Vec3::Z * (13.0 * (t * PI).sin() - sweep * t * t * t)
            })
            .collect()
    })
}

/// Filaments hanging from the tips, with a light at the end.
fn lures(horns: &[Vec<Vec3>; HORNS]) -> [Vec<Vec3>; HORNS] {
    let lengths = [44.0, 34.0, 46.0, 28.0, 31.0, 38.0];
    std::array::from_fn(|i| {
        let tip = horns[i][horns[i].len() - 1];
        (0..=3)
            .map(|k| tip - Vec3::Y * lengths[i] * k as f32 / 3.0)
            .collect()
    })
}

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Adds a meshed field; strokes wrap around the bones.
fn add_flesh(
    skin: &mut Skin,
    rig: &Rig,
    field: &(impl Fn(Vec3) -> f32 + Sync),
    (min, max): (Vec3, Vec3),
    cell: f32,
    bone: Option<usize>,
) {
    let field = &field;
    let (points, triangles) = surface(field, min, max, cell);
    let normals: Vec<_> = points.iter().map(|p| gradient(field, *p)).collect();
    let mut known: HashMap<(u32, usize, i32), u32> = HashMap::new();
    for triangle in triangles {
        let corners = triangle.map(|i| points[i as usize]);
        let middle = (corners[0] + corners[1] + corners[2]) / 3.0;
        let leader = bone.unwrap_or_else(|| rig.leader(middle));
        let axis_of = &rig.bones[leader];
        let axis = (axis_of.end - axis_of.at).normalize_or(Vec3::Y);
        let side = axis.cross(Vec3::X).normalize_or(Vec3::Z);
        let other = axis.cross(side);
        let angle = |p: Vec3| {
            let d = p - axis_of.at;
            f32::atan2(d.dot(other), d.dot(side))
        };
        let first = angle(corners[0]);
        let triangle = [0, 1, 2].map(|k| {
            let mut turn = angle(corners[k]);
            // No seam inside a triangle.
            if turn - first > PI {
                turn -= TAU;
            } else if first - turn > PI {
                turn += TAU;
            }
            let wraps = (turn / PI).floor() as i32;
            *known
                .entry((triangle[k], leader, wraps))
                .or_insert_with(|| {
                    let i = triangle[k] as usize;
                    let p = points[i];
                    let along = (p - axis_of.at).dot(axis);
                    let flow = Vec2::new(turn * axis_of.radius, along + 2.0 * turn);
                    let binding = bone.map_or_else(|| rig.bind(p), rigid);
                    skin.vertex(p, normals[i], flow, binding)
                })
        });
        skin.triangles.push(triangle);
    }
}

/// Broken prism of basalt standing on `foot`.
#[allow(clippy::too_many_arguments)]
fn add_column(
    skin: &mut Skin,
    random: &mut Random,
    foot: Vec3,
    axis: Vec3,
    radius: f32,
    height: f32,
    slant: f32,
    binding: Binding,
) {
    let sides = random.range(5.0, 6.99) as usize;
    let u = axis.any_orthonormal_vector();
    let v = axis.cross(u);
    let start = random.range(0.0, TAU);
    let tilt = Vec2::from_angle(random.range(0.0, TAU)) * slant;
    let ring: Vec<_> = (0..sides)
        .map(|i| {
            let angle = start + TAU * (i as f32 + random.range(-0.2, 0.2)) / sides as f32;
            Vec2::from_angle(angle) * radius * random.range(0.88, 1.1)
        })
        .collect();
    let low: Vec<_> = ring.iter().map(|r| foot + u * r.x + v * r.y).collect();
    let high: Vec<_> = ring
        .iter()
        .map(|r| foot + (u * r.x + v * r.y) * 0.94 + axis * (height + r.dot(tilt)))
        .collect();
    for i in 0..sides {
        let j = (i + 1) % sides;
        let out = (low[i] + low[j]) * 0.5 - foot;
        skin.face(
            &[low[i], low[j], high[j], high[i]],
            out,
            axis + u * 0.35,
            binding,
        );
    }
    skin.face(&high, axis, u, binding);
}

/// The boat caught on the left shoulder: where it lies.
const WRECK: Vec3 = Vec3::new(-23.0, 113.0, 2.0);

/// A cliff of columns on the back, like a piece of sea bed torn away.
fn add_carapace(skin: &mut Skin, rig: &Rig, random: &mut Random) {
    let chest = rig.find("chest");
    let mut feet: Vec<Vec3> = Vec::new();
    for _ in 0..6000 {
        let (x, z) = (random.range(-44.0, 44.0), random.range(-22.0, 60.0));
        let mut p = Vec3::new(x, 125.0, z);
        while body(p) > 0.3 && p.y > 30.0 {
            p.y -= body(p).max(0.2) * 0.7;
        }
        let normal = gradient(&body, p);
        if p.y <= 44.0 || normal.y < 0.25 || feet.iter().any(|f| f.distance(p) < 5.2) {
            continue;
        }
        feet.push(p);
        // Highest behind the right shoulder: the silhouette is not symmetrical.
        let peak = |x0: f32, z0: f32, w: f32| {
            (-((x - x0) / w).powi(2) - ((z - z0) / (w * 1.1)).powi(2)).exp()
        };
        let mut height = 3.5
            + 23.0 * peak(13.0, 13.0, 17.0)
            + 12.0 * peak(-15.0, 20.0, 15.0)
            + 6.0 * peak(0.0, 40.0, 15.0);
        height *= 0.55 + 0.75 * noise(Vec3::new(x / 9.0, 0.0, z / 9.0) + 5.0);
        // Steps, as the sea leaves them.
        height = (height / 3.5).round() * 3.5 + random.range(-0.7, 0.7);
        if Vec2::new(x - WRECK.x, (z - WRECK.z) * 0.6).length() < 11.0 {
            height = height.min(3.0);
        }
        let lean = Vec3::new(x / 70.0, 1.0, (z - 4.0) / 62.0).normalize();
        let axis = lean.lerp(normal, 0.3).normalize();
        let binding = if p.y > 76.0 && x.abs() < 24.0 {
            rigid(chest)
        } else {
            rig.bind(p)
        };
        let radius = random.range(3.1, 4.6);
        add_column(
            skin,
            random,
            p - axis * 6.0,
            axis,
            radius,
            height.max(1.5) + 6.0,
            0.35,
            binding,
        );
    }
}

/// Slabs grown on the outside of the limbs.
fn add_slabs(skin: &mut Skin, rig: &Rig, random: &mut Random) {
    for s in [-1.0, 1.0] {
        let [shoulder, elbow, wrist, knuckles] = arm(s);
        let [hip, knee, ankle, _] = leg(s);
        let parts = [
            (shoulder, elbow, 60, 2.2, 1.0),
            (elbow, wrist, 80, 2.6, 1.15),
            (wrist, knuckles, 20, 2.0, 0.9),
            (hip, knee, 30, 1.8, 0.85),
            (knee, ankle, 20, 1.5, 0.6),
        ];
        for (from, to, tries, thickness, size) in parts {
            let mut feet: Vec<Vec3> = Vec::new();
            for _ in 0..tries * 6 {
                let start = from.lerp(to, random.range(-0.15, 1.0));
                let out = Vec3::new(
                    random.range(-0.35, 1.0) * s,
                    random.range(-0.5, 1.0),
                    random.range(-0.55, 1.0),
                );
                let Some(out) = out.try_normalize() else {
                    continue;
                };
                let mut p = start + out * 24.0;
                for _ in 0..30 {
                    p -= out * body(p) * 0.8;
                }
                let normal = gradient(&body, p);
                // The inside and the front stay bare: light comes out there.
                if body(p).abs() > 0.5
                    || p.y < 5.0
                    || normal.x * s < -0.1
                    || normal.z < -0.62
                    || normal.y < -0.45
                    || feet.iter().any(|f| f.distance(p) < 8.6 * size)
                {
                    continue;
                }
                feet.push(p);
                let axis = (normal + (from - to).normalize() * 0.5).normalize();
                let radius = random.range(5.0, 7.2) * size;
                let height = thickness * random.range(0.6, 1.5);
                add_column(
                    skin,
                    random,
                    p - axis * 4.0,
                    axis,
                    radius,
                    height + 4.0,
                    0.55,
                    rig.bind(p),
                );
            }
        }
    }
    // Plates on both cheeks.
    for s in [-1.0, 1.0] {
        let jaw = rig.find(if s < 0.0 { "jaw_l" } else { "jaw_r" });
        let mut feet: Vec<Vec3> = Vec::new();
        for _ in 0..500 {
            let start =
                HEAD.lerp(SNOUT, random.range(0.05, 0.85)) + Vec3::Y * random.range(-12.0, 15.0);
            let p = project(&muzzle, start + Vec3::X * s * 12.0);
            let normal = gradient(&muzzle, p);
            if normal.x * s < 0.35 || feet.iter().any(|f| f.distance(p) < 5.4) {
                continue;
            }
            feet.push(p);
            let axis = (normal + Vec3::Z * 0.5).normalize();
            let (radius, height) = (random.range(2.9, 4.0), random.range(3.0, 4.6));
            let foot = p - axis * 2.4;
            add_column(skin, random, foot, axis, radius, height, 0.5, rigid(jaw));
        }
    }
}

fn add_crown(
    horn: &mut Skin,
    glow: &mut Skin,
    rig: &Rig,
    random: &mut Random,
    horns: &[Vec<Vec3>; HORNS],
    lures: &[Vec<Vec3>; HORNS],
) {
    for (i, (curve, lure)) in horns.iter().zip(lures).enumerate() {
        let n = i + 1;
        let (base, tip) = (
            rig.find(&format!("horn_{n}")),
            rig.find(&format!("horn_{n}_tip")),
        );
        let last = curve.len() - 1;
        let half = curve.len() / 2;
        let bind = |k: usize| {
            let w = smoothstep(half as f32 - 2.0, half as f32 + 2.0, k as f32);
            [(base as u8, 1.0 - w), (tip as u8, w), (0, 0.0), (0, 0.0)]
        };
        let radius = |t: f32| 4.3 * (1.0 - t).powf(0.75) + 0.55;
        let points: Vec<_> = curve
            .iter()
            .enumerate()
            .map(|(k, p)| {
                (
                    *p,
                    radius(k as f32 / last as f32) * random.range(0.93, 1.07),
                )
            })
            .collect();
        horn.tube(&points, 9, bind);
        // Tines on the outer edge.
        let out = (curve[half] - HEAD).with_z(0.0).normalize();
        for (k, length) in [(4, 11.0), (7, 14.0), (10, 8.0)] {
            let length = length * random.range(0.75, 1.15);
            let ahead = (curve[k + 1] - curve[k - 1]).normalize();
            let aside = out.cross(Vec3::Z) * if (k + i) % 2 == 0 { 1.0 } else { -1.0 };
            let first = (ahead * 0.5 + aside * 0.8 + Vec3::Z * 0.2).normalize();
            let r = radius(k as f32 / last as f32) * 0.62;
            let tine: Vec<_> = (0..=4)
                .map(|j| {
                    let t = j as f32 / 4.0;
                    (
                        curve[k] + first * length * t + ahead * length * 0.5 * t * t,
                        r * (1.0 - t) + 0.12,
                    )
                })
                .collect();
            horn.tube(&tine, 6, |_| bind(k));
        }
        // Filament: thin, then a light.
        let bones: Vec<_> = (1..=3)
            .map(|part| rig.find(&format!("lure_{n}_{part}")))
            .collect();
        let (top, end) = (lure[0], lure[3]);
        let parts = 18;
        let bind = |k: usize| {
            let t = 3.0 * k as f32 / parts as f32;
            let bone = (t as usize).min(2);
            let w = smoothstep(0.5, 1.0, t - bone as f32) * 0.5;
            let w2 = (1.0 - smoothstep(0.0, 0.5, t - bone as f32)) * 0.5;
            let next = bones[(bone + 1).min(2)];
            let before = if bone == 0 { tip } else { bones[bone - 1] };
            [
                (bones[bone] as u8, 1.0 - w - w2),
                (next as u8, w),
                (before as u8, w2),
                (0, 0.0),
            ]
        };
        let thread: Vec<_> = (0..=parts)
            .map(|k| (top.lerp(end, k as f32 / parts as f32), 0.34))
            .collect();
        horn.tube(&thread, 4, bind);
        let size = random.range(1.9, 2.6);
        let bulb: Vec<_> = (0..=8)
            .map(|k| {
                let t = k as f32 / 8.0;
                (
                    end - Vec3::Y * (t * size * 3.2 - 0.6),
                    size * (PI * t.powf(0.75)).sin().max(0.02),
                )
            })
            .collect();
        glow.tube(&bulb, 8, |_| rigid(bones[2]));
        // Smaller ones along the thread.
        for k in [5usize, 9, 13] {
            let at = thread[k].0;
            let size = random.range(0.6, 0.95);
            let bead: Vec<_> = (0..=4)
                .map(|j| {
                    (
                        at + Vec3::Y * size * (j as f32 - 2.0),
                        size * (PI * j as f32 / 4.0).sin().max(0.02),
                    )
                })
                .collect();
            glow.tube(&bead, 6, |_| bind(k));
        }
    }
}

/// Broken line of light on the skin, with branches.
#[allow(clippy::too_many_arguments)]
fn add_crack(
    skin: &mut Skin,
    rig: &Rig,
    random: &mut Random,
    field: &impl Fn(Vec3) -> f32,
    from: Vec3,
    towards: Vec3,
    length: f32,
    width: f32,
    bone: Option<usize>,
    depth: u32,
) {
    const STEP: f32 = 1.5;
    let mut p = project(field, from);
    let steps = (length / STEP) as usize;
    let mut heading = towards;
    let mut left = 0;
    let mut path = Vec::new();
    for i in 0..steps {
        let normal = gradient(field, p);
        if left == 0 {
            // Angular, as stone breaks.
            let turn = random.range(0.35, 0.85) * if random.unit() > 0.5 { 1.0 } else { -1.0 };
            heading = Quat::from_axis_angle(normal, turn) * towards;
            left = random.range(2.0, 5.0) as u32;
            if depth > 0 && i > 2 && random.unit() > 0.45 {
                let aside = Quat::from_axis_angle(normal, -turn * 1.7) * towards;
                add_crack(
                    skin,
                    rig,
                    random,
                    field,
                    p,
                    aside,
                    length * 0.4,
                    width * 0.6,
                    bone,
                    depth - 1,
                );
            }
        }
        left -= 1;
        let Some(ahead) = (heading - normal * heading.dot(normal)).try_normalize() else {
            break;
        };
        let t = i as f32 / steps as f32;
        let w = width * (1.0 - t).powf(0.6) * (t * 5.0 + 0.25).min(1.0) * random.range(0.65, 1.2);
        path.push((p, normal, normal.cross(ahead), w));
        p = project(field, p + ahead * STEP);
    }
    let first = skin.positions.len() as u32;
    for (i, (p, normal, side, w)) in path.iter().enumerate() {
        let binding = bone.map_or_else(|| rig.bind(*p), rigid);
        for k in [-1.0, 1.0] {
            let at = project(field, *p + *side * w * k * 0.5) + *normal * 0.22;
            skin.vertex(at, *normal, Vec2::new(i as f32, k), binding);
        }
        if i > 0 {
            let a = first + 2 * i as u32;
            skin.triangles.push([a - 2, a + 1, a - 1]);
            skin.triangles.push([a - 2, a, a + 1]);
        }
    }
}

fn add_cracks(skin: &mut Skin, rig: &Rig, random: &mut Random) {
    for s in [-1.0, 1.0] {
        let [shoulder, elbow, wrist, _] = arm(s);
        let [hip, knee, _, _] = leg(s);
        let front = Vec3::new(-0.35 * s, 0.1, -1.0).normalize() * 16.0;
        let aside = Vec3::new(1.0 * s, 0.0, -0.4).normalize() * 14.0;
        let down = (elbow - shoulder).normalize();
        let lower = (wrist - elbow).normalize();
        let mut crack = |from: Vec3, towards: Vec3, length: f32, width: f32| {
            add_crack(
                skin, rig, random, &body, from, towards, length, width, None, 2,
            );
        };
        crack(shoulder.lerp(elbow, 0.05) + front, down, 46.0, 2.3);
        crack(elbow.lerp(wrist, 0.1) + front, lower, 34.0, 2.6);
        crack(
            elbow.lerp(wrist, 0.35) + front + aside * 0.8,
            lower,
            24.0,
            1.8,
        );
        crack(
            elbow.lerp(wrist, 0.2) - Vec3::X * s * 16.0,
            lower,
            30.0,
            2.0,
        );
        crack(
            shoulder.lerp(elbow, 0.3) - Vec3::X * s * 15.0,
            down,
            30.0,
            1.8,
        );
        // From the throat to the flanks.
        crack(
            CHEST + Vec3::new(8.0 * s, 4.0, -30.0),
            Vec3::new(0.75 * s, -0.5, 0.1).normalize(),
            34.0,
            2.6,
        );
        crack(
            CHEST + Vec3::new(6.0 * s, -12.0, -26.0),
            Vec3::new(0.35 * s, -0.8, 0.5).normalize(),
            34.0,
            2.2,
        );
        crack(
            LOINS + Vec3::new(22.0 * s, 4.0, -4.0),
            Vec3::new(0.0, -0.35, 1.0).normalize(),
            40.0,
            2.2,
        );
        crack(
            LOINS + Vec3::new(22.0 * s, -6.0, -14.0),
            Vec3::new(0.0, 0.15, 1.0).normalize(),
            28.0,
            1.6,
        );
        crack(
            hip + Vec3::new(14.0 * s, 4.0, -6.0),
            (knee - hip).normalize(),
            26.0,
            1.8,
        );
        crack(
            NECK + Vec3::new(16.0 * s, -2.0, 4.0),
            Vec3::new(0.0, -0.1, -1.0),
            22.0,
            1.8,
        );
        let jaw = rig.find(if s < 0.0 { "jaw_l" } else { "jaw_r" });
        for (height, length) in [(6.0, 22.0), (-7.0, 20.0)] {
            let from = HEAD.lerp(SNOUT, 0.95) + Vec3::new(8.0 * s, height, 0.0);
            add_crack(
                skin,
                rig,
                random,
                &muzzle,
                from,
                (HEAD - SNOUT).normalize(),
                length,
                1.3,
                Some(jaw),
                1,
            );
        }
    }
}

/// Front edge of the closed jaws at this height.
fn edge(y: f32) -> Option<Vec3> {
    let mut p = Vec3::new(0.0, y, SNOUT.z - 14.0);
    while p.z < HEAD.z {
        let d = muzzle(p);
        if d < 0.05 {
            return Some(p);
        }
        p.z += d.max(0.05) * 0.8;
    }
    None
}

/// Teeth cross the split of the mouth like stitches.
fn add_teeth(skin: &mut Skin, rig: &Rig, random: &mut Random) {
    let jaws = [rig.find("jaw_l"), rig.find("jaw_r")];
    let mut y = SNOUT.y - 15.0;
    let mut k = 0;
    while y < HEAD.y + 16.0 {
        if let Some(at) = edge(y) {
            let s = if k % 2 == 0 { -1.0 } else { 1.0 };
            let length = random.range(4.8, 6.6);
            let root = at + Vec3::new(2.9 * s, 0.0, 1.9);
            let point = at + Vec3::new((2.9 - length) * s, random.range(-0.8, 0.8), -0.9);
            let middle = root.lerp(point, 0.5) - Vec3::Z * 1.1;
            skin.tube(&[(root, 1.25), (middle, 0.95), (point, 0.08)], 5, |_| {
                rigid(jaws[k % 2])
            });
            k += 1;
        }
        y += 2.7;
    }
}

/// Tendons from one jaw to the other: they stretch across the light when the mouth opens.
fn add_tendons(skin: &mut Skin, rig: &Rig, random: &mut Random) {
    let (left, right) = (rig.find("jaw_l") as u8, rig.find("jaw_r") as u8);
    for i in 0..9 {
        let along = random.range(0.5, 0.88);
        let height = -11.0 + 23.0 * (i as f32 + random.range(0.1, 0.9)) / 9.0;
        let center = HEAD.lerp(SNOUT, along) + Vec3::Y * height * (1.1 - 0.35 * along);
        let slant = random.range(-2.6, 2.6);
        let thick = random.range(0.5, 1.0);
        let points: Vec<_> = (0..=8)
            .map(|k| {
                let t = k as f32 / 4.0 - 1.0;
                let at = center + Vec3::new(3.4 * t, slant * t, 0.0);
                (at, thick * (0.35 + 0.9 * t * t))
            })
            .collect();
        skin.tube(&points, 5, |k| {
            let t = k as f32 / 8.0;
            [(left, 1.0 - t), (right, t), (0, 0.0), (0, 0.0)]
        });
    }
}

/// A fishing boat torn off its moorings long ago, and the chains it dragged.
fn add_wrecks(skin: &mut Skin, rig: &Rig) {
    let chest = rig.find("chest");
    let turn =
        Quat::from_rotation_y(0.5) * Quat::from_rotation_z(0.42) * Quat::from_rotation_x(-0.5);
    let at = |x: f32, y: f32, z: f32| WRECK + turn * Vec3::new(x, y, z);
    // z, half beam at the bottom and at the deck, heights of both.
    let sections = [
        (-14.0, 0.1, 0.6, 2.2, 6.4),
        (-10.0, 1.2, 2.9, 0.3, 5.2),
        (-4.0, 2.4, 3.9, -0.6, 4.1),
        (4.0, 2.6, 4.0, -0.6, 3.8),
        (11.0, 1.9, 3.5, 0.0, 4.4),
    ];
    let out = |v: Vec3| turn * v;
    for pair in sections.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        for s in [-1.0, 1.0] {
            skin.face(
                &[
                    at(s * a.1, a.3, a.0),
                    at(s * b.1, b.3, b.0),
                    at(s * b.2, b.4, b.0),
                    at(s * a.2, a.4, a.0),
                ],
                out(Vec3::X * s),
                out(Vec3::Z),
                rigid(chest),
            );
        }
        skin.face(
            &[
                at(-a.1, a.3, a.0),
                at(a.1, a.3, a.0),
                at(b.1, b.3, b.0),
                at(-b.1, b.3, b.0),
            ],
            out(Vec3::NEG_Y),
            out(Vec3::Z),
            rigid(chest),
        );
        skin.face(
            &[
                at(-a.2, a.4 - 0.8, a.0),
                at(a.2, a.4 - 0.8, a.0),
                at(b.2, b.4 - 0.8, b.0),
                at(-b.2, b.4 - 0.8, b.0),
            ],
            out(Vec3::Y),
            out(Vec3::Z),
            rigid(chest),
        );
    }
    let e = sections[4];
    skin.face(
        &[
            at(-e.1, e.3, e.0),
            at(e.1, e.3, e.0),
            at(e.2, e.4, e.0),
            at(-e.2, e.4, e.0),
        ],
        out(Vec3::Z),
        out(Vec3::X),
        rigid(chest),
    );
    let mut block = |low: Vec3, high: Vec3| {
        let c = |x: bool, y: bool, z: bool| {
            at(
                if x { high.x } else { low.x },
                if y { high.y } else { low.y },
                if z { high.z } else { low.z },
            )
        };
        for (corners, normal) in [
            (
                [
                    c(false, false, true),
                    c(true, false, true),
                    c(true, true, true),
                    c(false, true, true),
                ],
                Vec3::Z,
            ),
            (
                [
                    c(false, false, false),
                    c(true, false, false),
                    c(true, true, false),
                    c(false, true, false),
                ],
                Vec3::NEG_Z,
            ),
            (
                [
                    c(true, false, false),
                    c(true, false, true),
                    c(true, true, true),
                    c(true, true, false),
                ],
                Vec3::X,
            ),
            (
                [
                    c(false, false, false),
                    c(false, false, true),
                    c(false, true, true),
                    c(false, true, false),
                ],
                Vec3::NEG_X,
            ),
            (
                [
                    c(false, true, false),
                    c(true, true, false),
                    c(true, true, true),
                    c(false, true, true),
                ],
                Vec3::Y,
            ),
        ] {
            skin.face(
                &corners,
                out(normal),
                out(Vec3::new(0.3, 1.0, 0.3)),
                rigid(chest),
            );
        }
    };
    block(Vec3::new(-2.2, 3.0, 3.0), Vec3::new(2.2, 8.2, 8.5));
    block(Vec3::new(-2.7, 8.2, 2.4), Vec3::new(2.7, 8.9, 9.0));
    for (z, height, lean) in [(-3.0, 15.0, 0.12), (6.0, 16.5, -0.06)] {
        skin.tube(
            &[
                (at(0.0, 3.0, z), 0.42),
                (at(lean * height, height, z - 0.5), 0.2),
            ],
            5,
            |_| rigid(chest),
        );
    }
    skin.tube(
        &[(at(0.0, 6.0, -3.0), 0.3), (at(0.4, 12.5, 4.0), 0.2)],
        5,
        |_| rigid(chest),
    );

    // Chains, thick and thin by turns like links, sagging between two points of the body.
    let [shoulder, elbow, wrist, _] = arm(1.0);
    let [left, left_elbow, ..] = arm(-1.0);
    for (from, to, sag) in [
        (
            CHEST + Vec3::new(-24.0, 2.0, -26.0),
            CHEST + Vec3::new(19.0, -6.0, -28.0),
            17.0,
        ),
        (
            CHEST + Vec3::new(-30.0, -4.0, -22.0),
            CHEST + Vec3::new(4.0, -14.0, -26.0),
            11.0,
        ),
        (
            shoulder.lerp(elbow, 0.5) + Vec3::new(12.0, 0.0, -10.0),
            elbow.lerp(wrist, 0.55) + Vec3::new(14.0, 0.0, -8.0),
            5.0,
        ),
        (
            left.lerp(left_elbow, 0.35) + Vec3::new(-6.0, 0.0, -18.0),
            left_elbow + Vec3::new(8.0, -2.0, -14.0),
            13.0,
        ),
    ] {
        let (from, to) = (project(&body, from), project(&body, to));
        let (a, b) = (rig.bind(from), rig.bind(to));
        let count = (from.distance(to) + sag) as usize;
        let points: Vec<_> = (0..=count)
            .map(|i| {
                let t = i as f32 / count as f32;
                let mut p = from.lerp(to, t) - Vec3::Y * sag * 4.0 * t * (1.0 - t);
                // Rests on the skin, does not go through it.
                let d = body(p);
                if d < 0.6 {
                    p += gradient(&body, p) * (0.6 - d);
                }
                (p, if i % 2 == 0 { 0.75 } else { 0.32 })
            })
            .collect();
        skin.tube(&points, 5, |i| {
            let t = i as f32 / count as f32;
            [(a[0].0, 1.0 - t), (b[0].0, t), (0, 0.0), (0, 0.0)]
        });
    }
}

pub fn model() -> Model {
    let horns = horns();
    let lures = lures(&horns);
    let rig = Rig::new(&horns, &lures);
    let mut random = Random::new(12);

    let mut hide = Skin::new("hide");
    add_flesh(
        &mut hide,
        &rig,
        &body,
        (Vec3::new(-88.0, -3.0, -56.0), Vec3::new(88.0, 116.0, 76.0)),
        CELL,
        None,
    );
    for (name, s) in [("jaw_l", -1.0), ("jaw_r", 1.0)] {
        let x = if s < 0.0 { (-18.0, 2.0) } else { (-2.0, 18.0) };
        let bounds = (Vec3::new(x.0, 50.0, -78.0), Vec3::new(x.1, 106.0, -26.0));
        add_flesh(
            &mut hide,
            &rig,
            &|p| jaw(p, s),
            bounds,
            0.95,
            Some(rig.find(name)),
        );
    }

    let mut basalt = Skin::new("basalt");
    add_carapace(&mut basalt, &rig, &mut random);
    add_slabs(&mut basalt, &rig, &mut random);

    let mut horn = Skin::new("horn");
    let mut glow = Skin::new("glow");
    add_crown(&mut horn, &mut glow, &rig, &mut random, &horns, &lures);
    add_teeth(&mut horn, &rig, &mut random);
    add_tendons(&mut hide, &rig, &mut random);
    add_cracks(&mut glow, &rig, &mut random);
    // The furnace behind the teeth.
    let throat = |p: Vec3| cut(muzzle(p) + 4.2, p.z - HEAD.z + 2.0, 1.0);
    add_flesh(
        &mut glow,
        &rig,
        &throat,
        (Vec3::new(-14.0, 54.0, -74.0), Vec3::new(14.0, 102.0, -32.0)),
        1.6,
        Some(rig.find("head")),
    );

    let mut wreck = Skin::new("wreck");
    add_wrecks(&mut wreck, &rig);

    Model {
        rig,
        skins: vec![hide, basalt, horn, glow, wreck],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_model_is_sound() {
        let model = model();
        assert!(model.rig.bones.len() < 256, "WebGL2 allows 256 joints");
        let (mut low, mut high) = (f32::MAX, f32::MIN);
        for skin in &model.skins {
            assert!(!skin.triangles.is_empty(), "{}", skin.name);
            for (i, p) in skin.positions.iter().enumerate() {
                assert!(
                    p.is_finite() && skin.normals[i].is_normalized(),
                    "{} {p}",
                    skin.name
                );
                let sum: f32 = skin.bindings[i].iter().map(|(_, w)| w).sum();
                assert!((sum - 1.0).abs() < 1e-3, "{} {sum}", skin.name);
                low = low.min(p.y);
                high = high.max(p.y);
            }
        }
        assert!((-1.0..1.0).contains(&low), "{low}");
        assert!((135.0..150.0).contains(&high), "{high}");
    }
}
