use serde::{Deserialize, Serialize};

use crate::{PlayerCommand, Sim, SimSetup, Snapshot};

/// A recorded game: the setup, then each command at the first tick where it changes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Replay {
    pub setup: SimSetup,
    /// Length of the recording, in ticks.
    pub ticks: u64,
    /// Sorted by tick. Commands hold until replaced, as in [`Sim::step`].
    pub commands: Vec<(u64, PlayerCommand)>,
}

impl Replay {
    /// Commands that change at `tick` (the first step is tick 1).
    pub fn commands_at(&self, tick: u64) -> Vec<PlayerCommand> {
        let start = self.commands.partition_point(|(at, _)| *at < tick);
        self.commands[start..]
            .iter()
            .take_while(|(at, _)| *at == tick)
            .map(|(_, command)| *command)
            .collect()
    }

    /// Plays everything without a window and returns the final state.
    pub fn run(&self) -> Snapshot {
        let mut sim = Sim::new(&self.setup);
        for tick in 1..=self.ticks {
            sim.step(&self.commands_at(tick));
        }
        sim.snapshot()
    }
}

/// Builds a [`Replay`] while a game is being played.
pub struct ReplayRecorder {
    replay: Replay,
    last: Vec<PlayerCommand>,
}

impl ReplayRecorder {
    pub fn new(setup: SimSetup) -> Self {
        Self {
            replay: Replay {
                setup,
                ticks: 0,
                commands: Vec::new(),
            },
            last: Vec::new(),
        }
    }

    /// Call once per [`Sim::step`], with the same commands.
    pub fn record(&mut self, commands: &[PlayerCommand]) {
        self.replay.ticks += 1;
        for command in commands {
            match self
                .last
                .iter_mut()
                .find(|last| last.player == command.player)
            {
                Some(last) if last == command => continue,
                Some(last) => *last = *command,
                None => self.last.push(*command),
            }
            self.replay.commands.push((self.replay.ticks, *command));
        }
    }

    pub fn replay(&self) -> &Replay {
        &self.replay
    }
}
