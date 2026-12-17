#![allow(dead_code)]

use bevy_math::{Vec2, Vec3};
use sim::{
    Act, Bay, Buttons, Lure, PlayerCommand, Rod, Sim, SimConfig, SimSetup, Snapshot, TICK_SECONDS,
};

/// The shipped configuration, in a calm that never ends.
pub fn setup(players: u8) -> SimSetup {
    let mut setup = shipped(players);
    setup.config.story.calm = (1e7, 1e7);
    setup
}

/// A game with the shipped configuration.
pub fn shipped(players: u8) -> SimSetup {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/config/sim.ron");
    let config: SimConfig = ron::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    SimSetup {
        seed: 42,
        act: Act::Calm,
        players,
        config,
    }
}

pub fn flat(position: Vec3) -> Vec2 {
    Vec2::new(position.x, position.z)
}

/// Looks and walks towards a place.
pub fn towards(from: Vec3, to: Vec2) -> PlayerCommand {
    let d = to - flat(from);
    PlayerCommand {
        movement: Vec2::Y,
        yaw: f32::atan2(-d.x, -d.y),
        ..Default::default()
    }
}

/// How a simulated player fights a fish.
#[derive(Clone, Copy, PartialEq)]
pub enum Style {
    /// Opposes the rod, gives line when it gets tight.
    Careful,
    /// Reels in without looking.
    Brutal,
    /// Hooks, then does nothing.
    Absent,
}

/// Fishes from where it stands, looking towards `heading`.
pub struct Fisher {
    pub heading: f32,
    pub style: Style,
    /// Aims at the closest shoal, or only casts straight ahead.
    pub aims: bool,
    power: f32,
    /// Seconds between the bite and the strike.
    pub reaction: f32,
    since_bite: f32,
}

impl Fisher {
    pub fn new(heading: f32, style: Style) -> Self {
        Self {
            heading,
            style,
            aims: true,
            power: 0.6,
            reaction: 0.3,
            since_bite: 0.0,
        }
    }

    pub fn command(&mut self, sim: &mut Sim) -> PlayerCommand {
        let Snapshot {
            players,
            shoals,
            tick,
            act,
            ..
        } = sim.snapshot();
        let state = &players[0];
        if self.aims && matches!(state.rod, Rod::Idle | Rod::Charging { .. }) {
            let from = flat(state.position);
            let target = shoals
                .iter()
                .filter(|shoal| !shoal.fleeing)
                .map(|shoal| shoal.at - from)
                .filter(|d| (6.0..34.0).contains(&d.length()))
                .min_by(|a, b| a.length().total_cmp(&b.length()));
            if act.act != Act::Calm {
                self.heading = Bay::new().comforts.yaw;
                self.power = 0.6;
            }
            if let Some(d) = target {
                self.heading = f32::atan2(-d.x, -d.y);
                self.power = ((d.length() - 8.5) / 24.0).clamp(0.02, 0.98);
            }
        }
        let mut command = PlayerCommand {
            player: state.id,
            yaw: self.heading,
            ..Default::default()
        };
        let mut biting = false;
        let primary = match state.rod {
            // Lets go first: casting takes a new press.
            Rod::Idle => tick % 2 == 0,
            Rod::Charging { power } => power < self.power,
            Rod::Waiting {
                lure: Lure::Bite { .. },
                ..
            } => {
                biting = true;
                self.since_bite += TICK_SECONDS;
                self.since_bite > self.reaction
            }
            // Nothing here: pulls the line in, to try elsewhere. Later, there is only to wait.
            Rod::Waiting { at, .. } => {
                act.act == Act::Calm && shoals.iter().all(|shoal| shoal.interest(at) == 0.0)
            }
            // Whatever one does.
            Rod::Snagged { .. } => true,
            Rod::Fighting(fight) => {
                let d = fight.at - flat(state.position);
                let bearing = f32::atan2(-d.x, -d.y);
                match self.style {
                    Style::Careful => {
                        command.yaw = bearing - if fight.running { fight.side * 0.6 } else { 0.0 };
                        fight.tension < if fight.running { 0.6 } else { 0.9 }
                    }
                    Style::Brutal => {
                        command.yaw = bearing;
                        true
                    }
                    Style::Absent => {
                        command.yaw = bearing;
                        false
                    }
                }
            }
            _ => false,
        };
        if !biting {
            self.since_bite = 0.0;
        }
        command.buttons.set(Buttons::PRIMARY, primary);
        command
    }
}

/// Walks to the bench at the end of the pier, without sitting down.
pub fn go_to_the_end(sim: &mut Sim) -> Vec<PlayerCommand> {
    let seat = Bay::new().comforts.seats[0];
    let mut played = Vec::new();
    for _ in 0..60 * 60 {
        let state = sim.snapshot().players[0];
        if flat(state.position).distance(flat(seat)) < 1.2 {
            break;
        }
        let command = towards(state.position, flat(seat));
        sim.step(&[command]);
        played.push(command);
    }
    played
}
