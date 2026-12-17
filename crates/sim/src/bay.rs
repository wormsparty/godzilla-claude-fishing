//! The place: ground, quays, pier, breakwater, buildings. Fixed, identical in every game.
//!
//! The sea is at y = 0, the open sea towards -Z, the town towards +Z. Rendering draws this very
//! description, so that what is seen is what is walked on.

use bevy_ecs::prelude::Resource;
use bevy_math::{Vec2, Vec3, ops};
use std::f32::consts::TAU;

use crate::{SimRng, riposte::WINCHES};

/// Where the creature will rise, far behind the lighthouse seen from the pier.
pub const DEEP: Vec3 = Vec3::new(40.0, 0.0, -470.0);
/// Height of the town's streets and of the quay.
pub const STREET: f32 = 2.0;
/// Deepest ground one can wade on.
pub const WADING: f32 = -0.6;

const BAY_RADIUS: f32 = 135.0;
const COAST: f32 = -100.0;
const PIER: (Vec2, Vec2) = (Vec2::new(-111.0, 112.0), Vec2::new(-80.0, 52.0));
const PIER_TOP: f32 = 1.5;
const BREAKWATER_TOP: f32 = 2.6;
const BREAKWATER: [Vec2; 5] = [
    Vec2::new(140.0, -76.0),
    Vec2::new(112.0, -128.0),
    Vec2::new(86.0, -170.0),
    Vec2::new(56.0, -204.0),
    Vec2::new(22.0, -226.0),
];
pub(crate) const LIGHTHOUSE: Vec2 = BREAKWATER[4];
/// Level areas: centre, half size.
pub(crate) const TOWN: (Vec2, Vec2) = (Vec2::new(18.0, 220.0), Vec2::new(92.0, 84.0));
pub(crate) const DEPOT: (Vec2, Vec2) = (Vec2::new(132.0, 108.0), Vec2::new(20.0, 22.0));
pub const TANKS: [Vec2; 3] = [
    Vec2::new(124.0, 98.0),
    Vec2::new(140.0, 98.0),
    Vec2::new(132.0, 113.0),
];
/// Side of the lighthouse where a boat can land: sheltered by the breakwater.
pub const LANDING: Vec2 = Vec2::new(-0.342_02, 0.939_69);
/// Limits of the walkable land and of the navigable sea.
const LAND_LIMIT: (Vec2, Vec2) = (Vec2::new(-330.0, -260.0), Vec2::new(330.0, 360.0));
pub(crate) const SEA_LIMIT: (Vec2, Vec2) = (Vec2::new(-360.0, -560.0), Vec2::new(360.0, 200.0));

/// What a [`Solid`] is, for those who draw it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SolidKind {
    Pier,
    Quay,
    Pavement,
    Breakwater,
    Stairs,
    LighthouseBase,
    Lighthouse,
    Building {
        floors: u32,
    },
    Shed,
    Tank,
    Crate,
    Bench,
    /// Foot of a harpoon winch.
    Winch,
    Tree,
    Rock {
        seed: u64,
    },
    /// Piece of a fallen building.
    Debris {
        seed: u64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Footprint {
    /// Half sizes along local x and z.
    Box(Vec2),
    Disc(f32),
}

/// Something one can stand on or bump into: a footprint extruded from `bottom` to `top`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Solid {
    pub kind: SolidKind,
    pub footprint: Footprint,
    pub center: Vec2,
    /// Rotation around +Y, in radians.
    pub yaw: f32,
    pub bottom: f32,
    pub top: f32,
}

impl Solid {
    fn to_local(self, at: Vec2) -> Vec2 {
        let (sin, cos) = ops::sin_cos(self.yaw);
        let d = at - self.center;
        Vec2::new(d.x * cos - d.y * sin, d.x * sin + d.y * cos)
    }

    fn turn(self, v: Vec2) -> Vec2 {
        let (sin, cos) = ops::sin_cos(self.yaw);
        Vec2::new(v.x * cos + v.y * sin, -v.x * sin + v.y * cos)
    }

