//! Simulated players who flee to the lighthouse: they read the warnings, as a player would.

use bevy_math::{Vec2, Vec3};
use sim::{Bay, Buttons, Phase, PlayerCommand, Sim, SimConfig, Snapshot, TICK_RATE};

use super::flat;

/// Steps between two places, on foot from the pier to the lighthouse.
#[allow(dead_code)]
pub const ON_FOOT: [Vec2; 14] = [
    Vec2::new(-112.0, 115.0),
    Vec2::new(-68.0, 136.0),
    Vec2::new(-34.0, 150.0),
    Vec2::new(0.0, 152.0),
    Vec2::new(35.5, 153.0),
    Vec2::new(70.0, 150.0),
    Vec2::new(106.0, 144.0),
    Vec2::new(147.0, 120.0),
    Vec2::new(150.0, 40.0),
    Vec2::new(144.5, -67.5),
    Vec2::new(112.0, -128.0),
    Vec2::new(86.0, -170.0),
    Vec2::new(56.0, -204.0),
    Vec2::new(27.0, -222.0),
];
pub const BY_BOAT: [Vec2; 4] = [
    Vec2::new(-55.0, 20.0),
    Vec2::new(30.0, -60.0),
    Vec2::new(45.0, -150.0),
    Vec2::new(14.0, -206.0),
];

/// Through the streets rather than along the quay.
#[allow(dead_code)]
pub const THROUGH_TOWN: [Vec2; 17] = [
    Vec2::new(-112.0, 115.0),
    Vec2::new(-68.0, 136.0),
    Vec2::new(-34.5, 153.0),
    Vec2::new(-34.5, 186.5),
    Vec2::new(0.5, 186.5),
    Vec2::new(35.5, 186.5),
    Vec2::new(35.5, 219.5),
    Vec2::new(70.5, 219.5),
    Vec2::new(70.5, 153.0),
    Vec2::new(106.0, 144.0),
    Vec2::new(147.0, 120.0),
    Vec2::new(150.0, 40.0),
    Vec2::new(144.5, -67.5),
    Vec2::new(112.0, -128.0),
    Vec2::new(86.0, -170.0),
    Vec2::new(56.0, -204.0),
    Vec2::new(27.0, -222.0),
];

pub struct Survivor {
    pub way: Vec<Vec2>,
    pub next: usize,
    /// Looks at what is about to happen.
    pub careful: bool,
    /// Fallen beside the breakwater.
    beside: bool,
    stuck: (Vec2, u32),
    bay: Bay,
}

impl Survivor {
    pub fn new(way: &[Vec2], careful: bool) -> Self {
        Self {
            way: way.to_vec(),
            next: 0,
            careful,
            stuck: (Vec2::ZERO, 0),
            beside: false,
            bay: Bay::new(),
        }
    }

    pub fn command(&mut self, sim: &mut Sim, config: &SimConfig) -> PlayerCommand {
        let now = sim.snapshot();
        let player = now.players[0];
        let at = flat(player.position);
        let reach = if player.aboard.is_some() { 14.0 } else { 3.0 };
        while self.next + 1 < self.way.len() && at.distance(self.way[self.next]) < reach {
            self.next += 1;
        }
        // Fallen beside the breakwater: back to its steps.
        let steps = Vec2::new(144.5, -67.5);
        let beside = player.position.y < 2.0 && at.x > 60.0 && at.y < -77.0;
        self.beside = (self.beside || beside) && at.distance(steps) > 3.0;
        let place = if self.beside && player.aboard.is_none() {
            steps
        } else {
            self.way[self.next]
        };
        let goal = (place - at).normalize_or(Vec2::X);
        if player.aboard.is_some() {
            return self.sail(&now, config, goal);
        }
        // Sent back: the way starts again from there.
        if player.downed.is_some() {
            let distance = |i: &usize| (self.way[*i].distance(at) * 10.0) as i32;
            let closest = (0..self.way.len()).min_by_key(distance).unwrap();
            self.next = self.next.min(closest);
        }
        if at.distance(self.stuck.0) > 1.0 {
            self.stuck = (at, 0);
        }
        self.stuck.1 += 1;
        // Stops before a wave, and holds on.
        let wave = now.sea.shocks.iter().any(|shock| {
            let age = (now.tick - shock.start_tick) as f32 / TICK_RATE as f32;
            let gap = (at.distance(shock.origin) - age * shock.speed).clamp(-16.0, 60.0);
            let height = shock.amplitude / (1.0 + at.distance(shock.origin) / 250.0);
            height > player.position.y + 0.6 && (-15.0..32.0).contains(&gap)
        });
        if self.careful && wave && self.bay.terrain(at) < 1.9 {
            self.stuck.1 = 0;
            return PlayerCommand::default();
        }
        let bay = &self.bay;
        let best = (0..24)
            .map(|i| {
                let way = Vec2::from_angle(i as f32 * std::f32::consts::TAU / 24.0).rotate(goal);
                let mut cost = 1.0 - way.dot(goal);
                // Around what blocks the way.
                if self.stuck.1 > 40 {
                    cost = (1.0 - way.dot(goal.perp())) * 0.5;
                }
                if self.careful {
                    cost += threat(bay, &now, config, at, way * config.player.run_speed);
                }
                (cost, way)
            })
            .chain([(
                0.9 + if self.careful {
                    threat(bay, &now, config, at, Vec2::ZERO)
                } else {
                    1.0
                },
                Vec2::ZERO,
            )])
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap()
            .1;
        let mut command = PlayerCommand {
            movement: if best == Vec2::ZERO {
                Vec2::ZERO
            } else {
                Vec2::Y
            },
            yaw: f32::atan2(-best.x, -best.y),
            ..Default::default()
        };
        command.buttons.set(Buttons::RUN, true);
        command
    }

