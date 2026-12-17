//! Simulated player of the last two acts: from winch to winch, then away along the breakwater.

use bevy_math::{Vec2, Vec3};
use sim::{Act, Bay, Buttons, Cable, Offer, PlayerCommand, Sim, SimConfig, TICK_RATE};

use super::{flat, survivor::Survivor, towards};

const FROM_LIGHTHOUSE: [Vec2; 5] = [
    Vec2::new(24.0, -217.0),
    Vec2::new(36.0, -216.0),
    Vec2::new(56.0, -204.0),
    Vec2::new(86.0, -170.0),
    Vec2::new(112.0, -128.0),
];
const TO_QUAY: [Vec2; 5] = [
    Vec2::new(140.0, -76.0),
    Vec2::new(144.5, -67.5),
    Vec2::new(150.0, 40.0),
    Vec2::new(149.0, 124.0),
    Vec2::new(112.0, 123.0),
];
pub const AWAY: [Vec2; 7] = [
    Vec2::new(112.0, 123.0),
    Vec2::new(149.0, 124.0),
    Vec2::new(150.0, 40.0),
    Vec2::new(144.5, -67.5),
    Vec2::new(140.0, -76.0),
    Vec2::new(112.0, -128.0),
    Vec2::new(86.0, -170.0),
];

#[derive(Clone, Copy, PartialEq)]
pub enum Hand {
    /// Gives line when it pulls.
    Wise,
    /// Never lets go.
    Brutal,
}

pub struct Gunner {
    hand: Hand,
    walker: Survivor,
    /// Winch the way leads to.
    aim: Option<usize>,
    bay: Bay,
    /// Stops on the breakwater, once it is over.
    pub rests: bool,
}

impl Gunner {
    pub fn new(hand: Hand) -> Self {
        Self {
            hand,
            walker: Survivor::new(&AWAY, true),
            aim: None,
            bay: Bay::new(),
            rests: true,
        }
    }

    pub fn command(&mut self, sim: &mut Sim, config: &SimConfig) -> PlayerCommand {
        let now = sim.snapshot();
        let player = now.players[0];
        let next = now.riposte.next();
        if now.act.act == Act::Exit || next.is_none() {
            if self.aim.is_some() || self.walker.way.len() != AWAY.len() {
                self.walker = Survivor::new(&AWAY, true);
                self.aim = None;
            }
            if self.rests && flat(player.position).distance(AWAY[6]) < 4.0 {
                return PlayerCommand::default();
            }
            return self.walker.command(sim, config);
        }
        let index = next.unwrap();
        let (foot, _) = self.bay.winches[index];
        if self.aim != Some(index) {
            self.aim = Some(index);
            let mut way = match index {
                0 => vec![],
                1 => FROM_LIGHTHOUSE.to_vec(),
                _ => TO_QUAY.to_vec(),
            };
            way.push(flat(foot));
            self.walker = Survivor::new(&way, true);
        }
        // A line of fire through the winch: one steps aside in time, and comes back.
        let at = flat(player.position);
        let burning = now.creature.as_ref().and_then(|creature| {
            creature.rakes.iter().find_map(|rake| {
                let d = rake.to - rake.from;
                let t = ((at - rake.from).dot(d) / d.length_squared()).clamp(0.0, 1.0);
                let left = (rake.start_tick as f32 - now.tick as f32) / TICK_RATE as f32;
                let close = at.distance(rake.from + d * t) < config.havoc.rake_radius + 2.0;
                (left < 1.8 && now.tick < rake.end_tick && close)
                    .then_some((rake.from, d.normalize()))
            })
        });
        if let Some((from, line)) = burning
            && (player.post.is_some() || player.position.distance(foot) < 8.0)
        {
            // Away from it, where one can stand all along.
            let dry = |way: Vec2| {
                (1..=6).all(|step| {
                    let to = at + way * step as f32;
                    let ground = self.bay.ground(to, player.position.y, 0.5);
                    (ground - player.position.y).abs() < 0.6
                })
            };
            let way = (0..24)
                .map(|i| Vec2::from_angle(i as f32 * std::f32::consts::TAU / 24.0))
                .filter(|way| dry(*way))
                .max_by(|a, b| {
                    let far = |way: &Vec2| (at + *way * 5.0 - from).dot(line.perp()).abs();
                    far(a).total_cmp(&far(b))
                })
                .unwrap_or(line.perp());
            let mut command = towards(player.position, at + way * 5.0);
            command.buttons.set(Buttons::RUN, true);
            // Lets go of the handles first: keys already held do not count.
            return command;
        }
        let Some(_) = player.post else {
            let close = player.position.distance(foot) < 2.4;
            if close {
                let mut command = PlayerCommand::default();
                let ready = matches!(player.offer, Some(Offer::Winch(_)));
                (command.buttons).set(Buttons::INTERACT, ready && now.tick.is_multiple_of(2));
                return command;
            }
            return self.walker.command(sim, config);
        };
        let creature = now.creature.as_ref().unwrap();
        let d = creature.trunk() - (foot + Vec3::Y * sim::riposte::BARREL.0);
        let mut command = towards(foot, flat(creature.trunk()));
        command.movement = Vec2::ZERO;
        command.pitch = f32::atan2(d.y, flat(d).length());
        let winch = now.riposte.winches[index];
        let primary = match winch.cable {
            Cable::Idle => {
                let aimed = winch.direction().dot(d.normalize()) > 0.998;
                aimed && d.length() < config.riposte.range - 30.0 && now.tick.is_multiple_of(2)
            }
            Cable::Hooked { pulling, .. } => self.hand == Hand::Brutal || !pulling,
            _ => false,
        };
        command.buttons.set(Buttons::PRIMARY, primary);
        command
    }
}