    pub fn contains(&self, at: Vec2) -> bool {
        match self.footprint {
            Footprint::Box(half) => {
                let local = self.to_local(at).abs();
                local.x <= half.x && local.y <= half.y
            }
            Footprint::Disc(radius) => (at - self.center).length_squared() <= radius * radius,
        }
    }

    /// Shortest move that takes a disc out of the footprint, if they overlap.
    pub fn push_out(&self, at: Vec2, radius: f32) -> Option<Vec2> {
        match self.footprint {
            Footprint::Disc(own) => {
                let d = at - self.center;
                let gap = own + radius - d.length();
                (gap > 0.0).then(|| d.normalize_or(Vec2::X) * gap)
            }
            Footprint::Box(half) => {
                let local = self.to_local(at);
                let nearest = local.clamp(-half, half);
                let d = local - nearest;
                let push = if d != Vec2::ZERO {
                    let distance = d.length();
                    if distance >= radius {
                        return None;
                    }
                    d / distance * (radius - distance)
                } else {
                    let gap = half - local.abs();
                    if gap.x < gap.y {
                        Vec2::new((gap.x + radius) * 1f32.copysign(local.x), 0.0)
                    } else {
                        Vec2::new(0.0, (gap.y + radius) * 1f32.copysign(local.y))
                    }
                };
                Some(self.turn(push))
            }
        }
    }
}

#[derive(Resource, Clone, Debug)]
pub struct Bay {
    pub solids: Vec<Solid>,
    pub comforts: Comforts,
    /// Feet of the harpoon winches, and the heading each was built for.
    pub winches: [(Vec3, f32); WINCHES],
}

/// What makes waiting pleasant, at the end of the pier.
#[derive(Clone, Copy, Debug, Default)]
pub struct Comforts {
    /// Feet of those seated on the bench.
    pub seats: [Vec3; 2],
    /// Heading of the bench.
    pub yaw: f32,
    pub radio: Vec3,
    pub coffee: Vec3,
}

impl Default for Bay {
    fn default() -> Self {
        Self::new()
    }
}

impl Bay {
    pub fn new() -> Self {
        let mut bay = Self {
            solids: Vec::new(),
            comforts: Comforts::default(),
            winches: Default::default(),
        };
        bay.build_shore();
        bay.build_town();
        bay.build_port();
        bay.scatter();
        // Last: what is drawn depends on the rank of each solid.
        bay.arm();
        bay
    }

    fn slab(&mut self, kind: SolidKind, min: Vec2, max: Vec2, bottom: f32, top: f32) {
        self.solids.push(Solid {
            kind,
            footprint: Footprint::Box((max - min) / 2.0),
            center: (min + max) / 2.0,
            yaw: 0.0,
            bottom,
            top,
        });
    }

    fn disc(&mut self, kind: SolidKind, center: Vec2, radius: f32, bottom: f32, top: f32) {
        self.solids.push(Solid {
            kind,
            footprint: Footprint::Disc(radius),
            center,
            yaw: 0.0,
            bottom,
            top,
        });
    }

    /// Straight deck from `a` to `b`: local z runs along it.
    fn span(&mut self, kind: SolidKind, (a, b): (Vec2, Vec2), width: f32, bottom: f32, top: f32) {
        let d = b - a;
        self.solids.push(Solid {
            kind,
            footprint: Footprint::Box(Vec2::new(width, d.length()) / 2.0),
            center: (a + b) / 2.0,
            yaw: ops::atan2(d.x, d.y),
            bottom,
            top,
        });
    }