    /// Faces the waves, then goes on.
    fn sail(&self, now: &Snapshot, config: &SimConfig, goal: Vec2) -> PlayerCommand {
        let boat = now.boats[0];
        let at = flat(boat.position);
        let bow = flat(boat.rotation * Vec3::NEG_Z).normalize_or(Vec2::NEG_Y);
        let mut aim = goal;
        if self.careful {
            for shock in &now.sea.shocks {
                let radius = (now.tick - shock.start_tick) as f32 / TICK_RATE as f32 * shock.speed;
                let d = at - shock.origin;
                let gap = d.length() - radius;
                if shock.amplitude > 4.0 && (-8.0..75.0).contains(&gap) {
                    aim = -d.normalize_or(Vec2::Y);
                }
            }
        }
        if self.careful && aim == goal {
            let speed = flat(boat.velocity).length().max(4.0);
            let cost = |way: Vec2| {
                let turned = bow.lerp(way, 0.6).normalize_or(way);
                1.0 - way.dot(goal) + threat(&self.bay, now, config, at, turned * speed)
            };
            aim = (-8..=8)
                .map(|i| Vec2::from_angle(i as f32 * 0.2).rotate(goal))
                .min_by(|a, b| cost(*a).total_cmp(&cost(*b)))
                .unwrap();
        }
        let aim = aim.normalize_or(goal);
        let starboard = Vec2::new(-bow.y, bow.x);
        let steer = if aim.dot(bow) < 0.0 {
            1f32.copysign(aim.dot(starboard))
        } else {
            (aim.dot(starboard) * 3.0).clamp(-1.0, 1.0)
        };
        PlayerCommand {
            movement: Vec2::new(steer, 1.0),
            ..Default::default()
        }
    }
}

/// What running that way for three seconds would meet.
fn threat(bay: &Bay, now: &Snapshot, config: &SimConfig, at: Vec2, velocity: Vec2) -> f32 {
    let rules = &config.havoc;
    let seconds = |tick: u64| (tick as f32 - now.tick as f32) / TICK_RATE as f32;
    let mut cost = 0.0;
    let place = |t: f32| at + velocity * t.clamp(0.0, 3.0);
    let rakes = now.creature.as_ref().map(|creature| &creature.rakes);
    for rake in rakes.into_iter().flatten() {
        let (a, b) = (seconds(rake.start_tick), seconds(rake.end_tick));
        for i in 0..=12 {
            let t = i as f32 / 12.0;
            let when = a + (b - a) * t;
            if when < 0.0 {
                continue;
            }
            let gap = place(when).distance(rake.from.lerp(rake.to, t));
            cost += (1.0 - gap / (rules.rake_radius + 3.0)).max(0.0) * 4.0;
        }
    }
    for building in &now.havoc.buildings {
        let since = -seconds(building.since_tick);
        let left = match building.phase {
            Phase::Cracked => rules.crack_seconds - since + rules.fall_seconds * 0.55,
            Phase::Falling => rules.fall_seconds * 0.55 - since,
            _ => continue,
        };
        if left < -0.8 {
            continue;
        }
        let zone = building.zone(&bay.solids[usize::from(building.solid)]);
        if zone.contains(place(left), 2.5) {
            let out = (place(left) - zone.center).length() * 0.02;
            cost += 4.0 - out;
        }
    }
    for chunk in &now.havoc.chunks {
        let left = seconds(chunk.end_tick);
        if left > 0.0 {
            let gap = place(left).distance(flat(chunk.to));
            cost += (1.0 - gap / (chunk.radius + 2.5)).max(0.0) * 5.0;
        }
    }
    cost
}
