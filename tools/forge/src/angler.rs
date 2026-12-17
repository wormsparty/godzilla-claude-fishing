//! The one who fishes: a long oilskin with its hood up, rubber boots, a tackle box on a strap.
//!
//! Metres, feet at y = 0, looking towards -Z. Arms slightly away from the body in the bind pose.
//! Each part has a material of its own, named `stuff:part`: the game draws an outline around each.

use crate::{
    field::{blend, cone, cut, ellipsoid, gradient, noise, surface},
    mesh::{Model, Skin},
    rig::{Binding, Rig, rigid},
};
use bevy_math::{Vec2, Vec3};
use std::{
    collections::HashMap,
    f32::consts::{PI, TAU},
};

/// Fields are meshed in units of 2 cm, the scale `field` was made for.
const FINE: f32 = 50.0;

const PELVIS: Vec3 = Vec3::new(0.0, 0.92, 0.01);
const SPINE: Vec3 = Vec3::new(0.0, 1.05, 0.015);
const CHEST: Vec3 = Vec3::new(0.0, 1.20, 0.02);
const NECK: Vec3 = Vec3::new(0.0, 1.44, 0.015);
const HEAD: Vec3 = Vec3::new(0.0, 1.52, 0.0);
/// Lower edge of the coat.
const HEM: f32 = 0.50;
/// Centre of the tackle box, behind the left hip.
const BOX: Vec3 = Vec3::new(-0.215, 0.87, 0.175);

/// Joints on the side `s` (-1 left, 1 right): shoulder, elbow, wrist, knuckles.
fn arm(s: f32) -> [Vec3; 4] {
    [
        Vec3::new(0.170 * s, 1.352, 0.015),
        Vec3::new(0.305 * s, 1.13, 0.03),
        Vec3::new(0.405 * s, 0.91, -0.01),
        Vec3::new(0.440 * s, 0.833, -0.026),
    ]
}

/// Hip, knee, ankle, ball of the foot.
fn leg(s: f32) -> [Vec3; 4] {
    [
        Vec3::new(0.095 * s, 0.90, 0.01),
        Vec3::new(0.105 * s, 0.49, -0.005),
        Vec3::new(0.11 * s, 0.09, 0.025),
        Vec3::new(0.118 * s, 0.03, -0.105),
    ]
}

/// Along the hand, towards the thumb, out of the palm.
fn palm(s: f32) -> [Vec3; 3] {
    let [_, _, wrist, knuckles] = arm(s);
    let along = (knuckles - wrist).normalize();
    let thumb = (Vec3::NEG_Z - along * along.dot(Vec3::NEG_Z)).normalize();
    let inner = along.cross(thumb) * s;
    let inner = if inner.x * s > 0.0 { -inner } else { inner };
    [along, thumb, inner]
}

/// Joints of a finger, 0 to 3 from the index.
fn finger(s: f32, n: usize) -> [Vec3; 4] {
    let [along, thumb, inner] = palm(s);
    let spread = 1.5 - n as f32;
    let length = [0.93, 1.0, 0.95, 0.78][n];
    let root = arm(s)[3] + thumb * 0.0195 * spread;
    let middle = root + (along * 0.036 + inner * 0.010 + thumb * 0.001 * spread) * length;
    let last = middle + (along * 0.022 + inner * 0.015) * length;
    [
        root,
        middle,
        last,
        last + (along * 0.010 + inner * 0.017) * length,
    ]
}

fn thumb(s: f32) -> [Vec3; 3] {
    let [along, thumb, inner] = palm(s);
    let root = arm(s)[2] + along * 0.022 + thumb * 0.022 + inner * 0.006;
    let middle = root + along * 0.032 + thumb * 0.020 + inner * 0.010;
    [
        root,
        middle,
        middle + along * 0.028 + thumb * 0.004 + inner * 0.010,
    ]
}