    fn build_shore(&mut self) {
        self.span(SolidKind::Pier, PIER, 3.0, -9.0, PIER_TOP);
        let along = (PIER.1 - PIER.0).normalize();
        // Wider head, where one fishes.
        self.span(
            SolidKind::Pier,
            (PIER.1, PIER.1 + along * 5.0),
            8.0,
            -9.0,
            PIER_TOP,
        );

        self.furnish(along);

        for pair in BREAKWATER.windows(2) {
            self.span(
                SolidKind::Breakwater,
                (pair[0], pair[1]),
                5.0,
                -16.0,
                BREAKWATER_TOP,
            );
        }
        for corner in &BREAKWATER[1..4] {
            self.disc(SolidKind::Breakwater, *corner, 2.5, -16.0, BREAKWATER_TOP);
        }
        // Steps from the shore up to the breakwater.
        let back = (BREAKWATER[0] - BREAKWATER[1]).normalize();
        for i in 0..4 {
            let near = BREAKWATER[0] + back * (i as f32 * 0.9);
            self.span(
                SolidKind::Stairs,
                (near, near + back * 0.9),
                3.6,
                -4.0,
                BREAKWATER_TOP - 0.35 * (i + 1) as f32,
            );
        }
        let end = BREAKWATER[4];
        self.disc(
            SolidKind::LighthouseBase,
            end,
            9.0,
            -16.0,
            BREAKWATER_TOP + 0.3,
        );
        self.disc(SolidKind::Lighthouse, end, 3.4, 0.0, BREAKWATER_TOP + 30.3);
        // Landing stage towards the bay, and its steps.
        let out = LANDING;
        for (from, to, top) in [(6.0, 10.4, 2.45), (10.4, 11.2, 2.0), (11.2, 12.0, 1.55)] {
            let line = (end + out * from, end + out * to);
            self.span(SolidKind::Stairs, line, 3.4, -4.0, top);
        }
        let line = (end + out * 12.0, end + out * 16.0);
        self.span(SolidKind::Stairs, line, 6.0, -6.0, 1.15);
    }

    /// Bench facing the sea, a crate on each side: radio on the right, coffee on the left.
    fn furnish(&mut self, along: Vec2) {
        let side = Vec2::new(-along.y, along.x);
        let yaw = ops::atan2(-along.x, -along.y);
        let at = |x: f32, z: f32| PIER.1 + along * z + side * x;
        let mut stand = |kind, center, half: Vec2, height: f32| {
            self.solids.push(Solid {
                kind,
                footprint: Footprint::Box(half),
                center,
                yaw,
                bottom: PIER_TOP,
                top: PIER_TOP + height,
            });
        };
        // Just too high to be climbed.
        stand(SolidKind::Bench, at(-1.4, 3.0), Vec2::new(0.8, 0.2), 0.52);
        stand(SolidKind::Crate, at(-0.15, 3.0), Vec2::new(0.3, 0.24), 0.56);
        stand(SolidKind::Crate, at(-2.6, 3.0), Vec2::new(0.24, 0.24), 0.54);
        let above = |x: f32, height: f32| {
            let flat = at(x, 3.0);
            Vec3::new(flat.x, PIER_TOP + height, flat.y)
        };
        self.comforts = Comforts {
            seats: [above(-1.75, 0.0), above(-1.05, 0.0)],
            yaw,
            radio: above(-0.15, 0.56),
            coffee: above(-2.6, 0.54),
        };
    }

    fn build_town(&mut self) {
        self.slab(
            SolidKind::Quay,
            Vec2::new(-74.0, 116.0),
            Vec2::new(110.0, 141.0),
            -9.0,
            STREET,
        );
        let mut random = SimRng::new(5);
        for row in 0..4 {
            for column in 0..5 {
                // An empty plot: the square, facing the quay.
                if (row, column) == (0, 2) {
                    continue;
                }
                let center = Vec2::new(
                    18.0 + 35.0 * (column as f32 - 2.0),
                    170.0 + 33.0 * row as f32,
                );
                let half = Vec2::new(random.range(8.5, 10.5), random.range(7.0, 8.5));
                let low = [3.0, 5.0, 7.0, 8.0][row];
                let floors = random.range(low, low * 2.0) as u32;
                self.slab(
                    SolidKind::Pavement,
                    center - half - 2.6,
                    center + half + 2.6,
                    0.0,
                    STREET + 0.16,
                );
                self.slab(
                    SolidKind::Building { floors },
                    center - half,
                    center + half,
                    0.0,
                    STREET + 0.16 + floors as f32 * 3.3,
                );
            }
        }
    }

    fn build_port(&mut self) {
        for x in [52.0, 80.0] {
            self.slab(
                SolidKind::Shed,
                Vec2::new(x - 11.0, 129.0),
                Vec2::new(x + 11.0, 140.0),
                0.0,
                STREET + 5.5,
            );
        }
        for at in TANKS {
            self.disc(SolidKind::Tank, at, 6.0, 0.0, self.terrain(at) + 9.0);
        }
        let mut random = SimRng::new(9);
        for (x, z) in [
            (36.0, 124.5),
            (38.6, 125.2),
            (34.2, 127.4),
            (99.0, 125.0),
            (101.6, 127.0),
            (98.4, 128.6),
            (-18.0, 137.0),
            (-15.4, 137.6),
        ] {
            let half = random.range(0.75, 1.1);
            self.solids.push(Solid {
                kind: SolidKind::Crate,
                footprint: Footprint::Box(Vec2::splat(half)),
                center: Vec2::new(x, z),
                yaw: random.range(-0.3, 0.3),
                bottom: 0.0,
                top: STREET + half * 2.0,
            });
        }
    }

    /// Three winches that once hauled whalers and wrecks: lighthouse, breakwater, quay.
    fn arm(&mut self) {
        let out = LANDING.rotate(Vec2::from_angle(0.75));
        let along = (BREAKWATER[1] - BREAKWATER[0]).normalize();
        let inside = Vec2::new(along.y, -along.x);
        self.winches = [
            (LIGHTHOUSE + out * 7.1, BREAKWATER_TOP + 0.3, out),
            (
                BREAKWATER[0] + along * 22.0 + inside * 1.55,
                BREAKWATER_TOP,
                inside,
            ),
            (Vec2::new(103.0, 118.6), STREET, Vec2::new(-0.5, -0.86)),
        ]
        .map(|(at, floor, out)| {
            self.disc(SolidKind::Winch, at, 0.55, floor, floor + 1.1);
            (Vec3::new(at.x, floor, at.y), ops::atan2(-out.x, -out.y))
        });
    }

    /// Trees on the slopes, rocks at the water's edge.
    fn scatter(&mut self) {
        let mut random = SimRng::new(21);
        let mut trees = 0;
        while trees < 150 {
            let at = Vec2::new(random.range(-300.0, 300.0), random.range(-90.0, 340.0));
            let height = random.range(5.0, 10.0);
            let free = inland(at) > 26.0
                && box_distance(at, TOWN) > 14.0
                && box_distance(at, DEPOT) > 8.0
                && self
                    .solids
                    .iter()
                    .all(|solid| solid.push_out(at, 3.0).is_none());
            if !free {
                continue;
            }
            let ground = self.terrain(at);
            self.disc(SolidKind::Tree, at, 0.35, ground - 1.0, ground + height);
            trees += 1;
        }
        for (x, z, radius, height) in [
            (-112.0, -104.0, 9.0, 9.0),
            (-97.0, -116.0, 6.0, 5.0),
            (-128.0, -116.0, 7.0, 12.0),
            (-146.0, 8.0, 4.0, 3.5),
            (126.0, -42.0, 4.5, 4.0),
            (160.0, -112.0, 8.0, 8.0),
            (-60.0, -140.0, 5.0, 3.5),
        ] {
            let at = Vec2::new(x, z);
            let ground = self.terrain(at);
            self.disc(
                SolidKind::Rock {
                    seed: random.next_u64(),
                },
                at,
                radius,
                ground - 1.0,
                ground.max(0.0) + height,
            );
        }
    }