fn rig() -> Rig {
    let mut rig = Rig { bones: Vec::new() };
    let root = rig.add("root", None, Vec3::ZERO, Vec3::Y, 1.0, false);
    let pelvis = rig.add("pelvis", Some(root), PELVIS, SPINE, 0.17, true);
    let spine = rig.add("spine", Some(pelvis), SPINE, CHEST, 0.17, true);
    let chest = rig.add("chest", Some(spine), CHEST, NECK, 0.17, true);
    let neck = rig.add("neck", Some(chest), NECK, HEAD, 0.09, false);
    rig.add("head", Some(neck), HEAD, HEAD + Vec3::Y * 0.15, 0.1, false);
    rig.add("box", Some(pelvis), BOX + Vec3::Y * 0.07, BOX, 0.1, false);
    for (side, s) in [("l", -1.0), ("r", 1.0)] {
        let [shoulder, elbow, wrist, knuckles] = arm(s);
        let mut bone = |name: &str, parent, from, to, radius, flesh| {
            rig.add(
                &format!("{name}_{side}"),
                Some(parent),
                from,
                to,
                radius,
                flesh,
            )
        };
        let upper = bone("arm", chest, shoulder, elbow, 0.07, true);
        let fore = bone("forearm", upper, elbow, wrist, 0.06, true);
        let hand = bone("hand", fore, wrist, knuckles, 0.04, false);
        let [a, b, _, d] = finger(s, 1);
        let fingers = bone("fingers", hand, a, b, 0.03, false);
        bone("tips", fingers, b, d, 0.03, false);
        let [a, _, c] = thumb(s);
        bone("thumb", hand, a, c, 0.02, false);
        let [hip, knee, ankle, ball] = leg(s);
        let thigh = bone("thigh", pelvis, hip, knee, 0.08, false);
        let shin = bone("shin", thigh, knee, ankle, 0.06, false);
        let foot = bone("foot", shin, ankle, ball, 0.05, false);
        bone("toes", foot, ball, ball - Vec3::Z * 0.06, 0.04, false);
        // Panels of the coat, free below the hips.
        for (name, x, z) in [
            ("front", 0.10, -0.14),
            ("side", 0.20, 0.01),
            ("back", 0.09, 0.16),
        ] {
            let top = Vec3::new(x * s, 0.90, z);
            bone(
                name,
                pelvis,
                top,
                Vec3::new(0.14 * s, HEM, z * 1.3),
                0.1,
                false,
            );
        }
    }
    rig
}

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Half width, half depth and centre of the coat at this height.
fn girth(y: f32) -> Vec3 {
    const PROFILE: [(f32, f32, f32, f32); 10] = [
        (0.46, 0.292, 0.246, 0.005),
        (0.62, 0.262, 0.214, 0.005),
        (0.80, 0.226, 0.184, 0.010),
        (0.94, 0.200, 0.160, 0.012),
        (1.04, 0.184, 0.142, 0.015),
        (1.16, 0.194, 0.143, 0.018),
        (1.28, 0.205, 0.143, 0.022),
        (1.37, 0.180, 0.126, 0.022),
        (1.43, 0.128, 0.106, 0.018),
        (1.50, 0.085, 0.090, 0.015),
    ];
    let next = (PROFILE.iter().position(|row| row.0 > y))
        .unwrap_or(PROFILE.len() - 1)
        .max(1);
    let (a, b) = (PROFILE[next - 1], PROFILE[next]);
    let t = smoothstep(a.0, b.0, y) * 0.5 + 0.5 * ((y - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
    Vec3::new(a.1, a.2, a.3).lerp(Vec3::new(b.1, b.2, b.3), t)
}

/// Angle around the body: 0 behind, positive to the right, half a turn in front.
fn bearing(p: Vec3) -> f32 {
    f32::atan2(p.x, p.z - 0.015)
}

/// The coat without its sleeves, filled.
fn trunk(p: Vec3) -> f32 {
    let g = girth(p.y);
    let q = Vec2::new(p.x / g.x, (p.z - g.z) / g.y);
    let turn = bearing(p);
    // Heavy folds that start at the waist and deepen towards the hem.
    let fall = smoothstep(1.0, 0.52, p.y);
    let waver = 1.6 * (noise(Vec3::new(p.x * 5.0, p.y * 3.0, p.z * 5.0) + 9.0) - 0.5);
    let fold = (turn * 8.0 + waver).sin() * 0.7 + (turn * 5.0 + 2.0 - waver).sin() * 0.6;
    // Cloth pulled towards the shoulders.
    let pull = smoothstep(1.02, 1.12, p.y) * smoothstep(1.36, 1.24, p.y);
    let drag = (p.y * 46.0 + p.x.abs() * 60.0 + 5.0 * waver).sin();
    // Gathered by the half belt.
    let gather = (-((p.y - 1.04) / 0.05).powi(2)).exp() * (turn * 17.0).sin();
    (q.length() - 1.0) * g.x.min(g.y) - 0.018 * fall * fold - 0.003 * pull * drag - 0.003 * gather
}

fn sleeve(p: Vec3) -> f32 {
    let s = if p.x < 0.0 { -1.0 } else { 1.0 };
    let [shoulder, elbow, wrist, _] = arm(s);
    let d = blend(
        cone(p, shoulder, elbow, 0.073, 0.062),
        cone(p, elbow, wrist + (wrist - elbow) * 0.2, 0.064, 0.060),
        0.02,
    );
    // Creases pile up around the elbow and above the cuff.
    let near = |at: Vec3, width: f32| (-(p.distance(at) / width).powi(2)).exp();
    let along = (p - shoulder).dot((wrist - shoulder).normalize());
    let twist = 3.0 * noise(p * 9.0 + 3.0);
    let crease = (along * 95.0 + twist * 2.0 + p.z * 30.0).sin();
    d - 0.0055
        * crease
        * (near(elbow, 0.10) + 0.6 * near(wrist, 0.09) + 0.35 * near(shoulder, 0.12))
}

/// The whole outer surface of the coat, filled.
fn cloth(p: Vec3) -> f32 {
    let d = cut(trunk(p), p.y - 1.46, 0.03);
    blend(d, sleeve(p), 0.045)
}

/// How far a point is beyond the end of the sleeve.
fn past_cuff(p: Vec3) -> f32 {
    let [_, elbow, wrist, _] = arm(if p.x < 0.0 { -1.0 } else { 1.0 });
    let axis = (wrist - elbow).normalize();
    let end = (p - wrist).dot(axis) - 0.004;
    // Only there: the plane crosses the skirt too.
    if p.x.abs() > 0.31 { end } else { -0.05 }
}

fn coat(p: Vec3) -> f32 {
    let outer = cloth(p);
    let edge = HEM + 0.012 * (bearing(p) * 3.0 + 0.6).sin();
    let mut d = cut(outer, edge - p.y, 0.008);
    // Hollow under the waist.
    let skirt = p.x.abs() < 0.33;
    if skirt {
        d = cut(d, -(trunk(p) + 0.026).max(p.y - 0.74), 0.006);
        // Open in front, split behind.
        let open = if p.z < 0.0 {
            (p.x - 0.02).abs() - 0.115 * (0.80 - p.y)
        } else {
            p.x.abs() - 0.07 * (0.82 - p.y)
        };
        if p.y < 0.84 {
            d = cut(d, -open, 0.008);
        }
    }
    d = cut(d, past_cuff(p), 0.006);
    // Hollow sleeves.
    let [_, elbow, wrist, _] = arm(if p.x < 0.0 { -1.0 } else { 1.0 });
    let axis = (wrist - elbow).normalize();
    cut(
        d,
        -cone(p, wrist - axis * 0.02, wrist + axis * 0.08, 0.044, 0.046),
        0.006,
    )
}

/// Storm flap over the shoulders, longer behind.
fn yoke(p: Vec3) -> f32 {
    let lifted = cloth(p) - 0.010;
    let front = smoothstep(0.05, -0.08, p.z);
    let edge = 1.205 + 0.055 * front + 0.03 * smoothstep(0.08, 0.2, p.x.abs())
        - 0.006 * (p.x * 24.0).sin();
    let mut d = lifted.max(-(cloth(p) + 0.010));
    d = cut(d, edge - p.y, 0.006);
    cut(d, p.x.abs() - 0.232, 0.01)
}

fn hood(p: Vec3) -> f32 {
    // Deep and soft: it hangs over the face.
    let dome = |swell: f32| {
        ellipsoid(
            p,
            Vec3::new(0.0, 1.598, -0.002),
            Vec3::new(0.126, 0.152, 0.176) + swell,
        )
    };
    let mut d = dome(0.0);
    // Its point, fallen back.
    d = blend(
        d,
        cone(
            p,
            Vec3::new(0.0, 1.655, 0.09),
            Vec3::new(0.0, 1.615, 0.178),
            0.07,
            0.024,
        ),
        0.07,
    );
    // Falls on the shoulders.
    d = blend(
        d,
        cone(
            p,
            Vec3::new(0.0, 1.50, 0.025),
            Vec3::new(0.0, 1.425, 0.022),
            0.108,
            0.140,
        ),
        0.05,
    );
    let low = smoothstep(1.62, 1.50, p.y) * smoothstep(-0.02, 0.06, p.z);
    let wrinkle = (p.y * 92.0 - p.x.abs() * 46.0 + 2.5 * noise(p * 10.0)).sin();
    d -= 0.0065 * low * wrinkle;
    // Cloth pulled towards the opening.
    let drape = smoothstep(0.04, -0.08, p.z) * smoothstep(1.50, 1.58, p.y);
    d -= 0.003 * drape * (f32::atan2(p.x, p.y - 1.58) * 11.0 + p.z * 30.0).sin();
    d = cut(d, -dome(-0.023), 0.01);
    // Open ahead, the top further than the chin.
    d = cut(d, -0.128 - 0.30 * (p.y - 1.60) - p.z, 0.012);
    d = cut(d, 1.395 + 0.02 * smoothstep(0.0, -0.1, p.z) - p.y, 0.01);
    // Hollow around the neck.
    cut(
        d,
        -cone(
            p,
            Vec3::new(0.0, 1.36, 0.01),
            Vec3::new(0.0, 1.50, -0.005),
            0.112,
            0.095,
        ),
        0.01,
    )
}

fn face(p: Vec3) -> f32 {
    let mut d = ellipsoid(
        p,
        Vec3::new(0.0, 1.605, -0.002),
        Vec3::new(0.076, 0.098, 0.092),
    );
    let q = Vec3::new(p.x.abs(), p.y, p.z);
    d = blend(
        d,
        ellipsoid(
            p,
            Vec3::new(0.0, 1.545, -0.045),
            Vec3::new(0.05, 0.05, 0.05),
        ),
        0.04,
    );
    d = blend(
        d,
        cone(
            p,
            Vec3::new(0.0, 1.618, -0.088),
            Vec3::new(0.0, 1.583, -0.112),
            0.008,
            0.013,
        ),
        0.015,
    );
    d = blend(
        d,
        ellipsoid(
            q,
            Vec3::new(0.03, 1.629, -0.080),
            Vec3::new(0.030, 0.009, 0.014),
        ),
        0.015,
    );
    d = blend(
        d,
        ellipsoid(
            q,
            Vec3::new(0.045, 1.583, -0.062),
            Vec3::new(0.022, 0.02, 0.02),
        ),
        0.02,
    );
    // Sockets.
    cut(
        d,
        -ellipsoid(
            q,
            Vec3::new(0.031, 1.611, -0.100),
            Vec3::new(0.020, 0.010, 0.016),
        ),
        0.012,
    )
}

/// Rolled collar of a thick jersey, up to the chin.
fn collar(p: Vec3) -> f32 {
    let q = p - Vec3::new(0.0, 1.492, -0.016);
    // Lower behind.
    let y = q.y + 0.3 * (q.z + 0.02);
    let around = Vec2::new(q.x, q.z * 0.95).length() - 0.072;
    let roll = Vec2::new(around, y * 0.62).length() - 0.027;
    // The fold of the roll.
    roll + 0.004 * (-((y + 0.012) / 0.006).powi(2)).exp()
}

fn trousers(p: Vec3) -> f32 {
    let q = Vec3::new(p.x.abs(), p.y, p.z);
    let [hip, knee, ankle, _] = leg(1.0);
    let mut d = cone(q, hip, knee, 0.092, 0.071);
    d = blend(d, cone(q, knee, ankle, 0.071, 0.060), 0.03);
    d = blend(
        d,
        ellipsoid(p, PELVIS + Vec3::Y * 0.02, Vec3::new(0.155, 0.10, 0.115)),
        0.05,
    );
    let near = |at: f32, width: f32| (-((p.y - at) / width).powi(2)).exp();
    let twist = 3.0 * noise(p * 8.0 + 21.0);
    let crease = (p.y * 90.0 + twist * 2.0 + p.z * 26.0).sin();
    d -= 0.0055 * crease * (near(0.49, 0.07) + near(0.36, 0.07));
    cut(cut(d, 0.27 - p.y, 0.01), p.y - 0.97, 0.01)
}

/// Where a point of the right leg is, along the sole: heel 0, toe 1, and how wide the boot is there.
fn last(z: f32) -> f32 {
    let t = ((0.085 - z) / 0.275).clamp(0.0, 1.0);
    0.037 + 0.014 * (PI * (t - 0.12).clamp(0.0, 1.0)).sin() - 0.004 * (TAU * t).sin()
}

fn boots(p: Vec3) -> f32 {
    let q = Vec3::new(p.x.abs(), p.y, p.z);
    let [_, knee, ankle, ball] = leg(1.0);
    let top = knee.lerp(ankle, 0.28);
    let mut d = cone(q, top, ankle + Vec3::new(0.0, 0.03, 0.005), 0.078, 0.058);
    let mut foot = cone(
        q,
        ankle + Vec3::new(0.002, -0.034, 0.012),
        ball + Vec3::new(0.002, 0.024, -0.035),
        0.054,
        0.046,
    );
    foot = blend(
        foot,
        cone(
            q,
            ankle + Vec3::new(0.0, 0.02, 0.0),
            ball + Vec3::new(0.0, 0.035, 0.02),
            0.052,
            0.040,
        ),
        0.03,
    );
    d = blend(d, foot, 0.035);
    // Rubber that folds at the ankle.
    let near = (-((p.y - 0.135) / 0.035).powi(2)).exp();
    d -= 0.004 * near * (p.y * 150.0 + p.z * 40.0).sin();
    d = cut(d, p.y - 0.385 - 0.15 * p.z, 0.008);
    cut(d, 0.018 - p.y, 0.004)
}

/// Thick soles with a heel.
fn soles(p: Vec3) -> f32 {
    let q = Vec3::new(p.x.abs() - 0.116, p.y, p.z);
    let length = (q.z + 0.048).abs() - 0.098;
    let round = Vec2::new(q.x, length.max(0.0)).length() - last(p.z) - 0.005;
    let arch = 0.010 * smoothstep(0.040, 0.030, p.z) * smoothstep(-0.065, -0.030, p.z);
    cut(cut(round, p.y - 0.026, 0.004), arch - p.y, 0.003)
}

/// Rims of the boots.
fn rims(p: Vec3) -> f32 {
    let [_, knee, ankle, _] = leg(1.0);
    let at = knee.lerp(ankle, 0.28);
    let q = Vec3::new(p.x.abs(), p.y, p.z) - at;
    let y = p.y - 0.378 - 0.15 * p.z;
    let around = Vec2::new(q.x, q.z).length() - 0.077;
    (Vec2::new(around, y).abs() - Vec2::new(0.005, 0.012)).max_element()
}

fn hands(p: Vec3) -> f32 {
    let s = if p.x < 0.0 { -1.0 } else { 1.0 };
    let [along, side, inner] = palm(s);
    let [_, elbow, wrist, knuckles] = arm(s);
    let mut d = cone(
        p,
        wrist - (wrist - elbow).normalize() * 0.06,
        wrist + along * 0.01,
        0.031,
        0.027,
    );
    for k in [-1.5f32, -0.5, 0.5, 1.5] {
        let heel = wrist + along * 0.018 + side * 0.013 * k;
        d = blend(
            d,
            cone(p, heel, knuckles + side * 0.0195 * k, 0.017, 0.0135),
            0.014,
        );
    }
    let [root, middle, end] = thumb(s);
    d = blend(
        d,
        cone(
            p,
            wrist + along * 0.02 + side * 0.012 + inner * 0.004,
            root,
            0.017,
            0.015,
        ),
        0.014,
    );
    let mut digits = cone(p, root, middle, 0.0135, 0.0115);
    digits = blend(digits, cone(p, middle, end, 0.0115, 0.0095), 0.004);
    d = blend(d, digits, 0.010);
    for n in 0..4 {
        let [a, b, c, e] = finger(s, n);
        let mut digit = cone(p, a, b, 0.0115, 0.0100);
        digit = blend(digit, cone(p, b, c, 0.0100, 0.0092), 0.004);
        digit = blend(digit, cone(p, c, e, 0.0092, 0.0080), 0.004);
        d = blend(d, digit, 0.005);
    }
    d
}

fn crate_body(p: Vec3, low: f32, high: f32, swell: f32) -> f32 {
    // Against the hip, a little turned.
    let turn = bevy_math::Quat::from_rotation_y(0.62);
    let q = turn * (p - BOX);
    let half = Vec3::new(0.115, (high - low) * 0.5, 0.055) + Vec3::new(swell, 0.0, swell);
    let d = (q - Vec3::Y * (high + low) * 0.5).abs() - (half - 0.014);
    d.max(Vec3::ZERO).length() + d.max_element().min(0.0) - 0.014
}

/// How strokes run on a surface.
#[derive(Clone, Copy)]
enum Grain {
    /// Down the body, slanted, with its seam in front.
    Fall,
    /// Around an axis: origin, direction, radius.
    Around(Vec3, Vec3, f32),
}

impl Grain {
    /// Angle, and coordinates from an angle.
    fn angle(self, p: Vec3) -> f32 {
        match self {
            Grain::Fall => bearing(p),
            Grain::Around(origin, axis, _) => {
                let side = axis.cross(Vec3::X).normalize_or(Vec3::Z);
                f32::atan2((p - origin).dot(axis.cross(side)), (p - origin).dot(side))
            }
        }
    }

    fn flow(self, p: Vec3, turn: f32) -> Vec2 {
        match self {
            Grain::Fall => {
                let across = turn * 0.21;
                Vec2::new(p.y * 0.94 + across * 0.34, across * 0.94 - p.y * 0.34)
            }
            Grain::Around(origin, axis, radius) => {
                Vec2::new(turn * radius, (p - origin).dot(axis) + 0.012 * turn)
            }
        }
    }
}

/// Meshes a field. `grain` is asked at the middle of each triangle, and gives a number to each region.
fn add(
    skin: &mut Skin,
    field: &(impl Fn(Vec3) -> f32 + Sync),
    (min, max): (Vec3, Vec3),
    cell: f32,
    bind: impl Fn(Vec3) -> Binding,
    grain: impl Fn(Vec3) -> (usize, Grain),
) {
    let large = |p: Vec3| field(p / FINE) * FINE;
    let (points, triangles) = surface(&large, min * FINE, max * FINE, cell * FINE);
    let normals: Vec<_> = points.iter().map(|p| gradient(&large, *p)).collect();
    let mut known: HashMap<(u32, usize, i32), u32> = HashMap::new();
    for triangle in triangles {
        let corners = triangle.map(|i| points[i as usize] / FINE);
        let (region, grain) = grain((corners[0] + corners[1] + corners[2]) / 3.0);
        let first = grain.angle(corners[0]);
        let triangle = [0, 1, 2].map(|k| {
            let mut turn = grain.angle(corners[k]);
            // No seam inside a triangle.
            if turn - first > PI {
                turn -= TAU;
            } else if first - turn > PI {
                turn += TAU;
            }
            let key = (triangle[k], region, (turn / PI).floor() as i32);
            *known.entry(key).or_insert_with(|| {
                let p = corners[k];
                let normal = normals[triangle[k] as usize];
                skin.vertex(p, normal, grain.flow(p, turn), bind(p))
            })
        });
        skin.triangles.push(triangle);
    }
}

fn mirrored(x: f32, low: (f32, f32), high: (f32, f32)) -> (Vec3, Vec3) {
    (Vec3::new(-x, low.0, low.1), Vec3::new(x, high.0, high.1))
}

/// Keeps the four heaviest.
fn lighten(mut all: Vec<(usize, f32)>) -> Binding {
    all.sort_by(|a, b| b.1.total_cmp(&a.1));
    all.truncate(4);
    let sum: f32 = all.iter().map(|(_, weight)| weight).sum();
    let mut binding = [(0, 0.0); 4];
    for (slot, (bone, weight)) in binding.iter_mut().zip(all) {
        *slot = (bone as u8, weight / sum);
    }
    binding
}

/// The coat follows the body, then its six panels under the hips.
fn bind_coat(rig: &Rig, p: Vec3) -> Binding {
    let free = smoothstep(0.93, 0.74, p.y);
    let body = rig.bind(p);
    // Hands hang lower than the hips.
    if free <= 0.0 || sleeve(p) < trunk(p) {
        return body;
    }
    let turn = bearing(p).to_degrees();
    let side = if p.x < 0.0 { "l" } else { "r" };
    let other = if p.x < 0.0 { "r" } else { "l" };
    // Middle of each panel, from the back. Nothing joins both sides in front.
    let (back, flank, front) = (28.0, 88.0, 140.0);
    let turn = turn.abs();
    let (a, b, t) = if turn < back {
        let t = 0.5 + 0.5 * turn / back;
        (format!("back_{other}"), format!("back_{side}"), t)
    } else if turn < flank {
        let t = (turn - back) / (flank - back);
        (format!("back_{side}"), format!("side_{side}"), t)
    } else {
        let t = ((turn - flank) / (front - flank)).min(1.0);
        (format!("side_{side}"), format!("front_{side}"), t)
    };
    let t = smoothstep(0.0, 1.0, t);
    lighten(vec![
        (rig.find("pelvis"), 1.0 - free),
        (rig.find(&a), free * (1.0 - t)),
        (rig.find(&b), free * t),
    ])
}

fn bind_hood(rig: &Rig, p: Vec3) -> Binding {
    let head = smoothstep(1.45, 1.55, p.y);
    let chest = smoothstep(1.47, 1.41, p.y);
    lighten(vec![
        (rig.find("head"), head),
        (rig.find("chest"), chest),
        (rig.find("neck"), (1.0 - head - chest).max(0.0)),
    ])
}

fn bind_leg(rig: &Rig, p: Vec3) -> Binding {
    let side = if p.x < 0.0 { "l" } else { "r" };
    let find = |name: &str| rig.find(&format!("{name}_{side}"));
    let pelvis = smoothstep(0.86, 0.98, p.y).max(smoothstep(0.03, 0.0, p.x.abs()) * 0.5);
    let shin = smoothstep(0.55, 0.43, p.y);
    let foot = smoothstep(0.17, 0.08, p.y);
    let toes = smoothstep(-0.085, -0.125, p.z) * foot;
    lighten(vec![
        (rig.find("pelvis"), pelvis),
        (find("thigh"), (1.0 - pelvis) * (1.0 - shin)),
        (find("shin"), shin * (1.0 - foot)),
        (find("foot"), foot - toes),
        (find("toes"), toes),
    ])
}

fn bind_hand(rig: &Rig, p: Vec3) -> Binding {
    let s = if p.x < 0.0 { -1.0 } else { 1.0 };
    let side = if s < 0.0 { "l" } else { "r" };
    let find = |name: &str| rig.find(&format!("{name}_{side}"));
    let [along, aside, _] = palm(s);
    let [_, _, wrist, knuckles] = arm(s);
    let far = (p - knuckles).dot(along);
    let [root, _, end] = thumb(s);
    // Closer to the thumb than to the index.
    let digit = cone(p, root, end, 0.011, 0.011);
    let index = {
        let [a, b, _, _] = finger(s, 0);
        cone(p, a - along * 0.03, b, 0.011, 0.011)
    };
    if (p - wrist).dot(aside) > 0.022 && digit < index {
        let t = smoothstep(-0.004, 0.016, (p - root).dot((end - root).normalize()));
        return lighten(vec![(find("hand"), 1.0 - t), (find("thumb"), t)]);
    }
    let fingers = smoothstep(-0.008, 0.010, far);
    let [_, middle, _, _] = finger(s, 1);
    let tips = smoothstep(-0.006, 0.006, (p - middle).dot(along));
    let fore = smoothstep(0.01, -0.02, (p - wrist).dot(along));
    lighten(vec![
        (find("forearm"), fore),
        (find("hand"), (1.0 - fore) * (1.0 - fingers)),
        (find("fingers"), fingers * (1.0 - tips)),
        (find("tips"), fingers * tips),
    ])
}

/// Point of the surface met when coming from outside towards `center`.
fn meet(field: &impl Fn(Vec3) -> f32, center: Vec3, out: Vec3) -> Vec3 {
    let mut t = 0.5;
    while t > 0.0 {
        let d = field(center + out * t);
        if d < 0.0005 {
            break;
        }
        t -= d.max(0.0005) * 0.6;
    }
    center + out * t
}

fn normal(field: &impl Fn(Vec3) -> f32, p: Vec3) -> Vec3 {
    let large = |p: Vec3| field(p / FINE) * FINE;
    gradient(&large, p * FINE)
}

/// Flat band laid on a surface, with its own thickness.
fn add_band(
    skin: &mut Skin,
    field: &impl Fn(Vec3) -> f32,
    path: &[Vec3],
    width: f32,
    thick: f32,
    bind: impl Fn(Vec3) -> Binding,
) {
    let mut rows = Vec::new();
    let mut length = 0.0;
    for (i, p) in path.iter().enumerate() {
        let ahead = (path[(i + 1).min(path.len() - 1)] - path[i.saturating_sub(1)]).normalize();
        let up = normal(field, *p);
        let side = up.cross(ahead).normalize();
        if i > 0 {
            length += p.distance(path[i - 1]);
        }
        let binding = bind(*p);
        let place = |across: f32, height: f32| *p + side * across * width * 0.5 + up * height;
        // Each edge twice: flat top, straight sides.
        let row = [
            (place(-1.0, -0.004), -side),
            (place(-1.0, thick), -side),
            (place(-1.0, thick), up),
            (place(1.0, thick), up),
            (place(1.0, thick), side),
            (place(1.0, -0.004), side),
        ]
        .map(|(at, normal)| {
            let across = (at - *p).dot(side);
            skin.vertex(at, normal, Vec2::new(length, across), binding)
        });
        rows.push(row);
    }
    for pair in rows.windows(2) {
        for k in [0, 2, 4] {
            let (a, b, c, d) = (pair[0][k], pair[0][k + 1], pair[1][k + 1], pair[1][k]);
            skin.triangles.push([a, c, b]);
            skin.triangles.push([a, d, c]);
        }
    }
    for (row, out) in [(0, 1), (path.len() - 1, path.len() - 2)] {
        let corners = [0, 1, 4, 5].map(|k| skin.positions[rows[row][k] as usize]);
        skin.face(&corners, path[row] - path[out], Vec3::Y, bind(path[row]));
    }
}

fn add_button(skin: &mut Skin, at: Vec3, out: Vec3, radius: f32, binding: Binding) {
    let u = out.any_orthonormal_vector();
    let v = out.cross(u);
    let ring: Vec<_> = (0..10)
        .map(|i| Vec2::from_angle(TAU * i as f32 / 10.0) * radius)
        .map(|r| at + u * r.x + v * r.y)
        .collect();
    let high: Vec<_> = ring.iter().map(|p| *p + out * 0.006).collect();
    for i in 0..10 {
        let j = (i + 1) % 10;
        let aside = (ring[i] + ring[j]) * 0.5 - at;
        skin.face(&[ring[i], ring[j], high[j], high[i]], aside, out, binding);
    }
    skin.face(&high, out, u, binding);
}

/// Half belt, pocket flaps, front placket and cuffs.
fn add_trims(trim: &mut Skin, metal: &mut Skin, rig: &Rig) {
    let outer = |p: Vec3| coat_surface(p);
    let around = |y: f32, turn: f32| {
        let out = Vec3::new(turn.sin(), 0.0, turn.cos());
        meet(&outer, Vec3::new(0.0, y, 0.015), out)
    };
    let steps = |from: f32, to: f32, count: usize| {
        (0..=count).map(move |i| from + (to - from) * i as f32 / count as f32)
    };
    let bind = |p: Vec3| bind_coat(rig, p);
    let belt: Vec<_> = steps(-1.0, 1.0, 22)
        .map(|turn| around(1.04, turn))
        .collect();
    add_band(trim, &outer, &belt, 0.046, 0.008, bind);
    for end in [2, belt.len() - 3] {
        let p = belt[end];
        let up = normal(&outer, p);
        add_button(metal, p + up * 0.007, up, 0.011, bind(p));
    }
    for s in [-1.0f32, 1.0] {
        let flap: Vec<_> = steps(1.35, 2.25, 10)
            .map(|turn| around(0.895 + 0.02 * (turn - 1.8), turn * s))
            .collect();
        add_band(trim, &outer, &flap, 0.062, 0.009, bind);
    }
    let covered = |p: Vec3| outer(p) - 0.010 * smoothstep(1.25, 1.27, p.y);
    let placket: Vec<_> = steps(1.385, 0.80, 26)
        .map(|y| meet(&covered, Vec3::new(0.022, y, 0.0), Vec3::NEG_Z))
        .collect();
    add_band(trim, &covered, &placket, 0.052, 0.008, bind);
    for k in [2, 8, 14, 20] {
        let p = placket[k];
        let up = normal(&outer, p);
        add_button(metal, p + up * 0.007, up, 0.010, bind(p));
    }
    for s in [-1.0f32, 1.0] {
        let [_, elbow, wrist, _] = arm(s);
        let axis = (wrist - elbow).normalize();
        let u = axis.any_orthonormal_vector();
        let v = axis.cross(u);
        let at = wrist - axis * 0.024;
        let loop_: Vec<_> = steps(0.0, TAU, 20)
            .map(|a| meet(&sleeve, at, u * a.cos() + v * a.sin()))
            .collect();
        add_band(trim, &sleeve, &loop_, 0.034, 0.006, bind);
    }
}

/// What trims and strap lie on: not the sleeves, which would be met first.
fn coat_surface(p: Vec3) -> f32 {
    cut(trunk(p), p.y - 1.46, 0.03)
}

/// Over the right shoulder, down to the box.
fn add_strap(skin: &mut Skin, rig: &Rig) {
    let outer = |p: Vec3| {
        let flap = smoothstep(1.18, 1.22, p.y);
        blend(
            coat_surface(p),
            sleeve(p) + 0.6 * smoothstep(0.0, -0.1, p.x),
            0.045,
        ) - 0.010 * flap
    };
    let (high, low) = (Vec3::new(0.105, 1.45, 0.015), Vec3::new(-0.20, 0.96, 0.05));
    let center = high.lerp(low, 0.5);
    let up = (high - low).normalize();
    let path: Vec<_> = (0..=64)
        .map(|i| {
            // From the box, behind the back, over the shoulder, and down the front.
            let angle = PI + 0.10 - (TAU - 0.2) * i as f32 / 64.0;
            meet(&outer, center, up * angle.cos() + Vec3::Z * angle.sin())
        })
        .collect();
    add_band(skin, &outer, &path, 0.036, 0.005, |p| bind_coat(rig, p));
}

pub fn model() -> Model {
    let rig = rig();
    let find = |name: &str| rig.find(name);
    let fall = |_: Vec3| (0, Grain::Fall);
    // Sleeves are drawn around the arm, like any tube.
    let dressed = |p: Vec3| {
        let side = if p.x < 0.0 { "l" } else { "r" };
        let leader = rig.leader(p);
        for (region, name) in [(1, "arm"), (2, "forearm")] {
            let bone = rig.find(&format!("{name}_{side}"));
            if leader == bone && p.y > 0.8 {
                let bone = &rig.bones[bone];
                let axis = (bone.end - bone.at).normalize();
                let region = if p.x < 0.0 { region } else { region + 2 };
                return (region, Grain::Around(bone.at, axis, 0.065));
            }
        }
        (0, Grain::Fall)
    };
    let upright = |x: f32, radius: f32| {
        move |p: Vec3| {
            let (region, x) = if p.x < 0.0 { (1, -x) } else { (2, x) };
            (
                region,
                Grain::Around(Vec3::new(x, 0.0, 0.0), Vec3::Y, radius),
            )
        }
    };
    let coated = |p: Vec3| bind_coat(&rig, p);
    let legs = |p: Vec3| bind_leg(&rig, p);

    let mut skins = Vec::new();
    let mut part = |name: &'static str, build: &dyn Fn(&mut Skin)| {
        let mut skin = Skin::new(name);
        build(&mut skin);
        skins.push(skin);
    };
    part("oilskin:coat", &|skin| {
        let bounds = mirrored(0.52, (0.46, -0.30), (1.50, 0.32));
        add(skin, &coat, bounds, 0.0185, coated, dressed);
    });
    part("oilskin:yoke", &|skin| {
        let bounds = mirrored(0.27, (1.17, -0.19), (1.49, 0.21));
        add(skin, &yoke, bounds, 0.0138, coated, fall);
    });
    part("oilskin:hood", &|skin| {
        let bounds = mirrored(0.18, (1.37, -0.18), (1.79, 0.23));
        add(skin, &hood, bounds, 0.0138, |p| bind_hood(&rig, p), fall);
    });
    part("wool:collar", &|skin| {
        let bounds = mirrored(0.13, (1.41, -0.14), (1.58, 0.11));
        let bind = |p: Vec3| {
            let head = smoothstep(1.46, 1.54, p.y);
            lighten(vec![(find("head"), head), (find("neck"), 1.0 - head)])
        };
        add(skin, &collar, bounds, 0.0095, bind, fall);
    });
    part("skin:face", &|skin| {
        let bounds = mirrored(0.10, (1.48, -0.15), (1.72, 0.12));
        add(skin, &face, bounds, 0.0085, |_| rigid(find("head")), fall);
    });
    part("skin:hands", &|skin| {
        let bounds = mirrored(0.52, (0.70, -0.12), (0.99, 0.06));
        let grain = |p: Vec3| {
            let s = if p.x < 0.0 { -1.0 } else { 1.0 };
            let region = if s < 0.0 { 1 } else { 2 };
            (region, Grain::Around(arm(s)[2], palm(s)[0], 0.03))
        };
        add(skin, &hands, bounds, 0.0052, |p| bind_hand(&rig, p), grain);
    });
    part("wool:trousers", &|skin| {
        let bounds = mirrored(0.21, (0.24, -0.15), (1.0, 0.16));
        add(skin, &trousers, bounds, 0.019, legs, upright(0.1, 0.07));
    });
    part("rubber:boots", &|skin| {
        let bounds = mirrored(0.21, (0.0, -0.22), (0.42, 0.13));
        add(skin, &boots, bounds, 0.0155, legs, upright(0.11, 0.06));
    });
    part("rubber:soles", &|skin| {
        let bounds = mirrored(0.20, (-0.02, -0.23), (0.05, 0.13));
        add(skin, &soles, bounds, 0.008, legs, upright(0.11, 0.06));
        let bounds = mirrored(0.21, (0.33, -0.11), (0.42, 0.11));
        add(skin, &rims, bounds, 0.008, legs, upright(0.11, 0.06));
    });
    let mut trim = Skin::new("oilskin:trim");
    let mut metal = Skin::new("metal:buttons");
    add_trims(&mut trim, &mut metal, &rig);
    let mut strap = Skin::new("leather:strap");
    add_strap(&mut strap, &rig);
    let mut case = Skin::new("leather:box");
    let mut lid = Skin::new("leather:lid");
    let held = |_: Vec3| rigid(find("box"));
    let bounds = (BOX - Vec3::splat(0.17), BOX + Vec3::splat(0.17));
    add(
        &mut case,
        &|p| crate_body(p, -0.075, 0.035, 0.0),
        bounds,
        0.01,
        held,
        fall,
    );
    add(
        &mut lid,
        &|p| crate_body(p, 0.028, 0.078, 0.005),
        bounds,
        0.01,
        held,
        fall,
    );
    // Its clasp.
    let out = bevy_math::Quat::from_rotation_y(-0.62) * Vec3::Z;
    add_button(
        &mut metal,
        BOX + out * 0.056 + Vec3::Y * 0.02,
        out,
        0.013,
        held(BOX),
    );
    skins.extend([trim, metal, strap, case, lid]);

    Model {
        name: "angler",
        rig,
        skins,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_model_is_sound() {
        let model = model();
        let (mut low, mut high) = (Vec3::MAX, Vec3::MIN);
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
                low = low.min(*p);
                high = high.max(*p);
            }
        }
        assert!(low.y.abs() < 0.01, "{low}");
        assert!((1.70..1.80).contains(&high.y), "{high}");
    }
}