    /// Height of the natural ground, also under water.
    pub fn terrain(&self, at: Vec2) -> f32 {
        terrain(at)
    }

    /// Highest surface a foot at height `feet` can step on at this point.
    pub fn ground(&self, at: Vec2, feet: f32, step: f32) -> f32 {
        self.solids
            .iter()
            .filter(|solid| solid.top <= feet + step && solid.contains(at))
            .map(|solid| solid.top)
            .fold(terrain(at), f32::max)
    }

    /// Water deep enough for a fish, with nothing built on it.
    pub fn is_water(&self, at: Vec2, level: f32) -> bool {
        terrain(at) < level - 0.35
            && !self
                .solids
                .iter()
                .any(|solid| solid.top > level - 0.2 && solid.bottom < level && solid.contains(at))
    }

    /// Moves a disc out of everything standing between these two heights.
    pub(crate) fn push_out(&self, mut at: Vec2, radius: f32, low: f32, high: f32) -> Vec2 {
        for _ in 0..3 {
            let mut free = true;
            for solid in &self.solids {
                if solid.top > low
                    && solid.bottom < high
                    && let Some(push) = solid.push_out(at, radius)
                {
                    at += push;
                    free = false;
                }
            }
            if free {
                break;
            }
        }
        at
    }

    /// Inside a wall or under the ground.
    pub fn is_solid(&self, at: Vec3) -> bool {
        let flat = Vec2::new(at.x, at.z);
        at.y < terrain(flat)
            || self
                .solids
                .iter()
                .any(|solid| at.y > solid.bottom && at.y < solid.top && solid.contains(flat))
    }

    pub(crate) fn inside_land(at: Vec2) -> Vec2 {
        at.clamp(LAND_LIMIT.0, LAND_LIMIT.1)
    }

    /// Start of a player: on the pier, looking at the sea.
    pub(crate) fn player_start(&self, index: u8) -> (Vec3, f32) {
        let along = (PIER.1 - PIER.0).normalize();
        let at = PIER.0 + along * (24.0 + 1.5 * f32::from(index));
        (
            Vec3::new(at.x, PIER_TOP, at.y),
            ops::atan2(-along.x, -along.y),
        )
    }

    /// Start of a player in the last acts: at the foot of the lighthouse.
    pub(crate) fn lighthouse_start(&self, index: u8) -> (Vec3, f32) {
        let at = LIGHTHOUSE + LANDING.rotate(Vec2::from_angle(-0.5 - 0.2 * f32::from(index))) * 6.5;
        (
            Vec3::new(at.x, BREAKWATER_TOP + 0.3, at.y),
            ops::atan2(-LANDING.x, -LANDING.y),
        )
    }

    /// Start of a player in the last act: beside the winch of the quay.
    pub(crate) fn quay_start(&self, index: u8) -> (Vec3, f32) {
        let (at, _) = self.winches[WINCHES - 1];
        (at + Vec3::new(1.5 + 1.2 * f32::from(index), 0.0, 1.6), -2.2)
    }

    /// The boat is moored along the pier, bow towards the sea.
    pub(crate) fn boat_start(&self) -> (Vec2, f32) {
        let along = (PIER.1 - PIER.0).normalize();
        let side = Vec2::new(-along.y, along.x);
        (
            PIER.0 + along * 52.0 + side * 3.1,
            ops::atan2(-along.x, -along.y),
        )
    }
}

/// Distance to the coast in metres, positive on land.
pub fn inland(at: Vec2) -> f32 {
    let wobble = (noise(at / 46.0) - 0.5) * 16.0 + (noise(at / 17.0 + 9.0) - 0.5) * 4.0;
    let bay = at.length() - BAY_RADIUS;
    let sea = at.y - COAST;
    // Smooth union of the bay and the sea: rounded headlands.
    let k = 30.0;
    let h = (k - (bay - sea).abs()).max(0.0) / k;
    let shore = bay.min(sea) - h * h * k * 0.25 + wobble;
    // The land ends behind the hills.
    shore.min(400.0 - at.x.abs()).min(560.0 - at.y)
}

fn terrain(at: Vec2) -> f32 {
    let d = inland(at);
    if d <= 0.0 {
        return (d * 0.11).max(-14.0);
    }
    let beach = if d < 22.0 {
        d * 0.08
    } else {
        1.76 + (d - 22.0) * 0.012
    };
    let town = box_distance(at, TOWN).min(box_distance(at, DEPOT));
    let rolling = 0.45 + noise(at / 75.0 + 3.0) * 0.8 + noise(at / 28.0) * 0.18;
    let hills = 42.0 * rolling * smoothstep(40.0, 190.0, d) * smoothstep(8.0, 130.0, town);
    // Steep ridges close the horizon.
    let ridge = smoothstep(285.0, 335.0, at.x.abs()).max(smoothstep(318.0, 366.0, at.y))
        * 46.0
        * smoothstep(30.0, 90.0, d);
    let natural = beach + hills + ridge;
    let level = 1.0 - smoothstep(0.0, 18.0, town);
    natural + (STREET - 0.06 - natural) * level
}

/// Distance outside of a level area.
fn box_distance(at: Vec2, (center, half): (Vec2, Vec2)) -> f32 {
    ((at - center).abs() - half).max(Vec2::ZERO).length()
}

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Value noise, 0 to 1.
fn noise(p: Vec2) -> f32 {
    let cell = p.floor();
    let f = p - cell;
    let u = f * f * (Vec2::splat(3.0) - 2.0 * f);
    let corner = |x: i32, y: i32| {
        let mut h = (cell.x as i32 + x).wrapping_mul(0x27D4_EB2D) as u32
            ^ ((cell.y as i32 + y).wrapping_mul(0x1656_67B1) as u32).rotate_left(15);
        h = (h ^ (h >> 15)).wrapping_mul(0x85EB_CA77);
        h = (h ^ (h >> 13)).wrapping_mul(0xC2B2_AE3D);
        (h >> 16) as f32 / 65535.0
    };
    let low = corner(0, 0) + (corner(1, 0) - corner(0, 0)) * u.x;
    let high = corner(0, 1) + (corner(1, 1) - corner(0, 1)) * u.x;
    low + (high - low) * u.y
}

/// Points on a circle, for searches around a place.
pub(crate) fn around(center: Vec2, radius: f32, count: u32) -> impl Iterator<Item = Vec2> {
    (0..count).map(move |i| {
        let (sin, cos) = ops::sin_cos(TAU * i as f32 / count as f32);
        center + Vec2::new(cos, sin) * radius
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_out_frees_the_disc() {
        let solid = Solid {
            kind: SolidKind::Crate,
            footprint: Footprint::Box(Vec2::new(3.0, 1.0)),
            center: Vec2::new(10.0, -4.0),
            yaw: 0.7,
            bottom: 0.0,
            top: 1.0,
        };
        for at in around(solid.center, 1.2, 24).chain([solid.center]) {
            let push = solid.push_out(at, 0.5).unwrap();
            assert!(!solid.contains(at + push));
            assert!(
                solid
                    .push_out(at + push, 0.499)
                    .is_none_or(|p| p.length() < 0.01)
            );
        }
        assert!(
            solid
                .push_out(solid.center + Vec2::new(9.0, 0.0), 0.5)
                .is_none()
        );
    }

    #[test]
    fn the_sea_is_where_boats_start_and_the_creature_rises() {
        let bay = Bay::new();
        assert!(bay.terrain(bay.boat_start().0) < -2.0);
        assert_eq!(bay.terrain(Vec2::new(DEEP.x, DEEP.z)), -14.0);
        let (player, _) = bay.player_start(0);
        assert_eq!(
            bay.ground(Vec2::new(player.x, player.z), player.y, 0.5),
            player.y
        );
    }
}
